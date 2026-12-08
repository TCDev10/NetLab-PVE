import type Konva from "konva";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Circle, Group, Layer, Line, Rect, Stage, Text } from "react-konva";

import { canvasIconGlyph } from "../assets/icons/netlabIcons";
import { deviceByKind, type CatalogDevice } from "../catalog/devices";
import { useIotStore } from "../store/useIotStore";
import { useSimulationStore } from "../store/useSimulationStore";
import {
  nodeStatusColor,
  useTopologyStore,
} from "../store/useTopologyStore";
import { fetchGuestState } from "../api/tauriClient";
import type { Link, Node } from "../types";
import { isLiveGuestState } from "../types/guest";
import { portStatusColor, type StpPortState } from "../types/schemas";
import { linkSpeedLabel } from "./physical/physicalSite";
import { DRAG_MIME } from "./DeviceCatalogSidebar";
import { PhysicalWorkspace } from "./physical/PhysicalWorkspace";
import { PacketAnimationLayer } from "./simulation/PacketAnimationLayer";

/** nodeId → iface → STP / err-disabled state (synced from guest GET /state). */
type PortStateMap = Record<string, Record<string, StpPortState>>;

const NODE_W = 72;
const NODE_H = 56;

function iconLabel(node: Node): string {
  if (node.nodeType === "ip_phone" && node.ipPhone?.extension) {
    return `IP${node.ipPhone.extension}`;
  }
  return canvasIconGlyph(node);
}

function mid(a: Node, b: Node) {
  return {
    x: (a.position.x + b.position.x) / 2,
    y: (a.position.y + b.position.y) / 2,
  };
}

function isCellularLink(link: Link, nodes: Node[]): boolean {
  const a = nodes.find((n) => n.id === link.sourceNodeId);
  const b = nodes.find((n) => n.id === link.targetNodeId);
  return Boolean(
    a?.nodeType === "cell_tower" ||
      b?.nodeType === "cell_tower" ||
      link.sourceInterfaceId === "rf0" ||
      link.targetInterfaceId === "rf0",
  );
}

function isWirelessLink(link: Link, nodes: Node[]): boolean {
  if (isCellularLink(link, nodes)) return false;
  if (link.linkType === "wireless") return true;
  const a = nodes.find((n) => n.id === link.sourceNodeId);
  const b = nodes.find((n) => n.id === link.targetNodeId);
  return Boolean(a?.wireless?.mloEnabled && b?.wireless);
}

function resolvePortState(
  map: PortStateMap,
  node: Node,
  ifaceId: string,
): StpPortState | undefined {
  const byNode = map[node.id];
  if (!byNode) return undefined;
  if (byNode[ifaceId]) return byNode[ifaceId];
  // Match by interface name when link stores name vs id.
  const iface = node.interfaces.find((i) => i.id === ifaceId || i.name === ifaceId);
  if (iface && byNode[iface.name]) return byNode[iface.name];
  for (const [k, v] of Object.entries(byNode)) {
    if (ifaceId.includes(k) || k.includes(ifaceId)) return v;
  }
  return undefined;
}

