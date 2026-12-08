import { useState } from "react";

import {
  configureService,
  runServiceAction,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

interface PeerRow {
  name: string;
  publicKey: string;
  allowedIps: string;
  clientAddress: string;
}

export function WireGuardServicePanel(props: ServicePanelProps) {
  const [port, setPort] = useState("51820");
  const [subnet, setSubnet] = useState("10.66.0.1/24");
  const [privateKey, setPrivateKey] = useState("");
  const [publicKey, setPublicKey] = useState("");
  const [peers, setPeers] = useState<PeerRow[]>([
    {
      name: "pc1",
      publicKey: "",
      allowedIps: "10.66.0.2/32",
      clientAddress: "10.66.0.2/32",
    },
  ]);
  const [clientConf, setClientConf] = useState("");

  const genKeys = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      const result = await runServiceAction(props.nodeId, {
        type: "run_desktop_command",
        kind: "raw",
        program: "wg",
        args: ["genkey"],
      });
      const priv = (result.stdout || "").trim().split("\n")[0] || "";
      setPrivateKey(priv);
      setPublicKey("(calcolata sul guest al configure)");
      props.onInfo("Chiavi generate");
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "wireguard",
        interface: "wg0",
        addressCidr: subnet,
        listenPort: Number(port) || 51820,
        privateKey: privateKey || null,
        publicKey: publicKey || null,
        peers: peers.map((p) => ({
          name: p.name,
          publicKey: p.publicKey || "PEER_PUBLIC_KEY",
          allowedIps: p.allowedIps,
          clientAddress: p.clientAddress || null,
          endpoint: null,
        })),
      });
      props.onInfo("WireGuard configurato");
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
        "wireguard",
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

  const exportPeer = async (name: string) => {
    props.onBusy(true);
    try {
      const result = await runServiceAction(props.nodeId, {
        type: "export_wireguard_client",
        peer_name: name,
      });
      setClientConf(result.stdout || result.message);
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  return (
    <div className="svc-panel">
      <h3>WireGuard VPN</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <div className="config-row">
        <label className="config-field">
          <span>UDP Port</span>
          <input value={port} onChange={(e) => setPort(e.target.value)} />
        </label>
        <label className="config-field">
          <span>Subnet tunnel</span>
          <input value={subnet} onChange={(e) => setSubnet(e.target.value)} />
        </label>
      </div>
      <div className="config-actions">
        <button type="button" className="btn" disabled={props.busy} onClick={() => void genKeys()}>
          Genera chiavi server
        </button>
        <button type="button" className="btn primary" disabled={props.busy} onClick={() => void apply()}>
          Salva config
        </button>
      </div>
      <label className="config-field">
        <span>Private Key</span>
        <input value={privateKey} onChange={(e) => setPrivateKey(e.target.value)} />
      </label>
      <table className="config-table">
        <thead>
          <tr>
            <th>Peer</th>
            <th>Public Key</th>
            <th>AllowedIPs</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {peers.map((p, i) => (
            <tr key={p.name + i}>
              <td>
                <input
                  value={p.name}
                  onChange={(e) =>
                    setPeers((rows) =>
                      rows.map((r, j) => (j === i ? { ...r, name: e.target.value } : r)),
                    )
                  }
                />
              </td>
              <td>
                <input
                  value={p.publicKey}
                  onChange={(e) =>
                    setPeers((rows) =>
                      rows.map((r, j) =>
                        j === i ? { ...r, publicKey: e.target.value } : r,
                      ),
                    )
                  }
                />
              </td>
              <td>
                <input
                  value={p.allowedIps}
                  onChange={(e) =>
                    setPeers((rows) =>
                      rows.map((r, j) =>
                        j === i ? { ...r, allowedIps: e.target.value } : r,
                      ),
                    )
                  }
                />
              </td>
              <td>
                <button
                  type="button"
                  className="btn"
                  onClick={() => void exportPeer(p.name)}
                >
                  Export client
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {clientConf && (
        <label className="config-field">
          <span>Config client (copia)</span>
          <textarea
            className="desktop-textarea"
            rows={6}
            value={clientConf}
            readOnly
          />
        </label>
      )}
      <p className="muted">{props.details}</p>
    </div>
  );
}
