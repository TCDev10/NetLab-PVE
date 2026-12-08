import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function SipPbxServicePanel(props: ServicePanelProps) {
  const [startExt, setStartExt] = useState("1001");
  const [endExt, setEndExt] = useState("1020");
  const [sipPort, setSipPort] = useState("5060");

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "sip_pbx",
        extensionStart: Number(startExt),
        extensionEnd: Number(endExt),
        sipPort: Number(sipPort),
        rtpStart: 10000,
        rtpEnd: 10100,
        bindAddress: "0.0.0.0",
        context: "from-internal",
      });
      props.onInfo(
        `PBX SIP interni ${startExt}–${endExt} (Asterisk PJSIP + RTP)`,
      );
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
        "sip_pbx",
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
      <h3>PBX SIP (Asterisk / PJSIP)</h3>
      <p className="muted">
        Dialplan automatico tra interni · UDP 5060 · codec G.711 · RTP
        10000–10100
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
      <div className="fw-grid">
        <label className="config-field">
          <span>Interno iniziale</span>
          <input
            value={startExt}
            disabled={props.busy}
            onChange={(e) => setStartExt(e.target.value)}
          />
        </label>
        <label className="config-field">
          <span>Interno finale</span>
          <input
            value={endExt}
            disabled={props.busy}
            onChange={(e) => setEndExt(e.target.value)}
          />
        </label>
        <label className="config-field">
          <span>SIP Port</span>
          <input
            value={sipPort}
            disabled={props.busy}
            onChange={(e) => setSipPort(e.target.value)}
          />
        </label>
      </div>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva config PBX
        </button>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
