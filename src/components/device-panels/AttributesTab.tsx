import { useState } from "react";

import type { Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";

export function AttributesTab({ node }: { node: Node }) {
  const [watts, setWatts] = useState(node.attributes?.powerWatts ?? 5);
  const [cost, setCost] = useState(node.attributes?.estimatedCost ?? 25);
  const [mtbf, setMtbf] = useState(node.attributes?.mtbfHours ?? 50_000);

  const save = () => {
    const topo = useTopologyStore.getState().topology;
    if (!topo) return;
    useTopologyStore.setState({
      topology: {
        ...topo,
        nodes: topo.nodes.map((n) =>
          n.id === node.id
            ? {
                ...n,
                attributes: {
                  powerWatts: watts,
                  estimatedCost: cost,
                  mtbfHours: mtbf,
                },
              }
            : n,
        ),
        updatedAt: new Date().toISOString(),
      },
    });
  };

  return (
    <div className="attributes-tab">
      <h3>Attributes</h3>
      <p className="muted">
        Consumo energetico, costo stimato e MTBF (Packet Tracer–style).
      </p>
      <label>
        Consumo (Watt)
        <input
          type="number"
          min={0}
          step={0.1}
          value={watts}
          onChange={(e) => setWatts(Number(e.target.value))}
        />
      </label>
      <label>
        Costo stimato
        <input
          type="number"
          min={0}
          step={1}
          value={cost}
          onChange={(e) => setCost(Number(e.target.value))}
        />
      </label>
      <label>
        MTBF (ore)
        <input
          type="number"
          min={0}
          step={1000}
          value={mtbf}
          onChange={(e) => setMtbf(Number(e.target.value))}
        />
      </label>
      <div className="attr-summary">
        <div>
          <span className="muted">Energia/giorno</span>
          <strong>{((watts * 24) / 1000).toFixed(3)} kWh</strong>
        </div>
        <div>
          <span className="muted">Affidabilità</span>
          <strong>{(mtbf / 8760).toFixed(1)} anni MTBF</strong>
        </div>
      </div>
      <button type="button" className="primary" onClick={save}>
        Salva attributi
      </button>
    </div>
  );
}
