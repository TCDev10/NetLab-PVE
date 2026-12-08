import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";

import {
  EngineEvents,
  fetchNodeTables,
  getCapturedPackets,
  ingestCaptureLine,
  sendComplexPdu,
  sendSimplePdu,
  setSimulationMode,
  type ComplexPduSpec,
} from "../api/tauriClient";
import type { Node, SimulationPacket } from "../types";
import { useTopologyStore } from "./useTopologyStore";

export const PROTOCOL_FILTER_OPTIONS = [
  "ARP",
  "ICMP",
  "DHCP",
  "DNS",
  "OSPF",
  "BGP",
  "TCP",
  "UDP",
  "QUIC",
  "HTTP/3",
  "802.11",
] as const;

export type ProtocolFilterId = (typeof PROTOCOL_FILTER_OPTIONS)[number];

export type SimInteraction = "none" | "simple_pdu" | "inspect";

export interface NodeTablesSnapshot {
  arpTable?: unknown;
  macTable?: unknown;
  routingTable?: unknown;
  natTable?: unknown;
  ospfNeighbors?: unknown;
  bgpSummary?: unknown;
  raw?: unknown;
}

function defaultFilters(): Record<ProtocolFilterId, boolean> {
  return Object.fromEntries(
    PROTOCOL_FILTER_OPTIONS.map((p) => [p, true]),
  ) as Record<ProtocolFilterId, boolean>;
}

function normalizeProtocol(proto: string): string {
  const p = proto.trim().toUpperCase();
  if (p === "HTTP3" || p === "HTTP/3") return "HTTP/3";
  if (p === "WLAN" || p === "802.11" || p === "WIFI") return "802.11";
  return p;
}

function protocolMatchesFilter(
  proto: string,
  filters: Record<ProtocolFilterId, boolean>,
): boolean {
  const n = normalizeProtocol(proto);
  const key = PROTOCOL_FILTER_OPTIONS.find(
    (f) => f === n || (f === "HTTP/3" && n === "HTTP3"),
  );
  if (!key) return true;
  return filters[key];
}

function nodeName(nodes: Node[], id: string): string {
  return nodes.find((n) => n.id === id)?.name ?? id;
}

function pathNodesForPacket(
  pkt: SimulationPacket,
  nodes: Node[],
): string[] {
  if (pkt.path && pkt.path.length >= 2) return pkt.path;
  if (pkt.hops && pkt.hops.length >= 2) {
    return pkt.hops.map((h) => h.nodeId);
  }
  const src = pkt.sourceNodeId;
  const dst = pkt.destinationNodeId;
  if (src && dst && src !== dst) return [src, dst];
  // Fallback: first two nodes
  if (nodes.length >= 2) return [nodes[0].id, nodes[1].id];
  return src ? [src] : [];
}

function buildSyntheticEk(
  src: Node,
  dst: Node,
  kind: "arp" | "icmp",
): string {
  const srcMac = src.interfaces[0]?.mac ?? "02:00:00:00:00:01";
  const dstMac = dst.interfaces[0]?.mac ?? "02:00:00:00:00:02";
  const srcIp =
    src.interfaces.find((i) => i.ipv4)?.ipv4?.split("/")[0] ?? "10.0.0.1";
  const dstIp =
    dst.interfaces.find((i) => i.ipv4)?.ipv4?.split("/")[0] ?? "10.0.0.2";
  if (kind === "arp") {
    return JSON.stringify({
      timestamp: String(Date.now() / 1000),
      layers: {
        frame: {
          frame_frame_len: "42",
          frame_frame_protocols: "eth:ethertype:arp",
        },
        eth: { eth_eth_src: srcMac, eth_eth_dst: "ff:ff:ff:ff:ff:ff" },
        arp: {
          arp_arp_src_proto_ipv4: srcIp,
          arp_arp_dst_proto_ipv4: dstIp,
        },
      },
    });
  }
  return JSON.stringify({
    timestamp: String(Date.now() / 1000),
    layers: {
      frame: { frame_frame_len: "98" },
      eth: { eth_eth_src: srcMac, eth_eth_dst: dstMac },
      ip: {
        ip_ip_src: srcIp,
        ip_ip_dst: dstIp,
        ip_ip_ttl: "64",
      },
      icmp: { icmp_icmp_type: "8", icmp_icmp_code: "0" },
    },
  });
}

