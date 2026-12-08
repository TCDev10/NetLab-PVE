import { useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

type Folder = "inbox" | "sent" | "compose";

export function EmailClientApp({ node }: DesktopAppProps) {
  const [name, setName] = useState(node.name);
  const [address, setAddress] = useState("alice@netlab.it");
  const [pop3, setPop3] = useState("192.168.20.1");
  const [smtp, setSmtp] = useState("192.168.20.1");
  const [password, setPassword] = useState("alice");
  const [folder, setFolder] = useState<Folder>("inbox");
  const [to, setTo] = useState("bob@netlab.it");
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [inbox, setInbox] = useState("");
  const [sentLog, setSentLog] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [info, setInfo] = useState<string | null>(null);

  const send = async () => {
    setBusy(true);
    setInfo(null);
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "email_send",
          smtpHost: smtp,
          smtpPort: 25,
          from: address,
          to,
          subject,
          body,
        },
      });
      if (isGuestActionResult(raw)) {
        setInfo(raw.message);
        setSentLog((s) => [`→ ${to}: ${subject}`, ...s].slice(0, 20));
        setFolder("sent");
      }
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const fetchMail = async () => {
    setBusy(true);
    setInfo(null);
    try {
      const user = address.split("@")[0] || "alice";
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "email_fetch",
          pop3Host: pop3,
          pop3Port: 110,
          username: user,
          password,
        },
      });
      if (isGuestActionResult(raw)) {
        setInbox(raw.stdout || "(vuota)");
        setInfo(raw.message);
        setFolder("inbox");
      }
    } catch (e) {
      setInfo(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="email-app">
      <h3>Email Client</h3>
      <div className="fw-grid">
        <label>
          Nome
          <input value={name} onChange={(e) => setName(e.target.value)} disabled={busy} />
        </label>
        <label>
          Indirizzo
          <input value={address} onChange={(e) => setAddress(e.target.value)} disabled={busy} />
        </label>
        <label>
          POP3
          <input value={pop3} onChange={(e) => setPop3(e.target.value)} disabled={busy} />
        </label>
        <label>
          SMTP
          <input value={smtp} onChange={(e) => setSmtp(e.target.value)} disabled={busy} />
        </label>
        <label>
          Password
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            disabled={busy}
          />
        </label>
      </div>
      <div className="form-row">
        <button type="button" className={folder === "inbox" ? "btn primary" : "btn"} disabled={busy} onClick={() => void fetchMail()}>
          Posta in arrivo
        </button>
        <button type="button" className={folder === "sent" ? "btn primary" : "btn"} disabled={busy} onClick={() => setFolder("sent")}>
          Inviata
        </button>
        <button type="button" className={folder === "compose" ? "btn primary" : "btn"} disabled={busy} onClick={() => setFolder("compose")}>
          Scrivi
        </button>
      </div>
      {folder === "inbox" && <pre className="svc-log">{inbox || "Premi «Posta in arrivo» per POP3 RETR"}</pre>}
      {folder === "sent" && (
        <ul className="email-sent">
          {sentLog.length === 0 ? <li className="muted">Nessun inviato in questa sessione</li> : sentLog.map((l) => <li key={l}>{l}</li>)}
        </ul>
      )}
      {folder === "compose" && (
        <div className="email-compose">
          <label>
            A
            <input value={to} onChange={(e) => setTo(e.target.value)} disabled={busy} />
          </label>
          <label>
            Oggetto
            <input value={subject} onChange={(e) => setSubject(e.target.value)} disabled={busy} />
          </label>
          <textarea rows={8} value={body} onChange={(e) => setBody(e.target.value)} disabled={busy} />
          <button type="button" className="btn primary" disabled={busy || !to} onClick={() => void send()}>
            Invia (SMTP)
          </button>
        </div>
      )}
      {info && <p className="muted">{info}</p>}
    </div>
  );
}
