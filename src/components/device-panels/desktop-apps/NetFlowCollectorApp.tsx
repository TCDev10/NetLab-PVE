import { useCallback, useEffect, useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

interface ProtocolSlice {
  protocol: string;
  bytes: number;
  percent: number;
}

interface FlowRow {
  srcIp: string;
  dstIp: string;
  protocol: string;
  bytes: number;
  packets: number;
  srcPort: number;
  dstPort: number;
}

export function NetFlowCollectorApp({ node }: DesktopAppProps) {
  const [slices, setSlices] = useState<ProtocolSlice[]>([]);
  const [flows, setFlows] = useState<FlowRow[]>([]);
  const [total, setTotal] = useState(0);
  const [busy, setBusy] = useState(false);
  const [info, setInfo] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: { type: "netflow_stats" },
      });
      if (isGuestActionResult(raw) && raw.stdout) {
        const parsed = JSON.parse(raw.stdout) as {
          flows?: FlowRow[];
          byProtocol?: ProtocolSlice[];
          totalBytes?: number;
        };
        setFlows(parsed.flows ?? []);
        setSlices(parsed.byProtocol ?? []);
        setTotal(parsed.totalBytes ?? 0);
        setInfo(raw.message);
      }
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [node.id]);

  useEffect(() => {
    void refresh();
    const t = window.setInterval(() => void refresh(), 5000);
    return () => window.clearInterval(t);
  }, [refresh]);

  const colors = ["#3cb371", "#5a9fff", "#e0a24a", "#d45d5d", "#9b7bff", "#6ec6ff"];

  return (
    <div className="netflow-app">
      <h3>NetFlow Collector</h3>
      <p className="muted">
        Flussi aggregati · {total.toLocaleString()} byte · aggiornamento 5s
      </p>
      <div className="netflow-charts">
        <div className="netflow-bars">
          {slices.map((s, i) => (
            <div key={s.protocol} className="nf-bar-row">
              <span>{s.protocol}</span>
              <div className="nf-bar-track">
                <div
                  className="nf-bar-fill"
                  style={{
                    width: `${Math.max(2, s.percent)}%`,
                    background: colors[i % colors.length],
                  }}
                  title={`${s.bytes} B`}
                />
              </div>
              <span className="muted">{s.percent.toFixed(1)}%</span>
            </div>
          ))}
          {slices.length === 0 && <p className="muted">Nessun flusso — avvia collector sul Server</p>}
        </div>
        <div
          className="netflow-pie"
          style={{
            background:
              slices.length === 0
                ? "#1a222d"
                : `conic-gradient(${slices
                    .map((s, i) => {
                      const start = slices
                        .slice(0, i)
                        .reduce((a, x) => a + x.percent, 0);
                      const end = start + s.percent;
                      return `${colors[i % colors.length]} ${start}% ${end}%`;
                    })
                    .join(", ")})`,
          }}
          title="Protocolli"
        />
      </div>
      <div className="form-row">
        <button type="button" className="btn" disabled={busy} onClick={() => void refresh()}>
          Aggiorna
        </button>
      </div>
      <table className="nf-table">
        <thead>
          <tr>
            <th>Src</th>
            <th>Dst</th>
            <th>Proto</th>
            <th>Porte</th>
            <th>Byte</th>
          </tr>
        </thead>
        <tbody>
          {flows.slice(0, 40).map((f, idx) => (
            <tr key={`${f.srcIp}-${f.dstIp}-${idx}`}>
              <td>{f.srcIp}</td>
              <td>{f.dstIp}</td>
              <td>{f.protocol}</td>
              <td>
                {f.srcPort}→{f.dstPort}
              </td>
              <td>{f.bytes.toLocaleString()}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {info && <p className="muted">{info}</p>}
    </div>
  );
}
