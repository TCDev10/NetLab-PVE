import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";

import { pollIotTelemetry, publishIotSensor } from "../api/tauriClient";
import { useTopologyStore } from "./useTopologyStore";

export interface IotTelemetryEvent {
  topic: string;
  payload: string;
  timestampMs: number;
  sourceNodeId?: string | null;
}

interface IotState {
  /** topic → latest payload */
  values: Record<string, string>;
  /** nodeId → animated actuator state */
  actuatorOn: Record<string, boolean>;
  brokerNodeId: string | null;
  polling: boolean;

  setBroker: (nodeId: string | null) => void;
  applyEvent: (ev: IotTelemetryEvent) => void;
  bindEvents: () => Promise<UnlistenFn>;
  pollOnce: () => Promise<void>;
  publishSensor: (nodeId: string, topic: string, value: string) => Promise<void>;
}

function topicMatchesActuator(topic: string, kind: string): boolean {
  if (kind === "lamp_actuator") return topic.includes("/lamp");
  if (kind === "door_actuator") return topic.includes("/door");
  if (kind === "fan_actuator") return topic.includes("/fan");
  return false;
}

function payloadIsOn(payload: string): boolean {
  const p = payload.trim().toLowerCase();
  if (p === "on" || p === "1" || p === "true" || p === "open") return true;
  if (p === "off" || p === "0" || p === "false" || p === "closed") return false;
  const n = Number(p);
  if (!Number.isNaN(n)) return n > 0;
  return p.length > 0;
}

export const useIotStore = create<IotState>((set, get) => ({
  values: {},
  actuatorOn: {},
  brokerNodeId: null,
  polling: false,

  setBroker: (brokerNodeId) => set({ brokerNodeId }),

  applyEvent: (ev) => {
    set((s) => ({ values: { ...s.values, [ev.topic]: ev.payload } }));
    const topo = useTopologyStore.getState().topology;
    if (!topo) return;
    const nextAct: Record<string, boolean> = { ...get().actuatorOn };
    for (const n of topo.nodes) {
      if (!n.iot || !n.iot.kind.includes("actuator")) continue;
      const topic = n.iot.mqttTopic;
      if (ev.topic === topic || topicMatchesActuator(ev.topic, n.iot.kind)) {
        nextAct[n.id] = payloadIsOn(ev.payload);
        useTopologyStore.setState((st) => {
          if (!st.topology) return st;
          return {
            topology: {
              ...st.topology,
              nodes: st.topology.nodes.map((node) =>
                node.id === n.id && node.iot
                  ? {
                      ...node,
                      iot: { ...node.iot, lastValue: ev.payload },
                    }
                  : node,
              ),
            },
          };
        });
      }
      // Cross-link: temperature → lamp on same lab (demo rule)
      if (
        n.iot.kind === "lamp_actuator" &&
        (ev.topic.includes("/temperature") || ev.topic.includes("/light"))
      ) {
        const num = Number(ev.payload);
        if (!Number.isNaN(num)) {
          nextAct[n.id] = num >= 24 || (ev.topic.includes("/light") && num > 50);
        }
      }
    }
    set({ actuatorOn: nextAct });
  },

  bindEvents: async () => {
    return listen<IotTelemetryEvent>("iot://telemetry-updated", (e) => {
      get().applyEvent(e.payload);
    });
  },

  pollOnce: async () => {
    const broker = get().brokerNodeId;
    if (!broker || get().polling) return;
    set({ polling: true });
    try {
      const events = await pollIotTelemetry(broker, 40);
      for (const ev of events) get().applyEvent(ev);
    } catch {
      /* broker not ready */
    } finally {
      set({ polling: false });
    }
  },

  publishSensor: async (nodeId, topic, value) => {
    await publishIotSensor(nodeId, topic, value);
    get().applyEvent({
      topic,
      payload: value,
      timestampMs: Date.now(),
      sourceNodeId: nodeId,
    });
  },
}));
