import { useMemo, useState } from "react";

import { useSimulationStore } from "../../store/useSimulationStore";
import { useTopologyStore } from "../../store/useTopologyStore";

type InspectTab = "arp" | "mac" | "routing" | "nat";

function asRows(value: unknown): { key: string; cells: string[] }[] {
  if (value == null) return [];
  if (typeof value === "string") {
    return value
      .split("\n")
      .filter(Boolean)
      .map((line, i) => ({ key: String(i), cells: [line] }));
  }
  if (Array.isArray(value)) {
    return value.map((row, i) => {
      if (row && typeof row === "object") {
        return {
          key: String(i),
          cells: Object.values(row as Record<string, unknown>).map((v) =>
            typeof v === "object" ? JSON.stringify(v) : String(v ?? ""),
          ),
        };
      }
      return { key: String(i), cells: [String(row)] };
    });
  }
  if (typeof value === "object") {
    return Object.entries(value as Record<string, unknown>).map(
      ([k, v]) => ({
        key: k,
        cells: [k, typeof v === "object" ? JSON.stringify(v) : String(v ?? "")],
      }),
    );
  }
  return [{ key: "0", cells: [String(value)] }];
}

export function InspectToolPopover() {
  const nodeId = useSimulationStore((s) => s.inspectNodeId);
  const anchor = useSimulationStore((s) => s.inspectAnchor);
  const tables = useSimulationStore((s) => s.inspectTables);
  const loading = useSimulationStore((s) => s.inspectLoading);
  const error = useSimulationStore((s) => s.inspectError);
  const closeInspect = useSimulationStore((s) => s.closeInspect);
  const getNode = useTopologyStore((s) => s.getNode);
  const [tab, setTab] = useState<InspectTab>("arp");

  const node = nodeId ? getNode(nodeId) : undefined;

  const rows = useMemo(() => {
    if (!tables) return [];
    switch (tab) {
      case "arp":
        return asRows(tables.arpTable);
      case "mac":
        return asRows(tables.macTable);
      case "routing":
        return asRows(tables.routingTable);
      case "nat":
        return asRows(tables.natTable);
      default:
        return [];
    }
  }, [tables, tab]);

  if (!nodeId || !anchor) return null;

  return (
    <div
      className="inspect-popover"
      style={{ left: anchor.x, top: anchor.y }}
      role="dialog"
      aria-label="Inspect Tool"
    >
      <div className="inspect-popover-header">
        <strong>Inspect · {node?.name ?? nodeId}</strong>
        <button type="button" onClick={closeInspect}>
          ×
        </button>
      </div>
      <div className="inspect-tabs">
        {(
          [
            ["arp", "ARP Table"],
            ["mac", "MAC Table"],
            ["routing", "Routing Table"],
            ["nat", "NAT Table"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            className={tab === id ? "active" : ""}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="inspect-body">
        {loading ? <p className="muted">Lettura tabelle dal container…</p> : null}
        {error ? <p className="error-text">{error}</p> : null}
        {!loading && !error && rows.length === 0 ? (
          <p className="muted">Nessuna entry (tabella vuota o non supportata).</p>
        ) : null}
        {!loading && rows.length > 0 ? (
          <table className="inspect-table">
            <tbody>
              {rows.map((r) => (
                <tr key={r.key}>
                  {r.cells.map((c, i) => (
                    <td key={i}>
                      <code>{c}</code>
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </div>
    </div>
  );
}
