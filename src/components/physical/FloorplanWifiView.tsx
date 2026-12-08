import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  fetchGuestState,
  updateWirelessCoordinates,
} from "../../api/tauriClient";
import type { LiveGuestState } from "../../types/guest";
import type { Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";

const DEBOUNCE_MS = 100;

/** Free-space path loss estimate (dBm) for UI when live link is unavailable. */
function estimateRssi(
  ap: { x: number; y: number; tx: number },
  client: { x: number; y: number },
  bandGhz: number,
): number {
  const dx = client.x - ap.x;
  const dy = client.y - ap.y;
  // floorplan units ≈ meters * 10
  const distM = Math.max(0.5, Math.hypot(dx, dy) / 10);
  const fsl = 20 * Math.log10(distM) + 20 * Math.log10(bandGhz) + 32.44;
  return Math.round(Math.max(-95, Math.min(-20, ap.tx - fsl)));
}

function floorPos(n: Node): { x: number; y: number } {
  return {
    x: n.physical?.floorX ?? n.position.x,
    y: n.physical?.floorY ?? n.position.y,
  };
}

export function FloorplanWifiView({
  nodes,
  onNodesChange,
}: {
  nodes: Node[];
  onNodesChange: (nodes: Node[]) => void;
}) {
  const setError = useTopologyStore((s) => s.setError);
  const [rssiByNode, setRssiByNode] = useState<Record<string, number>>({});
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingRef = useRef<{ nodeId: string; x: number; y: number } | null>(
    null,
  );
  const floorRef = useRef<HTMLDivElement>(null);

  const aps = useMemo(
    () => nodes.filter((n) => n.nodeType === "access_point"),
    [nodes],
  );
  const towers = useMemo(
    () => nodes.filter((n) => n.nodeType === "cell_tower"),
    [nodes],
  );
  const clients = useMemo(
    () =>
      nodes.filter(
        (n) =>
          n.nodeType === "host" ||
          (n.wireless &&
            n.nodeType !== "access_point" &&
            n.nodeType !== "cell_tower"),
      ),
    [nodes],
  );

  const flushPositions = useCallback(async () => {
    const pending = pendingRef.current;
    pendingRef.current = null;
    if (!pending) return;
    try {
      await updateWirelessCoordinates([
        { nodeId: pending.nodeId, x: pending.x, y: pending.y },
      ]);
    } catch (e) {
      setError(
        e instanceof Error ? e.message : "Aggiornamento wmediumd fallito",
      );
    }
  }, [setError]);

  const scheduleUpdate = useCallback(
    (nodeId: string, x: number, y: number) => {
      pendingRef.current = { nodeId, x, y };
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => {
        void flushPositions();
      }, DEBOUNCE_MS);
    },
    [flushPositions],
  );

  useEffect(() => {
    return () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
    };
  }, []);

  // Live RSSI poll + distance estimate fallback
  useEffect(() => {
    let cancelled = false;
    const tick = async () => {
      const next: Record<string, number> = {};
      const primaryAp = aps[0];
      const apPos = primaryAp ? floorPos(primaryAp) : { x: 200, y: 160 };
      const tx = primaryAp?.wireless?.txPowerDbm ?? 20;

      for (const c of clients) {
        const pos = floorPos(c);
        let rssi = estimateRssi(
          { x: apPos.x, y: apPos.y, tx },
          pos,
          5.9,
        );
        try {
          const raw = await fetchGuestState(c.id);
          const st = raw as LiveGuestState;
          const live = st.radios?.[0]?.rssiDbm;
          if (typeof live === "number") {
            // Blend live mock with distance so drag still shows attenuation.
            const est = estimateRssi(
              { x: apPos.x, y: apPos.y, tx },
              pos,
              5.9,
            );
            rssi = Math.round((live + est) / 2);
          }
        } catch {
          /* estimate only */
        }
        next[c.id] = rssi;
      }
      if (!cancelled) setRssiByNode(next);
    };
    void tick();
    const id = setInterval(() => void tick(), 1500);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [aps, clients, nodes]);

  const onPointerDown = (nodeId: string, e: React.PointerEvent) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    setDraggingId(nodeId);
  };

  const onPointerMove = (nodeId: string, e: React.PointerEvent) => {
    if (draggingId !== nodeId) return;
    const rect = floorRef.current?.getBoundingClientRect();
    if (!rect) return;
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const clamped = {
      x: Math.max(24, Math.min(rect.width - 24, x)),
      y: Math.max(24, Math.min(rect.height - 24, y)),
    };
    onNodesChange(
      nodes.map((n) =>
        n.id === nodeId
          ? {
              ...n,
              position: { x: clamped.x, y: clamped.y },
              physical: {
                siteId: n.physical?.siteId ?? "intercity",
                buildingId: n.physical?.buildingId ?? "sede-centrale",
                roomId: n.physical?.roomId ?? "lab-wifi",
                rackHeightU: n.physical?.rackHeightU ?? 0,
                chassisSlots: n.physical?.chassisSlots ?? [],
                floorX: clamped.x,
                floorY: clamped.y,
                rackId: n.physical?.rackId ?? null,
                rackUnit: n.physical?.rackUnit ?? null,
              },
            }
          : n,
      ),
    );
    scheduleUpdate(nodeId, clamped.x, clamped.y);
  };

  const onPointerUp = () => {
    setDraggingId(null);
    void flushPositions();
  };

  return (
    <div className="floorplan-view">
      <header className="rack-view-header">
        <h3>Piantina copertura Wi-Fi / Cellulare (2D)</h3>
        <span className="muted">
          Debounce {DEBOUNCE_MS} ms · Wi-Fi 7 + Cell Tower 4G/5G
        </span>
      </header>

      <div className="floorplan-canvas" ref={floorRef}>
        {/* Coverage rings around APs */}
        {aps.map((ap) => {
          const p = floorPos(ap);
          return (
            <div
              key={`cov-${ap.id}`}
              className="ap-coverage"
              style={{ left: p.x, top: p.y }}
            >
              <div className="ring band24" title="2.4 GHz" />
              <div className="ring band5" title="5 GHz" />
              <div className="ring band6" title="6 GHz" />
              <div className="floor-node ap">
                <strong>{ap.name}</strong>
                <span>Wi-Fi 7</span>
              </div>
            </div>
          );
        })}

        {/* Cell Tower 4G/5G coverage (radius from profile, px ≈ m×0.4) */}
        {towers.map((tower) => {
          const p = floorPos(tower);
          const radiusM = tower.cellTower?.coverageRadiusM ?? 250;
          const diam = Math.max(80, radiusM * 0.8);
          const tech = tower.cellTower?.technology ?? "nr5g";
          return (
            <div
              key={`cell-${tower.id}`}
              className="ap-coverage cell-coverage"
              style={{ left: p.x, top: p.y }}
            >
              <div
                className={`ring cell-ring ${tech}`}
                title={`${tech} · ${radiusM} m`}
                style={{ width: diam, height: diam }}
              />
              <div className="floor-node cell-tower">
                <strong>{tower.name}</strong>
                <span>
                  {tech === "lte" ? "4G LTE" : "5G NR"} · {radiusM} m
                </span>
              </div>
            </div>
          );
        })}

        {clients.map((c) => {
          const p = floorPos(c);
          const rssi = rssiByNode[c.id];
          return (
            <div
              key={c.id}
              className={`floor-node client ${draggingId === c.id ? "dragging" : ""}`}
              style={{ left: p.x, top: p.y }}
              onPointerDown={(e) => onPointerDown(c.id, e)}
              onPointerMove={(e) => onPointerMove(c.id, e)}
              onPointerUp={onPointerUp}
              onPointerCancel={onPointerUp}
            >
              <strong>{c.name}</strong>
              <span className="rssi-badge">
                {typeof rssi === "number" ? `${rssi} dBm` : "… dBm"}
              </span>
            </div>
          );
        })}

        {aps.length === 0 && towers.length === 0 && clients.length === 0 ? (
          <div className="floorplan-empty">
            Aggiungi AP Wi-Fi 7 / Cell Tower e un Laptop/Smartphone nella
            topologia Logical.
          </div>
        ) : null}
      </div>
    </div>
  );
}
