import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function NtpServicePanel(props: ServicePanelProps) {
  const [upstreams, setUpstreams] = useState("1.1.1.1, 8.8.8.8");
  const [allow, setAllow] = useState("0.0.0.0/0");

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "ntp",
        upstreamServers: upstreams.split(/[,\s]+/).filter(Boolean),
        allowNetworks: allow.split(/[,\s]+/).filter(Boolean),
        localStratum: true,
      });
      props.onInfo("NTP configurato");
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
      const result = await startStopService(props.nodeId, "ntp", !props.running);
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
      <h3>NTP (chrony)</h3>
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
        <span>Upstream servers</span>
        <input value={upstreams} onChange={(e) => setUpstreams(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Allow networks</span>
        <input value={allow} onChange={(e) => setAllow(e.target.value)} />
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
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
