import { useState } from "react";

import type { GuestActionResult, ParsedRoute } from "../../../types/guest";
import { isAsn, isCidr, isIp } from "./validation";

interface Props {
  applying: boolean;
  routes: ParsedRoute[];
  onApply: (action: Record<string, unknown>) => Promise<GuestActionResult | null>;
}

type DynProto = "rip" | "ospf" | "bgp";

export function RoutingConfigView({ applying, routes, onApply }: Props) {
  const [network, setNetwork] = useState("");
  const [maskOrPrefix, setMaskOrPrefix] = useState("24");
  const [nextHop, setNextHop] = useState("");
  const [proto, setProto] = useState<DynProto>("ospf");
  const [announceNet, setAnnounceNet] = useState("");
  const [areaId, setAreaId] = useState("0.0.0.0");
  const [asn, setAsn] = useState("65001");
  const [neighbor, setNeighbor] = useState("");
  const [remoteAs, setRemoteAs] = useState("65002");
  const [error, setError] = useState<string | null>(null);

  const toCidr = (): string | null => {
    const n = network.trim();
    if (isCidr(n)) return n;
    const prefix = Number(maskOrPrefix.trim());
    if (isIp(n) && Number.isInteger(prefix) && prefix >= 0 && prefix <= 32) {
      return `${n}/${prefix}`;
    }
    // dotted mask → prefix
    if (isIpv4Mask(maskOrPrefix.trim()) && isIp(n)) {
      const p = maskToPrefix(maskOrPrefix.trim());
      if (p !== null) return `${n}/${p}`;
    }
    return null;
  };

  const addStatic = async () => {
    setError(null);
    const cidr = toCidr();
    if (!cidr) {
      setError("Network/Mask non validi (usa CIDR o prefisso 0–32)");
      return;
    }
    if (!isIp(nextHop.trim())) {
      setError("Next Hop non valido");
      return;
    }
    await onApply({
      type: "frr_static_routes",
      routes: [{ network: cidr, nextHop: nextHop.trim() }],
    });
    // also kernel route for hosts without FRR
    await onApply({
      type: "add_static_route",
      destinationCidr: cidr,
      gateway: nextHop.trim(),
    });
  };

  const removeStatic = async (dst: string, gateway?: string) => {
    setError(null);
    await onApply({
      type: "delete_static_route",
      destinationCidr: dst === "default" ? "0.0.0.0/0" : dst,
      gateway: gateway ?? null,
    });
  };

  const applyDynamic = async () => {
    setError(null);
    const net = announceNet.trim();
    if (!isCidr(net) && !(isIp(net) && net.includes("."))) {
      // allow network without prefix by appending /24
      if (!isIp(net)) {
        setError("Rete annunciata non valida (CIDR)");
        return;
      }
    }
    const networkCidr = isCidr(net) ? net : `${net}/24`;

    if (proto === "rip") {
      await onApply({
        type: "frr_rip",
        networks: [networkCidr],
        version: 2,
      });
      return;
    }
    if (proto === "ospf") {
      if (!areaId.trim()) {
        setError("Area ID OSPF obbligatorio");
        return;
      }
      await onApply({
        type: "frr_ospf",
        networks: [{ network: networkCidr, area: areaId.trim() }],
        passiveInterfaces: [],
      });
      return;
    }
    const localAs = Number(asn);
    const remAs = Number(remoteAs);
    if (!isAsn(localAs) || !isAsn(remAs)) {
      setError("ASN non valido");
      return;
    }
    if (!isIp(neighbor.trim())) {
      setError("Neighbor BGP non valido");
      return;
    }
    await onApply({
      type: "frr_bgp",
      localAs,
      neighbors: [{ address: neighbor.trim(), remoteAs: remAs }],
      networks: [networkCidr],
      redistributeConnected: false,
    });
  };

  return (
    <div className="config-view">
      <h3>Routing — Static</h3>
      <div className="config-row">
        <label className="config-field">
          <span>Network</span>
          <input value={network} onChange={(e) => setNetwork(e.target.value)} placeholder="10.0.0.0" />
        </label>
        <label className="config-field">
          <span>Mask / Prefix</span>
          <input
            value={maskOrPrefix}
            onChange={(e) => setMaskOrPrefix(e.target.value)}
            placeholder="24 o 255.255.255.0"
          />
        </label>
        <label className="config-field">
          <span>Next Hop</span>
          <input value={nextHop} onChange={(e) => setNextHop(e.target.value)} placeholder="192.168.1.1" />
        </label>
      </div>
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void addStatic()}>
          Applica rotta statica
        </button>
      </div>

      <table className="config-table">
        <thead>
          <tr>
            <th>Destinazione</th>
            <th>Gateway</th>
            <th>Dev</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {routes.length === 0 && (
            <tr>
              <td colSpan={4} className="muted">
                Nessuna rotta dal kernel
              </td>
            </tr>
          )}
          {routes.map((r, i) => (
            <tr key={`${r.dst}-${r.gateway ?? ""}-${i}`}>
              <td>{r.dst}</td>
              <td>{r.gateway ?? "—"}</td>
              <td>{r.dev ?? "—"}</td>
              <td>
                <button
                  type="button"
                  className="btn"
                  disabled={applying}
                  onClick={() => void removeStatic(r.dst, r.gateway)}
                >
                  Rimuovi
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>

      <h3>Routing — Dynamic (RIP / OSPF / BGP)</h3>
      <label className="config-field">
        <span>Protocollo</span>
        <select value={proto} onChange={(e) => setProto(e.target.value as DynProto)}>
          <option value="rip">RIP</option>
          <option value="ospf">OSPF</option>
          <option value="bgp">BGP</option>
        </select>
      </label>
      <label className="config-field">
        <span>Rete annunciata (CIDR)</span>
        <input
          value={announceNet}
          onChange={(e) => setAnnounceNet(e.target.value)}
          placeholder="10.0.0.0/24"
        />
      </label>
      {proto === "ospf" && (
        <label className="config-field">
          <span>Area ID OSPF</span>
          <input value={areaId} onChange={(e) => setAreaId(e.target.value)} />
        </label>
      )}
      {proto === "bgp" && (
        <>
          <label className="config-field">
            <span>ASN locale</span>
            <input value={asn} onChange={(e) => setAsn(e.target.value)} />
          </label>
          <label className="config-field">
            <span>Neighbor</span>
            <input value={neighbor} onChange={(e) => setNeighbor(e.target.value)} />
          </label>
          <label className="config-field">
            <span>Remote ASN</span>
            <input value={remoteAs} onChange={(e) => setRemoteAs(e.target.value)} />
          </label>
        </>
      )}
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={applying} onClick={() => void applyDynamic()}>
          Applica routing dinamico
        </button>
      </div>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}

function isIpv4Mask(mask: string): boolean {
  const parts = mask.split(".").map(Number);
  if (parts.length !== 4 || parts.some((p) => !Number.isInteger(p) || p < 0 || p > 255)) {
    return false;
  }
  return true;
}

function maskToPrefix(mask: string): number | null {
  const parts = mask.split(".").map(Number);
  let bits = 0;
  let seenZero = false;
  for (const p of parts) {
    for (let i = 7; i >= 0; i--) {
      const bit = (p >> i) & 1;
      if (bit === 1) {
        if (seenZero) return null;
        bits++;
      } else {
        seenZero = true;
      }
    }
  }
  return bits;
}