function LinkShape({
  link,
  nodes,
  selected,
  onSelect,
  portStates,
}: {
  link: Link;
  nodes: Node[];
  selected: boolean;
  onSelect: () => void;
  portStates: PortStateMap;
}) {
  const a = nodes.find((n) => n.id === link.sourceNodeId);
  const b = nodes.find((n) => n.id === link.targetNodeId);
  if (!a || !b) return null;

  const x1 = a.position.x;
  const y1 = a.position.y;
  const x2 = b.position.x;
  const y2 = b.position.y;
  const m = mid(a, b);
  const deg = link.degradation;
  const speed = linkSpeedLabel(link, nodes);
  const label = speed
    ? deg
      ? `${speed} · ${deg.latencyMs}ms`
      : speed
    : deg
      ? `${deg.bandwidthMbps ?? "?"}Mbps, ${deg.latencyMs}ms`
      : "";

  const stateA = resolvePortState(portStates, a, link.sourceInterfaceId);
  const stateB = resolvePortState(portStates, b, link.targetInterfaceId);
  // Offset dots slightly along the cable toward each endpoint (Packet Tracer style).
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy) || 1;
  const ux = dx / len;
  const uy = dy / len;
  const dotDist = 22;
  const ax = x1 + ux * dotDist;
  const ay = y1 + uy * dotDist;
  const bx = x2 - ux * dotDist;
  const by = y2 - uy * dotDist;
  const showDotA =
    a.nodeType === "switch" || a.nodeType === "router" || Boolean(stateA);
  const showDotB =
    b.nodeType === "switch" || b.nodeType === "router" || Boolean(stateB);

  if (isCellularLink(link, nodes)) {
    const tower = a.nodeType === "cell_tower" ? a : b;
    const tech = tower.cellTower?.technology === "lte" ? "4G" : "5G";
    return (
      <Group onClick={onSelect} onTap={onSelect}>
        <Line
          points={[x1, y1, x2, y2]}
          stroke={selected ? "#5ad67a" : "#3cb371"}
          strokeWidth={selected ? 3 : 2}
          dash={[10, 6]}
          lineCap="round"
        />
        <Text
          x={m.x - 10}
          y={m.y - 14}
          text={tech}
          fontSize={11}
          fill="#3cb371"
        />
      </Group>
    );
  }

  if (isWirelessLink(link, nodes)) {
    // Double arc for Wi-Fi 7 MLO: 5 GHz + 6 GHz
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len = Math.hypot(dx, dy) || 1;
    const nx = -dy / len;
    const ny = dx / len;
    const bend = 28;
    const c5 = { x: m.x + nx * bend, y: m.y + ny * bend };
    const c6 = { x: m.x - nx * bend, y: m.y - ny * bend };
    return (
      <Group onClick={onSelect} onTap={onSelect}>
        <Line
          points={[x1, y1, c5.x, c5.y, x2, y2]}
          stroke={selected ? "#5a9fff" : "#f0a020"}
          strokeWidth={selected ? 3 : 2}
          tension={0.4}
          lineCap="round"
        />
        <Line
          points={[x1, y1, c6.x, c6.y, x2, y2]}
          stroke={selected ? "#7ec8ff" : "#6ec6ff"}
          strokeWidth={selected ? 3 : 2}
          tension={0.4}
          dash={[6, 4]}
          lineCap="round"
        />
        <Text
          x={c5.x - 14}
          y={c5.y - 14}
          text="5GHz"
          fontSize={10}
          fill="#f0a020"
        />
        <Text
          x={c6.x - 14}
          y={c6.y + 4}
          text="6GHz"
          fontSize={10}
          fill="#6ec6ff"
        />
      </Group>
    );
  }

  return (
    <Group onClick={onSelect} onTap={onSelect}>
      <Line
        points={[x1, y1, x2, y2]}
        stroke={selected ? "#5a9fff" : "#7a8ca0"}
        strokeWidth={selected ? 3 : 2}
        hitStrokeWidth={16}
      />
      {showDotA && (
        <Circle
          x={ax}
          y={ay}
          radius={5}
          fill={portStatusColor(stateA ?? "forwarding")}
          stroke="#0d1117"
          strokeWidth={1}
        />
      )}
      {showDotB && (
        <Circle
          x={bx}
          y={by}
          radius={5}
          fill={portStatusColor(stateB ?? "forwarding")}
          stroke="#0d1117"
          strokeWidth={1}
        />
      )}
      <Text
        x={m.x - 40}
        y={m.y - 16}
        width={80}
        align="center"
        text={label}
        fontSize={10}
        fill="#a8b8cc"
      />
      <Text
        x={x1 + (x2 - x1) * 0.15 - 10}
        y={y1 + (y2 - y1) * 0.15 - 6}
        text={link.sourceInterfaceId}
        fontSize={9}
        fill="#8b9bb0"
      />
      <Text
        x={x1 + (x2 - x1) * 0.85 - 10}
        y={y1 + (y2 - y1) * 0.85 - 6}
        text={link.targetInterfaceId}
        fontSize={9}
        fill="#8b9bb0"
      />
    </Group>
  );
}

