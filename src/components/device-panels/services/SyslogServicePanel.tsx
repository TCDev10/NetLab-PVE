import { useCallback, useEffect, useState } from "react";

import {
  configureService,
  runServiceAction,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function SyslogServicePanel(props: ServicePanelProps) {
  const [port, setPort] = useState("514");
  const [log, setLog] = useState("");

  const onError = props.onError;
  const refresh = useCallback(async () => {
    try {
      const result = await runServiceAction(props.nodeId, {
        type: "syslog_tail",
        lines: 200,
      });
      setLog(result.stdout || "");
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    }
  }, [props.nodeId, onError]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "syslog",
        udpPort: Number(port) || 514,
        enableTcp: true,
        logFile: "/var/log/netlab-syslog.log",
      });
      props.onInfo("Syslog configurato");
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
      const result = await startStopService(props.nodeId, "syslog", !props.running);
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
      <h3>Syslog collector (rsyslog)</h3>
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
        <span>UDP Port</span>
        <input value={port} onChange={(e) => setPort(e.target.value)} />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva config
        </button>
        <button type="button" className="btn" onClick={() => void refresh()}>
          Aggiorna
        </button>
        <button type="button" className="btn" onClick={() => setLog("")}>
          Pulisci
        </button>
      </div>
      <pre className="desktop-stats">{log || "# nessun log"}</pre>
      <p className="muted">{props.details}</p>
    </div>
  );
}
