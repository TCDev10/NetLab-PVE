import { useMemo, useState } from "react";

import type { GuestActionResult, LiveGuestState } from "../../../types/guest";
import type {
  EtherChannelMode,
  PortSecurityViolationAction,
  StpMode,
  StpPortStatus,
} from "../../../types/schemas";

interface Props {
  applying: boolean;
  state: LiveGuestState | null;
  ifaces: string[];
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
}

const PRIORITIES = [0, 4096, 8192, 12288, 16384, 20480, 24576, 28672, 32768, 36864, 40960, 45056, 49152, 53248, 57344, 61440];

export function SwitchingL2View({ applying, state, ifaces, onApply }: Props) {
  const l2 = state?.l2;
  const stp = l2?.stp;
  const [mode, setMode] = useState<StpMode>(stp?.mode ?? "rstp");
  const [priority, setPriority] = useState<number>(stp?.priority ?? 32768);
  const [bondName, setBondName] = useState("bond0");
  const [bondMode, setBondMode] = useState<EtherChannelMode>("802_3ad");
  const [bondMembers, setBondMembers] = useState<string[]>([]);
  const [secIface, setSecIface] = useState(ifaces[0] ?? "eth0");
  const [maxMac, setMaxMac] = useState(1);
  const [sticky, setSticky] = useState(true);
  const [violation, setViolation] =
    useState<PortSecurityViolationAction>("shutdown");

  const ports: StpPortStatus[] = useMemo(() => stp?.ports ?? [], [stp]);

  const toggleMember = (name: string) => {
    setBondMembers((prev) =>
      prev.includes(name) ? prev.filter((x) => x !== name) : [...prev, name],
    );
  };

  return (
    <div className="switching-l2">
      <section className="config-section">
        <h4>Spanning Tree Protocol (RSTP)</h4>
        <div className="form-row">
          <label>
            Modalità STP
            <select
              value={mode}
              disabled={applying}
              onChange={(e) => setMode(e.target.value as StpMode)}
            >
              <option value="off">Off</option>
              <option value="stp">STP (802.1D)</option>
              <option value="rstp">RSTP (802.1w)</option>
            </select>
          </label>
          <label>
            Bridge Priority
            <select
              value={priority}
              disabled={applying}
              onChange={(e) => setPriority(Number(e.target.value))}
            >
              {PRIORITIES.map((p) => (
                <option key={p} value={p}>
                  {p}
                  {p === 4096 ? " (tipico Root)" : p === 32768 ? " (default)" : ""}
                </option>
              ))}
            </select>
          </label>
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              void onApply({
                type: "configure_stp",
                bridge: "br0",
                mode,
                priority,
              })
            }
          >
            Applica STP
          </button>
        </div>
        {stp && (
          <p className="muted">
            Bridge ID <code>{stp.bridgeId}</code>
            {" · "}
            Root <code>{stp.rootId}</code>
            {stp.isRoot ? " · questo switch è Root Bridge" : ""}
          </p>
        )}
        <table className="l2-port-table">
          <thead>
            <tr>
              <th>Porta</th>
              <th>Ruolo</th>
              <th>Stato</th>
              <th>Port-Security</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {ports.length === 0 && (
              <tr>
                <td colSpan={5} className="muted">
                  Nessuna porta bridge — applica STP o collega porte a br0
                </td>
              </tr>
            )}
            {ports.map((p) => (
              <tr key={p.interface}>
                <td>
                  <code>{p.interface}</code>
                </td>
                <td>{p.role}</td>
                <td>
                  <span className={`stp-pill ${p.state}`}>{p.state}</span>
                </td>
                <td>
                  {p.portSecurityEnabled
                    ? `OK (${p.secureMacCount ?? 0}/${p.maxMac ?? 1} MAC)`
                    : "Disattivata"}
                </td>
                <td>
                  {p.state === "err_disabled" && (
                    <button
                      type="button"
                      disabled={applying}
                      onClick={() =>
                        void onApply({
                          type: "err_disabled_recovery",
                          interface: p.interface,
                        })
                      }
                    >
                      Riattiva Porta
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      <section className="config-section">
        <h4>EtherChannel (Port-Channel)</h4>
        <div className="form-row">
          <label>
            Bond
            <input
              value={bondName}
              disabled={applying}
              onChange={(e) => setBondName(e.target.value)}
            />
          </label>
          <label>
            Mode
            <select
              value={bondMode}
              disabled={applying}
              onChange={(e) => setBondMode(e.target.value as EtherChannelMode)}
            >
              <option value="802_3ad">LACP 802.3ad</option>
              <option value="balance_rr">Static (balance-rr)</option>
            </select>
          </label>
        </div>
        <div className="module-palette">
          {ifaces.map((name) => (
            <button
              key={name}
              type="button"
              className={`module-chip ${bondMembers.includes(name) ? "active" : ""}`}
              disabled={applying}
              onClick={() => toggleMember(name)}
            >
              {name}
            </button>
          ))}
        </div>
        <button
          type="button"
          disabled={applying || bondMembers.length < 2}
          onClick={() =>
            void onApply({
              type: "configure_etherchannel",
              bond: bondName,
              mode: bondMode,
              members: bondMembers.map((interfaceName) => ({
                interface: interfaceName,
                // Homogeneous defaults for lab; guest validates speed/medium.
                speedMbps: 1000,
                medium: "copper",
              })),
            })
          }
        >
          Crea Port-Channel ({bondMembers.length} membri)
        </button>
        {(l2?.etherchannels?.length ?? 0) > 0 && (
          <ul>
            {l2!.etherchannels!.map((g) => (
              <li key={g.bond}>
                <code>{g.bond}</code> · {g.mode} ·{" "}
                {g.members.map((m) => m.interface).join("+")}
                {g.aggregatedSpeedMbps
                  ? ` · ${g.aggregatedSpeedMbps} Mbps aggregati`
                  : ""}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="config-section">
        <h4>Port Security</h4>
        <div className="form-row">
          <label>
            Porta
            <select
              value={secIface}
              disabled={applying}
              onChange={(e) => setSecIface(e.target.value)}
            >
              {ifaces.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </label>
          <label>
            Max MAC
            <input
              type="number"
              min={1}
              max={64}
              value={maxMac}
              disabled={applying}
              onChange={(e) => setMaxMac(Number(e.target.value))}
            />
          </label>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={sticky}
              disabled={applying}
              onChange={(e) => setSticky(e.target.checked)}
            />
            Sticky MAC
          </label>
          <label>
            Violation
            <select
              value={violation}
              disabled={applying}
              onChange={(e) =>
                setViolation(e.target.value as PortSecurityViolationAction)
              }
            >
              <option value="shutdown">shutdown (err-disabled)</option>
              <option value="restrict">restrict</option>
              <option value="protect">protect</option>
            </select>
          </label>
          <button
            type="button"
            disabled={applying}
            onClick={() =>
              void onApply({
                type: "configure_port_security",
                interface: secIface,
                enabled: true,
                maxMac,
                sticky,
                violationAction: violation,
                stickyMacs: [],
              })
            }
          >
            Applica Port Security
          </button>
        </div>
      </section>

      <section className="config-section">
        <h4>LLDP / CDP</h4>
        <button
          type="button"
          disabled={applying}
          onClick={() => void onApply({ type: "ensure_lldpd" })}
        >
          Avvia lldpd (-c)
        </button>
        <p className="muted">
          I vicini rilevati compaiono in Inspect → LLDP Neighbors (`GET /tables`).
        </p>
      </section>
    </div>
  );
}
