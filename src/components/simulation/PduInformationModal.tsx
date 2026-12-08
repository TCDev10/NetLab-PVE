import { useMemo, useState } from "react";

import { useSimulationStore } from "../../store/useSimulationStore";
import { useTopologyStore } from "../../store/useTopologyStore";
import type { OsiLayer, SimulationPacket } from "../../types";

const OSI_NAMES: Record<number, string> = {
  1: "Physical",
  2: "Data Link",
  3: "Network",
  4: "Transport",
  5: "Session",
  6: "Presentation",
  7: "Application",
};

function LayerStack({
  title,
  layers,
  selected,
  onSelect,
}: {
  title: string;
  layers: OsiLayer[];
  selected: number | null;
  onSelect: (n: number) => void;
}) {
  const byNum = useMemo(() => {
    const m = new Map<number, OsiLayer>();
    for (const l of layers) m.set(l.number, l);
    return m;
  }, [layers]);

  return (
    <div className="osi-stack">
      <h4>{title}</h4>
      {[7, 6, 5, 4, 3, 2, 1].map((n) => {
        const layer = byNum.get(n);
        const active = selected === n;
        return (
          <button
            key={`${title}-${n}`}
            type="button"
            className={`osi-layer ${active ? "active" : ""} ${layer ? "" : "empty"}`}
            onClick={() => onSelect(n)}
          >
            <span className="osi-num">L{n}</span>
            <span className="osi-name">
              {layer?.name || OSI_NAMES[n]}
            </span>
            <span className="osi-hint">
              {layer
                ? Object.keys(layer.fields).length + " campi"
                : "—"}
            </span>
          </button>
        );
      })}
    </div>
  );
}

function FieldTable({ layer }: { layer: OsiLayer | undefined }) {
  if (!layer) {
    return (
      <p className="muted">Nessun campo catturato per questo livello.</p>
    );
  }
  const entries = Object.entries(layer.fields);
  if (entries.length === 0) {
    return <p className="muted">Layer presente senza campi dettagliati.</p>;
  }
  return (
    <table className="pdu-fields">
      <thead>
        <tr>
          <th>Campo</th>
          <th>Valore</th>
        </tr>
      </thead>
      <tbody>
        {entries.map(([k, v]) => (
          <tr key={k}>
            <td>{k}</td>
            <td>
              <code>{v}</code>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function packetLabel(pkt: SimulationPacket, names: Map<string, string>) {
  return `${names.get(pkt.sourceNodeId) ?? pkt.sourceNodeId} → ${
    names.get(pkt.destinationNodeId) ?? pkt.destinationNodeId
  } · ${pkt.protocol}`;
}

export function PduInformationModal() {
  const open = useSimulationStore((s) => s.pduModalOpen);
  const selectedId = useSimulationStore((s) => s.selectedPacketId);
  const packets = useSimulationStore((s) => s.packets);
  const openPduModal = useSimulationStore((s) => s.openPduModal);
  const nodes = useTopologyStore((s) => s.topology?.nodes ?? []);
  const [tab, setTab] = useState<"osi" | "details">("osi");
  const [selectedLayer, setSelectedLayer] = useState<number | null>(3);
  const [direction, setDirection] = useState<"inbound" | "outbound">(
    "inbound",
  );

  const names = useMemo(
    () => new Map(nodes.map((n) => [n.id, n.name])),
    [nodes],
  );

  const pkt = packets.find((p) => p.id === selectedId) ?? null;

  if (!open || !pkt) return null;

  const layers =
    direction === "inbound"
      ? (pkt.inboundLayers ?? [])
      : (pkt.outboundLayers ?? []);
  const activeLayer = layers.find((l) => l.number === selectedLayer);

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={() => openPduModal(null)}
    >
      <div
        className="modal modal-pdu"
        role="dialog"
        aria-label="PDU Information"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="pdu-header">
          <h3>PDU Information</h3>
          <button type="button" onClick={() => openPduModal(null)}>
            Chiudi
          </button>
        </div>
        <p className="muted">{packetLabel(pkt, names)}</p>
        <p className="pdu-summary">
          {pkt.summary || `${pkt.protocol} · ${pkt.payloadSize} B · TTL ${pkt.ttl}`}
        </p>

        <div className="pdu-tabs">
          <button
            type="button"
            className={tab === "osi" ? "active" : ""}
            onClick={() => setTab("osi")}
          >
            OSI Model
          </button>
          <button
            type="button"
            className={tab === "details" ? "active" : ""}
            onClick={() => setTab("details")}
          >
            PDU Details
          </button>
        </div>

        {tab === "osi" ? (
          <div className="pdu-osi-body">
            <div className="pdu-dir-toggle">
              <button
                type="button"
                className={direction === "inbound" ? "active" : ""}
                onClick={() => setDirection("inbound")}
              >
                Inbound
              </button>
              <button
                type="button"
                className={direction === "outbound" ? "active" : ""}
                onClick={() => setDirection("outbound")}
              >
                Outbound
              </button>
            </div>
            <div className="pdu-osi-grid">
              <LayerStack
                title={direction === "inbound" ? "Inbound" : "Outbound"}
                layers={layers}
                selected={selectedLayer}
                onSelect={setSelectedLayer}
              />
              <div className="pdu-layer-detail">
                <h4>
                  Layer {selectedLayer}:{" "}
                  {activeLayer?.name ||
                    (selectedLayer ? OSI_NAMES[selectedLayer] : "")}
                </h4>
                <FieldTable layer={activeLayer} />
              </div>
            </div>
          </div>
        ) : (
          <div className="pdu-details-body">
            <dl className="pdu-meta">
              <div>
                <dt>Protocol</dt>
                <dd>{pkt.protocol}</dd>
              </div>
              <div>
                <dt>Size</dt>
                <dd>{pkt.payloadSize} B</dd>
              </div>
              <div>
                <dt>TTL</dt>
                <dd>{pkt.ttl}</dd>
              </div>
              <div>
                <dt>Src MAC</dt>
                <dd>{pkt.srcMac ?? "—"}</dd>
              </div>
              <div>
                <dt>Dst MAC</dt>
                <dd>{pkt.dstMac ?? "—"}</dd>
              </div>
              <div>
                <dt>Src IP</dt>
                <dd>{pkt.srcIp ?? "—"}</dd>
              </div>
              <div>
                <dt>Dst IP</dt>
                <dd>{pkt.dstIp ?? "—"}</dd>
              </div>
              <div>
                <dt>VLAN</dt>
                <dd>{pkt.vlanId ?? "—"}</dd>
              </div>
              <div>
                <dt>Link</dt>
                <dd>{pkt.linkId ?? "—"}</dd>
              </div>
            </dl>
            <h4>Tutti i campi Inbound</h4>
            {(pkt.inboundLayers ?? []).map((l) => (
              <div key={`in-${l.number}`} className="pdu-layer-block">
                <strong>
                  L{l.number} {l.name}
                </strong>
                <FieldTable layer={l} />
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
