import { useEffect, useMemo, useState } from "react";

import type { GuestActionResult, GuestSecurity } from "../../../types/guest";
import type { WirelessParams } from "../../../types";
import {
  channelWidthsForBands,
  securityAllowedOnBands,
} from "./validation";

interface Props {
  ifaceName: string;
  wireless: WirelessParams | null | undefined;
  applying: boolean;
  /** When set, SSID/radio is owned by the WLC (Lightweight AP). */
  managedByWlc?: string | null;
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
}

export function WirelessApInterfaceView({
  ifaceName,
  wireless,
  applying,
  managedByWlc,
  onApply,
}: Props) {
  const centrallyManaged = Boolean(managedByWlc);
  const [up, setUp] = useState(true);
  const [ssid, setSsid] = useState(wireless?.ssid ?? "NetLab-WiFi7");
  const [band24, setBand24] = useState(true);
  const [band5, setBand5] = useState(true);
  const [band6, setBand6] = useState(wireless?.band === "band6");
  const [widthMhz, setWidthMhz] = useState(wireless?.widthMhz ?? 80);
  const [mlo, setMlo] = useState(wireless?.mloEnabled ?? false);
  const [security, setSecurity] = useState<GuestSecurity>(
    (wireless?.security as GuestSecurity) ?? "wpa3_sae",
  );
  const [passphrase, setPassphrase] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!wireless) return;
    setSsid(wireless.ssid);
    setWidthMhz(wireless.widthMhz);
    setMlo(wireless.mloEnabled);
    setSecurity((wireless.security as GuestSecurity) || "wpa3_sae");
    setBand6(wireless.band === "band6");
    setBand5(wireless.band === "band5" || wireless.band === "band6");
    setBand24(wireless.band === "band2_4" || wireless.mloEnabled);
  }, [wireless, ifaceName]);

  const widths = useMemo(
    () => channelWidthsForBands({ band24, band5, band6 }),
    [band24, band5, band6],
  );

  useEffect(() => {
    if (!widths.includes(widthMhz)) {
      setWidthMhz(widths[widths.length - 1] ?? 20);
    }
  }, [widths, widthMhz]);

  useEffect(() => {
    if (band6 && security === "wpa2_psk") {
      setSecurity("wpa3_sae");
    }
  }, [band6, security]);

  const apply = async () => {
    setError(null);
    if (centrallyManaged) {
      setError(
        `Gestito centralmente da WLC-${managedByWlc} — modifica l'SSID dal controller`,
      );
      return;
    }
    if (!ssid.trim()) {
      setError("SSID obbligatorio");
      return;
    }
    if (!band24 && !band5 && !band6) {
      setError("Seleziona almeno una banda");
      return;
    }
    if (!securityAllowedOnBands(security, { band24, band5, band6 })) {
      setError("WPA2-PSK non consentito con 6 GHz attivo (usa WPA3/OWE)");
      return;
    }
    if (
      (security === "wpa3_sae" || security === "wpa2_psk") &&
      passphrase.trim().length < 8
    ) {
      setError("Passphrase minimo 8 caratteri");
      return;
    }

    await onApply({
      type: "set_interface_state",
      interface: ifaceName,
      up,
    });

    const primaryBand = band6 ? "band6" : band5 ? "band5" : "band2_4";
    const channel =
      primaryBand === "band6" ? 37 : primaryBand === "band5" ? 36 : 6;
    const mloLinks = [];
    if (mlo) {
      if (band5 && primaryBand !== "band5") {
        mloLinks.push({
          band: "band5",
          channel: 36,
          widthMhz: Math.min(widthMhz, 160),
          interface: "wlan1",
        });
      }
      if (band24 && primaryBand !== "band2_4") {
        mloLinks.push({
          band: "band2_4",
          channel: 6,
          widthMhz: 20,
          interface: "wlan2",
        });
      }
    }

    await onApply({
      type: "configure_access_point",
      interface: ifaceName,
      bridge: "br0",
      ssid: ssid.trim(),
      band: primaryBand,
      channel,
      widthMhz,
      standard: band6 || widthMhz >= 320 ? "wifi7" : "wifi6_e",
      security,
      passphrase: passphrase.trim() || null,
      mloEnabled: mlo,
      mloLinks,
      countryCode: "IT",
      txPowerDbm: 20,
    });
  };

  return (
    <div className="config-view">
      <h3>
        Interfaccia: {ifaceName} (Wi-Fi 7 EHT / 802.11be)
      </h3>
      {centrallyManaged && (
        <p className="config-error" role="status">
          Gestito centralmente da WLC-{managedByWlc}
        </p>
      )}
      <label className="config-check">
        <input
          type="checkbox"
          checked={up}
          disabled={centrallyManaged}
          onChange={(e) => setUp(e.target.checked)}
        />
        Stato Porta: Attiva (UP)
      </label>
      <label className="config-field">
        <span>SSID</span>
        <input
          value={ssid}
          disabled={centrallyManaged}
          onChange={(e) => setSsid(e.target.value)}
        />
      </label>
      <div className="config-vlan-pills">
        <span>Bande:</span>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={band24}
            disabled={centrallyManaged}
            onChange={(e) => setBand24(e.target.checked)}
          />
          2.4 GHz
        </label>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={band5}
            disabled={centrallyManaged}
            onChange={(e) => setBand5(e.target.checked)}
          />
          5 GHz
        </label>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={band6}
            disabled={centrallyManaged}
            onChange={(e) => setBand6(e.target.checked)}
          />
          6 GHz
        </label>
      </div>
      <label className="config-field">
        <span>Larghezza Canale</span>
        <select
          value={widthMhz}
          disabled={centrallyManaged}
          onChange={(e) => setWidthMhz(Number(e.target.value))}
        >
          {widths.map((w) => (
            <option key={w} value={w}>
              {w} MHz
            </option>
          ))}
        </select>
      </label>
      <label className="config-check">
        <input
          type="checkbox"
          checked={mlo}
          disabled={centrallyManaged}
          onChange={(e) => setMlo(e.target.checked)}
        />
        MLO (Multi-Link Operation) Attivo
      </label>
      <label className="config-field">
        <span>Sicurezza</span>
        <select
          value={security}
          disabled={centrallyManaged}
          onChange={(e) => setSecurity(e.target.value as GuestSecurity)}
        >
          <option value="wpa3_sae">WPA3-SAE (Personal)</option>
          <option value="wpa3_enterprise">WPA3-Enterprise</option>
          <option value="owe">OWE</option>
          <option value="wpa2_psk" disabled={band6}>
            WPA2-PSK{band6 ? " (disabilitato su 6 GHz)" : ""}
          </option>
        </select>
      </label>
      {(security === "wpa3_sae" || security === "wpa2_psk") && (
        <label className="config-field">
          <span>Passphrase</span>
          <input
            type="password"
            value={passphrase}
            disabled={centrallyManaged}
            onChange={(e) => setPassphrase(e.target.value)}
            autoComplete="new-password"
          />
        </label>
      )}
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={applying || centrallyManaged}
          onClick={() => void apply()}
        >
          Applica
        </button>
      </div>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
