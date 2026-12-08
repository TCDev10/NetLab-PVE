import { useMemo, useState } from "react";

import type { Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";
import { DeviceChassisModal } from "./DeviceChassisModal";
import { RACK_UNITS } from "./physicalSite";

function isRackable(n: Node): boolean {
  return (
    n.nodeType === "router" ||
    n.nodeType === "switch" ||
    n.nodeType === "firewall" ||
    n.nodeType === "server" ||
    n.nodeType === "wlc"
  );
}

export function Rack19View({
  nodes,
  onNodesChange,
}: {
  nodes: Node[];
  onNodesChange: (nodes: Node[]) => void;
}) {
  const nodeStatuses = useTopologyStore((s) => s.nodeStatuses);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [chassisId, setChassisId] = useState<string | null>(null);

  const rackNodes = useMemo(() => {
    return nodes
      .filter(isRackable)
      .map((n, idx) => {
        const u = n.physical?.rackUnit ?? idx + 1;
        const h = Math.max(1, n.physical?.rackHeightU ?? 1);
        return { node: n, unit: u, height: h };
      })
      .sort((a, b) => a.unit - b.unit);
  }, [nodes]);

  const occupied = useMemo(() => {
    const map = new Map<number, { node: Node; height: number; isStart: boolean }>();
    for (const r of rackNodes) {
      for (let i = 0; i < r.height; i++) {
        map.set(r.unit + i, {
          node: r.node,
          height: r.height,
          isStart: i === 0,
        });
      }
    }
    return map;
  }, [rackNodes]);

  const selected = nodes.find((n) => n.id === chassisId) ?? null;

  const moveUnit = (nodeId: string, delta: number) => {
    const next = nodes.map((n) => {
      if (n.id !== nodeId || !n.physical) return n;
      const cur = n.physical.rackUnit ?? 1;
      const h = Math.max(1, n.physical.rackHeightU ?? 1);
      const nu = Math.min(RACK_UNITS - h + 1, Math.max(1, cur + delta));
      return {
        ...n,
        physical: { ...n.physical, rackUnit: nu },
      };
    });
    onNodesChange(next);
  };

  return (
    <div className="rack-view">
      <header className="rack-view-header">
        <h3>Armadio Rack 19&quot; (42U)</h3>
        <span className="muted">rack-01 · patch cable schematic</span>
      </header>

      <div className="rack-frame">
        <div className="rack-rail left" />
        <div className="rack-units">
          {Array.from({ length: RACK_UNITS }, (_, i) => {
            const unit = i + 1;
            const occ = occupied.get(unit);
            if (occ && !occ.isStart) {
              return <div key={unit} className="rack-unit spacer" />;
            }
            if (occ?.isStart) {
              const st = nodeStatuses[occ.node.id]?.status;
              const on =
                st === "ready" || st === "booting" || st === "creating";
              return (
                <div
                  key={unit}
                  className={`rack-unit device ${selectedId === occ.node.id ? "selected" : ""}`}
                  style={{ height: `${occ.height * 22}px` }}
                  onClick={() => setSelectedId(occ.node.id)}
                  onDoubleClick={() => setChassisId(occ.node.id)}
                >
                  <span className="rack-u-label">{unit}U</span>
                  <span className="rack-dev-name">{occ.node.name}</span>
                  <span className={`rack-power-dot ${on ? "on" : "off"}`} />
                  <span className="rack-type">{occ.node.nodeType}</span>
                  <div className="rack-unit-actions">
                    <button
                      type="button"
                      title="Sposta su"
                      onClick={(e) => {
                        e.stopPropagation();
                        moveUnit(occ.node.id, -1);
                      }}
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      title="Sposta giù"
                      onClick={(e) => {
                        e.stopPropagation();
                        moveUnit(occ.node.id, 1);
                      }}
                    >
                      ↓
                    </button>
                    <button
                      type="button"
                      title="Apri chassis"
                      onClick={(e) => {
                        e.stopPropagation();
                        setChassisId(occ.node.id);
                      }}
                    >
                      Chassis
                    </button>
                  </div>
                </div>
              );
            }
            return (
              <div key={unit} className="rack-unit empty">
                <span className="rack-u-label">{unit}U</span>
              </div>
            );
          })}
        </div>
        <div className="rack-rail right" />
      </div>

      <div className="rack-patch">
        <h4>Cavi patch (vista schematica)</h4>
        <svg viewBox="0 0 320 80" className="patch-svg" aria-hidden>
          {rackNodes.slice(0, 4).map((r, i) => (
            <g key={r.node.id}>
              <path
                d={`M ${20 + i * 70} 10 C ${20 + i * 70} 40, ${40 + i * 60} 50, 160 70`}
                fill="none"
                stroke={i % 2 === 0 ? "#3d8bfd" : "#e0a24a"}
                strokeWidth="2"
              />
            </g>
          ))}
        </svg>
      </div>

      {selected ? (
        <DeviceChassisModal
          node={selected}
          onClose={() => setChassisId(null)}
          onNodeUpdated={(updated) => {
            onNodesChange(
              nodes.map((n) => (n.id === updated.id ? updated : n)),
            );
          }}
        />
      ) : null}
    </div>
  );
}
