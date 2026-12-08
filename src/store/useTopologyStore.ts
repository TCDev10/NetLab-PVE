import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";

import {
  EngineEvents,
  type NodeRuntimeStatus,
  type NodeStatusEvent,
  addNode as ipcAddNode,
  connectNodes as ipcConnectNodes,
  createEmptyTopology,
  disconnectNodes as ipcDisconnectNodes,
  fastForwardTime as ipcFastForward,
  getEngineStatus,
  loadTopologyFile,
  removeNode as ipcRemoveNode,
  replaceLabTopology,
  saveTopologyFile,
  startEngine as ipcStartEngine,
  stopEngine as ipcStopEngine,
  updateLinkDegradation as ipcUpdateDegradation,
  updateWirelessPositions as ipcUpdatePositions,
} from "../api/tauriClient";
import type { CatalogDevice } from "../catalog/devices";
import { createNodeFromCatalog } from "../catalog/devices";
import { topologyHistory } from "./historyMiddleware";
import { useActivityStore } from "./useActivityStore";
import type {
  EngineStatus,
  Interface,
  Link,
  LinkDegradation,
  Node,
  Topology,
} from "../types";

export type CanvasTool =
  | "select"
  | "cable_auto"
  | "copper"
  | "fiber"
  | "serial"
  | "note"
  | "subnet"
  | "delete";

export type UiLabMode = "realtime" | "simulation";
export type WorkspaceTab = "logical" | "physical";

export interface CanvasNote {
  id: string;
  x: number;
  y: number;
  text: string;
}

export interface SubnetArea {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  label: string;
  color: string;
}

export interface PendingCable {
  sourceNodeId: string;
  sourceIface?: string;
}

interface TopologyState {
  topology: Topology | null;
  engineStatus: EngineStatus | null;
  nodeStatuses: Record<string, NodeStatusEvent>;
  selectedNodeId: string | null;
  selectedLinkId: string | null;
  tool: CanvasTool;
  uiMode: UiLabMode;
  workspaceTab: WorkspaceTab;
  zoom: number;
  stagePos: { x: number; y: number };
  notes: CanvasNote[];
  subnetAreas: SubnetArea[];
  pendingCable: PendingCable | null;
  portModal: {
    sourceNodeId: string;
    targetNodeId: string;
    mediaHint: "ethernet" | "serial" | "fiber";
  } | null;
  busy: boolean;
  engineBusy: boolean;
  error: string | null;
  bootMessage: string | null;

  setError: (msg: string | null) => void;
  setTool: (tool: CanvasTool) => void;
  setUiMode: (mode: UiLabMode) => void;
  setWorkspaceTab: (tab: WorkspaceTab) => void;
  setZoom: (zoom: number) => void;
  setStagePos: (pos: { x: number; y: number }) => void;
  selectNode: (id: string | null) => void;
  selectLink: (id: string | null) => void;
  clearPortModal: () => void;

  hydrateEngine: () => Promise<void>;
  bindBackendEvents: () => Promise<UnlistenFn>;
  newProject: (name?: string) => Promise<void>;
  openProject: (path: string) => Promise<void>;
  saveProject: (path: string) => Promise<void>;
  startOrStopEngine: () => Promise<void>;
  fastForward: () => Promise<void>;

  dropCatalogDevice: (
    device: CatalogDevice,
    position: { x: number; y: number },
  ) => Promise<void>;
  moveNode: (nodeId: string, position: { x: number; y: number }) => Promise<void>;
  beginCableFrom: (nodeId: string) => void;
  completeCableTo: (nodeId: string) => Promise<void>;
  confirmCablePorts: (
    sourceIface: string,
    targetIface: string,
  ) => Promise<void>;
  deleteSelection: () => Promise<void>;
  updateDegradation: (
    linkId: string,
    degradation: LinkDegradation,
  ) => Promise<void>;
  addNote: (x: number, y: number) => void;
  addSubnetArea: (x: number, y: number) => void;
  getNode: (id: string) => Node | undefined;
  upsertLocalNode: (node: Node) => void;
  getLink: (id: string) => Link | undefined;
  renameNode: (nodeId: string, name: string) => void;
  patchNodeInterface: (
    nodeId: string,
    ifaceName: string,
    patch: Partial<Interface>,
  ) => void;

