import { useCallback, useEffect, useMemo, useState } from "react";

import {
  applyWlcConfig,
  registerLapToWlc,
  wlcDashboard,
} from "../../api/tauriClient";
import { useTopologyStore } from "../../store/useTopologyStore";
import type {
  ManagedApEntry,
  Node,
  WlanProfile,
  WlcControllerConfig,
} from "../../types";

type WlcNav = "dashboard" | "wlans" | "aps" | "clients" | "radius";

interface Props {
  node: Node;
}

function emptyWlan(n: number): WlanProfile {
  return {
    id: `wlan-${n}`,
    name: `WLAN-${n}`,
    ssid: "Corp-WiFi7",
    vlanId: 10,
    band: "band6",
    widthMhz: 160,
    standard: "wifi7",
    security: "wpa3_sae",
    passphrase: "",
    mloEnabled: true,
    mloLinks: [
      { band: "band5", channel: 36, widthMhz: 80 },
      { band: "band6", channel: 37, widthMhz: 160 },
    ],
    fastTransition: true,
    ftOverDs: true,
    enabled: true,
  };
}

function defaultConfig(node: Node): WlcControllerConfig {
  return (
    node.wlc?.controller ?? {
      mobilityDomain: "a1b2",
      wlans: [],
      managedAps: [],
      apGroups: [{ id: "default", name: "default", wlanIds: [] }],
    }
  );
}

