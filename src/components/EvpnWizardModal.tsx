import { useMemo, useState } from "react";

import { executeGuestAction } from "../api/tauriClient";
import type { Node } from "../types";
import { useTopologyStore } from "../store/useTopologyStore";

type VniKind = "l2_vni" | "l3_vni";

interface Mapping {
  vlan: number;
  vni: number;
  kind: VniKind;
}

function previewCommands(opts: {
  underlay: "ospf" | "bgp";
  vtep: string;
  asn: number;
  spine: string;
  spineAs: number;
  underlayNet: string;
  mappings: Mapping[];
}): string[] {
  const lines: string[] = ["configure terminal"];
  if (opts.underlay === "ospf") {
    lines.push("router ospf");
    lines.push(` ospf router-id ${opts.vtep.split("/")[0]}`);
    if (opts.underlayNet) {
      lines.push(` network ${opts.underlayNet} area 0.0.0.0`);
    }
    lines.push("exit");
  } else {
    lines.push(`router bgp ${opts.asn}`);
    lines.push(` neighbor ${opts.spine} remote-as ${opts.spineAs}`);
    lines.push(" address-family ipv4 unicast");
    lines.push(`  neighbor ${opts.spine} activate`);
    lines.push(" exit-address-family");
    lines.push("exit");
  }
  lines.push("interface lo");
  lines.push(
    ` ip address ${opts.vtep.includes("/") ? opts.vtep : `${opts.vtep}/32`}`,
  );
  lines.push("exit");
  for (const m of opts.mappings) {
    lines.push(`interface vxlan${m.vni}`);
    lines.push(` vxlan id ${m.vni}`);
    lines.push(` vxlan local-tunnelip ${opts.vtep.split("/")[0]}`);
    lines.push("exit");
  }
  lines.push(`router bgp ${opts.asn}`);
  lines.push(` neighbor ${opts.spine} remote-as ${opts.spineAs}`);
  lines.push(` neighbor ${opts.spine} update-source lo`);
  lines.push(" address-family l2vpn evpn");
  lines.push("  advertise-all-vni");
  lines.push(`  neighbor ${opts.spine} activate`);
  for (const m of opts.mappings) lines.push(`  vni ${m.vni}`);
  lines.push(" exit-address-family");
  lines.push("exit");
  lines.push("end");
  lines.push("! verify: show bgp l2vpn evpn");
  return lines;
}

