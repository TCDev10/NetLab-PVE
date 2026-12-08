import { useMemo, useState } from "react";

import type { ComplexPduKind } from "../../api/tauriClient";
import { useSimulationStore } from "../../store/useSimulationStore";
import { useTopologyStore } from "../../store/useTopologyStore";

const KINDS: { id: ComplexPduKind; label: string }[] = [
  { id: "icmp", label: "ICMP (ping)" },
  { id: "tcp", label: "TCP" },
  { id: "udp", label: "UDP" },
  { id: "dns", label: "DNS" },
  { id: "http", label: "HTTP" },
];

export function ComplexPduModal() {
  const open = useSimulationStore((s) => s.complexModalOpen);
  const openComplexModal = useSimulationStore((s) => s.openComplexModal);
  const sendComplex = useSimulationStore((s) => s.sendComplex);
  const busy = useSimulationStore((s) => s.busy);
  const nodes = useTopologyStore((s) => s.topology?.nodes ?? []);

  const [srcNodeId, setSrc] = useState("");
  const [dstNodeId, setDst] = useState("");
  const [kind, setKind] = useState<ComplexPduKind>("icmp");
  const [target, setTarget] = useState("");
  const [port, setPort] = useState(80);
  const [ttl, setTtl] = useState(64);
  const [size, setSize] = useState(64);
  const [count, setCount] = useState(2);

  const srcVal = srcNodeId || nodes[0]?.id || "";
  const dstVal =
    dstNodeId || nodes.find((n) => n.id !== srcVal)?.id || nodes[1]?.id || "";

  const dstIp = useMemo(() => {
    const n = nodes.find((x) => x.id === dstVal);
    return n?.interfaces.find((i) => i.ipv4)?.ipv4?.split("/")[0] ?? "";
  }, [nodes, dstVal]);

  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={() => openComplexModal(false)}
    >
      <div
        className="modal modal-wide"
        role="dialog"
        aria-label="Complex PDU"
        onClick={(e) => e.stopPropagation()}
      >
        <h3>Complex PDU</h3>
        <p className="muted">
          Genera traffico reale dal container sorgente (TCP/UDP/ICMP/DNS/HTTP).
        </p>

        <label>
          Nodo sorgente
          <select
            value={srcVal}
            disabled={busy}
            onChange={(e) => setSrc(e.target.value)}
          >
            {nodes.map((n) => (
              <option key={n.id} value={n.id}>
                {n.name}
              </option>
            ))}
          </select>
        </label>

        <label>
          Nodo destinazione
          <select
            value={dstVal}
            disabled={busy}
            onChange={(e) => setDst(e.target.value)}
          >
            {nodes.map((n) => (
              <option key={n.id} value={n.id}>
                {n.name}
              </option>
            ))}
          </select>
        </label>

        <label>
          Protocollo
          <select
            value={kind}
            disabled={busy}
            onChange={(e) => setKind(e.target.value as ComplexPduKind)}
          >
            {KINDS.map((k) => (
              <option key={k.id} value={k.id}>
                {k.label}
              </option>
            ))}
          </select>
        </label>

        <label>
          Target (IP / host)
          <input
            value={target}
            placeholder={dstIp || "es. 192.168.10.10"}
            disabled={busy}
            onChange={(e) => setTarget(e.target.value)}
          />
        </label>

        <div className="modal-row">
          <label>
            Porta
            <input
              type="number"
              min={1}
              max={65535}
              value={port}
              disabled={busy || kind === "icmp"}
              onChange={(e) => setPort(Number(e.target.value))}
            />
          </label>
          <label>
            TTL
            <input
              type="number"
              min={1}
              max={255}
              value={ttl}
              disabled={busy}
              onChange={(e) => setTtl(Number(e.target.value))}
            />
          </label>
          <label>
            Size (B)
            <input
              type="number"
              min={16}
              max={1400}
              value={size}
              disabled={busy}
              onChange={(e) => setSize(Number(e.target.value))}
            />
          </label>
          <label>
            Count
            <input
              type="number"
              min={1}
              max={20}
              value={count}
              disabled={busy}
              onChange={(e) => setCount(Number(e.target.value))}
            />
          </label>
        </div>

        <div className="modal-actions">
          <button
            type="button"
            disabled={busy}
            onClick={() => openComplexModal(false)}
          >
            Annulla
          </button>
          <button
            type="button"
            className="primary"
            disabled={busy || !srcVal || !dstVal || srcVal === dstVal}
            onClick={() =>
              void sendComplex({
                srcNodeId: srcVal,
                dstNodeId: dstVal,
                kind,
                target: target.trim() || dstIp,
                port,
                ttl,
                size,
                count,
              })
            }
          >
            Invia PDU
          </button>
        </div>
      </div>
    </div>
  );
}