function NodeShape({
  node,
  statusColor,
  selected,
  draggable,
  actuatorOn,
  onSelect,
  onDragEnd,
  onCableClick,
}: {
  node: Node;
  statusColor: string;
  selected: boolean;
  draggable: boolean;
  actuatorOn?: boolean;
  onSelect: () => void;
  onDragEnd: (x: number, y: number) => void;
  onCableClick: () => void;
}) {
  const ip =
    node.interfaces.find((i) => i.ipv4)?.ipv4 ??
    node.interfaces[0]?.name ??
    "";
  const lampOn = node.iot?.kind === "lamp_actuator" && actuatorOn;
  const fanOn = node.iot?.kind === "fan_actuator" && actuatorOn;
  const doorOpen = node.iot?.kind === "door_actuator" && actuatorOn;
  const fill = lampOn ? "#5a4010" : "#1e2835";
  const stroke = lampOn
    ? "#f5d76e"
    : selected
      ? "#5a9fff"
      : "#3a4658";
  const subtitle = node.iot?.lastValue
    ? String(node.iot.lastValue)
    : ip;

  return (
    <Group
      x={node.position.x}
      y={node.position.y}
      offsetX={NODE_W / 2}
      offsetY={NODE_H / 2}
      draggable={draggable}
      rotation={fanOn ? 15 : doorOpen ? -8 : 0}
      onClick={(e) => {
        e.cancelBubble = true;
        onSelect();
        onCableClick();
      }}
      onTap={(e) => {
        e.cancelBubble = true;
        onSelect();
        onCableClick();
      }}
      onDragEnd={(e) => {
        onDragEnd(e.target.x(), e.target.y());
      }}
    >
      <Rect
        width={NODE_W}
        height={NODE_H}
        cornerRadius={8}
        fill={fill}
        stroke={stroke}
        strokeWidth={selected || lampOn ? 2.5 : 1.5}
        shadowColor={lampOn ? "#f5d76e" : "#000"}
        shadowBlur={lampOn ? 22 : selected ? 12 : 4}
        shadowOpacity={lampOn ? 0.7 : 0.35}
      />
      <Text
        x={0}
        y={10}
        width={NODE_W}
        align="center"
        text={iconLabel(node)}
        fontSize={16}
        fontStyle="bold"
        fill={lampOn ? "#fff6c8" : "#e8eef6"}
      />
      <Circle x={NODE_W - 10} y={10} radius={5} fill={statusColor} />
      <Text
        x={-20}
        y={NODE_H + 4}
        width={NODE_W + 40}
        align="center"
        text={node.name}
        fontSize={11}
        fill="#e8eef6"
      />
      <Text
        x={-20}
        y={NODE_H + 18}
        width={NODE_W + 40}
        align="center"
        text={subtitle}
        fontSize={10}
        fill={lampOn ? "#f5d76e" : "#8b9bb0"}
      />
    </Group>
  );
}

