import { useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

export function FtpClientApp({ node }: DesktopAppProps) {
  const [proto, setProto] = useState<"ftp" | "tftp">("ftp");
  const [host, setHost] = useState("192.168.20.1");
  const [user, setUser] = useState("cisco");
  const [pass, setPass] = useState("cisco");
  const [remote, setRemote] = useState("welcome.txt");
  const [content, setContent] = useState("");
  const [listing, setListing] = useState("");
  const [busy, setBusy] = useState(false);
  const [info, setInfo] = useState<string | null>(null);

  const run = async (action: Record<string, unknown>) => {
    setBusy(true);
    setInfo(null);
    try {
      const raw = await executeGuestAction({ nodeId: node.id, action });
      if (isGuestActionResult(raw)) {
        setInfo(raw.message);
        if (raw.stdout) {
          setListing(raw.stdout);
          if (action.type === "ftp_get" || action.type === "tftp_transfer") {
            setContent(raw.stdout);
          }
        }
      }
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="ftp-app">
      <h3>FTP / TFTP Client</h3>
      <div className="form-row">
        <label className="config-check">
          <input
            type="radio"
            checked={proto === "ftp"}
            onChange={() => setProto("ftp")}
          />{" "}
          FTP
        </label>
        <label className="config-check">
          <input
            type="radio"
            checked={proto === "tftp"}
            onChange={() => setProto("tftp")}
          />{" "}
          TFTP
        </label>
      </div>
      <div className="fw-grid">
        <label>
          Server
          <input value={host} disabled={busy} onChange={(e) => setHost(e.target.value)} />
        </label>
        {proto === "ftp" && (
          <>
            <label>
              User
              <input value={user} disabled={busy} onChange={(e) => setUser(e.target.value)} />
            </label>
            <label>
              Pass
              <input value={pass} disabled={busy} onChange={(e) => setPass(e.target.value)} />
            </label>
          </>
        )}
        <label>
          File remoto
          <input value={remote} disabled={busy} onChange={(e) => setRemote(e.target.value)} />
        </label>
      </div>
      <div className="form-row">
        {proto === "ftp" ? (
          <>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "ftp_list",
                  host,
                  port: 21,
                  username: user,
                  password: pass,
                  remotePath: "",
                  rootHint: "/srv/ftp",
                })
              }
            >
              Lista
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "ftp_get",
                  host,
                  port: 21,
                  username: user,
                  password: pass,
                  remotePath: remote,
                  rootHint: "/srv/ftp",
                })
              }
            >
              Scarica
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "ftp_put",
                  host,
                  port: 21,
                  username: user,
                  password: pass,
                  remotePath: remote,
                  localContent: content || "NetLab upload\n",
                  rootHint: "/srv/ftp",
                })
              }
            >
              Carica
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "tftp_transfer",
                  host,
                  port: 69,
                  filename: remote,
                  mode: "get",
                })
              }
            >
              TFTP Get
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "tftp_transfer",
                  host,
                  port: 69,
                  filename: remote,
                  content: content || "! running-config\n",
                  mode: "put",
                })
              }
            >
              TFTP Put
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run({
                  type: "copy_running_config_tftp",
                  host,
                  filename: remote || "running-config",
                  runningConfig:
                    content ||
                    `!\n! copy running-config tftp:\nhostname ${node.name}\n`,
                })
              }
            >
              copy running-config tftp:
            </button>
          </>
        )}
      </div>
      <label className="config-field">
        <span>Contenuto / editor</span>
        <textarea
          rows={8}
          value={content}
          disabled={busy}
          onChange={(e) => setContent(e.target.value)}
        />
      </label>
      <pre className="svc-log">{listing}</pre>
      {info && <p className="muted">{info}</p>}
    </div>
  );
}
