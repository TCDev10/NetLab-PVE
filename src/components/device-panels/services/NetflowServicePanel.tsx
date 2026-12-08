import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function NetflowServicePanel(props: ServicePanelProps) {
  const [port, setPort] = useState("2055");

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "netflow",
        listenPort: Number(port) || 2055,
        protocol: "netflow5",
      });
      props.onInfo(`NetFlow collector UDP ${port}`);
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
      const result = await startStopService(
        props.nodeId,
        "netflow",
        !props.running,
      );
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
      <h3>NetFlow / IPFIX Collector</h3>
      <p className="muted">
        softflowd export dai router → collector UDP · apri Desktop → NetFlow
        Collector
      </p>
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
        <span>Listen UDP</span>
        <input
          value={port}
          disabled={props.busy}
          onChange={(e) => setPort(e.target.value)}
        />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva
        </button>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