export function WlcManagementPanel({ node }: Props) {
  const topology = useTopologyStore((s) => s.topology);
  const upsertLocalNode = useTopologyStore((s) => s.upsertLocalNode);
  const [nav, setNav] = useState<WlcNav>("dashboard");
  const [cfg, setCfg] = useState<WlcControllerConfig>(() => defaultConfig(node));
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [selectedLap, setSelectedLap] = useState("");

  const laps = useMemo(
    () =>
      (topology?.nodes ?? []).filter(
        (n) =>
          n.nodeType === "access_point" &&
          (n.wlc?.role === "lightweight_ap" ||
            n.id.startsWith("lap-") ||
            !n.wlc?.controllerId ||
            true),
      ),
    [topology],
  );

  const availableLaps = useMemo(
    () =>
      (topology?.nodes ?? []).filter(
        (n) =>
          n.nodeType === "access_point" &&
          !cfg.managedAps.some((a) => a.nodeId === n.id),
      ),
    [topology, cfg.managedAps],
  );

  const refresh = useCallback(async () => {
    try {
      const dash = await wlcDashboard(node.id);
      if (dash?.managedAps) {
        const domain =
          typeof dash.mobilityDomain === "string"
            ? dash.mobilityDomain
            : undefined;
        setCfg((prev) => ({
          ...prev,
          mobilityDomain: domain ?? prev.mobilityDomain,
          managedAps: dash.managedAps as ManagedApEntry[],
          wlans: (dash.wlans as WlanProfile[]) ?? prev.wlans,
        }));
      }
    } catch {
      /* dashboard optional when WLC not provisioned */
    }
  }, [node.id]);

  useEffect(() => {
    setCfg(defaultConfig(node));
    void refresh();
  }, [node, refresh]);

  const apply = async () => {
    setBusy(true);
    setErr(null);
    setMsg(null);
    try {
      const result = await applyWlcConfig({
        wlcNodeId: node.id,
        config: cfg,
      });
      if (result.wlc) upsertLocalNode(result.wlc);
      setMsg(result.message);
      setCfg((prev) => ({
        ...prev,
        mobilityDomain: result.mobilityDomain || prev.mobilityDomain,
      }));
      await refresh();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const register = async () => {
    if (!selectedLap) return;
    setBusy(true);
    setErr(null);
    try {
      const result = await registerLapToWlc({
        wlcNodeId: node.id,
        lapNodeId: selectedLap,
        apGroup: "default",
        channel5: 36 + cfg.managedAps.length * 8,
        channel6: 37 + cfg.managedAps.length * 16,
        txPowerDbm: 20,
      });
      if (result.wlc) {
        upsertLocalNode(result.wlc);
        const next = result.wlc.wlc?.controller;
        if (next) setCfg(next);
      }
      setMsg(result.message);
      setSelectedLap("");
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const clients = cfg.managedAps.reduce((s, a) => s + (a.clientCount || 0), 0);
  const activeWlans = cfg.wlans.filter((w) => w.enabled);

  return (
    <div className="wlc-panel">
      <aside className="config-nav" aria-label="WLC">
        <div className="config-nav-title">CONTROLLER</div>
        {(
          [
            ["dashboard", "Dashboard"],
            ["wlans", "WLANs (SSID)"],
            ["aps", "Access Points"],
            ["clients", "Client Connessi"],
            ["radius", "Sicurezza RADIUS"],
          ] as const
        ).map(([k, label]) => (
          <button
            key={k}
            type="button"
            className={nav === k ? "active" : ""}
            onClick={() => setNav(k)}
          >
            {label}
          </button>
        ))}
      </aside>

      <div className="config-main">
        {msg && <p className="ok-text">{msg}</p>}
        {err && <p className="config-error">{err}</p>}

        {nav === "dashboard" && (
          <div className="fw-config">
            <h4>Dashboard WLC — {node.name}</h4>
            <div className="wlc-kpis">
              <div>
                <span className="muted">LAP registrati</span>
                <strong>{cfg.managedAps.length}</strong>
              </div>
              <div>
                <span className="muted">Client wireless</span>
                <strong>{clients}</strong>
              </div>
              <div>
                <span className="muted">WLAN attive</span>
                <strong>{activeWlans.length}</strong>
              </div>
              <div>
                <span className="muted">mobility_domain</span>
                <strong>
                  <code>{cfg.mobilityDomain}</code>
                </strong>
              </div>
            </div>
            <p className="muted">
              Profili WLAN:{" "}
              {activeWlans.length === 0
                ? "nessuno"
                : activeWlans
                    .map(
                      (w) =>
                        `${w.ssid} (VLAN ${w.vlanId ?? "—"}, ${w.security}${
                          w.fastTransition ? "-FT" : ""
                        })`,
                    )
                    .join(", ")}
            </p>
            <h5>Access Point Leggeri Registrati (LAP): {cfg.managedAps.length}</h5>
            <table className="l2-port-table">
              <thead>
                <tr>
                  <th>Nome AP</th>
                  <th>IP Gestione</th>
                  <th>Canali 5/6GHz</th>
                  <th>Client</th>
                  <th>Stato</th>
                </tr>
              </thead>
              <tbody>
                {cfg.managedAps.length === 0 && (
                  <tr>
                    <td colSpan={5} className="muted">
                      Nessun LAP — usa tab Access Points
                    </td>
                  </tr>
                )}
                {cfg.managedAps.map((ap) => (
                  <tr key={ap.nodeId}>
                    <td>{ap.name}</td>
                    <td>
                      <code>{ap.managementIp ?? "—"}</code>
                    </td>
                    <td>
                      ch{ap.channel5} / ch{ap.channel6}
                    </td>
                    <td>{ap.clientCount}</td>
                    <td className={ap.status === "UP" ? "ok-text" : ""}>
                      {ap.status}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {nav === "wlans" && (
          <div className="fw-config">
            <h4>WLANs centralizzate</h4>
            <p className="muted">
              802.11r FT · mobility_domain condiviso <code>{cfg.mobilityDomain}</code>{" "}
              · ft_over_ds=1
            </p>
            {cfg.wlans.map((w, idx) => (
              <div key={w.id} className="wlc-wlan-card">
                <div className="fw-grid">
                  <label>
                    Nome
                    <input
                      value={w.name}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = { ...w, name: e.target.value };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    />
                  </label>
                  <label>
                    SSID
                    <input
                      value={w.ssid}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = { ...w, ssid: e.target.value };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    />
                  </label>
                  <label>
                    VLAN 802.1Q
                    <input
                      type="number"
                      value={w.vlanId ?? ""}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = {
                          ...w,
                          vlanId: e.target.value ? Number(e.target.value) : null,
                        };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    />
                  </label>
                  <label>
                    Sicurezza
                    <select
                      value={w.security}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = {
                          ...w,
                          security: e.target.value as WlanProfile["security"],
                        };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    >
                      <option value="wpa3_sae">WPA3-SAE</option>
                      <option value="wpa3_enterprise">WPA3-Enterprise</option>
                      <option value="wpa2_psk">WPA2-PSK</option>
                    </select>
                  </label>
                  <label>
                    Passphrase
                    <input
                      type="password"
                      value={w.passphrase ?? ""}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = { ...w, passphrase: e.target.value };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    />
                  </label>
                  <label className="config-check">
                    <input
                      type="checkbox"
                      checked={w.fastTransition}
                      disabled={busy}
                      onChange={(e) => {
                        const next = [...cfg.wlans];
                        next[idx] = { ...w, fastTransition: e.target.checked };
                        setCfg({ ...cfg, wlans: next });
                      }}
                    />
                    Fast Transition 802.11r
                  </label>
                </div>
              </div>
            ))}
            <div className="form-row">
              <button
                type="button"
                disabled={busy}
                onClick={() =>
                  setCfg({
                    ...cfg,
                    wlans: [...cfg.wlans, emptyWlan(cfg.wlans.length + 1)],
                  })
                }
              >
                + Crea WLAN
              </button>
              <button type="button" disabled={busy} onClick={() => void apply()}>
                Applica → tutti i LAP
              </button>
            </div>
          </div>
        )}

        {nav === "aps" && (
          <div className="fw-config">
            <h4>Wireless / Access Points</h4>
            <table className="l2-port-table">
              <thead>
                <tr>
                  <th>Nome AP</th>
                  <th>IP Gestione</th>
                  <th>Canali 5/6</th>
                  <th>TX dBm</th>
                  <th>Client</th>
                  <th>Stato</th>
                </tr>
              </thead>
              <tbody>
                {cfg.managedAps.map((ap, idx) => (
                  <tr key={ap.nodeId}>
                    <td>{ap.name}</td>
                    <td>
                      <code>{ap.managementIp ?? "—"}</code>
                    </td>
                    <td>
                      <input
                        type="number"
                        style={{ width: 56 }}
                        value={ap.channel5}
                        disabled={busy}
                        onChange={(e) => {
                          const next = [...cfg.managedAps];
                          next[idx] = {
                            ...ap,
                            channel5: Number(e.target.value),
                          };
                          setCfg({ ...cfg, managedAps: next });
                        }}
                      />
                      {" / "}
                      <input
                        type="number"
                        style={{ width: 56 }}
                        value={ap.channel6}
                        disabled={busy}
                        onChange={(e) => {
                          const next = [...cfg.managedAps];
                          next[idx] = {
                            ...ap,
                            channel6: Number(e.target.value),
                          };
                          setCfg({ ...cfg, managedAps: next });
                        }}
                      />
                    </td>
                    <td>
                      <input
                        type="number"
                        style={{ width: 56 }}
                        value={ap.txPowerDbm}
                        disabled={busy}
                        onChange={(e) => {
                          const next = [...cfg.managedAps];
                          next[idx] = {
                            ...ap,
                            txPowerDbm: Number(e.target.value),
                          };
                          setCfg({ ...cfg, managedAps: next });
                        }}
                      />
                    </td>
                    <td>{ap.clientCount}</td>
                    <td>{ap.status}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="form-row">
              <select
                value={selectedLap}
                disabled={busy}
                onChange={(e) => setSelectedLap(e.target.value)}
              >
                <option value="">— Seleziona LAP —</option>
                {availableLaps.map((n) => (
                  <option key={n.id} value={n.id}>
                    {n.name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                disabled={busy || !selectedLap}
                onClick={() => void register()}
              >
                Registra LAP
              </button>
              <button type="button" disabled={busy} onClick={() => void apply()}>
                Sync radio
              </button>
            </div>
            <p className="muted">
              APs disponibili in topologia: {laps.length} · non registrati:{" "}
              {availableLaps.length}
            </p>
          </div>
        )}

        {nav === "clients" && (
          <div className="fw-config">
            <h4>Client Connessi</h4>
            <p className="muted">
              Totale stimato dai LAP: <strong>{clients}</strong>
            </p>
            <ul>
              {cfg.managedAps.map((ap) => (
                <li key={ap.nodeId}>
                  {ap.name}: {ap.clientCount} client
                </li>
              ))}
            </ul>
          </div>
        )}

        {nav === "radius" && (
          <div className="fw-config">
            <h4>Sicurezza RADIUS</h4>
            <div className="fw-grid">
              <label>
                Server
                <input
                  value={cfg.radiusServer ?? ""}
                  disabled={busy}
                  placeholder="10.0.0.5"
                  onChange={(e) =>
                    setCfg({ ...cfg, radiusServer: e.target.value || null })
                  }
                />
              </label>
              <label>
                Shared Secret
                <input
                  type="password"
                  value={cfg.radiusSecret ?? ""}
                  disabled={busy}
                  onChange={(e) =>
                    setCfg({ ...cfg, radiusSecret: e.target.value || null })
                  }
                />
              </label>
            </div>
            <button type="button" disabled={busy} onClick={() => void apply()}>
              Salva
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
