import { useEffect, useMemo, useState } from "react";

import { ensurePhysicalPlacement } from "../../api/tauriClient";
import { useTopologyStore } from "../../store/useTopologyStore";
import { FloorplanWifiView } from "./FloorplanWifiView";
import { breadcrumbPath, PHYSICAL_SITE_TREE } from "./physicalSite";
import { Rack19View } from "./Rack19View";

export function PhysicalWorkspace({
  onSwitchLogical,
}: {
  onSwitchLogical: () => void;
}) {
  const topology = useTopologyStore((s) => s.topology);
  const setError = useTopologyStore((s) => s.setError);
  const [roomId, setRoomId] = useState("sala-server");
  const [view, setView] = useState<"rack" | "floorplan">("rack");

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const topo = await ensurePhysicalPlacement();
        if (!cancelled) {
          useTopologyStore.setState({ topology: topo });
        }
      } catch (e) {
        // Soft-fail: still show UI with local defaults
        if (!cancelled && topology) {
          /* keep current */
        } else if (!cancelled) {
          setError(
            e instanceof Error ? e.message : "Physical placement non disponibile",
          );
        }
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const crumbs = useMemo(() => breadcrumbPath(roomId), [roomId]);

  const rooms =
    PHYSICAL_SITE_TREE.children?.[0]?.children ?? [];

  const replaceNodes = (nodes: typeof topology extends null ? never : NonNullable<typeof topology>["nodes"]) => {
    if (!topology) return;
    useTopologyStore.setState({
      topology: { ...topology, nodes, updatedAt: new Date().toISOString() },
    });
  };

  return (
    <div className="physical-workspace">
      <div className="workspace-tabs physical-tabs">
        <button type="button" onClick={onSwitchLogical}>
          Logical
        </button>
        <button type="button" className="active">
          Physical
        </button>
        <nav className="phys-breadcrumb" aria-label="Percorso sede">
          {crumbs.map((c, i) => (
            <span key={c.id}>
              {i > 0 ? <span className="crumb-sep">›</span> : null}
              <button
                type="button"
                className="crumb"
                onClick={() => {
                  const room = rooms.find((r) => r.id === c.id);
                  if (room) {
                    setRoomId(room.id);
                    setView(room.view ?? "rack");
                  }
                }}
              >
                {c.label}
              </button>
            </span>
          ))}
        </nav>
        <div className="phys-view-toggle" role="group" aria-label="Vista fisica">
          <button
            type="button"
            className={view === "rack" ? "active" : ""}
            onClick={() => {
              setView("rack");
              setRoomId("sala-server");
            }}
          >
            Armadio Rack 19&quot;
          </button>
          <button
            type="button"
            className={view === "floorplan" ? "active" : ""}
            onClick={() => {
              setView("floorplan");
              setRoomId("lab-wifi");
            }}
          >
            Piantina Edificio/Stanza
          </button>
        </div>
      </div>

      {!topology ? (
        <div className="workspace-empty">
          <strong>Nessuna topologia</strong>
          <span>Apri o crea un progetto dalla toolbar</span>
        </div>
      ) : view === "rack" ? (
        <Rack19View nodes={topology.nodes} onNodesChange={replaceNodes} />
      ) : (
        <FloorplanWifiView nodes={topology.nodes} onNodesChange={replaceNodes} />
      )}
    </div>
  );
}
