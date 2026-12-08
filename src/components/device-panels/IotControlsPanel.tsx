import { useEffect, useState } from "react";

import type { Node } from "../../types";
import { useIotStore } from "../../store/useIotStore";
import { useTopologyStore } from "../../store/useTopologyStore";

export function IotControlsPanel({ node }: { node: Node }) {
  const iot = node.iot;
  const publishSensor = useIotStore((s) => s.publishSensor);
  const setBroker = useIotStore((s) => s.setBroker);
  const pollOnce = useIotStore((s) => s.pollOnce);
  const actuatorOn = useIotStore((s) => s.actuatorOn[node.id]);
  const servers = useTopologyStore((s) =>
    (s.topology?.nodes ?? []).filter((n) => n.nodeType === "server"),
  );
  const [value, setValue] = useState(Number(iot?.lastValue ?? 20));
  const [broker, setBrokerLocal] = useState(
    iot?.brokerNodeId || servers[0]?.id || "",
  );
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (broker) setBroker(broker);
  }, [broker, setBroker]);

  if (!iot) {
    return <p className="muted">Nessun profilo IoT su questo nodo.</p>;
  }

  const isSensor = iot.kind.includes("sensor");
  const isActuator = iot.kind.includes("actuator");

  const publish = async (v: string) => {
    setBusy(true);
    try {
      // Prefer publishing from broker/server if available (Mosquitto host),
      // otherwise from the IoT node itself.
      const pubNode = broker || node.id;
      await publishSensor(pubNode, iot.mqttTopic, v);
      await pollOnce();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="iot-panel">
      <h3>IoT MQTT — {iot.kind}</h3>
      <p className="muted">
        Topic: <code>{iot.mqttTopic}</code> (Mosquitto standard)
      </p>
      <label>
        Broker MQTT (Server)
        <select
          value={broker}
          onChange={(e) => setBrokerLocal(e.target.value)}
        >
          {servers.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </label>

      {isSensor ? (
        <>
          <label>
            Valore simulato
            <input
              type="range"
              min={iot.kind === "temp_sensor" ? 0 : 0}
              max={iot.kind === "temp_sensor" ? 40 : 100}
              value={value}
              disabled={busy}
              onChange={(e) => setValue(Number(e.target.value))}
              onMouseUp={() => void publish(String(value))}
              onTouchEnd={() => void publish(String(value))}
            />
            <strong>
              {value}
              {iot.kind === "temp_sensor" ? " °C" : ""}
            </strong>
          </label>
          <button
            type="button"
            className="primary"
            disabled={busy}
            onClick={() => void publish(String(value))}
          >
            Pubblica su MQTT
          </button>
        </>
      ) : null}

      {isActuator ? (
        <div className={`actuator-preview ${actuatorOn ? "on" : "off"}`}>
          <div className={`actuator-icon ${iot.kind}`}>
            {iot.kind === "lamp_actuator"
              ? actuatorOn
                ? "💡 ON"
                : "💡 OFF"
              : iot.kind === "door_actuator"
                ? actuatorOn
                  ? "🚪 OPEN"
                  : "🚪 CLOSED"
                : actuatorOn
                  ? "🌀 SPIN"
                  : "🌀 STOP"}
          </div>
          <p className="muted">Stato da payload MQTT sul topic attuatore</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void publish(actuatorOn ? "off" : "on")}
          >
            Toggle MQTT
          </button>
        </div>
      ) : null}

      {!isSensor && !isActuator ? (
        <button
          type="button"
          className="primary"
          disabled={busy}
          onClick={() => void publish(JSON.stringify({ ok: true, ts: Date.now() }))}
        >
          Pubblica telemetry
        </button>
      ) : null}
    </div>
  );
}
