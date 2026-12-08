import { useCallback, useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";

import {
  createEmptyTopology,
  getEngineStatus,
  loadTopologyFile,
  saveTopologyFile,
} from "./api/tauri";
import type { EngineMode, EngineStatus, Topology } from "./types";
import "./styles/app.css";

type UiMode = "realtime" | "simulation";
type LoadState = "idle" | "loading";

const ENGINE_STATE_LABELS: Record<EngineStatus["state"], string> = {
  not_initialized: "Non inizializzato",
  starting: "Avvio in corso",
  ready: "Pronto",
  running: "In esecuzione",
  stopping: "Arresto in corso",
  error: "Errore",
};

const MODE_LABELS: Record<EngineMode, string> = {
  local: "Locale",
  realtime: "Realtime",
  simulation: "Simulation",
};

function statusDotClass(state: EngineStatus["state"]): string {
  if (state === "error") return "error";
  if (state === "ready" || state === "running") return "ok";
  return "";
}

export default function App() {
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [topology, setTopology] = useState<Topology | null>(null);
  const [uiMode, setUiMode] = useState<UiMode>("realtime");
  const [loadState, setLoadState] = useState<LoadState>("idle");
  const [error, setError] = useState<string | null>(null);

  const refreshStatus = useCallback(async () => {
    const next = await getEngineStatus();
    setStatus(next);
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const next = await getEngineStatus();
        if (!cancelled) {
          setStatus(next);
        }
      } catch (err) {
        if (!cancelled) {
          setError(
            err instanceof Error
              ? err.message
              : "Impossibile leggere lo stato del motore",
          );
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const withIo = useCallback(async (action: () => Promise<void>) => {
    setLoadState("loading");
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Operazione fallita");
    } finally {
      setLoadState("idle");
    }
  }, []);

  const handleNewProject = () =>
    withIo(async () => {
      const created = await createEmptyTopology("Nuovo laboratorio");
      setTopology(created);
      await refreshStatus();
    });

  const handleOpenProject = () =>
    withIo(async () => {
      const selected = await open({
        multiple: false,
        filters: [
          {
            name: "NetLab Topology",
            extensions: ["netlab.json", "netlab.yaml", "netlab.yml", "json", "yaml", "yml"],
          },
        ],
      });
      if (selected === null) {
        return;
      }
      const path = Array.isArray(selected) ? selected[0] : selected;
      const loaded = await loadTopologyFile(path);
      setTopology(loaded);
      await refreshStatus();
    });

  const handleSaveProject = () =>
    withIo(async () => {
      if (!topology) {
        setError("Nessun progetto aperto");
        return;
      }

      const existingPath = status?.projectPath;
      let path = existingPath ?? null;

      if (!path) {
        path = await save({
          defaultPath: `${topology.name}.netlab.json`,
          filters: [
            { name: "NetLab JSON", extensions: ["netlab.json"] },
            { name: "NetLab YAML", extensions: ["netlab.yaml"] },
          ],
        });
      }

      if (!path) {
        return;
      }

      const saved = await saveTopologyFile(path, topology);
      setTopology(saved);
      await refreshStatus();
    });

  const handleSaveAs = () =>
    withIo(async () => {
      if (!topology) {
        setError("Nessun progetto aperto");
        return;
      }

      const path = await save({
        defaultPath: `${topology.name}.netlab.json`,
        filters: [
          { name: "NetLab JSON", extensions: ["netlab.json"] },
          { name: "NetLab YAML", extensions: ["netlab.yaml"] },
        ],
      });

      if (!path) {
        return;
      }

      const saved = await saveTopologyFile(path, topology);
      setTopology(saved);
      await refreshStatus();
    });

  const projectOpen = topology !== null;
  const nodeCount = status?.nodeCount ?? topology?.nodes.length ?? 0;
  const linkCount = status?.linkCount ?? topology?.links.length ?? 0;
  const engineState = status?.state ?? "not_initialized";
  const engineMode = status?.mode ?? "local";

  return (
    <div className="app-shell">
      <header className="toolbar">
        <div className="toolbar-group">
          <button type="button" onClick={handleNewProject} disabled={loadState === "loading"}>
            File ▾ Nuovo
          </button>
          <button type="button" onClick={handleOpenProject} disabled={loadState === "loading"}>
            Apri
          </button>
          <button
            type="button"
            onClick={handleSaveProject}
            disabled={!projectOpen || loadState === "loading"}
          >
            Salva
          </button>
          <button
            type="button"
            onClick={handleSaveAs}
            disabled={!projectOpen || loadState === "loading"}
          >
            Salva come…
          </button>
        </div>

        <div className="toolbar-group">
          <button type="button" disabled title="Disponibile nei prossimi prompt">
            Modifica
          </button>
        </div>

        <span className="mode-label">Modalità:</span>
        <div className="mode-toggle" role="group" aria-label="Modalità laboratorio">
          <button
            type="button"
            className={uiMode === "realtime" ? "active" : ""}
            onClick={() => setUiMode("realtime")}
          >
            Realtime
          </button>
          <button
            type="button"
            className={uiMode === "simulation" ? "active" : ""}
            onClick={() => setUiMode("simulation")}
          >
            Simulation
          </button>
        </div>

        <div className="toolbar-spacer" />

        <button
          type="button"
          className="primary"
          disabled
          title="L'avvio dell'hypervisor è previsto nei Prompt 2–5"
        >
          Avvia Motore
        </button>
      </header>

      <div className="main-area">
        <aside className="catalog">
          <h2>Catalogo</h2>
          <div className="catalog-empty">Vuoto — disponibile dal Prompt 6</div>
        </aside>

        <section className="workspace" aria-label="Area di lavoro topologia">
          {error ? (
            <div className="banner" role="alert">
              {error}
              <button type="button" onClick={() => setError(null)}>
                Chiudi
              </button>
            </div>
          ) : null}

          {loadState === "loading" ? (
            <div className="workspace-loading">Operazione su file in corso…</div>
          ) : null}

          {!projectOpen ? (
            <div className="workspace-empty">
              <strong>Nessun progetto aperto</strong>
              <span>Crea o apri un progetto per iniziare</span>
            </div>
          ) : (
            <div className="workspace-project">
              <h1>{topology.name}</h1>
              <span>
                {nodeCount} nodi · {linkCount} link · schema {topology.version}
              </span>
              <span>
                Area canvas vuota — il disegno topologia arriverà nei prompt successivi
              </span>
            </div>
          )}
        </section>
      </div>

      <footer className="status-bar">
        <span className="status-pill">
          <span className={`status-dot ${statusDotClass(engineState)}`} />
          Stato Motore: {ENGINE_STATE_LABELS[engineState]}
        </span>
        <span className="sep">|</span>
        <span>Nodi: {nodeCount}</span>
        <span className="sep">|</span>
        <span>Link: {linkCount}</span>
        <span className="sep">|</span>
        <span>Modalità: {MODE_LABELS[engineMode]}</span>
        {status?.projectName ? (
          <>
            <span className="sep">|</span>
            <span>Progetto: {status.projectName}</span>
          </>
        ) : null}
      </footer>
    </div>
  );
}
