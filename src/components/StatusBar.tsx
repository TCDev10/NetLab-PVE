import type { EngineMode, EngineState } from "../types";
import { useSimulationStore } from "../store/useSimulationStore";
import { useTopologyStore } from "../store/useTopologyStore";

const ENGINE_LABELS: Record<EngineState, string> = {
  not_initialized: "Non inizializzato",
  starting: "Avvio VM in background…",
  ready: "Proxmox VE Pronto",
  running: "In esecuzione",
  stopping: "Arresto…",
  error: "Errore",
};

const MODE_LABELS: Record<EngineMode, string> = {
  local: "Locale",
  realtime: "Realtime",
  simulation: "Simulation",
};

export function StatusBar() {
  const status = useTopologyStore((s) => s.engineStatus);
  const topology = useTopologyStore((s) => s.topology);
  const uiMode = useTopologyStore((s) => s.uiMode);
  const bootMessage = useTopologyStore((s) => s.bootMessage);
  const simEnabled = useSimulationStore((s) => s.enabled);

  const engineState = status?.state ?? "not_initialized";
  const nodeCount = topology?.nodes.length ?? status?.nodeCount ?? 0;
  const linkCount = topology?.links.length ?? status?.linkCount ?? 0;
  const mode: EngineMode = simEnabled
    ? "simulation"
    : (status?.mode ?? (uiMode === "simulation" ? "simulation" : "local"));

  const dot =
    engineState === "error"
      ? "error"
      : engineState === "ready" || engineState === "running"
        ? "ok"
        : engineState === "starting"
          ? "warn"
          : "";

  return (
    <footer className="status-bar cpt-status">
      <span className="status-pill">
        <span className={`status-dot ${dot}`} />
        Motore: {ENGINE_LABELS[engineState]}
        {bootMessage && engineState === "starting" ? ` (${bootMessage})` : ""}
      </span>
      <span className="sep">|</span>
      <span>Nodi: {nodeCount}</span>
      <span className="sep">|</span>
      <span>Link: {linkCount}</span>
      <span className="sep">|</span>
      <span>
        Modalità: {uiMode === "realtime" ? "Realtime" : "Simulation"} /{" "}
        {MODE_LABELS[mode]}
      </span>
      {status?.accelerator ? (
        <>
          <span className="sep">|</span>
          <span>Accel: {status.accelerator}</span>
        </>
      ) : null}
      {status?.projectName ? (
        <>
          <span className="sep">|</span>
          <span>Progetto: {status.projectName}</span>
        </>
      ) : null}
    </footer>
  );
}
