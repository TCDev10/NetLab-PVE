import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

interface DnsRow {
  name: string;
  recordType: "a" | "aaaa" | "cname" | "mx" | "srv";
  value: string;
}

export function DnsServicePanel(props: ServicePanelProps) {
  const [doh, setDoh] = useState(true);
  const [dot, setDot] = useState(false);
  const [dnssec, setDnssec] = useState(true);
  const [zone, setZone] = useState("lab.locale");
  const [records, setRecords] = useState<DnsRow[]>([
    { name: "lab.locale", recordType: "a", value: "192.168.10.10" },
    { name: "www.lab.locale", recordType: "cname", value: "lab.locale" },
  ]);
  const [draft, setDraft] = useState<DnsRow>({
    name: "",
    recordType: "a",
    value: "",
  });

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "dns",
        listenAddress: "0.0.0.0",
        forwarders: ["1.1.1.1", "8.8.8.8"],
        localZone: zone,
        records: records.map((r) => ({
          name: r.name,
          recordType: r.recordType,
          value: r.value,
        })),
        dnssec,
        enableDot: dot,
        enableDoh: doh,
        dohPort: 8443,
      });
      props.onInfo("DNS configurato");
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
      const result = await startStopService(props.nodeId, "dns", !props.running);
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
      <h3>DNS / DoH (Unbound)</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <div className="config-vlan-pills">
        <label className="config-check inline">
          <input type="checkbox" checked={doh} onChange={(e) => setDoh(e.target.checked)} />
          DoH
        </label>
        <label className="config-check inline">
          <input type="checkbox" checked={dot} onChange={(e) => setDot(e.target.checked)} />
          DoT
        </label>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={dnssec}
            onChange={(e) => setDnssec(e.target.checked)}
          />
          DNSSEC
        </label>
      </div>
      <label className="config-field">
        <span>Local zone</span>
        <input value={zone} onChange={(e) => setZone(e.target.value)} />
      </label>
      <table className="config-table">
        <thead>
          <tr>
            <th>Nome</th>
            <th>Tipo</th>
            <th>Valore</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {records.map((r, i) => (
            <tr key={`${r.name}-${i}`}>
              <td>{r.name}</td>
              <td>{r.recordType.toUpperCase()}</td>
              <td>{r.value}</td>
              <td>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setRecords((rows) => rows.filter((_, j) => j !== i))}
                >
                  Elimina
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="config-row">
        <label className="config-field">
          <span>Nome</span>
          <input
            value={draft.name}
            onChange={(e) => setDraft((d) => ({ ...d, name: e.target.value }))}
          />
        </label>
        <label className="config-field">
          <span>Tipo</span>
          <select
            value={draft.recordType}
            onChange={(e) =>
              setDraft((d) => ({
                ...d,
                recordType: e.target.value as DnsRow["recordType"],
              }))
            }
          >
            <option value="a">A</option>
            <option value="aaaa">AAAA</option>
            <option value="cname">CNAME</option>
            <option value="mx">MX</option>
            <option value="srv">SRV</option>
          </select>
        </label>
        <label className="config-field">
          <span>Valore</span>
          <input
            value={draft.value}
            onChange={(e) => setDraft((d) => ({ ...d, value: e.target.value }))}
          />
        </label>
      </div>
      <div className="config-actions">
        <button
          type="button"
          className="btn"
          onClick={() => {
            if (!draft.name.trim() || !draft.value.trim()) return;
            setRecords((rows) => [...rows, { ...draft }]);
            setDraft({ name: "", recordType: "a", value: "" });
          }}
        >
          Aggiungi record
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
