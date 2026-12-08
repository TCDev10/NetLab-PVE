import { Group, Label, Rect, Tag, Text } from "react-konva";

import {
  packetPathNodes,
  useSimulationStore,
} from "../../store/useSimulationStore";
import type { Node, SimulationPacket } from "../../types";

const PROTO_COLORS: Record<string, string> = {
  ARP: "#e0a24a",
  ICMP: "#3fbf7f",
  DHCP: "#9b59b6",
  DNS: "#5dade2",
  OSPF: "#e67e22",
  BGP: "#c0392b",
  TCP: "#3d8bfd",
  UDP: "#1abc9c",
  QUIC: "#8e44ad",
  "HTTP/3": "#e91e63",
  HTTP: "#e91e63",
  WLAN: "#6ec6ff",
  "802.11": "#6ec6ff",
};

function colorFor(proto: string): string {
  return PROTO_COLORS[proto] ?? PROTO_COLORS[proto.toUpperCase()] ?? "#a8b8cc";
}

function nodePos(nodes: Node[], id: string): { x: number; y: number } | null {
  const n = nodes.find((x) => x.id === id);
  return n ? { x: n.position.x, y: n.position.y } : null;
}

function lerp(
  a: { x: number; y: number },
  b: { x: number; y: number },
  t: number,
) {
  return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
}

export function PacketAnimationLayer({
  nodes,
  onEnvelopeClick,
}: {
  nodes: Node[];
  onEnvelopeClick: (pkt: SimulationPacket) => void;
}) {
  const enabled = useSimulationStore((s) => s.enabled);
  const playIndex = useSimulationStore((s) => s.playIndex);
  const hopIndex = useSimulationStore((s) => s.hopIndex);
  const hopProgress = useSimulationStore((s) => s.hopProgress);
  const filteredPackets = useSimulationStore((s) => s.filteredPackets);

  if (!enabled) return null;

  const list = filteredPackets();
  const pkt = list[playIndex];
  if (!pkt) return null;

  const path = packetPathNodes(pkt, nodes);
  if (path.length < 2) return null;

  const hi = Math.min(hopIndex, path.length - 2);
  const a = nodePos(nodes, path[hi]);
  const b = nodePos(nodes, path[hi + 1]);
  if (!a || !b) return null;

  const pos = lerp(a, b, hopProgress);
  const fill = colorFor(pkt.protocol);

  return (
    <Group
      x={pos.x}
      y={pos.y}
      onClick={(e) => {
        e.cancelBubble = true;
        onEnvelopeClick(pkt);
      }}
      onTap={(e) => {
        e.cancelBubble = true;
        onEnvelopeClick(pkt);
      }}
    >
      {/* Envelope body */}
      <Rect
        x={-18}
        y={-12}
        width={36}
        height={24}
        cornerRadius={3}
        fill={fill}
        stroke="#0f1419"
        strokeWidth={1.5}
        shadowColor="#000"
        shadowBlur={8}
        shadowOpacity={0.45}
      />
      {/* Flap */}
      <Rect
        x={-18}
        y={-12}
        width={36}
        height={10}
        fill="#0004"
      />
      <Label x={0} y={-28}>
        <Tag
          fill="#1e2835"
          stroke={fill}
          cornerRadius={3}
          pointerDirection="down"
          pointerWidth={6}
          pointerHeight={4}
        />
        <Text
          text={pkt.protocol}
          fontSize={10}
          padding={4}
          fill="#e8eef6"
        />
      </Label>
    </Group>
  );
}
