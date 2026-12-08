import { useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

function randomKeyHint(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  let bin = "";
  bytes.forEach((b) => {
    bin += String.fromCharCode(b);
  });
  return btoa(bin);
}

export function WireGuardClientApp({ node }: DesktopAppProps) {
  const [privateKey, setPrivateKey] = useState("");
  const [publicKey, setPublicKey] = useState("");
  const [peerConfig, setPeerConfig] = useState(
    "[Interface]\nPrivateKey = \nAddress = 10.66.0.2/32\n\n[Peer]\nPublicKey = \nEndpoint = 10.0.0.1:51820\nAllowedIPs = 0.0.0.0/0\n",
  );
  const [connected, setConnected] = useState(false);
  const [stats, setStats] = useState("—");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const genKeys = async () => {
    setBusy(true);
    setError(null);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "run_desktop_command",
          kind: "raw",
          program: "wg",
          args: ["genkey"],
        },
      });
      let priv = "";
      if (isGuestActionResult(raw) && raw.stdout?.trim()) {
        priv = raw.stdout.trim().split("\n")[0];
      } else {
        priv = randomKeyHint();
      }
      setPrivateKey(priv);
      setPublicKey("(deriva con wg pubkey sul guest)");
      setPeerConfig((c) =>
        c.replace(/PrivateKey = .*/g, `PrivateKey = ${priv}`),
      );
    } catch (e) {
      setPrivateKey(randomKeyHint());
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const toggle = async () => {
    setBusy(true);
    setError(null);
    try {
      if (!connected) {
        await executeGuestAction({
          nodeId: node.id,
          action: {
            type: "configure_service",
            service: "wireguard",
            interface: "wg0",
            addressCidr: "10.66.0.2/32",
            listenPort: 51820,
            privateKey: privateKey || null,
            peers: [
              {
                name: "lab",
                publicKey: publicKey || "PEER_PUBLIC_KEY",
                allowedIps: "0.0.0.0/0",
                endpoint: "10.0.0.1:51820",
              },
            ],
          },
        });
        await executeGuestAction({
          nodeId: node.id,
          action: { type: "start_service", service: "wireguard" },
        });
        setConnected(true);
      } else {
        await executeGuestAction({
          nodeId: node.id,
          action: { type: "stop_service", service: "wireguard" },
        });
        setConnected(false);
      }
      await refreshStats();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const refreshStats = async () => {
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: { type: "run_desktop_command", kind: "wg_show" },
      });
      if (isGuestActionResult(raw)) {
        setStats(raw.stdout || raw.message || "nessun handshake");
      }
    } catch {
      setStats("wg show non disponibile");
    }
  };

  return (
    <div className="desktop-app">
      <h3>VPN Client (WireGuard)</h3>
      <div className="config-actions">
        <button type="button" className="btn" disabled={busy} onClick={() => void genKeys()}>
          Genera chiavi
        </button>
        <button
          type="button"
          className={`btn ${connected ? "" : "primary"}`}
          disabled={busy}
          onClick={() => void toggle()}
        >
          {connected ? "Disconnetti" : "Connetti"}
        </button>
        <button type="button" className="btn" disabled={busy} onClick={() => void refreshStats()}>
          Aggiorna handshake
        </button>
      </div>
      <label className="config-field">
        <span>Private Key</span>
        <input value={privateKey} onChange={(e) => setPrivateKey(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Public Key</span>
        <input value={publicKey} onChange={(e) => setPublicKey(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Config peer (import)</span>
        <textarea
          className="desktop-textarea"
          rows={8}
          value={peerConfig}
          onChange={(e) => setPeerConfig(e.target.value)}
          spellCheck={false}
        />
      </label>
      <pre className="desktop-stats">{stats}</pre>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