export function LogicalCanvas() {
  const containerRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<Konva.Stage>(null);
  const [size, setSize] = useState({ w: 800, h: 500 });

  const topology = useTopologyStore((s) => s.topology);
  const tool = useTopologyStore((s) => s.tool);
  const zoom = useTopologyStore((s) => s.zoom);
  const stagePos = useTopologyStore((s) => s.stagePos);
  const selectedNodeId = useTopologyStore((s) => s.selectedNodeId);
  const selectedLinkId = useTopologyStore((s) => s.selectedLinkId);
  const nodeStatuses = useTopologyStore((s) => s.nodeStatuses);
  const notes = useTopologyStore((s) => s.notes);
  const subnetAreas = useTopologyStore((s) => s.subnetAreas);
  const pendingCable = useTopologyStore((s) => s.pendingCable);
  const workspaceTab = useTopologyStore((s) => s.workspaceTab);
  const engineBusy = useTopologyStore((s) => s.engineBusy);
  const engineState = useTopologyStore((s) => s.engineStatus?.state);

  const setZoom = useTopologyStore((s) => s.setZoom);
  const setStagePos = useTopologyStore((s) => s.setStagePos);
  const setWorkspaceTab = useTopologyStore((s) => s.setWorkspaceTab);
  const selectNode = useTopologyStore((s) => s.selectNode);
  const selectLink = useTopologyStore((s) => s.selectLink);
  const dropCatalogDevice = useTopologyStore((s) => s.dropCatalogDevice);
  const moveNode = useTopologyStore((s) => s.moveNode);
  const beginCableFrom = useTopologyStore((s) => s.beginCableFrom);
  const completeCableTo = useTopologyStore((s) => s.completeCableTo);
  const addNote = useTopologyStore((s) => s.addNote);
  const addSubnetArea = useTopologyStore((s) => s.addSubnetArea);

  const simEnabled = useSimulationStore((s) => s.enabled);
  const simInteraction = useSimulationStore((s) => s.interaction);
  const simplePduSourceId = useSimulationStore((s) => s.simplePduSourceId);
  const handleSimNodeClick = useSimulationStore((s) => s.handleNodeClick);
  const openPduModal = useSimulationStore((s) => s.openPduModal);
  const actuatorOn = useIotStore((s) => s.actuatorOn);
  const [portStates, setPortStates] = useState<PortStateMap>({});

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      setSize({ w: el.clientWidth, h: el.clientHeight });
    });
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  const nodes = topology?.nodes ?? [];
  const links = topology?.links ?? [];

  // Poll switch/router guest L2 STP port states so cable-end dots track kernel stp_state.
  useEffect(() => {
    let cancelled = false;
    const switches = nodes.filter(
      (n) => n.nodeType === "switch" || n.nodeType === "router",
    );
    if (switches.length === 0 || engineState !== "ready") {
      setPortStates({});
      return;
    }
    const tick = async () => {
      const next: PortStateMap = {};
      await Promise.all(
        switches.map(async (n) => {
          const st = nodeStatuses[n.id]?.status;
          if (st !== "ready" && st !== "booting") return;
          try {
            const raw = await fetchGuestState(n.id);
            if (!isLiveGuestState(raw) || !raw.l2?.stp?.ports) return;
            const map: Record<string, StpPortState> = {};
            for (const p of raw.l2.stp.ports) {
              map[p.interface] = p.state;
            }
            for (const err of raw.l2.errDisabled ?? []) {
              map[err] = "err_disabled";
            }
            next[n.id] = map;
          } catch {
            /* offline / not provisioned */
          }
        }),
      );
      if (!cancelled) setPortStates(next);
    };
    void tick();
    const id = window.setInterval(() => void tick(), 2000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [nodes, nodeStatuses, engineState]);

  const cursor = useMemo(() => {
    if (simEnabled && simInteraction === "inspect") return "zoom-in";
    if (simEnabled && simInteraction === "simple_pdu") return "crosshair";
    if (tool === "select") return "default";
    if (tool.startsWith("cable") || tool === "copper" || tool === "fiber" || tool === "serial")
      return "crosshair";
    return "cell";
  }, [tool, simEnabled, simInteraction]);

  const toWorld = useCallback(
    (clientX: number, clientY: number) => {
      const rect = containerRef.current?.getBoundingClientRect();
      if (!rect) return { x: 0, y: 0 };
      return {
        x: (clientX - rect.left - stagePos.x) / zoom,
        y: (clientY - rect.top - stagePos.y) / zoom,
      };
    },
    [stagePos, zoom],
  );

  const onDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      const raw = e.dataTransfer.getData(DRAG_MIME);
      if (!raw) return;
      let device: CatalogDevice;
      try {
        device = JSON.parse(raw) as CatalogDevice;
      } catch {
        const kind = raw;
        const found = deviceByKind(kind);
        if (!found) return;
        device = found;
      }
      const pos = toWorld(e.clientX, e.clientY);
      void dropCatalogDevice(device, pos);
    },
    [dropCatalogDevice, toWorld],
  );

  const onWheel = (e: Konva.KonvaEventObject<WheelEvent>) => {
    e.evt.preventDefault();
    const scaleBy = 1.05;
    const old = zoom;
    const next = e.evt.deltaY > 0 ? old / scaleBy : old * scaleBy;
    setZoom(next);
  };

  const cableMode =
    tool === "cable_auto" ||
    tool === "copper" ||
    tool === "fiber" ||
    tool === "serial";

  if (workspaceTab === "physical") {
    return (
      <div className="canvas-host physical-host" ref={containerRef}>
        <PhysicalWorkspace onSwitchLogical={() => setWorkspaceTab("logical")} />
      </div>
    );
  }

  return (
    <div
      className="canvas-host"
      ref={containerRef}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
      style={{ cursor }}
    >
      <div className="workspace-tabs">
        <button
          type="button"
          className="active"
          onClick={() => setWorkspaceTab("logical")}
        >
          Logical
        </button>
        <button type="button" onClick={() => setWorkspaceTab("physical")}>
          Physical
        </button>
        <span className="zoom-label">Zoom: {Math.round(zoom * 100)}%</span>
        {pendingCable ? (
          <span className="cable-hint">
            Cavo da {pendingCable.sourceNodeId} — clicca il secondo nodo
          </span>
        ) : null}
        {simEnabled && simInteraction === "simple_pdu" ? (
          <span className="cable-hint">
            {simplePduSourceId
              ? "Simple PDU: clicca il nodo destinazione"
              : "Simple PDU: clicca il nodo sorgente"}
          </span>
        ) : null}
        {simEnabled && simInteraction === "inspect" ? (
          <span className="cable-hint">
            Lente Inspect: clicca un nodo per le tabelle di rete
          </span>
        ) : null}
      </div>

      {engineBusy || engineState === "starting" ? (
        <div className="canvas-boot-overlay">
          Avvio Motore Proxmox in background…
        </div>
      ) : null}

      {!topology ? (
        <div className="workspace-empty">
          <strong>Canvas vuoto</strong>
          <span>
            Crea un progetto o trascina un dispositivo dal catalogo per iniziare
          </span>
        </div>
      ) : (
        <Stage
          ref={stageRef}
          width={size.w}
          height={size.h}
          scaleX={zoom}
          scaleY={zoom}
          x={stagePos.x}
          y={stagePos.y}
          draggable={tool === "select"}
          onWheel={onWheel}
          onDragEnd={(e) => {
            if (e.target === e.target.getStage()) {
              setStagePos({ x: e.target.x(), y: e.target.y() });
            }
          }}
          onMouseDown={(e) => {
            if (e.target !== e.target.getStage()) return;
            const pos = e.target.getPointerPosition();
            if (!pos) return;
            const world = {
              x: (pos.x - stagePos.x) / zoom,
              y: (pos.y - stagePos.y) / zoom,
            };
            if (tool === "note") addNote(world.x, world.y);
            if (tool === "subnet") addSubnetArea(world.x, world.y);
            if (tool === "select") {
              selectNode(null);
              selectLink(null);
            }
          }}
        >
          <Layer listening={false}>
            {/* subtle grid */}
            {Array.from({ length: 40 }).map((_, i) => (
              <Line
                key={`vg-${i}`}
                points={[i * 40, 0, i * 40, 2000]}
                stroke="#243040"
                strokeWidth={1}
              />
            ))}
            {Array.from({ length: 30 }).map((_, i) => (
              <Line
                key={`hg-${i}`}
                points={[0, i * 40, 2000, i * 40]}
                stroke="#243040"
                strokeWidth={1}
              />
            ))}
          </Layer>

          <Layer>
            {subnetAreas.map((a) => (
              <Group key={a.id}>
                <Rect
                  x={a.x}
                  y={a.y}
                  width={a.width}
                  height={a.height}
                  fill={a.color}
                  stroke="#3d8bfd66"
                  dash={[8, 6]}
                  cornerRadius={6}
                />
                <Text
                  x={a.x + 8}
                  y={a.y + 8}
                  text={a.label}
                  fontSize={12}
                  fill="#8eb6ff"
                />
              </Group>
            ))}
          </Layer>

          <Layer>
            {links.map((link) => (
              <LinkShape
                key={link.id}
                link={link}
                nodes={nodes}
                selected={selectedLinkId === link.id}
                onSelect={() => selectLink(link.id)}
                portStates={portStates}
              />
            ))}
          </Layer>

          <Layer>
            {nodes.map((node) => (
              <NodeShape
                key={node.id}
                node={node}
                statusColor={nodeStatusColor(nodeStatuses[node.id]?.status)}
                selected={
                  selectedNodeId === node.id || simplePduSourceId === node.id
                }
                actuatorOn={actuatorOn[node.id]}
                draggable={tool === "select" && simInteraction === "none"}
                onSelect={() => {
                  if (simEnabled && simInteraction !== "none") {
                    const stage = stageRef.current;
                    const pointer = stage?.getPointerPosition();
                    const rect = containerRef.current?.getBoundingClientRect();
                    const clientPos =
                      pointer && rect
                        ? {
                            x: rect.left + pointer.x + 12,
                            y: rect.top + pointer.y + 12,
                          }
                        : { x: 120, y: 120 };
                    void handleSimNodeClick(node.id, clientPos);
                    return;
                  }
                  selectNode(node.id);
                }}
                onDragEnd={(x, y) => void moveNode(node.id, { x, y })}
                onCableClick={() => {
                  if (simEnabled && simInteraction !== "none") return;
                  if (!cableMode) return;
                  if (!pendingCable) beginCableFrom(node.id);
                  else void completeCableTo(node.id);
                }}
              />
            ))}
            {notes.map((n) => (
              <Group key={n.id} x={n.x} y={n.y}>
                <Rect
                  width={120}
                  height={48}
                  fill="#2a2418"
                  stroke="#e0a24a"
                  cornerRadius={4}
                />
                <Text
                  x={6}
                  y={8}
                  width={108}
                  text={n.text}
                  fontSize={11}
                  fill="#f5e6c8"
                />
              </Group>
            ))}
          </Layer>

          <Layer>
            <PacketAnimationLayer
              nodes={nodes}
              onEnvelopeClick={(pkt) => openPduModal(pkt.id)}
            />
          </Layer>
        </Stage>
      )}
    </div>
  );
}
