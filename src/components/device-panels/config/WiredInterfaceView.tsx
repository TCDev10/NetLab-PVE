import { useEffect, useState } from "react";

import type { GuestActionResult, ParsedIface } from "../../../types/guest";
import type { NodeType } from "../../../types";
import { isCidr, isVlanId } from "./validation";

interface Props {
  ifaceName: string;
  nodeType: NodeType;
  live: ParsedIface | null;
  applying: boolean;
  knownVlans: number[];
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
}

type IpMode = "static" | "dhcp";
type Ip6Mode = "static" | "slaac" | "dhcpv6";
type SwitchMode = "access" | "trunk";

export function WiredInterfaceView({
  ifaceName,
  nodeType,
  live,
  applying,
  knownVlans,
  onApply,
}: Props) {
  const isSwitch = nodeType === "switch";
  const [up, setUp] = useState(true);
  const [mac, setMac] = useState("");
  const [ipMode, setIpMode] = useState<IpMode>("static");
  const [ipv4, setIpv4] = useState("");
  const [ip6Mode, setIp6Mode] = useState<Ip6Mode>("slaac");
  const [ipv6, setIpv6] = useState("");
  const [swMode, setSwMode] = useState<SwitchMode>("access");
  const [accessVlan, setAccessVlan] = useState("1");
  const [trunkVlans, setTrunkVlans] = useState<number[]>([1]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setUp(live?.up ?? true);
    setMac(live?.mac ?? "");
    setIpv4(live?.ipv4[0] ?? "");
    setIpv6(live?.ipv6[0] ?? "");
    setIpMode(live?.ipv4.length ? "static" : "dhcp");
  }, [live, ifaceName]);

  const apply = async () => {
    setError(null);
    await onApply({
      type: "set_interface_state",
      interface: ifaceName,
      up,
    });

    if (!isSwitch) {
      if (ipMode === "dhcp") {
        await onApply({ type: "configure_ipv4_dhcp", interface: ifaceName });
      } else {
        if (!isCidr(ipv4.trim())) {
          setError("IPv4 deve essere in formato CIDR (es. 192.168.1.10/24)");
          return;
        }
        await onApply({
          type: "configure_ipv4_static",
          interface: ifaceName,
          addressCidr: ipv4.trim(),
        });
      }

      if (ip6Mode === "slaac") {
        await onApply({ type: "configure_ipv6_slaac", interface: ifaceName });
      } else if (ip6Mode === "static") {
        if (!isCidr(ipv6.trim())) {
          setError("IPv6 deve essere in formato CIDR");
          return;
        }
        await onApply({
          type: "configure_ipv6_static",
          interface: ifaceName,
          addressCidr: ipv6.trim(),
        });
      } else {
        // DHCPv6: best-effort via SLAAC enable + note (guest has no dedicated action yet)
        await onApply({ type: "configure_ipv6_slaac", interface: ifaceName });
      }
    }

    if (isSwitch) {
      const vlan = Number(accessVlan);
      if (!isVlanId(vlan)) {
        setError("VLAN ID non valido (1–4094)");
        return;
      }
      const allowed =
        swMode === "trunk"
          ? trunkVlans.filter((v) => isVlanId(v))
          : [];
      if (swMode === "trunk" && allowed.length === 0) {
        setError("Seleziona almeno una VLAN sul trunk");
        return;
      }
      await onApply({
        type: "configure_switchport",
        bridge: "br0",
        interface: ifaceName,
        mode: swMode,
        vlanId: vlan,
        allowedVlans: allowed,
      });
    }
  };

  const toggleTrunkVlan = (id: number) => {
    setTrunkVlans((prev) =>
      prev.includes(id) ? prev.filter((v) => v !== id) : [...prev, id].sort((a, b) => a - b),
    );
  };

  return (
    <div className="config-view">
      <h3>
        Interfaccia: {ifaceName}
        {isSwitch ? " (Switchport)" : ""}
      </h3>
      <label className="config-check">
        <input type="checkbox" checked={up} onChange={(e) => setUp(e.target.checked)} />
        Stato Porta: Attiva (UP)
      </label>
      <label className="config-field">
        <span>Indirizzo MAC</span>
        <input value={mac} readOnly className="readonly" />
      </label>

      {!isSwitch && (
        <>
          <label className="config-field">
            <span>IPv4</span>
            <select value={ipMode} onChange={(e) => setIpMode(e.target.value as IpMode)}>
              <option value="static">Static</option>
              <option value="dhcp">DHCP</option>
            </select>
          </label>
          {ipMode === "static" && (
            <label className="config-field">
              <span>Indirizzo CIDR</span>
              <input
                value={ipv4}
                onChange={(e) => setIpv4(e.target.value)}
                placeholder="192.168.10.2/24"
              />
            </label>
          )}
          <label className="config-field">
            <span>IPv6</span>
            <select value={ip6Mode} onChange={(e) => setIp6Mode(e.target.value as Ip6Mode)}>
              <option value="static">Static</option>
              <option value="slaac">SLAAC</option>
              <option value="dhcpv6">DHCPv6</option>
            </select>
          </label>
          {ip6Mode === "static" && (
            <label className="config-field">
              <span>Indirizzo IPv6 CIDR</span>
              <input
                value={ipv6}
                onChange={(e) => setIpv6(e.target.value)}
                placeholder="2001:db8::1/64"
              />
            </label>
          )}
        </>
      )}

      {isSwitch && (
        <>
          <label className="config-field">
            <span>Modalità</span>
            <select value={swMode} onChange={(e) => setSwMode(e.target.value as SwitchMode)}>
              <option value="access">Access</option>
              <option value="trunk">Trunk</option>
            </select>
          </label>
          <label className="config-field">
            <span>{swMode === "access" ? "VLAN" : "Native VLAN"}</span>
            <input value={accessVlan} onChange={(e) => setAccessVlan(e.target.value)} />
          </label>
          {swMode === "trunk" && (
            <div className="config-vlan-pills">
              <span>VLAN consentite:</span>
              {(knownVlans.length ? knownVlans : [1, 10, 20, 30]).map((id) => (
                <label key={id} className="config-check inline">
                  <input
                    type="checkbox"
                    checked={trunkVlans.includes(id)}
                    onChange={() => toggleTrunkVlan(id)}
                  />
                  {id}
                </label>
              ))}
            </div>
          )}
        </>
      )}

      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void apply()}>
          Applica
        </button>
      </div>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
