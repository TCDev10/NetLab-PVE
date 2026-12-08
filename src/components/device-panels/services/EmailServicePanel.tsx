import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function EmailServicePanel(props: ServicePanelProps) {
  const [domain, setDomain] = useState("netlab.it");
  const [users, setUsers] = useState("alice:alice\nbob:bob");

  const mailboxes = () =>
    users
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean)
      .map((l) => {
        const [username, password] = l.split(":");
        return {
          username: (username ?? "").trim(),
          password: (password ?? username ?? "").trim(),
        };
      })
      .filter((m) => m.username);

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "email",
        domain,
        smtpPort: 25,
        pop3Port: 110,
        mailboxes: mailboxes(),
      });
      props.onInfo(`Email dominio ${domain} · ${mailboxes().length} caselle`);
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
        "email",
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

  return (
    <div className="svc-panel">
      <h3>Email (SMTP / POP3)</h3>
      <p className="muted">
        Demone Python SMTP:25 + POP3:110 · caselle file-backed
      </p>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <label className="config-field">
        <span>Dominio</span>
        <input
          value={domain}
          disabled={props.busy}
          onChange={(e) => setDomain(e.target.value)}
        />
      </label>
      <label className="config-field">
        <span>Caselle (user:password per riga)</span>
        <textarea
          rows={4}
          value={users}
          disabled={props.busy}
          onChange={(e) => setUsers(e.target.value)}
        />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva caselle
        </button>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
