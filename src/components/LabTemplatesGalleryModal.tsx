import { useEffect, useState } from "react";

import {
  getEngineStatus,
  listBuiltinLabs,
  loadBuiltinLab,
  type BuiltinLabInfo,
} from "../api/tauriClient";
import { topologyHistory } from "../store/historyMiddleware";
import { useTopologyStore } from "../store/useTopologyStore";

interface Props {
  open: boolean;
  onClose: () => void;
}

export function LabTemplatesGalleryModal({ open, onClose }: Props) {
  const [labs, setLabs] = useState<BuiltinLabInfo[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    void listBuiltinLabs()
      .then((items) => {
        setLabs(items);
        setSelected(items[0]?.id ?? null);
      })
      .catch((e) => {
        setError(e instanceof Error ? e.message : String(e));
      });
  }, [open]);

  if (!open) return null;

  const selectedLab = labs.find((l) => l.id === selected) ?? null;

  const onLoad = async () => {
    if (!selectedLab) return;
    setBusy(true);
    setError(null);
    try {
      const topology = await loadBuiltinLab(selectedLab.filename);
      topologyHistory.clear();
      let engineStatus = useTopologyStore.getState().engineStatus;
      try {
        engineStatus = await getEngineStatus();
      } catch {
        /* keep previous */
      }
      useTopologyStore.setState({
        topology,
        engineStatus,
        notes: [],
        subnetAreas: [],
        selectedNodeId: null,
        selectedLinkId: null,
        error: null,
        workspaceTab: "logical",
        historyEpoch: useTopologyStore.getState().historyEpoch + 1,
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal modal-gallery"
        role="dialog"
        aria-labelledby="gallery-title"
        onClick={(e) => e.stopPropagation()}
      >
        <h3 id="gallery-title">Galleria Laboratori Pronti all&apos;Uso — NetLab PVE</h3>
        {error ? (
          <div className="banner" role="alert">
            {error}
          </div>
        ) : null}
        <div className="lab-gallery-grid">
          {labs.map((lab) => (
            <button
              key={lab.id}
              type="button"
              className={
                selected === lab.id
                  ? "lab-gallery-card active"
                  : "lab-gallery-card"
              }
              onClick={() => setSelected(lab.id)}
            >
              <strong>
                [{lab.id}] {lab.name.replace(/^\d+\s*-\s*/, "")}
              </strong>
              <span className="muted">
                Livello: {lab.level} | {lab.nodeCount} Nodi
              </span>
              <span className="lab-gallery-desc">{lab.description}</span>
            </button>
          ))}
        </div>
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Chiudi
          </button>
          <button
            type="button"
            className="primary"
            disabled={busy || !selectedLab}
            onClick={() => void onLoad()}
          >
            {busy ? "Caricamento…" : "Carica Laboratorio"}
          </button>
        </div>
      </div>
    </div>
  );
}
