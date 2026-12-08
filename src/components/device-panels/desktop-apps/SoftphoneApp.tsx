import { useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import type { DesktopAppProps } from "./types";
import { isGuestActionResult } from "../../../types/guest";

/** Cisco IP Communicator–style softphone for PC / Laptop / Smartphone. */
export function SoftphoneApp({ node }: DesktopAppProps) {
  const [extension, setExtension] = useState("1001");
  const [pbx, setPbx] = useState("192.168.20.1");
  const [digits, setDigits] = useState("");
  const [status, setStatus] = useState("idle");
  const [busy, setBusy] = useState(false);
  const [log, setLog] = useState<string[]>([]);

  const push = (line: string) =>
    setLog((prev) => [`${new Date().toLocaleTimeString()} ${line}`, ...prev].slice(0, 12));

  const run = async (action: Record<string, unknown>) => {
    setBusy(true);
    try {
      const raw = await executeGuestAction({ nodeId: node.id, action });
      if (isGuestActionResult(raw)) {
        push(raw.message);
        for (const c of raw.equivalentCliCommands ?? []) push(c);
        return raw;
      }
    } catch (e) {
      push(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
    return null;
  };

  return (
    <div className="softphone-app">
      <h3>Cisco IP Communicator (Softphone)</h3>
      <div className="fw-grid">
        <label>
          Interno
          <input
            value={extension}
            disabled={busy}
            onChange={(e) => setExtension(e.target.value)}
          />
        </label>
        <label>
          PBX
          <input
            value={pbx}
            disabled={busy}
            onChange={(e) => setPbx(e.target.value)}
          />
        </label>
      </div>
      <p className="muted">
        Stato: <strong>{status}</strong> · pacchetti SIP/RTP reali su UDP
      </p>
      <div className="dial-display">
        <code>{digits || "Componi numero…"}</code>
      </div>
      <div className="numpad">
        {["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"].map((k) => (
          <button
            key={k}
            type="button"
            disabled={busy}
            onClick={() => setDigits((d) => d + k)}
          >
            {k}
          </button>
        ))}
      </div>
      <div className="form-row">
        <button
          type="button"
          disabled={busy}
          onClick={() =>
            void run({
              type: "softphone_register",
              extension,
              displayName: node.name,
              pbxAddress: pbx,
              pbxPort: 5060,
              password: `ext${extension}`,
              interface: "eth0",
            }).then(() => setStatus("registered"))
          }
        >
          Registra
        </button>
        <button
          type="button"
          disabled={busy || !digits}
          onClick={() =>
            void run({
              type: "softphone_dial",
              fromExtension: extension,
              toExtension: digits,
              pbxAddress: pbx,
              pbxPort: 5060,
              localRtpPort: 4000,
            }).then(() => setStatus("ringing"))
          }
        >
          Chiama
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() =>
            void run({
              type: "softphone_answer",
              extension,
              peerRtpHost: pbx,
              peerRtpPort: 10000,
              localRtpPort: 4000,
              rtpSeconds: 5,
            }).then(() => setStatus("active"))
          }
        >
          Rispondi
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() =>
            void run({ type: "softphone_hangup", extension }).then(() => {
              setStatus("idle");
              setDigits("");
            })
          }
        >
          Riaggancia
        </button>
      </div>
      <pre className="softphone-log">{log.join("\n")}</pre>
    </div>
  );
}
