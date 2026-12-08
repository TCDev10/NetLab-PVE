import { useMemo, useState } from "react";

import {
  disconnectMultiuserPeer,
  hostMultiuserSession,
  joinMultiuserSession,
} from "../api/tauriClient";
import type { Node } from "../types";
import { useTopologyStore } from "../store/useTopologyStore";

interface Props {
  node: Node;
  onClose: () => void;
}

export function MultiuserPeerModal({ node, onClose }: Props) {
  const upsertLocalNode = useTopologyStore((s) => s.upsertLocalNode);
  const [role, setRole] = useState<"host" | "join">(
    node.multiuser?.role === "join" ? "join" : "host",
  );
  const [listenPort, setListenPort] = useState(
    node.multiuser?.listenPort ?? 51820,
  );
  const [endpoint, setEndpoint] = useState(
    node.multiuser?.publicEndpoint ?? "192.168.1.50",
  );
  const [inviteIn, setInviteIn] = useState("");
  const [inviteOut, setInviteOut] = useState("");
  const [statusMsg, setStatusMsg] = useState(
    node.multiuser?.statusMessage ?? "Disconnesso",
  );
  const [latency, setLatency] = useState<number | null>(
    node.multiuser?.latencyMs ?? null,
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const tunnelLabel = useMemo(() => {
    const st = node.multiuser?.status ?? "disconnected";
    if (st === "connected") {
      return `Connesso (Handshake OK${latency != null ? ` — Latenza ${latency} ms` : ""} — RX/TX attivo)`;
    }
    if (st === "listening") return "In ascolto — in attesa del peer remoto";
    return statusMsg || "Disconnesso";
  }, [node.multiuser?.status, latency, statusMsg]);

  const applyResult = (result: {
    node: Node;
    invite?: string | null;
    message: string;
    latencyMs?: number | null;
  }) => {
    upsertLocalNode(result.node);
    if (result.invite) setInviteOut(result.invite);
    setStatusMsg(result.message);
    setLatency(result.latencyMs ?? null);
  };

  const onHost = async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await hostMultiuserSession({
        nodeId: node.id,
        listenPort,
        publicEndpoint: endpoint,
      });
      applyResult(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Host fallito");
    } finally {
      setBusy(false);
    }
  };

  const onJoin = async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await joinMultiuserSession({
        nodeId: node.id,
        invite: inviteIn.trim(),
        listenPort,
        publicEndpoint: endpoint || undefined,
      });
      applyResult(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Join fallito");
    } finally {
      setBusy(false);
    }
  };

  const onDisconnect = async () => {
    setBusy(true);
    setError(null);
    try {
      await disconnectMultiuserPeer(node.id);
      setStatusMsg("Disconnesso");
      setLatency(null);
      setInviteOut("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Disconnect fallito");
    } finally {
      setBusy(false);
    }
  };

  const copyInvite = async () => {
    if (!inviteOut) return;
    try {
      await navigator.clipboard.writeText(inviteOut);
    } catch {
      /* ignore */
    }
  };

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        className="modal modal-wide multiuser-modal"
        role="dialog"
        aria-labelledby="multiuser-title"
      >
        <h3 id="multiuser-title">
          Connessione Multiuser Peer — Collegamento Tra Istanze NetLab PVE
        </h3>

        {error ? (
          <div className="banner" role="alert">
            {error}
          </div>
        ) : null}

        <fieldset className="multiuser-role">
          <legend>Ruolo</legend>
          <label>
            <input
              type="radio"
              name="mu-role"
              checked={role === "host"}
              onChange={() => setRole("host")}
            />
            Ospita Sessione (Server)
          </label>
          <label>
            <input
              type="radio"
              name="mu-role"
              checked={role === "join"}
              onChange={() => setRole("join")}
            />
            Connetti a Peer Remoto
          </label>
        </fieldset>

        <div className="modal-row">
          <label>
            Porta UDP Locale
            <input
              type="number"
              min={1024}
              max={65535}
              value={listenPort}
              onChange={(e) => setListenPort(Number(e.target.value) || 51820)}
            />
          </label>
          <label>
            Endpoint Pubblico/LAN
            <input
              type="text"
              value={endpoint}
              onChange={(e) => setEndpoint(e.target.value)}
              placeholder="192.168.1.50"
            />
          </label>
        </div>

        {role === "join" ? (
          <label className="multiuser-invite-in">
            Stringa invito ricevuta
            <textarea
              rows={3}
              value={inviteIn}
              onChange={(e) => setInviteIn(e.target.value)}
              placeholder="netlab://peer/v1/…"
            />
          </label>
        ) : null}

        <label className="multiuser-invite-out">
          Stringa Invito da condividere con l&apos;altro utente
          <div className="multiuser-invite-row">
            <textarea
              rows={3}
              readOnly
              value={inviteOut}
              placeholder="Generata dopo Host / Join…"
            />
            <button
              type="button"
              disabled={!inviteOut}
              onClick={() => void copyInvite()}
            >
              Copia
            </button>
          </div>
        </label>

        <p className="multiuser-status">
          Stato Tunnel: <strong>{tunnelLabel}</strong>
        </p>
        {node.multiuser?.vlanId ? (
          <p className="muted">
            VLAN dedicata su vmbr_netlab: {node.multiuser.vlanId}
            {node.multiuser.vxlanVni
              ? ` · VNI ${node.multiuser.vxlanVni}`
              : ""}{" "}
            (management non esposta)
          </p>
        ) : null}

        <div className="modal-actions">
          {role === "host" ? (
            <button
              type="button"
              className="primary"
              disabled={busy}
              onClick={() => void onHost()}
            >
              Avvia Host
            </button>
          ) : (
            <button
              type="button"
              className="primary"
              disabled={busy || !inviteIn.trim()}
              onClick={() => void onJoin()}
            >
              Connetti Peer
            </button>
          )}
          <button
            type="button"
            disabled={busy}
            onClick={() => void onDisconnect()}
          >
            Disconnetti
          </button>
          <button type="button" disabled={busy} onClick={onClose}>
            Chiudi
          </button>
        </div>
      </div>
    </div>
  );
}
