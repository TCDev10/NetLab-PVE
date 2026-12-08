import { useState } from "react";

import {
  configureService,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function RadiusServicePanel(props: ServicePanelProps) {
  const [clients, setClients] = useState([
    { name: "ap1", ip: "192.168.10.2", secret: "testing123" },
  ]);
  const [users, setUsers] = useState([
    { username: "student", password: "netlab" },
  ]);

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "radius",
        users,
        clients,
        authPort: 1812,
        acctPort: 1813,
      });
      props.onInfo("RADIUS configurato");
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
      const result = await startStopService(props.nodeId, "radius", !props.running);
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
      <h3>AAA RADIUS (FreeRADIUS)</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <h4>Client NAS</h4>
      <table className="config-table">
        <thead>
          <tr>
            <th>Nome</th>
            <th>IP</th>
            <th>Secret</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {clients.map((c, i) => (
            <tr key={i}>
              <td>
                <input
                  value={c.name}
                  onChange={(e) =>
                    setClients((rows) =>
                      rows.map((r, j) => (j === i ? { ...r, name: e.target.value } : r)),
                    )
                  }
                />
              </td>
              <td>
                <input
                  value={c.ip}
                  onChange={(e) =>
                    setClients((rows) =>
                      rows.map((r, j) => (j === i ? { ...r, ip: e.target.value } : r)),
                    )
                  }
                />
              </td>
              <td>
                <input
                  value={c.secret}
                  onChange={(e) =>
                    setClients((rows) =>
                      rows.map((r, j) =>
                        j === i ? { ...r, secret: e.target.value } : r,
                      ),
                    )
                  }
                />
              </td>
              <td>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setClients((rows) => rows.filter((_, j) => j !== i))}
                >
                  Elimina
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <button
        type="button"
        className="btn"
        onClick={() =>
          setClients((rows) => [...rows, { name: "nas", ip: "192.168.10.3", secret: "secret" }])
        }
      >
        + NAS
      </button>

      <h4>Utenti</h4>
      <table className="config-table">
        <thead>
          <tr>
            <th>Username</th>
            <th>Password</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {users.map((u, i) => (
            <tr key={i}>
              <td>
                <input
                  value={u.username}
                  onChange={(e) =>
                    setUsers((rows) =>
                      rows.map((r, j) =>
                        j === i ? { ...r, username: e.target.value } : r,
                      ),
                    )
                  }
                />
              </td>
              <td>
                <input
                  value={u.password}
                  onChange={(e) =>
                    setUsers((rows) =>
                      rows.map((r, j) =>
                        j === i ? { ...r, password: e.target.value } : r,
                      ),
                    )
                  }
                />
              </td>
              <td>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setUsers((rows) => rows.filter((_, j) => j !== i))}
                >
                  Elimina
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="config-actions">
        <button
          type="button"
          className="btn"
          onClick={() =>
            setUsers((rows) => [...rows, { username: "user", password: "pass" }])
          }
        >
          + Utente
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva config
        </button>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
