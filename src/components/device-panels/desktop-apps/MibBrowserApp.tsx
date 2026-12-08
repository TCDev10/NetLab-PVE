import { useMemo, useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

interface MibNode {
  id: string;
  label: string;
  oid: string;
  children?: MibNode[];
}

const DEFAULT_TREE: MibNode[] = [
  {
    id: "mib-2",
    label: "iso.org.dod.internet.mgmt.mib-2",
    oid: ".1.3.6.1.2.1",
    children: [
      {
        id: "system",
        label: "system",
        oid: ".1.3.6.1.2.1.1",
        children: [
          { id: "sysDescr", label: "sysDescr", oid: ".1.3.6.1.2.1.1.1.0" },
          { id: "sysUpTime", label: "sysUpTime", oid: ".1.3.6.1.2.1.1.3.0" },
          { id: "sysContact", label: "sysContact", oid: ".1.3.6.1.2.1.1.4.0" },
          { id: "sysName", label: "sysName", oid: ".1.3.6.1.2.1.1.5.0" },
        ],
      },
      {
        id: "interfaces",
        label: "interfaces (ifTable)",
        oid: ".1.3.6.1.2.1.2",
        children: [
          { id: "ifNumber", label: "ifNumber", oid: ".1.3.6.1.2.1.2.1.0" },
          { id: "ifTable", label: "ifTable", oid: ".1.3.6.1.2.1.2.2" },
        ],
      },
      {
        id: "ip",
        label: "ip (ipRouteTable)",
        oid: ".1.3.6.1.2.1.4",
        children: [
          { id: "ipForwarding", label: "ipForwarding", oid: ".1.3.6.1.2.1.4.1.0" },
          { id: "ipRouteTable", label: "ipRouteTable", oid: ".1.3.6.1.2.1.4.21" },
        ],
      },
    ],
  },
];

function Tree({
  nodes,
  depth,
  selected,
  onSelect,
}: {
  nodes: MibNode[];
  depth: number;
  selected: string;
  onSelect: (n: MibNode) => void;
}) {
  return (
    <ul className="mib-tree" style={{ paddingLeft: depth ? 14 : 0 }}>
      {nodes.map((n) => (
        <li key={n.id}>
          <button
            type="button"
            className={selected === n.oid ? "active" : ""}
            onClick={() => onSelect(n)}
          >
            {n.label} <span className="muted">({n.oid})</span>
          </button>
          {n.children && n.children.length > 0 && (
            <Tree
              nodes={n.children}
              depth={depth + 1}
              selected={selected}
              onSelect={onSelect}
            />
          )}
        </li>
      ))}
    </ul>
  );
}

export function MibBrowserApp({ node }: DesktopAppProps) {
  const [target, setTarget] = useState("192.168.10.1");
  const [community, setCommunity] = useState("public");
  const [version, setVersion] = useState("v2c");
  const [oid, setOid] = useState(".1.3.6.1.2.1.1.1.0");
  const [op, setOp] = useState("get");
  const [setValue, setSetValue] = useState("");
  const [result, setResult] = useState("");
  const [busy, setBusy] = useState(false);
  const tree = useMemo(() => DEFAULT_TREE, []);

  const execute = async () => {
    setBusy(true);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "snmp_query",
          target,
          community,
          version,
          oid,
          operation: op,
          setValue: setValue || null,
          setType: "s",
        },
      });
      if (isGuestActionResult(raw)) {
        setResult(raw.stdout || raw.message);
      }
    } catch (e) {
      setResult(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mib-browser">
      <h3>MIB Browser (SNMP)</h3>
      <div className="mib-layout">
        <aside>
          <div className="config-nav-title">Albero MIB-2</div>
          <Tree
            nodes={tree}
            depth={0}
            selected={oid}
            onSelect={(n) => setOid(n.oid)}
          />
        </aside>
        <section>
          <label>
            Target IP
            <input value={target} disabled={busy} onChange={(e) => setTarget(e.target.value)} />
          </label>
          <label>
            Community
            <input value={community} disabled={busy} onChange={(e) => setCommunity(e.target.value)} />
          </label>
          <label>
            Versione
            <select value={version} disabled={busy} onChange={(e) => setVersion(e.target.value)}>
              <option value="v1">v1</option>
              <option value="v2c">v2c</option>
              <option value="v3">v3</option>
            </select>
          </label>
          <label>
            OID
            <input value={oid} disabled={busy} onChange={(e) => setOid(e.target.value)} />
          </label>
          <label>
            Operazione
            <select value={op} disabled={busy} onChange={(e) => setOp(e.target.value)}>
              <option value="get">Get</option>
              <option value="get_next">Get Next</option>
              <option value="walk">Walk</option>
              <option value="set">Set</option>
            </select>
          </label>
          {op === "set" && (
            <label>
              Valore SET
              <input value={setValue} disabled={busy} onChange={(e) => setSetValue(e.target.value)} />
            </label>
          )}
          <button
            type="button"
            className="btn primary"
            disabled={busy}
            onClick={() => void execute()}
          >
            Esegui
          </button>
          <pre className="svc-log mib-result">{result || "Risultato SNMP…"}</pre>
        </section>
      </div>
    </div>
  );
}
