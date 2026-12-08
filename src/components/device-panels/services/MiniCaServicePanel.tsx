import { useState } from "react";

import {
  configureService,
  runServiceAction,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function MiniCaServicePanel(props: ServicePanelProps) {
  const [cn, setCn] = useState("NetLab Root CA");
  const [org, setOrg] = useState("NetLab");
  const [issueCn, setIssueCn] = useState("lab.locale");
  const [sans, setSans] = useState("lab.locale,www.lab.locale");
  const [lastIssue, setLastIssue] = useState<string | null>(null);

  const initCa = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "ca",
        commonName: cn,
        organization: org,
        validityDays: 3650,
      });
      const start = await startStopService(props.nodeId, "ca", true);
      props.onInfo(start.message || "Root CA inizializzata");
      await props.onStatusesChanged();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const issue = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      const result = await runServiceAction(props.nodeId, {
        type: "issue_certificate",
        commonName: issueCn.trim(),
        dnsSans: sans
          .split(/[,\s]+/)
          .map((s) => s.trim())
          .filter(Boolean),
        ipSans: [],
        validityDays: 825,
      });
      setLastIssue(result.message + (result.stdout ? `\n${result.stdout}` : ""));
      props.onInfo(`Certificato emesso per ${issueCn}`);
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
      const result = await startStopService(props.nodeId, "ca", !props.running);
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
      <h3>Mini-CA ACME / X.509</h3>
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
        <span>Root CN</span>
        <input value={cn} onChange={(e) => setCn(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Organization</span>
        <input value={org} onChange={(e) => setOrg(e.target.value)} />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void initCa()}
        >
          Inizializza Root CA (1 click)
        </button>
      </div>
      <h4>Emetti certificato TLS</h4>
      <label className="config-field">
        <span>Common Name</span>
        <input value={issueCn} onChange={(e) => setIssueCn(e.target.value)} />
      </label>
      <label className="config-field">
        <span>DNS SANs</span>
        <input value={sans} onChange={(e) => setSans(e.target.value)} />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void issue()}
        >
          Emetti certificato
        </button>
      </div>
      {lastIssue && <pre className="desktop-stats">{lastIssue}</pre>}
      <p className="muted">{props.details}</p>
    </div>
  );
}
