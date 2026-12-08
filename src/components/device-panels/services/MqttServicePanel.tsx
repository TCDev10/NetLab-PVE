import { useCallback, useEffect, useState } from "react";

import type { MqttMessage } from "../../../types/services";
import {
  configureService,
  runServiceAction,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function MqttServicePanel(props: ServicePanelProps) {
  const [port, setPort] = useState("1883");
  const [messages, setMessages] = useState<MqttMessage[]>([]);

  const refreshMsgs = useCallback(async () => {
    try {
      const result = await runServiceAction(props.nodeId, {
        type: "mqtt_recent_messages",
        limit: 50,
      });
      if (result.stdout) {
        const parsed = JSON.parse(result.stdout) as MqttMessage[];
        setMessages(Array.isArray(parsed) ? parsed : []);
      }
    } catch {
      /* ignore */
    }
  }, [props.nodeId]);

  useEffect(() => {
    void refreshMsgs();
    const t = window.setInterval(() => void refreshMsgs(), 3000);
    return () => window.clearInterval(t);
  }, [refreshMsgs]);

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "mqtt",
        port: Number(port) || 1883,
        allowAnonymous: true,
        persistence: false,
      });
      props.onInfo("MQTT configurato");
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
      const result = await startStopService(props.nodeId, "mqtt", !props.running);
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
      <h3>MQTT IoT Broker (Mosquitto)</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Broker {props.running ? "ON" : "OFF"}
      </label>
      <label className="config-field">
        <span>Porta</span>
        <input value={port} onChange={(e) => setPort(e.target.value)} />
      </label>
      <div className="config-actions">
        <button type="button" className="btn primary" disabled={props.busy} onClick={() => void apply()}>
          Salva config
        </button>
        <button type="button" className="btn" onClick={() => void refreshMsgs()}>
          Aggiorna messaggi
        </button>
      </div>
      <h4>Console topic live</h4>
      <pre className="desktop-stats">
        {messages.length === 0
          ? "# nessun messaggio recente"
          : messages
              .map(
                (m) =>
                  `[${new Date(m.timestampUnixMs || Date.now()).toLocaleTimeString()}] ${m.topic}: ${m.payload}`,
              )
              .join("\n")}
      </pre>
      <p className="muted">{props.details}</p>
    </div>
  );
}