function localFallbackPacket(
  src: Node,
  dst: Node,
  protocol: string,
  summary: string,
): SimulationPacket {
  return {
    id: `local-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    sourceNodeId: src.id,
    destinationNodeId: dst.id,
    protocol,
    payloadSize: protocol === "ARP" ? 42 : 98,
    ttl: 64,
    timestampMs: Date.now(),
    path: [src.id, dst.id],
    hops: [
      { nodeId: src.id },
      { nodeId: dst.id },
    ],
    summary,
    inboundLayers: [],
    outboundLayers: [],
  };
}

function parseTables(raw: unknown): NodeTablesSnapshot {
  if (!raw || typeof raw !== "object") return { raw };
  const o = raw as Record<string, unknown>;
  return {
    arpTable: o.arpTable ?? o.arp_table ?? o.arp,
    macTable: o.macTable ?? o.mac_table ?? o.mac,
    routingTable: o.routingTable ?? o.routing_table ?? o.routes,
    natTable: o.natTable ?? o.nat_table ?? o.nat,
    ospfNeighbors: o.ospfNeighbors ?? o.ospf_neighbors,
    bgpSummary: o.bgpSummary ?? o.bgp_summary,
    raw,
  };
}

interface SimulationState {
  enabled: boolean;
  interaction: SimInteraction;
  simplePduSourceId: string | null;
  packets: SimulationPacket[];
  protocolFilters: Record<ProtocolFilterId, boolean>;
  playing: boolean;
  playIndex: number;
  hopIndex: number;
  hopProgress: number;
  speed: number;
  selectedPacketId: string | null;
  pduModalOpen: boolean;
  complexModalOpen: boolean;
  filterModalOpen: boolean;
  inspectNodeId: string | null;
  inspectAnchor: { x: number; y: number } | null;
  inspectTables: NodeTablesSnapshot | null;
  inspectLoading: boolean;
  inspectError: string | null;
  busy: boolean;

  filteredPackets: () => SimulationPacket[];
  currentPacket: () => SimulationPacket | null;

  setEnabled: (enabled: boolean) => Promise<void>;
  setInteraction: (interaction: SimInteraction) => void;
  setPlaying: (playing: boolean) => void;
  togglePlay: () => void;
  stepForward: () => void;
  stepBack: () => void;
  setSpeed: (speed: number) => void;
  setHopProgress: (p: number) => void;
  tickAnimation: (dtMs: number) => void;
  resetSimulation: () => void;
  setProtocolFilter: (id: ProtocolFilterId, on: boolean) => void;
  setAllProtocolFilters: (on: boolean) => void;
  openFilterModal: (open: boolean) => void;
  openComplexModal: (open: boolean) => void;
  openPduModal: (packetId: string | null) => void;
  selectEventIndex: (index: number) => void;
  appendPacket: (pkt: SimulationPacket) => void;
  refreshPackets: () => Promise<void>;
  bindCaptureEvents: () => Promise<UnlistenFn>;
  handleNodeClick: (nodeId: string, clientPos?: { x: number; y: number }) => Promise<void>;
  sendComplex: (spec: ComplexPduSpec) => Promise<void>;
  closeInspect: () => void;
}

export const useSimulationStore = create<SimulationState>((set, get) => ({
  enabled: false,
  interaction: "none",
  simplePduSourceId: null,
  packets: [],
  protocolFilters: defaultFilters(),
  playing: false,
  playIndex: 0,
  hopIndex: 0,
  hopProgress: 0,
  speed: 1,
  selectedPacketId: null,
  pduModalOpen: false,
  complexModalOpen: false,
  filterModalOpen: false,
  inspectNodeId: null,
  inspectAnchor: null,
  inspectTables: null,
  inspectLoading: false,
  inspectError: null,
  busy: false,

  filteredPackets: () => {
    const { packets, protocolFilters } = get();
    return packets.filter((p) =>
      protocolMatchesFilter(p.protocol, protocolFilters),
    );
  },

  currentPacket: () => {
    const list = get().filteredPackets();
    const idx = get().playIndex;
    return list[idx] ?? null;
  },

  setEnabled: async (enabled) => {
    set({ busy: true });
    try {
      const status = await setSimulationMode(enabled);
      useTopologyStore.setState({
        uiMode: enabled ? "simulation" : "realtime",
        engineStatus: status,
      });
      set({
        enabled,
        interaction: "none",
        simplePduSourceId: null,
        playing: false,
        playIndex: 0,
        hopIndex: 0,
        hopProgress: 0,
        ...(enabled
          ? {}
          : {
              packets: [],
              inspectNodeId: null,
              inspectTables: null,
              pduModalOpen: false,
              complexModalOpen: false,
            }),
      });
      if (enabled) {
        await get().refreshPackets();
      }
    } catch (e) {
      useTopologyStore.getState().setError(
        e instanceof Error ? e.message : "Simulation mode fallita",
      );
    } finally {
      set({ busy: false });
    }
  },

  setInteraction: (interaction) =>
    set({
      interaction,
      simplePduSourceId: null,
    }),

  setPlaying: (playing) => set({ playing }),
  togglePlay: () => set((s) => ({ playing: !s.playing })),

  stepForward: () => {
    const list = get().filteredPackets();
    if (list.length === 0) return;
    const topo = useTopologyStore.getState().topology;
    const nodes = topo?.nodes ?? [];
    const pkt = list[get().playIndex];
    const path = pkt ? pathNodesForPacket(pkt, nodes) : [];
    const maxHop = Math.max(0, path.length - 2);
    if (get().hopProgress < 0.999 && path.length >= 2) {
      set({ hopProgress: 1, playing: false });
      return;
    }
    if (get().hopIndex < maxHop) {
      set({ hopIndex: get().hopIndex + 1, hopProgress: 0, playing: false });
      return;
    }
    const next = Math.min(list.length - 1, get().playIndex + 1);
    set({
      playIndex: next,
      hopIndex: 0,
      hopProgress: 0,
      playing: false,
      selectedPacketId: list[next]?.id ?? null,
    });
  },

  stepBack: () => {
    const list = get().filteredPackets();
    if (list.length === 0) return;
    if (get().hopProgress > 0.01 || get().hopIndex > 0) {
      if (get().hopProgress > 0.01) {
        set({ hopProgress: 0, playing: false });
        return;
      }
      set({
        hopIndex: Math.max(0, get().hopIndex - 1),
        hopProgress: 1,
        playing: false,
      });
      return;
    }
    const prev = Math.max(0, get().playIndex - 1);
    const topo = useTopologyStore.getState().topology;
    const nodes = topo?.nodes ?? [];
    const pkt = list[prev];
    const path = pkt ? pathNodesForPacket(pkt, nodes) : [];
    set({
      playIndex: prev,
      hopIndex: Math.max(0, path.length - 2),
      hopProgress: path.length >= 2 ? 1 : 0,
      playing: false,
      selectedPacketId: list[prev]?.id ?? null,
    });
  },

  setSpeed: (speed) => set({ speed: Math.min(4, Math.max(0.25, speed)) }),
  setHopProgress: (p) => set({ hopProgress: Math.min(1, Math.max(0, p)) }),

  tickAnimation: (dtMs) => {
    const s = get();
    if (!s.playing || !s.enabled) return;
    const list = s.filteredPackets();
    if (list.length === 0) {
      set({ playing: false });
      return;
    }
    const topo = useTopologyStore.getState().topology;
    const nodes = topo?.nodes ?? [];
    const pkt = list[s.playIndex];
    if (!pkt) {
      set({ playing: false });
      return;
    }
    const path = pathNodesForPacket(pkt, nodes);
    if (path.length < 2) {
      // Advance to next packet
      if (s.playIndex >= list.length - 1) {
        set({ playing: false, hopProgress: 1 });
        return;
      }
      set({
        playIndex: s.playIndex + 1,
        hopIndex: 0,
        hopProgress: 0,
        selectedPacketId: list[s.playIndex + 1]?.id ?? null,
      });
      return;
    }
    const maxHop = path.length - 2;
    const hopMs = 900 / s.speed;
    let progress = s.hopProgress + dtMs / hopMs;
    let hopIndex = s.hopIndex;
    let playIndex = s.playIndex;
    while (progress >= 1) {
      progress -= 1;
      if (hopIndex < maxHop) {
        hopIndex += 1;
      } else if (playIndex < list.length - 1) {
        playIndex += 1;
        hopIndex = 0;
        const nextPkt = list[playIndex];
        const nextPath = nextPkt
          ? pathNodesForPacket(nextPkt, nodes)
          : [];
        if (nextPath.length < 2) {
          set({
            playIndex,
            hopIndex: 0,
            hopProgress: 0,
            selectedPacketId: nextPkt?.id ?? null,
          });
          return;
        }
      } else {
        set({
          playing: false,
          hopProgress: 1,
          hopIndex: maxHop,
          selectedPacketId: list[playIndex]?.id ?? null,
        });
        return;
      }
    }
    set({
      hopProgress: progress,
      hopIndex,
      playIndex,
      selectedPacketId: list[playIndex]?.id ?? null,
    });
  },

  resetSimulation: () =>
    set({
      packets: [],
      playIndex: 0,
      hopIndex: 0,
      hopProgress: 0,
      playing: false,
      selectedPacketId: null,
      pduModalOpen: false,
    }),

  setProtocolFilter: (id, on) =>
    set((s) => ({
      protocolFilters: { ...s.protocolFilters, [id]: on },
      playIndex: 0,
      hopIndex: 0,
      hopProgress: 0,
    })),

  setAllProtocolFilters: (on) =>
    set({
      protocolFilters: Object.fromEntries(
        PROTOCOL_FILTER_OPTIONS.map((p) => [p, on]),
      ) as Record<ProtocolFilterId, boolean>,
      playIndex: 0,
      hopIndex: 0,
      hopProgress: 0,
    }),

  openFilterModal: (open) => set({ filterModalOpen: open }),
  openComplexModal: (open) => set({ complexModalOpen: open }),

  openPduModal: (packetId) =>
    set({
      selectedPacketId: packetId,
      pduModalOpen: packetId != null,
      playing: false,
    }),

  selectEventIndex: (index) => {
    const list = get().filteredPackets();
    if (index < 0 || index >= list.length) return;
    set({
      playIndex: index,
      hopIndex: 0,
      hopProgress: 0,
      playing: false,
      selectedPacketId: list[index]?.id ?? null,
    });
  },

  appendPacket: (pkt) =>
    set((s) => {
      const exists = s.packets.some((p) => p.id === pkt.id);
      const packets = exists
        ? s.packets.map((p) => (p.id === pkt.id ? pkt : p))
        : [...s.packets, pkt];
      return {
        packets,
        selectedPacketId: s.selectedPacketId ?? pkt.id,
      };
    }),

  refreshPackets: async () => {
    try {
      const packets = await getCapturedPackets();
      set((s) => ({
        packets,
        playIndex: Math.min(s.playIndex, Math.max(0, packets.length - 1)),
      }));
    } catch {
      /* ignore when engine mock offline */
    }
  },

  bindCaptureEvents: async () => {
    const unlisten = await listen<SimulationPacket>(
      EngineEvents.packetCaptured,
      (ev) => {
        get().appendPacket(ev.payload);
      },
    );
    return unlisten;
  },

  handleNodeClick: async (nodeId, clientPos) => {
    const s = get();
    if (!s.enabled) return;
    const topo = useTopologyStore.getState().topology;
    if (!topo) return;

    if (s.interaction === "inspect") {
      set({
        inspectNodeId: nodeId,
        inspectAnchor: clientPos ?? { x: 80, y: 80 },
        inspectLoading: true,
        inspectError: null,
        inspectTables: null,
      });
      try {
        const raw = await fetchNodeTables(nodeId);
        set({
          inspectTables: parseTables(raw),
          inspectLoading: false,
        });
      } catch (e) {
        set({
          inspectLoading: false,
          inspectError:
            e instanceof Error ? e.message : "Tabelle non disponibili",
        });
      }
      return;
    }

    if (s.interaction === "simple_pdu") {
      if (!s.simplePduSourceId) {
        set({ simplePduSourceId: nodeId });
        return;
      }
      if (s.simplePduSourceId === nodeId) return;
      const srcId = s.simplePduSourceId;
      const dstId = nodeId;
      set({ busy: true, simplePduSourceId: null, interaction: "none" });
      try {
        await sendSimplePdu({ srcNodeId: srcId, dstNodeId: dstId, count: 2 });
        const src = topo.nodes.find((n) => n.id === srcId);
        const dst = topo.nodes.find((n) => n.id === dstId);
        if (src && dst) {
          try {
            const a = await ingestCaptureLine(buildSyntheticEk(src, dst, "arp"));
            if (a) get().appendPacket(a);
            const b = await ingestCaptureLine(
              buildSyntheticEk(src, dst, "icmp"),
            );
            if (b) get().appendPacket(b);
          } catch {
            get().appendPacket(
              localFallbackPacket(
                src,
                dst,
                "ARP",
                `Who has ${nodeName(topo.nodes, dstId)}?`,
              ),
            );
            get().appendPacket(
              localFallbackPacket(
                src,
                dst,
                "ICMP",
                `Echo request ${nodeName(topo.nodes, srcId)} → ${nodeName(topo.nodes, dstId)}`,
              ),
            );
          }
        }
        await get().refreshPackets();
        const list = get().filteredPackets();
        if (list.length > 0) {
          set({
            playIndex: Math.max(0, list.length - 2),
            hopIndex: 0,
            hopProgress: 0,
            playing: true,
            selectedPacketId: list[Math.max(0, list.length - 2)]?.id ?? null,
          });
        }
      } catch (e) {
        useTopologyStore.getState().setError(
          e instanceof Error ? e.message : "Simple PDU fallita",
        );
      } finally {
        set({ busy: false });
      }
    }
  },

  sendComplex: async (spec) => {
    const topo = useTopologyStore.getState().topology;
    set({ busy: true, complexModalOpen: false });
    try {
      await sendComplexPdu(spec);
      const src = topo?.nodes.find((n) => n.id === spec.srcNodeId);
      const dst = topo?.nodes.find((n) => n.id === spec.dstNodeId);
      if (src && dst) {
        const proto =
          spec.kind === "icmp"
            ? "ICMP"
            : spec.kind === "dns"
              ? "DNS"
              : spec.kind === "http"
                ? "HTTP/3"
                : spec.kind === "tcp"
                  ? "TCP"
                  : "UDP";
        try {
          const line = buildSyntheticEk(
            src,
            dst,
            spec.kind === "icmp" ? "icmp" : "icmp",
          );
          // Prefer real capture; seed ICMP-shaped frame then override protocol locally if needed
          const pkt = await ingestCaptureLine(line);
          if (pkt) {
            get().appendPacket({
              ...pkt,
              protocol: proto,
              summary: `Complex PDU ${proto} → ${spec.target || dst.name}`,
            });
          } else {
            get().appendPacket(
              localFallbackPacket(
                src,
                dst,
                proto,
                `Complex PDU ${proto} → ${spec.target || dst.name}`,
              ),
            );
          }
        } catch {
          get().appendPacket(
            localFallbackPacket(
              src,
              dst,
              proto,
              `Complex PDU ${proto} → ${spec.target || dst.name}`,
            ),
          );
        }
      }
      await get().refreshPackets();
      set({ playing: true, hopIndex: 0, hopProgress: 0 });
    } catch (e) {
      useTopologyStore.getState().setError(
        e instanceof Error ? e.message : "Complex PDU fallita",
      );
    } finally {
      set({ busy: false });
    }
  },

  closeInspect: () =>
    set({
      inspectNodeId: null,
      inspectAnchor: null,
      inspectTables: null,
      inspectError: null,
      inspectLoading: false,
    }),
}));

export function packetPathNodes(
  pkt: SimulationPacket,
  nodes: Node[],
): string[] {
  return pathNodesForPacket(pkt, nodes);
}

export function formatEventTime(pkt: SimulationPacket, baseMs: number): string {
  const delta = Math.max(0, (pkt.timestampMs - baseMs) / 1000);
  return `${delta.toFixed(3)}s`;
}
