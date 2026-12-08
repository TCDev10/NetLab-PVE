import { useEffect, useState } from "react";

import type { GuestActionResult, LiveGuestState } from "../../../types/guest";
import type { Node } from "../../../types";
import { isHostname, isIp } from "./validation";

interface Props {
  node: Node;
  state: LiveGuestState | null;
  applying: boolean;
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
  onRename: (displayName: string) => void;
  onExportText: (text: string, filename: string) => void;
}

export function GlobalSettingsView({
  node,
  state,
  applying,
  onApply,
  onRename,
  onExportText,
}: Props) {
  const [displayName, setDisplayName] = useState(node.name);
  const [hostname, setHostname] = useState(node.name);
  const [gateway, setGateway] = useState("");
  const [dns, setDns] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);

  useEffect(() => {
    setDisplayName(node.name);
    setHostname(node.name);
  }, [node.id, node.name]);

  useEffect(() => {
    const ns = state?.dns?.nameservers ?? [];
    setDns(ns.join(", "));
    const routes = Array.isArray(state?.routesV4) ? state!.routesV4 : [];
    let gw = "";
    for (const r of routes as Array<Record<string, unknown>>) {
      if (
        r &&
        (r.dst === "default" || r.dst === "0.0.0.0/0") &&
        typeof r.gateway === "string"
      ) {
        gw = r.gateway;
        break;
      }
    }
    setGateway(gw);
  }, [state]);

  const saveIdentity = async () => {
    setError(null);
    setInfo(null);
    if (!displayName.trim()) {
      setError("Display Name obbligatorio");
      return;
    }
    if (!isHostname(hostname)) {
      setError("Hostname non valido (1–63, alfanumerico/.-)");
      return;
    }
    onRename(displayName.trim());
    const result = await onApply({ type: "set_hostname", hostname: hostname.trim() });
    if (result?.success) setInfo(result.message);
  };

  const saveDnsGateway = async () => {
    setError(null);
    setInfo(null);
    const servers = dns
      .split(/[,\s]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (servers.length === 0 || !servers.every(isIp)) {
      setError("Indica almeno un DNS valido (IPv4/IPv6)");
      return;
    }
    if (gateway.trim() && !isIp(gateway.trim())) {
      setError("Default Gateway non valido");
      return;
    }
    const result = await onApply({
      type: "set_dns_servers",
      servers,
      search: [],
    });
    if (gateway.trim()) {
      await onApply({
        type: "add_static_route",
        destinationCidr: "0.0.0.0/0",
        gateway: gateway.trim(),
      });
    }
    if (result?.success) setInfo("DNS / gateway aggiornati");
  };

  const saveConfig = async () => {
    setError(null);
    const result = await onApply({ type: "frr_write_memory" });
    if (result?.success) setInfo(result.message || "Config salvata (write memory)");
  };

  const exportConfig = async () => {
    setError(null);
    const result = await onApply({ type: "frr_export_configs" });
    const text =
      result?.stdout ||
      state?.frrRunningConfig ||
      "# Nessuna running-config disponibile";
    onExportText(text, `${node.name || "device"}-config.txt`);
    setInfo("Export avviato");
  };

  const eraseConfig = async () => {
    if (!window.confirm("Cancellare la startup-config (write erase)?")) return;
    setError(null);
    const result = await onApply({ type: "frr_erase_config" });
    if (result?.success) setInfo(result.message);
  };

  return (
    <div className="config-view">
      <h3>Global Settings</h3>
      <label className="config-field">
        <span>Display Name</span>
        <input value={displayName} onChange={(e) => setDisplayName(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Hostname</span>
        <input value={hostname} onChange={(e) => setHostname(e.target.value)} />
      </label>
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void saveIdentity()}>
          Applica identità
        </button>
      </div>

      <label className="config-field">
        <span>Default Gateway</span>
        <input
          value={gateway}
          onChange={(e) => setGateway(e.target.value)}
          placeholder="192.168.1.1"
        />
      </label>
      <label className="config-field">
        <span>DNS Server</span>
        <input
          value={dns}
          onChange={(e) => setDns(e.target.value)}
          placeholder="1.1.1.1, 8.8.8.8"
        />
      </label>
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void saveDnsGateway()}>
          Applica DNS / Gateway
        </button>
      </div>

      <div className="config-actions wrap">
        <button type="button" className="btn" disabled={applying} onClick={() => void saveConfig()}>
          Save Config
        </button>
        <button type="button" className="btn" disabled={applying} onClick={() => void exportConfig()}>
          Export Config
        </button>
        <button type="button" className="btn danger" disabled={applying} onClick={() => void eraseConfig()}>
          Erase Config
        </button>
      </div>

      {error && <p className="config-error">{error}</p>}
      {info && <p className="config-info">{info}</p>}
    </div>
  );
}
