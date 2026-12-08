import { useState } from "react";

import type { GuestActionResult } from "../../../types/guest";
import type { Node } from "../../../types";

interface Props {
  node: Node;
  applying: boolean;
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
}

export function SnmpConfigView({ node, applying, onApply }: Props) {
  const [enabled, setEnabled] = useState(true);
  const [community, setCommunity] = useState("public");
  const [version, setVersion] = useState("v2c");
  const [contact, setContact] = useState("admin@netlab.it");
  const [location, setLocation] = useState("Lab");
  const [v3User, setV3User] = useState("");
  const [v3Auth, setV3Auth] = useState("");
  const [v3Priv, setV3Priv] = useState("");
  const [info, setInfo] = useState<string | null>(null);
  const [collector, setCollector] = useState("192.168.20.1");
  const [nfPort, setNfPort] = useState("2055");

  const saveSnmp = async () => {
    const result = await onApply({
      type: "configure_snmp_agent",
      enabled,
      community,
      version,
      contact,
      location,
      sysDescr: `NetLab ${node.name}`,
      v3User: v3User || null,
      v3AuthPass: v3Auth || null,
      v3PrivPass: v3Priv || null,
    });
    if (result) setInfo(result.message);
  };

  const saveNetflow = async () => {
    const result = await onApply({
      type: "configure_netflow_exporter",
      collector,
      collectorPort: Number(nfPort) || 2055,
      interface: node.interfaces[0]?.name ?? "eth0",
      protocol: "netflow5",
    });
    if (result) setInfo(result.message);
  };

  const backupTftp = async () => {
    const result = await onApply({
      type: "copy_running_config_tftp",
      host: collector,
      filename: `${node.name}-running-config`,
      runningConfig: `!\nhostname ${node.name}\n! exported via TFTP\n`,
    });
    if (result) setInfo(result.message);
  };

  return (
    <div className="config-panel snmp-config">
      <h3>SNMP Agent (snmpd)</h3>
      <p className="muted">v1/v2c community · v3 authPriv · UDP 161</p>
      <label className="config-check">
        <input
          type="checkbox"
          checked={enabled}
          disabled={applying}
          onChange={(e) => setEnabled(e.target.checked)}
        />
        Abilita snmpd
      </label>
      <div className="fw-grid">
        <label>
          Community
          <input value={community} disabled={applying} onChange={(e) => setCommunity(e.target.value)} />
        </label>
        <label>
          Versione
          <select value={version} disabled={applying} onChange={(e) => setVersion(e.target.value)}>
            <option value="v1">v1</option>
            <option value="v2c">v2c</option>
            <option value="v3">v3</option>
          </select>
        </label>
        <label>
          Contact
          <input value={contact} disabled={applying} onChange={(e) => setContact(e.target.value)} />
        </label>
        <label>
          Location
          <input value={location} disabled={applying} onChange={(e) => setLocation(e.target.value)} />
        </label>
      </div>
      {version === "v3" && (
        <div className="fw-grid">
          <label>
            v3 User
            <input value={v3User} disabled={applying} onChange={(e) => setV3User(e.target.value)} />
          </label>
          <label>
            Auth pass
            <input value={v3Auth} disabled={applying} onChange={(e) => setV3Auth(e.target.value)} />
          </label>
          <label>
            Priv pass
            <input value={v3Priv} disabled={applying} onChange={(e) => setV3Priv(e.target.value)} />
          </label>
        </div>
      )}
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void saveSnmp()}>
          Applica SNMP
        </button>
      </div>

      <h3>NetFlow Exporter (softflowd)</h3>
      <div className="fw-grid">
        <label>
          Collector
          <input value={collector} disabled={applying} onChange={(e) => setCollector(e.target.value)} />
        </label>
        <label>
          Porta
          <input value={nfPort} disabled={applying} onChange={(e) => setNfPort(e.target.value)} />
        </label>
      </div>
      <div className="config-actions">
        <button type="button" className="btn" disabled={applying} onClick={() => void saveNetflow()}>
          Avvia export NetFlow
        </button>
        <button type="button" className="btn" disabled={applying} onClick={() => void backupTftp()}>
          copy running-config tftp:
        </button>
      </div>
      {info && <p className="config-info">{info}</p>}
    </div>
  );
}
