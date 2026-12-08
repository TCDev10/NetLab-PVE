import { useCallback, useEffect, useState } from "react";

import {
  createLabSnapshot,
  deleteLabSnapshot,
  listLabSnapshots,
  restoreLabSnapshot,
  type LabSnapshotMeta,
} from "../api/tauriClient";
import { topologyHistory } from "../store/historyMiddleware";
import { useTopologyStore } from "../store/useTopologyStore";

interface Props {
  open: boolean;
  onClose: () => void;
}

function formatWhen(ms: number): string {
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return String(ms);
  }
}

export function LabSnapshotsPopover({ open, onClose }: Props) {
  const topology = useTopologyStore((s) => s.topology);
  const [items, setItems] = useState<LabSnapshotMeta[]>([]);
  const [name, setName] = useState("Checkpoint");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setItems(await listLabSnapshots());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setError(null);
    void refresh();
  }, [open, refresh]);

  if (!open) return null;

  const onCreate = async () => {
    if (!topology) return;
    setBusy(true);
    setError(null);
    try {
      await createLabSnapshot(name.trim() || "Checkpoint", null, true);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const onRestore = async (id: string) => {
    setBusy(true);
    setError(null);
    try {
      const topo = await restoreLabSnapshot(id);
      topologyHistory.clear();
      useTopologyStore.setState({
        topology: topo,
        notes: [],
        subnetAreas: [],
        selectedNodeId: null,
        selectedLinkId: null,
        error: null,
        historyEpoch: useTopologyStore.getState().historyEpoch + 1,
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const onDelete = async (id: string) => {
    setBusy(true);
    setError(null);
    try {
      await deleteLabSnapshot(id);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="link-popover lab-snap-popover" role="dialog" aria-label="Snapshot laboratorio">
      <header>
        <strong>Snapshot Laboratorio</strong>
        <button type="button" onClick={onClose} aria-label="Chiudi">
          ×
        </button>
      </header>
      {error ? <p className="banner">{error}</p> : null}
      <label>
        Nome checkpoint
        <input
          type="text"
          value={name}
          disabled={busy || !topology}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      <button
        type="button"
        className="primary"
        disabled={busy || !topology}
        onClick={() => void onCreate()}
      >
        Salva Snapshot
      </button>
      <ul className="lab-snap-list">
        {items.length === 0 ? (
          <li className="muted">Nessun checkpoint salvato</li>
        ) : (
          items.map((item) => (
            <li key={item.id}>
              <div>
                <strong>{item.name}</strong>
                <span className="muted">
                  {formatWhen(item.createdUnixMs)} · {item.nodeCount}n /{" "}
                  {item.linkCount}l
                </span>
              </div>
              <div className="lab-snap-actions">
                <button
                  type="button"
                  disabled={busy}
                  title="Ripristina Checkpoint"
                  onClick={() => void onRestore(item.id)}
                >
                  Ripristina Checkpoint
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void onDelete(item.id)}
                >
                  Elimina
                </button>
              </div>
            </li>
          ))
        )}
      </ul>
    </div>
  );
}
