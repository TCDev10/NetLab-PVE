import { useEffect, useState } from "react";

import { executeGuestAction } from "../../api/tauriClient";
import type { Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";
import { isGuestActionResult } from "../../types/guest";

interface Props {
  node: Node;
}

export function IpPhoneGuiView({ node }: Props) {
  const upsertLocalNode = useTopologyStore((s) => s.upsertLocalNode);
  const topology = useTopologyStore((s) => s.topology);
  const profile = node.ipPhone;
  const [digits, setDigits] = useState("");
  const [pbx, setPbx] = useState(profile?.pbxAddress ?? "192.168.20.1");
  const [status, setStatus] = useState(profile?.callState ?? "idle");
  const [peer, setPeer] = useState(profile?.peerExtension ?? "");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [startedAt, setStartedAt] = useState<number | null>(null);
  const [elapsed, setElapsed] = useState("00:00");

  const extension = profile?.extension ?? "1001";

  useEffect(() => {
    if (!startedAt || status !== "active") return;
    const t = window.setInterval(() => {
      const sec = Math.floor((Date.now() - startedAt) / 1000);
      const mm = String(Math.floor(sec / 60)).padStart(2, "0");
      const ss = String(sec % 60).padStart(2, "0");
      setElapsed(`${mm}:${ss}`);
    }, 500);
    return () => window.clearInterval(t);
  }, [startedAt, status]);

  const servers = (topology?.nodes ?? []).filter((n) => n.nodeType === "server");

  const run = async (action: Record<string, unknown>) => {
    setBusy(true);
    setMsg(null);
    try {
      const raw = await executeGuestAction({ nodeId: node.id, action });
      if (isGuestActionResult(raw)) {
        setMsg(raw.message);
        return raw;
      }
      return null;
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
      return null;
    } finally {
      setBusy(false);
    }
  };

  const register = async () => {
    await run({
      type: "softphone_register",
      extension,
      displayName: node.name,
      pbxAddress: pbx,
      pbxPort: 5060,
      password: `ext${extension}`,
      interface: "SW",
      voiceVlan: profile?.voiceVlan ?? 100,
    });
    await run({
      type: "configure_ip_phone_voice_vlan",
      voiceVlan: profile?.voiceVlan ?? 100,
      dataVlan: profile?.dataVlan ?? 10,
    });
    const next = {
      ...node,
      ipPhone: {
        extension,
        displayName: node.name,
        pbxNodeId: servers[0]?.id ?? null,
        pbxAddress: pbx,
        voiceVlan: profile?.voiceVlan ?? 100,
        dataVlan: profile?.dataVlan ?? 10,
        registered: true,
        callState: "idle",
        peerExtension: null,
      },
    };
    upsertLocalNode(next);
    setStatus("idle");
  };

  const dial = async () => {
    const to = digits.trim();
    if (!to) return;
    setPeer(to);
    setStatus("ringing");
    await run({
      type: "softphone_dial",
      fromExtension: extension,
      toExtension: to,
      pbxAddress: pbx,
      pbxPort: 5060,
      localRtpPort: 4000,
    });
  };

  const answer = async () => {
    setStatus("active");
    setStartedAt(Date.now());
    await run({
      type: "softphone_answer",
      extension,
      peerRtpHost: pbx,
      peerRtpPort: 10000,
      localRtpPort: 4000,
      rtpSeconds: 5,
    });
  };

  const hangup = async () => {
    await run({ type: "softphone_hangup", extension });
    setStatus("idle");
    setPeer("");
    setStartedAt(null);
    setElapsed("00:00");
    setDigits("");
  };

  const lcdLine =
    status === "active"
      ? `In chiamata con ${peer || "—"}`
      : status === "ringing"
        ? `Squillo → ${peer || digits}`
        : profile?.registered || status === "idle"
          ? `Pronto · Ext ${extension}`
          : "Non registrato";

  return (
    <div className="ip-phone-gui">
      <div className="ip-phone-lcd">
        <div className="lcd-title">{node.name}</div>
        <div className="lcd-line">{lcdLine}</div>
        <div className="lcd-meta">
          {status === "active"
            ? `Durata: ${elapsed} (Codec G.711)`
            : `PBX: ${pbx} (${profile?.registered ? "Registrato" : "—"})`}
        </div>
        <div className="lcd-meta">
          Voice VLAN {profile?.voiceVlan ?? 100} · Data VLAN{" "}
          {profile?.dataVlan ?? 10}
        </div>
      </div>
      <div className="ip-phone-side">
        <label className="config-field">
          <span>PBX Address</span>
          <input
            value={pbx}
            disabled={busy}
            onChange={(e) => setPbx(e.target.value)}
          />
        </label>
        <div className="dial-display">
          <code>{digits || "—"}</code>
        </div>
        <div className="numpad">
          {["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"].map(
            (k) => (
              <button
                key={k}
                type="button"
                disabled={busy}
                onClick={() => setDigits((d) => d + k)}
              >
                {k}
              </button>
            ),
          )}
        </div>
        <div className="form-row">
          <button type="button" disabled={busy} onClick={() => void register()}>
            Registra
          </button>
          <button type="button" disabled={busy} onClick={() => void dial()}>
            Chiama
          </button>
          <button type="button" disabled={busy} onClick={() => void answer()}>
            Rispondi
          </button>
          <button type="button" disabled={busy} onClick={() => void hangup()}>
            Riaggancia
          </button>
        </div>
        {msg && <p className="muted">{msg}</p>}
      </div>
    </div>
  );
}
