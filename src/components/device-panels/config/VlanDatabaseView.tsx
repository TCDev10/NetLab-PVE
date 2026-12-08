import { useState } from "react";

import type { GuestActionResult } from "../../../types/guest";
import { isVlanId } from "./validation";

export interface VlanRow {
  id: number;
  name: string;
}

interface Props {
  applying: boolean;
  vlans: VlanRow[];
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
  onLocalChange: (vlans: VlanRow[]) => void;
}

export function VlanDatabaseView({ applying, vlans, onApply, onLocalChange }: Props) {
  const [vlanId, setVlanId] = useState("10");
  const [vlanName, setVlanName] = useState("VLAN10");
  const [error, setError] = useState<string | null>(null);

  const addVlan = async () => {
    setError(null);
    const id = Number(vlanId);
    if (!isVlanId(id)) {
      setError("VLAN ID deve essere 1–4094");
      return;
    }
    const name = vlanName.trim() || `VLAN${id}`;
    if (vlans.some((v) => v.id === id)) {
      setError(`VLAN ${id} già presente`);
      return;
    }
    await onApply({
      type: "ensure_vlan_bridge",
      bridge: "br0",
    });
    await onApply({
      type: "configure_svi",
      bridge: "br0",
      vlanId: id,
      up: true,
    });
    onLocalChange([...vlans, { id, name }].sort((a, b) => a.id - b.id));
  };

  const removeVlan = async (id: number) => {
    setError(null);
    await onApply({
      type: "configure_svi",
      bridge: "br0",
      vlanId: id,
      up: false,
    });
    onLocalChange(vlans.filter((v) => v.id !== id));
  };

  return (
    <div className="config-view">
      <h3>Switching — VLAN Database</h3>
      <div className="config-row">
        <label className="config-field">
          <span>VLAN ID</span>
          <input value={vlanId} onChange={(e) => setVlanId(e.target.value)} />
        </label>
        <label className="config-field">
          <span>Nome</span>
          <input value={vlanName} onChange={(e) => setVlanName(e.target.value)} />
        </label>
      </div>
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void addVlan()}>
          Crea VLAN
        </button>
      </div>
      <table className="config-table">
        <thead>
          <tr>
            <th>ID</th>
            <th>Nome</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {vlans.length === 0 && (
            <tr>
              <td colSpan={3} className="muted">
                Nessuna VLAN definita
              </td>
            </tr>
          )}
          {vlans.map((v) => (
            <tr key={v.id}>
              <td>{v.id}</td>
              <td>{v.name}</td>
              <td>
                <button
                  type="button"
                  className="btn"
                  disabled={applying || v.id === 1}
                  onClick={() => void removeVlan(v.id)}
                >
                  Elimina
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
