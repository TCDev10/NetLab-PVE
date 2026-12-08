import { useMemo, useState } from "react";

import { executeGuestAction, fetchGuestState } from "../../../api/tauriClient";
import {
  isGuestActionResult,
  isLiveGuestState,
  type GuestSecurity,
  type RadioTelemetry,
} from "../../../types/guest";
import type { DesktopAppProps } from "./types";

interface ScanRow {
  ssid: string;
  bssid: string;
  freqMhz: number;
  band: string;
  channelWidthMhz?: number | null;
  rssiDbm: number;
  security: string[];
}

function bandLabel(band: string, freq?: number): string {
  if (band.includes("6") || (freq && freq >= 5925)) return "6GHz";
  if (band.includes("5") || (freq && freq >= 5000)) return "5GHz";
  return "2.4GHz";
}

function signalBars(dbm: number): string {
  if (dbm >= -50) return "████";
  if (dbm >= -60) return "███░";
  if (dbm >= -70) return "██░░";
  if (dbm >= -80) return "█░░░";
  return "░░░░";
}

export function PcWirelessApp({ node }: DesktopAppProps) {
  const wlan =
    node.interfaces.find((i) => i.media === "wireless")?.name ?? "wlan0";
  const [tab, setTab] = useState<"connect" | "status">("connect");
  const [networks, setNetworks] = useState<ScanRow[]>([]);
  const [selected, setSelected] = useState<ScanRow | null>(null);
  const [passphrase, setPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [radio, setRadio] = useState<RadioTelemetry | null>(null);

  const scan = async () => {
    setBusy(true);
    setError(null);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: { type: "scan_wireless_networks", interface: wlan },
      });
      if (isGuestActionResult(raw) && raw.stdout) {
        const parsed = JSON.parse(raw.stdout) as ScanRow[];
        setNetworks(Array.isArray(parsed) ? parsed : []);
      } else {
        setNetworks([]);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const connect = async () => {
    if (!selected) {
      setError("Seleziona un SSID");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      let security: GuestSecurity = "wpa3_sae";
      const sec = selected.security.map((s) => s.toLowerCase()).join(" ");
      if (sec.includes("owe")) security = "owe";
      else if (sec.includes("wpa3") && sec.includes("enterprise"))
        security = "wpa3_enterprise";
      else if (sec.includes("wpa3") || sec.includes("sae")) security = "wpa3_sae";
      else if (sec.includes("wpa2")) security = "wpa2_psk";
      else security = "open";

      if (
        (security === "wpa3_sae" || security === "wpa2_psk") &&
        passphrase.trim().length < 8
      ) {
        setError("Passphrase WPA3/WPA2: minimo 8 caratteri");
        return;
      }

      await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "connect_wireless",
          interface: wlan,
          ssid: selected.ssid,
          security,
          passphrase: passphrase.trim() || null,
          bssid: selected.bssid || null,
          mloEnabled: true,
          bandHint: selected.band,
        },
      });
      setTab("status");
      await refreshStatus();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const refreshStatus = async () => {
    try {
      const st = await fetchGuestState(node.id);
      if (isLiveGuestState(st) && st.radios?.length) {
        setRadio(st.radios.find((r) => r.interface === wlan) ?? st.radios[0]);
      }
    } catch {
      /* ignore */
    }
  };

  const mloHint = useMemo(() => {
    if (!selected) return false;
    return (selected.channelWidthMhz ?? 0) >= 160 || selected.band.includes("6");
  }, [selected]);

  return (
    <div className="desktop-app">
      <div className="desktop-app-tabs">
        <button
          type="button"
          className={tab === "connect" ? "active" : ""}
          onClick={() => setTab("connect")}
        >
          Connetti
        </button>
        <button
          type="button"
          className={tab === "status" ? "active" : ""}
          onClick={() => {
            setTab("status");
            void refreshStatus();
          }}
        >
          Stato Link
        </button>
        <button
          type="button"
          className="btn"
          disabled={busy}
          onClick={() => void scan()}
        >
          Aggiorna Scansione
        </button>
      </div>

      {tab === "connect" && (
        <>
          <table className="config-table desktop-scan-table">
            <thead>
              <tr>
                <th>SSID</th>
                <th>Bande</th>
                <th>Canale</th>
                <th>Sicurezza</th>
                <th>Segnale</th>
              </tr>
            </thead>
            <tbody>
              {networks.length === 0 && (
                <tr>
                  <td colSpan={5} className="muted">
                    Nessuna rete — premi Aggiorna Scansione
                  </td>
                </tr>
              )}
              {networks.map((n) => (
                <tr
                  key={`${n.bssid}-${n.ssid}`}
                  className={
                    selected?.bssid === n.bssid ? "selected-row" : undefined
                  }
                  onClick={() => setSelected(n)}
                >
                  <td>{n.ssid || "(hidden)"}</td>
                  <td>{bandLabel(String(n.band), n.freqMhz)}</td>
                  <td>
                    {n.channelWidthMhz ? `${n.channelWidthMhz}MHz` : "—"}
                  </td>
                  <td>{n.security?.join(", ") || "—"}</td>
                  <td>
                    {signalBars(n.rssiDbm)} {n.rssiDbm} dBm
                    {(n.channelWidthMhz ?? 0) >= 160 ? " (MLO)" : ""}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <label className="config-field">
            <span>Passphrase WPA3</span>
            <input
              type="password"
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              autoComplete="new-password"
            />
          </label>
          <div className="config-actions">
            <button
              type="button"
              className="btn primary"
              disabled={busy || !selected}
              onClick={() => void connect()}
            >
              Connetti{mloHint ? " (MLO)" : ""}
            </button>
          </div>
        </>
      )}

      {tab === "status" && (
        <div className="desktop-wifi-status">
          {radio ? (
            <>
              <p>
                <strong>SSID:</strong> {radio.connectedSsid ?? "—"}
              </p>
              <p>
                <strong>BSSID:</strong> {radio.bssid ?? "—"}
              </p>
              <p>
                <strong>Banda:</strong>{" "}
                {radio.band ? bandLabel(String(radio.band), radio.freqMhz ?? undefined) : "—"}
              </p>
              <p>
                <strong>RSSI:</strong>{" "}
                {radio.rssiDbm != null ? `${radio.rssiDbm} dBm` : "—"}
              </p>
              <p>
                <strong>MLO links:</strong> {radio.mloLinks?.length ?? 0}
              </p>
              <p>
                <strong>Presence:</strong> {radio.presence}
              </p>
            </>
          ) : (
            <p className="muted">Nessuna telemetria radio — connetti o aggiorna.</p>
          )}
          <button type="button" className="btn" onClick={() => void refreshStatus()}>
            Aggiorna stato
          </button>
        </div>
      )}
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
