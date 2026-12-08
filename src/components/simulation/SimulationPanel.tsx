import { useEffect, useMemo, useRef } from "react";

import {
  formatEventTime,
  useSimulationStore,
} from "../../store/useSimulationStore";
import { useTopologyStore } from "../../store/useTopologyStore";

export function SimulationPanel() {
  const enabled = useSimulationStore((s) => s.enabled);
  const packets = useSimulationStore((s) => s.packets);
  const protocolFilters = useSimulationStore((s) => s.protocolFilters);
  const playing = useSimulationStore((s) => s.playing);
  const playIndex = useSimulationStore((s) => s.playIndex);
  const speed = useSimulationStore((s) => s.speed);
  const selectedPacketId = useSimulationStore((s) => s.selectedPacketId);

  const togglePlay = useSimulationStore((s) => s.togglePlay);
  const stepForward = useSimulationStore((s) => s.stepForward);
  const stepBack = useSimulationStore((s) => s.stepBack);
  const setSpeed = useSimulationStore((s) => s.setSpeed);
  const resetSimulation = useSimulationStore((s) => s.resetSimulation);
  const openFilterModal = useSimulationStore((s) => s.openFilterModal);
  const selectEventIndex = useSimulationStore((s) => s.selectEventIndex);
  const openPduModal = useSimulationStore((s) => s.openPduModal);
  const tickAnimation = useSimulationStore((s) => s.tickAnimation);
  const filteredPacketsFn = useSimulationStore((s) => s.filteredPackets);

  const nodes = useTopologyStore((s) => s.topology?.nodes ?? []);
  const nameOf = useMemo(
    () => new Map(nodes.map((n) => [n.id, n.name])),
    [nodes],
  );

  const filtered = useMemo(
    () => filteredPacketsFn(),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [packets, protocolFilters, filteredPacketsFn],
  );

  const baseMs = filtered[0]?.timestampMs ?? Date.now();
  const rafRef = useRef<number | null>(null);
  const lastTs = useRef<number>(0);

  useEffect(() => {
    if (!enabled || !playing) {
      if (rafRef.current != null) cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
      lastTs.current = 0;
      return;
    }
    const loop = (ts: number) => {
      if (!lastTs.current) lastTs.current = ts;
      const dt = ts - lastTs.current;
      lastTs.current = ts;
      tickAnimation(dt);
      rafRef.current = requestAnimationFrame(loop);
    };
    rafRef.current = requestAnimationFrame(loop);
    return () => {
      if (rafRef.current != null) cancelAnimationFrame(rafRef.current);
    };
  }, [enabled, playing, tickAnimation]);

  if (!enabled) return null;

  const activeFilters = Object.entries(protocolFilters)
    .filter(([, on]) => on)
    .map(([k]) => k);

  return (
    <aside className="simulation-panel" aria-label="Simulation Event List">
      <header className="sim-panel-header">
        <h2>Simulation Panel</h2>
        <span className="muted">Event List</span>
      </header>

      <div className="sim-controls" role="toolbar" aria-label="Playback">
        <button type="button" title="Indietro" onClick={stepBack}>
          |&lt;
        </button>
        <button
          type="button"
          className="primary"
          title={playing ? "Pausa" : "Play"}
          onClick={togglePlay}
          disabled={filtered.length === 0}
        >
          {playing ? "Pause" : "Play"}
        </button>
        <button type="button" title="Avanti" onClick={stepForward}>
          &gt;|
        </button>
        <label className="sim-speed">
          Vel
          <input
            type="range"
            min={0.25}
            max={4}
            step={0.25}
            value={speed}
            onChange={(e) => setSpeed(Number(e.target.value))}
          />
          <span>{speed.toFixed(2)}x</span>
        </label>
        <button
          type="button"
          title="Resetta Simulazione"
          onClick={resetSimulation}
        >
          Reset
        </button>
      </div>

      <div className="sim-event-table-wrap">
        {filtered.length === 0 ? (
          <div className="sim-empty">
            Usa <strong>Simple PDU</strong> o genera traffico nella rete per
            osservare i pacchetti
          </div>
        ) : (
          <table className="sim-event-table">
            <thead>
              <tr>
                <th>Time</th>
                <th>Last Device</th>
                <th>At Device</th>
                <th>Protocol</th>
                <th>Info</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((pkt, i) => {
                const path =
                  pkt.path?.length >= 2
                    ? pkt.path
                    : [pkt.sourceNodeId, pkt.destinationNodeId];
                const last = path[Math.max(0, path.length - 2)] ?? pkt.sourceNodeId;
                const at = path[path.length - 1] ?? pkt.destinationNodeId;
                const active = i === playIndex;
                return (
                  <tr
                    key={pkt.id}
                    className={
                      active
                        ? "active"
                        : selectedPacketId === pkt.id
                          ? "selected"
                          : ""
                    }
                    onClick={() => selectEventIndex(i)}
                    onDoubleClick={() => openPduModal(pkt.id)}
                  >
                    <td>{formatEventTime(pkt, baseMs)}</td>
                    <td>{nameOf.get(last) ?? last}</td>
                    <td>{nameOf.get(at) ?? at}</td>
                    <td>
                      <span className={`proto-pill proto-${pkt.protocol.toLowerCase().replace(/[^a-z0-9]/g, "")}`}>
                        {pkt.protocol}
                      </span>
                    </td>
                    <td title={pkt.summary}>
                      {pkt.summary || `${pkt.payloadSize}B ttl=${pkt.ttl}`}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <footer className="sim-filters-footer">
        <div className="sim-filter-chips">
          {activeFilters.slice(0, 6).map((f) => (
            <span key={f} className="chip">
              {f}
            </span>
          ))}
          {activeFilters.length > 6 ? (
            <span className="chip">+{activeFilters.length - 6}</span>
          ) : null}
        </div>
        <button type="button" onClick={() => openFilterModal(true)}>
          Modifica filtri…
        </button>
      </footer>
    </aside>
  );
}
