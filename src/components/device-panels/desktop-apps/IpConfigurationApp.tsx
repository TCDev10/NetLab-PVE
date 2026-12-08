import { useCallback, useEffect, useState } from "react";

import { executeGuestAction, fetchGuestState } from "../../../api/tauriClient";
import {
  isLiveGuestState,
  parseIpAddrJson,
  type ParsedIface,
} from "../../../types/guest";
import { isCidr } from "../config/validation";
import type { DesktopAppProps } from "./types";

type V4Mode = "dhcp" | "static";
type V6Mode = "slaac" | "dhcpv6" | "static";

export function IpConfigurationApp({ node }: DesktopAppProps) {
  const ifaces = node.interfaces.filter((i) => i.media !== "wireless");
  const [iface, setIface] = useState(ifaces[0]?.name ?? "eth0");
  const [v4Mode, setV4Mode] = useState<V4Mode>("dhcp");
  const [v6Mode, setV6Mode] = useState<V6Mode>("slaac");
  const [v4Cidr, setV4Cidr] = useState("");
  const [v6Cidr, setV6Cidr] = useState("");
  const [gateway, setGateway] = useState("");
  const [live, setLive] = useState<ParsedIface | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const raw = await fetchGuestState(node.id);
      if (!isLiveGuestState(raw)) return;
      const parsed = parseIpAddrJson(raw.addresses);
      const hit = parsed.find((p) => p.name === iface) ?? null;
      setLive(hit);
      if (hit?.ipv4[0]) setV4Cidr(hit.ipv4[0]);
      if (hit?.ipv6[0]) setV6Cidr(hit.ipv6[0]);
    } catch {
      /* ignore until ready */
    }
  }, [node.id, iface]);

  useEffect(() => {
    void refresh();
    const t = window.setInterval(() => void refresh(), 4000);
    return () => window.clearInterval(t);
  }, [refresh]);

  const apply = async () => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      if (v4Mode === "dhcp") {
        await executeGuestAction({
          nodeId: node.id,
          action: { type: "configure_ipv4_dhcp", interface: iface },
        });
      } else {
        if (!isCidr(v4Cidr)) {
          setError("IPv4 statico richiede CIDR valido");
          return;
        }
        await executeGuestAction({
          nodeId: node.id,
          action: {
            type: "configure_ipv4_static",
            interface: iface,
            addressCidr: v4Cidr.trim(),
            gateway: gateway.trim() || null,
          },
        });
      }
      if (v6Mode === "slaac" || v6Mode === "dhcpv6") {
        await executeGuestAction({
          nodeId: node.id,
          action: { type: "configure_ipv6_slaac", interface: iface },
        });
      } else {
        if (!isCidr(v6Cidr)) {
          setError("IPv6 statico richiede CIDR valido");
          return;
        }
        await executeGuestAction({
          nodeId: node.id,
          action: {
            type: "configure_ipv6_static",
            interface: iface,
            addressCidr: v6Cidr.trim(),
          },
        });
      }
      setMessage("Configurazione IP applicata");
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="desktop-app">
      <h3>IP Configuration</h3>
      <label className="config-field">
        <span>Interfaccia</span>
        <select value={iface} onChange={(e) => setIface(e.target.value)}>
          {(ifaces.length ? ifaces : [{ name: "eth0" }]).map((i) => (
            <option key={i.name} value={i.name}>
              {i.name}
            </option>
          ))}
        </select>
      </label>

      <fieldset className="desktop-fieldset">
        <legend>IPv4</legend>
        <label className="config-check">
          <input
            type="radio"
            checked={v4Mode === "dhcp"}
            onChange={() => setV4Mode("dhcp")}
          />
          DHCP
        </label>
        <label className="config-check">
          <input
            type="radio"
            checked={v4Mode === "static"}
            onChange={() => setV4Mode("static")}
          />
          Static
        </label>
        {v4Mode === "static" && (
          <>
            <label className="config-field">
              <span>Indirizzo CIDR</span>
              <input value={v4Cidr} onChange={(e) => setV4Cidr(e.target.value)} />
            </label>
            <label className="config-field">
              <span>Gateway</span>
              <input value={gateway} onChange={(e) => setGateway(e.target.value)} />
            </label>
          </>
        )}
      </fieldset>

      <fieldset className="desktop-fieldset">
        <legend>IPv6</legend>
        <label className="config-check">
          <input
            type="radio"
            checked={v6Mode === "slaac"}
            onChange={() => setV6Mode("slaac")}
          />
          Auto / SLAAC
        </label>
        <label className="config-check">
          <input
            type="radio"
            checked={v6Mode === "dhcpv6"}
            onChange={() => setV6Mode("dhcpv6")}
          />
          DHCPv6
        </label>
        <label className="config-check">
          <input
            type="radio"
            checked={v6Mode === "static"}
            onChange={() => setV6Mode("static")}
          />
          Static
        </label>
        {v6Mode === "static" && (
          <label className="config-field">
            <span>Indirizzo IPv6 CIDR</span>
            <input value={v6Cidr} onChange={(e) => setV6Cidr(e.target.value)} />
          </label>
        )}
      </fieldset>

      <div className="desktop-live-ip">
        <strong>IP live:</strong>{" "}
        {live
          ? [...live.ipv4, ...live.ipv6].join(", ") || "(nessun indirizzo)"
          : "—"}
        {live ? ` · ${live.up ? "UP" : "DOWN"}` : ""}
      </div>

      <div className="config-actions">
        <button type="button" className="btn" disabled={busy} onClick={() => void refresh()}>
          Aggiorna
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={busy}
          onClick={() => void apply()}
        >
          Applica
        </button>
      </div>
      {error && <p className="config-error">{error}</p>}
      {message && <p className="config-info">{message}</p>}
    </div>
  );
}
