import { useMemo, useState } from "react";

import { useTopologyStore } from "../store/useTopologyStore";

export function PortSelectModal() {
  const modal = useTopologyStore((s) => s.portModal);
  const getNode = useTopologyStore((s) => s.getNode);
  const confirmCablePorts = useTopologyStore((s) => s.confirmCablePorts);
  const clearPortModal = useTopologyStore((s) => s.clearPortModal);
  const busy = useTopologyStore((s) => s.busy);

  const source = modal ? getNode(modal.sourceNodeId) : undefined;
  const target = modal ? getNode(modal.targetNodeId) : undefined;

  const sourcePorts = useMemo(
    () => source?.interfaces ?? [],
    [source],
  );
  const targetPorts = useMemo(
    () => target?.interfaces ?? [],
    [target],
  );

  const [src, setSrc] = useState("");
  const [dst, setDst] = useState("");

  if (!modal || !source || !target) return null;

  const srcVal = src || sourcePorts[0]?.id || "";
  const dstVal = dst || targetPorts[0]?.id || "";

  return (
    <div className="modal-backdrop" role="presentation">
      <div className="modal" role="dialog" aria-label="Selezione porte">
        <h3>Collega porte</h3>
        <p className="muted">
          {source.name} → {target.name}
        </p>
        <label>
          Porta sorgente ({source.name})
          <select
            value={srcVal}
            disabled={busy}
            onChange={(e) => setSrc(e.target.value)}
          >
            {sourcePorts.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.media})
              </option>
            ))}
          </select>
        </label>
        <label>
          Porta destinazione ({target.name})
          <select
            value={dstVal}
            disabled={busy}
            onChange={(e) => setDst(e.target.value)}
          >
            {targetPorts.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.media})
              </option>
            ))}
          </select>
        </label>
        <div className="modal-actions">
          <button type="button" disabled={busy} onClick={clearPortModal}>
            Annulla
          </button>
          <button
            type="button"
            className="primary"
            disabled={busy || !srcVal || !dstVal}
            onClick={() => void confirmCablePorts(srcVal, dstVal)}
          >
            Collega
          </button>
        </div>
      </div>
    </div>
  );
}