  /** Bumps when undo stack changes so toolbar can re-render. */
  historyEpoch: number;
  /** Push current topo+notes+subnets onto undo stack (max 50). */
  pushHistory: () => void;
  undo: () => Promise<void>;
  redo: () => Promise<void>;
  canUndo: () => boolean;
  canRedo: () => boolean;
}

function currentHistorySnapshot(get: () => TopologyState) {
  const s = get();
  return {
    topology: s.topology,
    notes: s.notes,
    subnetAreas: s.subnetAreas,
  };
}

function defaultDegradation(): LinkDegradation {
  return {
    latencyMs: 2,
    jitterMs: 0,
    packetLossPercent: 0,
    bandwidthMbps: 1000,
    corruptionPercent: 0,
  };
}

function ethIfaces(node: Node): Interface[] {
  return node.interfaces.filter((i) => i.media === "ethernet" || i.media === "serial");
}

export const useTopologyStore = create<TopologyState>((set, get) => ({
  topology: null,
  engineStatus: null,
  nodeStatuses: {},
  selectedNodeId: null,
  selectedLinkId: null,
  tool: "select",
  uiMode: "realtime",
  workspaceTab: "logical",
  zoom: 1,
  stagePos: { x: 0, y: 0 },
  notes: [],
  subnetAreas: [],
  pendingCable: null,
  portModal: null,
  busy: false,
  engineBusy: false,
  error: null,
  bootMessage: null,
  historyEpoch: 0,

  setError: (msg) => set({ error: msg }),
  setTool: (tool) => set({ tool, pendingCable: null, portModal: null }),
  setUiMode: (uiMode) => set({ uiMode }),
  setWorkspaceTab: (workspaceTab) => set({ workspaceTab }),
  setZoom: (zoom) => set({ zoom: Math.min(2.5, Math.max(0.25, zoom)) }),
  setStagePos: (stagePos) => set({ stagePos }),
  selectNode: (id) => set({ selectedNodeId: id, selectedLinkId: null }),
  selectLink: (id) => set({ selectedLinkId: id, selectedNodeId: null }),
  clearPortModal: () => set({ portModal: null, pendingCable: null }),

  hydrateEngine: async () => {
    try {
      const engineStatus = await getEngineStatus();
      set({ engineStatus, bootMessage: engineStatus.message });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Stato motore non disponibile",
      });
    }
  },

  bindBackendEvents: async () => {
    const unsubs: UnlistenFn[] = [];
    unsubs.push(
      await listen<Record<string, unknown>>(EngineEvents.stateChanged, (ev) => {
        const p = ev.payload;
        set((s) => ({
          engineStatus: {
            ...(s.engineStatus ?? {
              state: "not_initialized",
              nodeCount: 0,
              linkCount: 0,
              mode: "local",
              projectOpen: false,
              projectName: null,
              projectPath: null,
              message: null,
            }),
            state: (p.state as EngineStatus["state"]) ?? s.engineStatus?.state ?? "not_initialized",
            message: (p.message as string) ?? null,
            accelerator: (p.accelerator as string) ?? null,
            sessionTokenPresent: Boolean(p.sessionTokenPresent),
          },
          engineBusy:
            p.state === "starting" || p.state === "stopping",
          bootMessage: (p.message as string) ?? null,
        }));
      }),
    );
    unsubs.push(
      await listen<NodeStatusEvent>(EngineEvents.nodeStatusChanged, (ev) => {
        const st = ev.payload;
        set((s) => ({
          nodeStatuses: { ...s.nodeStatuses, [st.nodeId]: st },
        }));
      }),
    );
    return () => {
      for (const u of unsubs) u();
    };
  },

  pushHistory: () => {
    topologyHistory.push(currentHistorySnapshot(get));
    set((s) => ({ historyEpoch: s.historyEpoch + 1 }));
  },

  canUndo: () => topologyHistory.canUndo,
  canRedo: () => topologyHistory.canRedo,

  undo: async () => {
    const snap = topologyHistory.undo(currentHistorySnapshot(get));
    if (!snap) return;
    topologyHistory.beginApply();
    set({
      topology: snap.topology,
      notes: snap.notes,
      subnetAreas: snap.subnetAreas,
      selectedNodeId: null,
      selectedLinkId: null,
      historyEpoch: get().historyEpoch + 1,
    });
    topologyHistory.endApply();
    if (snap.topology) {
      try {
        await replaceLabTopology(snap.topology);
      } catch (e) {
        set({
          error:
            e instanceof Error ? e.message : "Sincronizzazione Undo fallita",
        });
      }
    }
  },

  redo: async () => {
    const snap = topologyHistory.redo(currentHistorySnapshot(get));
    if (!snap) return;
    topologyHistory.beginApply();
    set({
      topology: snap.topology,
      notes: snap.notes,
      subnetAreas: snap.subnetAreas,
      selectedNodeId: null,
      selectedLinkId: null,
      historyEpoch: get().historyEpoch + 1,
    });
    topologyHistory.endApply();
    if (snap.topology) {
      try {
        await replaceLabTopology(snap.topology);
      } catch (e) {
        set({
          error:
            e instanceof Error ? e.message : "Sincronizzazione Redo fallita",
        });
      }
    }
  },

  newProject: async (name = "Nuovo laboratorio") => {
    set({ busy: true, error: null });
    try {
      const topology = await createEmptyTopology(name);
      const engineStatus = await getEngineStatus();
      topologyHistory.clear();
      set({
        topology,
        engineStatus,
        notes: [],
        subnetAreas: [],
        nodeStatuses: {},
        selectedNodeId: null,
        selectedLinkId: null,
      });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Nuovo progetto fallito" });
    } finally {
      set({ busy: false });
    }
  },

  openProject: async (path) => {
    set({ busy: true, error: null });
    try {
      const topology = await loadTopologyFile(path);
      const engineStatus = await getEngineStatus();
      topologyHistory.clear();
      set({
        topology,
        engineStatus,
        notes: [],
        subnetAreas: [],
        nodeStatuses: {},
        selectedNodeId: null,
        selectedLinkId: null,
      });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Apertura fallita" });
    } finally {
      set({ busy: false });
    }
  },

  saveProject: async (path) => {
    const { topology } = get();
    if (!topology) {
      set({ error: "Nessun progetto aperto" });
      return;
    }
    set({ busy: true, error: null });
    try {
      const saved = await saveTopologyFile(path, topology);
      const engineStatus = await getEngineStatus();
      set({ topology: saved, engineStatus });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Salvataggio fallito" });
    } finally {
      set({ busy: false });
    }
  },

  startOrStopEngine: async () => {
    const state = get().engineStatus?.state;
    set({ engineBusy: true, error: null, bootMessage: "Operazione motore…" });
    try {
      if (state === "ready" || state === "running") {
        await ipcStopEngine();
      } else {
        await ipcStartEngine();
      }
      const engineStatus = await getEngineStatus();
      set({ engineStatus, bootMessage: engineStatus.message });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Avvio/arresto motore fallito",
      });
    } finally {
      set({ engineBusy: false });
    }
  },

  fastForward: async () => {
    set({ busy: true, error: null });
    try {
      await ipcFastForward();
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Fast Forward fallito",
      });
    } finally {
      set({ busy: false });
    }
  },

  dropCatalogDevice: async (device, position) => {
    if (useActivityStore.getState().topologyEditLocked()) {
      set({
        error:
          "Topologia bloccata dall'attività studente — sblocca con password docente",
      });
      return;
    }
    if (!get().topology) {
      await get().newProject();
    }
    get().pushHistory();
    set({ busy: true, error: null });
    try {
      const node = createNodeFromCatalog(device, position);
      const status = await ipcAddNode(node);
      set((s) => {
        if (!s.topology) return s;
        const nodes = s.topology.nodes.some((n) => n.id === node.id)
          ? s.topology.nodes
          : [...s.topology.nodes, node];
        return {
          topology: { ...s.topology, nodes },
          nodeStatuses: { ...s.nodeStatuses, [node.id]: status },
          selectedNodeId: node.id,
        };
      });
      const engineStatus = await getEngineStatus();
      set({ engineStatus });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "add_node fallito",
      });
    } finally {
      set({ busy: false });
    }
  },

  moveNode: async (nodeId, position) => {
    // Called on drag end → one history step per completed move.
    get().pushHistory();
    set((s) => {
      if (!s.topology) return s;
      return {
        topology: {
          ...s.topology,
          nodes: s.topology.nodes.map((n) =>
            n.id === nodeId ? { ...n, position } : n,
          ),
        },
      };
    });
    const node = get().getNode(nodeId);
    if (node?.wireless) {
      try {
        await ipcUpdatePositions([{ nodeId, x: position.x, y: position.y }]);
      } catch (e) {
        set({
          error:
            e instanceof Error
              ? e.message
              : "Aggiornamento posizione wireless fallito",
        });
      }
    }
  },

  beginCableFrom: (nodeId) => {
    if (useActivityStore.getState().topologyEditLocked()) {
      set({
        error:
          "Topologia bloccata dall'attività studente — sblocca con password docente",
      });
      return;
    }
    set({ pendingCable: { sourceNodeId: nodeId }, selectedNodeId: nodeId });
  },

  completeCableTo: async (nodeId) => {
    if (useActivityStore.getState().topologyEditLocked()) {
      set({
        error:
          "Topologia bloccata dall'attività studente — sblocca con password docente",
      });
      return;
    }
    const { pendingCable, tool, topology } = get();
    if (!pendingCable || !topology || pendingCable.sourceNodeId === nodeId) {
      return;
    }
    const source = topology.nodes.find((n) => n.id === pendingCable.sourceNodeId);
    const target = topology.nodes.find((n) => n.id === nodeId);
    if (!source || !target) return;

    if (tool === "cable_auto") {
      const sIf = ethIfaces(source)[0] ?? source.interfaces[0];
      const tIf = ethIfaces(target)[0] ?? target.interfaces[0];
      if (!sIf || !tIf) {
        set({ error: "Nessuna interfaccia disponibile per il cavo" });
        return;
      }
      await wireLink(set, source.id, sIf.id, target.id, tIf.id);
      set({ pendingCable: null });
      return;
    }

    set({
      portModal: {
        sourceNodeId: source.id,
        targetNodeId: target.id,
        mediaHint: tool === "serial" ? "serial" : "ethernet",
      },
      pendingCable: null,
    });
  },

  confirmCablePorts: async (sourceIface, targetIface) => {
    const modal = get().portModal;
    if (!modal) return;
    await wireLink(
      set,
      modal.sourceNodeId,
      sourceIface,
      modal.targetNodeId,
      targetIface,
    );
    set({ portModal: null });
  },

  deleteSelection: async () => {
    if (useActivityStore.getState().topologyEditLocked()) {
      set({
        error:
          "Topologia bloccata dall'attività studente — sblocca con password docente",
      });
      return;
    }
    const { selectedNodeId, selectedLinkId, topology } = get();
    if (!topology) return;
    if (!selectedLinkId && !selectedNodeId) return;
    get().pushHistory();
    set({ busy: true, error: null });
    try {
      if (selectedLinkId) {
        await ipcDisconnectNodes(selectedLinkId);
        set((s) =>
          s.topology
            ? {
                topology: {
                  ...s.topology,
                  links: s.topology.links.filter((l) => l.id !== selectedLinkId),
                },
                selectedLinkId: null,
              }
            : s,
        );
      } else if (selectedNodeId) {
        await ipcRemoveNode(selectedNodeId);
        set((s) =>
          s.topology
            ? {
                topology: {
                  ...s.topology,
                  nodes: s.topology.nodes.filter((n) => n.id !== selectedNodeId),
                  links: s.topology.links.filter(
                    (l) =>
                      l.sourceNodeId !== selectedNodeId &&
                      l.targetNodeId !== selectedNodeId,
                  ),
                },
                selectedNodeId: null,
              }
            : s,
        );
      }
      const engineStatus = await getEngineStatus();
      set({ engineStatus });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Eliminazione fallita",
      });
    } finally {
      set({ busy: false });
    }
  },

  updateDegradation: async (linkId, degradation) => {
    get().pushHistory();
    set({ busy: true, error: null });
    try {
      await ipcUpdateDegradation(linkId, degradation);
      set((s) =>
        s.topology
          ? {
              topology: {
                ...s.topology,
                links: s.topology.links.map((l) =>
                  l.id === linkId ? { ...l, degradation } : l,
                ),
              },
            }
          : s,
      );
    } catch (e) {
      set({
        error:
          e instanceof Error ? e.message : "update_link_degradation fallito",
      });
    } finally {
      set({ busy: false });
    }
  },

  addNote: (x, y) => {
    get().pushHistory();
    set((s) => ({
      notes: [
        ...s.notes,
        {
          id: `note-${Date.now()}`,
          x,
          y,
          text: "Nota",
        },
      ],
      tool: "select",
    }));
  },

  addSubnetArea: (x, y) => {
    get().pushHistory();
    set((s) => ({
      subnetAreas: [
        ...s.subnetAreas,
        {
          id: `subnet-${Date.now()}`,
          x: x - 80,
          y: y - 60,
          width: 280,
          height: 180,
          label: `Subnet ${s.subnetAreas.length + 1}`,
          color: "rgba(61, 139, 253, 0.12)",
        },
      ],
      tool: "select",
    }));
  },

  getNode: (id) => get().topology?.nodes.find((n) => n.id === id),

  upsertLocalNode: (node) => {
    set((s) => {
      if (!s.topology) return s;
      const exists = s.topology.nodes.some((n) => n.id === node.id);
      return {
        topology: {
          ...s.topology,
          nodes: exists
            ? s.topology.nodes.map((n) => (n.id === node.id ? node : n))
            : [...s.topology.nodes, node],
        },
      };
    });
  },
  getLink: (id) => get().topology?.links.find((l) => l.id === id),

  renameNode: (nodeId, name) =>
    set((s) => {
      if (!s.topology) return s;
      return {
        topology: {
          ...s.topology,
          nodes: s.topology.nodes.map((n) =>
            n.id === nodeId ? { ...n, name } : n,
          ),
        },
      };
    }),

  patchNodeInterface: (nodeId, ifaceName, patch) =>
    set((s) => {
      if (!s.topology) return s;
      return {
        topology: {
          ...s.topology,
          nodes: s.topology.nodes.map((n) => {
            if (n.id !== nodeId) return n;
            return {
              ...n,
              interfaces: n.interfaces.map((iface) =>
                iface.name === ifaceName ? { ...iface, ...patch } : iface,
              ),
            };
          }),
        },
      };
    }),
}));

