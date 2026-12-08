import { useMemo, useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { useTopologyStore } from "../../../store/useTopologyStore";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

export function CellularSettingsApp({ node }: DesktopAppProps) {
  const topology = useTopologyStore((s) => s.topology);
  const [tech, setTech] = useState<"lte" | "nr5g">("nr5g");
  const [apn, setApn] = useState("internet");
  const [busy, setBusy] = useState(false);
  const [info, setInfo] = useState<string | null>(null);
  const [attached, setAttached] = useState(false);

  const towers = useMemo(
    () => (topology?.nodes ?? []).filter((n) => n.nodeType === "cell_tower"),
    [topology],
  );
  const cos = useMemo(
    () => (topology?.nodes ?? []).filter((n) => n.nodeType === "central_office"),
    [topology],
  );

  const nearest = useMemo(() => {
    if (towers.length === 0) return undefined;
    const px = node.physical?.floorX ?? node.position.x;
    const py = node.physical?.floorY ?? node.position.y;
    let best = towers[0];
    let bestD = Number.POSITIVE_INFINITY;
    for (const t of towers) {
      const tx = t.physical?.floorX ?? t.position.x;
      const ty = t.physical?.floorY ?? t.position.y;
      const d = Math.hypot(tx - px, ty - py);
      const radius = t.cellTower?.coverageRadiusM ?? 250;
      // Prefer in-coverage towers; otherwise closest
      const score = d / 10 <= radius ? d : d + 10_000;
      if (score < bestD) {
        bestD = score;
        best = t;
      }
    }
    return best;
  }, [towers, node]);
  const co =
    cos.find((c) => c.id === nearest?.cellTower?.centralOfficeId) ?? cos[0];

  const attach = async () => {
    setBusy(true);
    setInfo(null);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "cellular_attach",
          technology: tech,
          apn,
          imsi: `00101${node.id.replace(/\W/g, "").slice(-9)}`,
          towerNodeId: nearest?.id ?? null,
          towerMgmtIp:
            nearest?.interfaces.find((i) => i.name === "s1")?.ipv4 ?? null,
          centralOfficeIp:
            co?.interfaces.find((i) => i.name === "eth0")?.ipv4?.split("/")[0] ??
            "10.64.0.1",
          interface: "wwan0",
        },
      });
      if (isGuestActionResult(raw)) {
        setInfo(raw.message);
        setAttached(true);
      }
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const detach = async () => {
    setBusy(true);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: { type: "cellular_detach", interface: "wwan0" },
      });
      if (isGuestActionResult(raw)) setInfo(raw.message);
      setAttached(false);
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="cellular-app">
      <h3>Impostazioni Cellulari 4G/5G</h3>
      <p className="muted">
        Torre più vicina:{" "}
        <strong>{nearest?.name ?? "nessuna CELL_TOWER"}</strong>
        {nearest?.cellTower
          ? ` · raggio ${nearest.cellTower.coverageRadiusM} m · ${nearest.cellTower.technology}`
          : ""}
      </p>
      <p className="muted">
        Central Office: <strong>{co?.name ?? "—"}</strong>
        {co?.centralOffice
          ? ` · pool ${co.centralOffice.ipPoolCidr}`
          : ""}
      </p>
      <label className="config-field">
        <span>Tecnologia</span>
        <select
          value={tech}
          disabled={busy}
          onChange={(e) => setTech(e.target.value as "lte" | "nr5g")}
        >
          <option value="lte">4G LTE</option>
          <option value="nr5g">5G NR</option>
        </select>
      </label>
      <label className="config-field">
        <span>APN</span>
        <input
          value={apn}
          disabled={busy}
          onChange={(e) => setApn(e.target.value)}
          list="apn-list"
        />
        <datalist id="apn-list">
          {(co?.centralOffice?.apnList ?? ["internet", "internet.4g"]).map(
            (a) => (
              <option key={a} value={a} />
            ),
          )}
        </datalist>
      </label>
      <div className="form-row">
        <button
          type="button"
          className="btn primary"
          disabled={busy || attached}
          onClick={() => void attach()}
        >
          Attiva dati mobili
        </button>
        <button
          type="button"
          disabled={busy || !attached}
          onClick={() => void detach()}
        >
          Disattiva
        </button>
      </div>
      {info && <p className={attached ? "ok-text" : "muted"}>{info}</p>}
    </div>
  );
}
