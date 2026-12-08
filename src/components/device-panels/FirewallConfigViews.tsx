import { useEffect, useMemo, useState } from "react";

import type {
  FwAction,
  GuestActionResult,
  IpsecTunnelConfig,
  LiveGuestState,
  PerimeterNatRule,
  SecurityZone,
  SuricataMode,
  ZoneInterfaceAssignment,
  ZonePolicyRule,
} from "../../types/guest";

type FwNav = "zones" | "rules" | "nat" | "ipsec" | "suricata";

interface Props {
  applying: boolean;
  state: LiveGuestState | null;
  ifaces: string[];
  section: FwNav;
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
  onRefresh: () => Promise<void>;
}

const ZONES: SecurityZone[] = ["wan", "lan", "dmz", "mgmt"];

function fmtCount(n?: number | null): string {
  if (n == null) return "—";
  return n.toLocaleString("it-IT");
}

export function FirewallConfigViews({
  applying,
  state,
  ifaces,
  section,
  onApply,
  onRefresh,
}: Props) {
  const perimeter = state?.perimeter;
  const [zones, setZones] = useState<ZoneInterfaceAssignment[]>([]);
  const [rules, setRules] = useState<ZonePolicyRule[]>([]);
  const [natRules, setNatRules] = useState<PerimeterNatRule[]>([]);
  const [tunnel, setTunnel] = useState<IpsecTunnelConfig>({
    name: "site-a-b",
    localEndpoint: "",
    remoteEndpoint: "",
    preSharedKey: "",
    localSubnet: "10.0.0.0/24",
    remoteSubnet: "10.1.0.0/24",
    localId: "fw-local",
    remoteId: "fw-remote",
    espProposal: "aes256gcm16-sha256",
    ikeProposal: "aes256gcm16-prfsha256-ecp256",
  });
  const [suricataMode, setSuricataMode] = useState<SuricataMode>("ids");
  const [suricataIface, setSuricataIface] = useState(ifaces[0] ?? "eth0");

  useEffect(() => {
    const cfg = perimeter?.config;
    if (cfg?.zones) setZones(cfg.zones);
    else if (zones.length === 0 && ifaces.length > 0) {
      setZones(
        ifaces.slice(0, 3).map((iface, i) => ({
          interface: iface,
          zone: (["wan", "lan", "dmz"] as SecurityZone[])[i] ?? "lan",
        })),
      );
    }
    if (perimeter?.rulesWithCounters?.length) {
      setRules(perimeter.rulesWithCounters);
    } else if (cfg?.rules) {
      setRules(cfg.rules);
    }
    if (cfg?.natRules) setNatRules(cfg.natRules);
    if (cfg?.ipsecTunnels?.[0]) {
      setTunnel({ ...tunnel, ...cfg.ipsecTunnels[0] });
    }
    if (cfg?.suricata) {
      setSuricataMode(cfg.suricata.mode);
      setSuricataIface(cfg.suricata.interface);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [perimeter, ifaces.join(",")]);

  const alerts = perimeter?.suricataAlerts ?? [];
  const sas = perimeter?.ipsecSas ?? [];

  const setZoneForIface = (iface: string, zone: SecurityZone) => {
    setZones((prev) => {
      const rest = prev.filter((z) => z.interface !== iface);
      return [...rest, { interface: iface, zone }];
    });
  };

  const zoneOf = (iface: string): SecurityZone =>
    zones.find((z) => z.interface === iface)?.zone ?? "lan";

  if (section === "zones") {
    return (
      <div className="fw-config">
        <h4>Zone &amp; Interfacce</h4>
        <p className="muted">
          Assegna ogni NIC a WAN / LAN / DMZ / MGMT. Policy default: DROP
          (tranne <code>ct state established,related accept</code>).
        </p>
        <table className="l2-port-table">
          <thead>
            <tr>
              <th>Interfaccia</th>
              <th>Zona</th>
            </tr>
          </thead>
          <tbody>
            {ifaces.map((iface) => (
              <tr key={iface}>
                <td>
                  <code>{iface}</code>
                </td>
                <td>
                  <select
                    value={zoneOf(iface)}
                    disabled={applying}
                    onChange={(e) =>
                      setZoneForIface(iface, e.target.value as SecurityZone)
                    }
                  >
                    {ZONES.map((z) => (
                      <option key={z} value={z}>
                        {z.toUpperCase()}
                      </option>
                    ))}
                  </select>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <button
          type="button"
          disabled={applying}
          onClick={() =>
            void onApply({ type: "assign_firewall_zones", zones })
          }
        >
          Applica Zone → nftables
        </button>
      </div>
    );
  }

  if (section === "rules") {
    return (
      <div className="fw-config">
        <h4>Regole Firewall Stateful Inter-Zona</h4>
        <table className="l2-port-table">
          <thead>
            <tr>
              <th>#</th>
              <th>Da Zona</th>
              <th>A Zona</th>
              <th>Proto/Porta</th>
              <th>Azione</th>
              <th>Pacchetti</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {rules.map((r, idx) => (
              <tr key={r.id}>
                <td>{r.id}</td>
                <td>
                  <select
                    value={r.sourceZone}
                    disabled={applying}
                    onChange={(e) => {
                      const next = [...rules];
                      next[idx] = {
                        ...r,
                        sourceZone: e.target.value as SecurityZone,
                      };
                      setRules(next);
                    }}
                  >
                    {ZONES.map((z) => (
                      <option key={z} value={z}>
                        {z.toUpperCase()}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <select
                    value={r.destZone}
                    disabled={applying}
                    onChange={(e) => {
                      const next = [...rules];
                      next[idx] = {
                        ...r,
                        destZone: e.target.value as SecurityZone,
                      };
                      setRules(next);
                    }}
                  >
                    {ZONES.map((z) => (
                      <option key={z} value={z}>
                        {z.toUpperCase()}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <select
                    value={r.protocol}
                    disabled={applying}
                    onChange={(e) => {
                      const next = [...rules];
                      next[idx] = { ...r, protocol: e.target.value };
                      setRules(next);
                    }}
                  >
                    <option value="any">ANY</option>
                    <option value="tcp">TCP</option>
                    <option value="udp">UDP</option>
                    <option value="icmp">ICMP</option>
                  </select>
                  {(r.protocol === "tcp" || r.protocol === "udp") && (
                    <input
                      type="number"
                      style={{ width: 72, marginLeft: 6 }}
                      value={r.dport ?? ""}
                      placeholder="port"
                      disabled={applying}
                      onChange={(e) => {
                        const next = [...rules];
                        next[idx] = {
                          ...r,
                          dport: e.target.value
                            ? Number(e.target.value)
                            : null,
                        };
                        setRules(next);
                      }}
                    />
                  )}
                </td>
                <td>
                  <select
                    value={r.action}
                    disabled={applying}
                    onChange={(e) => {
                      const next = [...rules];
                      next[idx] = {
                        ...r,
                        action: e.target.value as FwAction,
                      };
                      setRules(next);
                    }}
                  >
                    <option value="accept">ACCEPT</option>
                    <option value="drop">DROP</option>
                    <option value="reject">REJECT</option>
                  </select>
                </td>
                <td>{fmtCount(r.packets)}</td>
                <td>
                  <button
                    type="button"
                    disabled={applying}
                    onClick={() =>
                      setRules((prev) => prev.filter((_, i) => i !== idx))
                    }
                  >
                    ×
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="form-row">
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              setRules((prev) => [
                ...prev,
                {
                  id: (prev.length ? prev[prev.length - 1].id : 0) + 1,
                  sourceZone: "wan",
                  destZone: "dmz",
                  protocol: "tcp",
                  dport: 443,
                  action: "accept",
                },
              ])
            }
          >
            + Aggiungi Regola
          </button>
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              void onApply({
                type: "apply_perimeter_firewall_rules",
                rules,
              })
            }
          >
            Applica Regole
          </button>
          <button type="button" disabled={applying} onClick={() => void onRefresh()}>
            Aggiorna Contatori
          </button>
        </div>
      </div>
    );
  }

  if (section === "nat") {
    return (
      <div className="fw-config">
        <h4>NAT / Port Forwarding</h4>
        <table className="l2-port-table">
          <thead>
            <tr>
              <th>#</th>
              <th>Kind</th>
              <th>WAN if</th>
              <th>Proto/Port</th>
              <th>To</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {natRules.map((n, idx) => (
              <tr key={n.id}>
                <td>{n.id}</td>
                <td>{n.kind}</td>
                <td>
                  <code>{n.wanInterface ?? "—"}</code>
                </td>
                <td>
                  {n.kind === "dnat"
                    ? `${n.protocol ?? "tcp"} ${n.wanPort ?? ""}`
                    : "—"}
                </td>
                <td>
                  {n.kind === "dnat"
                    ? `${n.toAddress}:${n.toPort ?? n.wanPort}`
                    : "masquerade"}
                </td>
                <td>
                  <button
                    type="button"
                    onClick={() =>
                      setNatRules((prev) => prev.filter((_, i) => i !== idx))
                    }
                  >
                    ×
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="form-row">
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              setNatRules((prev) => [
                ...prev,
                {
                  id: (prev.length ? prev[prev.length - 1].id : 0) + 1,
                  kind: "masquerade",
                  wanInterface: ifaces[0] ?? "eth0",
                },
              ])
            }
          >
            + Masquerade WAN
          </button>
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              setNatRules((prev) => [
                ...prev,
                {
                  id: (prev.length ? prev[prev.length - 1].id : 0) + 1,
                  kind: "dnat",
                  wanInterface: ifaces[0] ?? "eth0",
                  protocol: "tcp",
                  wanPort: 443,
                  toAddress: "172.16.1.10",
                  toPort: 443,
                  comment: "WAN:443 → DMZ",
                },
              ])
            }
          >
            + Port Forward 443→DMZ
          </button>
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              void onApply({
                type: "apply_perimeter_nat_rules",
                natRules,
              })
            }
          >
            Applica NAT
          </button>
        </div>
      </div>
    );
  }

  if (section === "ipsec") {
    return (
      <div className="fw-config">
        <h4>VPN IPSec Site-to-Site IKEv2</h4>
        <div className="fw-grid">
          <label>
            Nome tunnel
            <input
              value={tunnel.name}
              disabled={applying}
              onChange={(e) => setTunnel({ ...tunnel, name: e.target.value })}
            />
          </label>
          <label>
            Local Endpoint
            <input
              value={tunnel.localEndpoint}
              disabled={applying}
              onChange={(e) =>
                setTunnel({ ...tunnel, localEndpoint: e.target.value })
              }
            />
          </label>
          <label>
            Remote Endpoint
            <input
              value={tunnel.remoteEndpoint}
              disabled={applying}
              onChange={(e) =>
                setTunnel({ ...tunnel, remoteEndpoint: e.target.value })
              }
            />
          </label>
          <label>
            Pre-Shared Key
            <input
              type="password"
              value={tunnel.preSharedKey ?? ""}
              disabled={applying}
              onChange={(e) =>
                setTunnel({ ...tunnel, preSharedKey: e.target.value })
              }
            />
          </label>
          <label>
            Local Subnet
            <input
              value={tunnel.localSubnet}
              disabled={applying}
              onChange={(e) =>
                setTunnel({ ...tunnel, localSubnet: e.target.value })
              }
            />
          </label>
          <label>
            Remote Subnet
            <input
              value={tunnel.remoteSubnet}
              disabled={applying}
              onChange={(e) =>
                setTunnel({ ...tunnel, remoteSubnet: e.target.value })
              }
            />
          </label>
        </div>
        <p className="muted">
          Cifratura: AES-256-GCM / SHA-256 · IKEv2 (`swanctl`)
        </p>
        <button
          type="button"
          disabled={applying}
          onClick={() =>
            void onApply({
              type: "configure_ipsec_ikev2",
              tunnels: [tunnel],
            })
          }
        >
          Applica Tunnel IPSec
        </button>
        <h5>Stato SA</h5>
        <ul>
          {sas.length === 0 && <li className="muted">Nessuna SA attiva</li>}
          {sas.map((s) => (
            <li key={s.name}>
              <code>{s.name}</code> —{" "}
              <strong className={s.state === "ESTABLISHED" ? "ok-text" : ""}>
                {s.state}
              </strong>
              {s.localHost ? ` · local ${s.localHost}` : ""}
              {s.remoteHost ? ` · remote ${s.remoteHost}` : ""}
            </li>
          ))}
        </ul>
      </div>
    );
  }

  // suricata
  return (
    <div className="fw-config">
      <h4>Suricata IDS/IPS Alert Feed</h4>
      <div className="form-row">
        <label>
          Modalità
          <select
            value={suricataMode}
            disabled={applying}
            onChange={(e) => setSuricataMode(e.target.value as SuricataMode)}
          >
            <option value="ids">IDS (alert)</option>
            <option value="ips">IPS (nfqueue drop)</option>
          </select>
        </label>
        <label>
          Interfaccia
          <select
            value={suricataIface}
            disabled={applying}
            onChange={(e) => setSuricataIface(e.target.value)}
          >
            {ifaces.map((i) => (
              <option key={i} value={i}>
                {i}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          disabled={applying}
          onClick={() =>
            void onApply({
              type: "configure_suricata",
              mode: suricataMode,
              interface: suricataIface,
              enabled: true,
            })
          }
        >
          Avvia Suricata
        </button>
        <button type="button" disabled={applying} onClick={() => void onRefresh()}>
          Aggiorna Feed
        </button>
      </div>
      <p className="muted">
        Ruleset Emerging Threats Open · log JSON{" "}
        <code>/var/log/suricata/eve.json</code>
      </p>
      <div className="suricata-feed">
        {alerts.length === 0 && (
          <p className="muted">Nessun alert recente</p>
        )}
        {alerts.map((a, i) => (
          <div key={`${a.timestamp}-${i}`} className={`alert-row sev-${a.severity}`}>
            <span className="alert-sev">sev{a.severity}</span>
            <span className="alert-sig">{a.signature}</span>
            <span className="muted">
              {a.srcIp} → {a.destIp} · {a.proto} · {a.timestamp}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

export type { FwNav };

export function FirewallSecurityNav({
  nav,
  setNav,
}: {
  nav: string;
  setNav: (k: FwNav) => void;
}) {
  const items: { key: FwNav; label: string }[] = useMemo(
    () => [
      { key: "zones", label: "Zone Interfacce" },
      { key: "rules", label: "Regole Stateful" },
      { key: "nat", label: "NAT / Port Fwd" },
      { key: "ipsec", label: "VPN IPSec IKEv2" },
      { key: "suricata", label: "Suricata IDS/IPS" },
    ],
    [],
  );
  return (
    <>
      <div className="config-nav-title">SICUREZZA</div>
      {items.map((it) => (
        <button
          key={it.key}
          type="button"
          className={nav === `fw:${it.key}` ? "active" : ""}
          onClick={() => setNav(it.key)}
        >
          {it.label}
        </button>
      ))}
    </>
  );
}