async function wireLink(
  set: (
    partial:
      | Partial<TopologyState>
      | ((s: TopologyState) => Partial<TopologyState>),
  ) => void,
  sourceNodeId: string,
  sourceIface: string,
  targetNodeId: string,
  targetIface: string,
) {
  useTopologyStore.getState().pushHistory();
  set({ busy: true, error: null });
  try {
    const linkId = `link-${Date.now().toString(36)}`;
    const link = await ipcConnectNodes({
      linkId,
      sourceNodeId,
      sourceIface,
      targetNodeId,
      targetIface,
      degradation: defaultDegradation(),
    });
    set((s) =>
      s.topology
        ? {
            topology: {
              ...s.topology,
              links: s.topology.links.some((l) => l.id === link.id)
                ? s.topology.links
                : [...s.topology.links, link],
            },
            selectedLinkId: link.id,
          }
        : s,
    );
    const engineStatus = await getEngineStatus();
    set({ engineStatus });
  } catch (e) {
    set({
      error: e instanceof Error ? e.message : "connect_nodes fallito",
    });
  } finally {
    set({ busy: false });
  }
}

export function nodeStatusColor(
  status: NodeRuntimeStatus | undefined,
): string {
  switch (status) {
    case "ready":
      return "#3fbf7f";
    case "booting":
    case "creating":
      return "#e0a24a";
    case "error":
    case "stopped":
      return "#e35d6a";
    default:
      return "#8b9bb0";
  }
}
