import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

interface PoolRow {
  name: string;
  interface: string;
  gateway: string;
  dns: string;
  start: string;
  end: string;
  netmask: string;
  maxUsers: string;
  ipv6Prefix: string;
}

const emptyPool = (): PoolRow => ({
  name: "LAN",
  interface: "eth0",
  gateway: "192.168.10.1",
  dns: "192.168.10.1",
  start: "192.168.10.100",
  end: "192.168.10.200",
  netmask: "255.255.255.0",
  maxUsers: "100",
  ipv6Prefix: "2001:db8:10::/64",
});

export function DhcpServicePanel(props: ServicePanelProps) {
  const [pools, setPools] = useState<PoolRow[]>([emptyPool()]);
  const [domain, setDomain] = useState("lab.locale");

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "dhcp",
        domain,
        authoritative: true,
        pools: pools.map((p) => ({
          interface: p.interface,
          start: p.start,
          end: p.end,
          netmask: p.netmask,
          gateway: p.gateway,
          dns: p.dns.split(/[,\s]+/).filter(Boolean),
          leaseTime: "12h",
          ipv6Prefix: p.ipv6Prefix.trim() || null,
        })),
      });
      props.onInfo(`DHCP configurato (${pools.length} pool)`);
      await props.onStatusesChanged();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const toggle = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      if (!props.running) await apply();
      const result = await startStopService(props.nodeId, "dhcp", !props.running);
      props.onInfo(result.message);
      await props.onStatusesChanged();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  return (
    <div className="svc-panel">
      <h3>DHCP / DHCPv6 (dnsmasq)</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <label className="config-field">
        <span>Domain</span>
        <input value={domain} onChange={(e) => setDomain(e.target.value)} />
      </label>
      {pools.map((p, idx) => (
        <fieldset key={idx} className="desktop-fieldset">
          <legend>Pool: {p.name || `#${idx + 1}`}</legend>
          <div className="config-row">
            <label className="config-field">
              <span>Nome Pool</span>
              <input
                value={p.name}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) => (i === idx ? { ...r, name: e.target.value } : r)),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>Interface</span>
              <input
                value={p.interface}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, interface: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>Gateway</span>
              <input
                value={p.gateway}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, gateway: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>DNS</span>
              <input
                value={p.dns}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) => (i === idx ? { ...r, dns: e.target.value } : r)),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>IP Iniziale</span>
              <input
                value={p.start}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, start: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>IP Finale</span>
              <input
                value={p.end}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) => (i === idx ? { ...r, end: e.target.value } : r)),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>Subnet Mask</span>
              <input
                value={p.netmask}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, netmask: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>Max Utenti</span>
              <input
                value={p.maxUsers}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, maxUsers: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
            <label className="config-field">
              <span>Prefisso IPv6</span>
              <input
                value={p.ipv6Prefix}
                onChange={(e) =>
                  setPools((rows) =>
                    rows.map((r, i) =>
                      i === idx ? { ...r, ipv6Prefix: e.target.value } : r,
                    ),
                  )
                }
              />
            </label>
          </div>
          <button
            type="button"
            className="btn"
            onClick={() => setPools((rows) => rows.filter((_, i) => i !== idx))}
            disabled={pools.length <= 1}
          >
            Elimina pool
          </button>
        </fieldset>
      ))}
      <div className="config-actions">
        <button
          type="button"
          className="btn"
          onClick={() => setPools((rows) => [...rows, emptyPool()])}
        >
          + Pool
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva config
        </button>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