export function EvpnWizardModal({
  node,
  onClose,
}: {
  node: Node;
  onClose: () => void;
}) {
  const setError = useTopologyStore((s) => s.setError);
  const [step, setStep] = useState(1);
  const [underlay, setUnderlay] = useState<"ospf" | "bgp">("ospf");
  const [vtep, setVtep] = useState("10.255.0.1/32");
  const [asn, setAsn] = useState(65001);
  const [spine, setSpine] = useState("10.255.0.254");
  const [spineAs, setSpineAs] = useState(65001);
  const [underlayNet, setUnderlayNet] = useState("10.0.0.0/24");
  const [mappings, setMappings] = useState<Mapping[]>([
    { vlan: 10, vni: 10010, kind: "l2_vni" },
  ]);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);

  const preview = useMemo(
    () =>
      previewCommands({
        underlay,
        vtep,
        asn,
        spine,
        spineAs,
        underlayNet,
        mappings,
      }),
    [underlay, vtep, asn, spine, spineAs, underlayNet, mappings],
  );

  const apply = async () => {
    setBusy(true);
    setResult(null);
    try {
      const res = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "frr_evpn_wizard",
          vtepLoopback: vtep,
          localAs: asn,
          routerId: vtep.split("/")[0],
          spineNeighbor: spine,
          spineRemoteAs: spineAs,
          underlay,
          underlayNetwork: underlayNet,
          mappings: mappings.map((m) => ({
            vlan: m.vlan,
            vni: m.vni,
            kind: m.kind,
          })),
          bridge: "br-evpn",
        },
      });
      const msg =
        typeof res === "object" && res && "message" in res
          ? String((res as { message: string }).message)
          : "EVPN applicato";
      const cmds =
        typeof res === "object" &&
        res &&
        "equivalentCliCommands" in res &&
        Array.isArray((res as { equivalentCliCommands: string[] }).equivalentCliCommands)
          ? (res as { equivalentCliCommands: string[] }).equivalentCliCommands
          : preview.map((c) => `vtysh -c '${c}'`);
      setResult(`${msg}\n\n${cmds.join("\n")}`);
      setStep(3);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Wizard EVPN fallito");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal modal-pdu"
        role="dialog"
        aria-label="Wizard VXLAN BGP EVPN"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="pdu-header">
          <h3>Wizard VXLAN + BGP EVPN — {node.name}</h3>
          <button type="button" onClick={onClose}>
            Chiudi
          </button>
        </div>

        <div className="evpn-steps">
          <span className={step === 1 ? "active" : ""}>1. Underlay &amp; VTEP</span>
          <span className={step === 2 ? "active" : ""}>2. Mapping VLAN → VNI</span>
          <span className={step === 3 ? "active" : ""}>3. Applica</span>
        </div>

        {step === 1 ? (
          <div className="evpn-step-body">
            <label>
              Underlay
              <select
                value={underlay}
                onChange={(e) => setUnderlay(e.target.value as "ospf" | "bgp")}
              >
                <option value="ospf">OSPF</option>
                <option value="bgp">BGP</option>
              </select>
            </label>
            <label>
              IP Sorgente VTEP (Loopback0)
              <input value={vtep} onChange={(e) => setVtep(e.target.value)} />
            </label>
            <label>
              ASN BGP Locale
              <input
                type="number"
                value={asn}
                onChange={(e) => setAsn(Number(e.target.value))}
              />
            </label>
            <label>
              Neighbor Spine IP
              <input value={spine} onChange={(e) => setSpine(e.target.value)} />
            </label>
            <label>
              Spine ASN
              <input
                type="number"
                value={spineAs}
                onChange={(e) => setSpineAs(Number(e.target.value))}
              />
            </label>
            <label>
              Underlay network
              <input
                value={underlayNet}
                onChange={(e) => setUnderlayNet(e.target.value)}
              />
            </label>
          </div>
        ) : null}

        {step === 2 ? (
          <div className="evpn-step-body">
            <table className="evpn-map-table">
              <thead>
                <tr>
                  <th>VLAN</th>
                  <th>VNI</th>
                  <th>Tipo</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {mappings.map((m, i) => (
                  <tr key={i}>
                    <td>
                      <input
                        type="number"
                        value={m.vlan}
                        onChange={(e) => {
                          const next = [...mappings];
                          next[i] = { ...m, vlan: Number(e.target.value) };
                          setMappings(next);
                        }}
                      />
                    </td>
                    <td>
                      <input
                        type="number"
                        value={m.vni}
                        onChange={(e) => {
                          const next = [...mappings];
                          next[i] = { ...m, vni: Number(e.target.value) };
                          setMappings(next);
                        }}
                      />
                    </td>
                    <td>
                      <select
                        value={m.kind}
                        onChange={(e) => {
                          const next = [...mappings];
                          next[i] = {
                            ...m,
                            kind: e.target.value as VniKind,
                          };
                          setMappings(next);
                        }}
                      >
                        <option value="l2_vni">L2VNI</option>
                        <option value="l3_vni">L3VNI</option>
                      </select>
                    </td>
                    <td>
                      <button
                        type="button"
                        onClick={() =>
                          setMappings(mappings.filter((_, j) => j !== i))
                        }
                      >
                        −
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <button
              type="button"
              onClick={() =>
                setMappings([
                  ...mappings,
                  {
                    vlan: 10 + mappings.length * 10,
                    vni: 10010 + mappings.length * 10,
                    kind: "l2_vni",
                  },
                ])
              }
            >
              + Aggiungi mapping
            </button>
          </div>
        ) : null}

        {step === 3 ? (
          <div className="evpn-step-body">
            <h4>Anteprima comandi FRR (vtysh)</h4>
            <pre className="evpn-preview">{preview.join("\n")}</pre>
            {result ? <pre className="evpn-preview ok">{result}</pre> : null}
          </div>
        ) : null}

        <div className="modal-actions">
          <button type="button" disabled={busy} onClick={onClose}>
            Annulla
          </button>
          {step > 1 ? (
            <button type="button" disabled={busy} onClick={() => setStep(step - 1)}>
              Indietro
            </button>
          ) : null}
          {step < 3 ? (
            <button
              type="button"
              className="primary"
              onClick={() => setStep(step + 1)}
            >
              Avanti
            </button>
          ) : (
            <button
              type="button"
              className="primary"
              disabled={busy}
              onClick={() => void apply()}
            >
              Applica
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
