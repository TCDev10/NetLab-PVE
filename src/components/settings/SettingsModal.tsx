import { useState } from "react";

import {
  useSettingsStore,
  type EngineModePref,
  type ToolbarDensity,
  type UiTheme,
} from "../../store/useSettingsStore";

export function SettingsModal() {
  const open = useSettingsStore((s) => s.settingsOpen);
  const closeSettings = useSettingsStore((s) => s.closeSettings);
  const theme = useSettingsStore((s) => s.theme);
  const engineMode = useSettingsStore((s) => s.engineMode);
  const remoteEndpoint = useSettingsStore((s) => s.remoteEndpoint);
  const remoteNodeName = useSettingsStore((s) => s.remoteNodeName);
  const remoteApiTokenId = useSettingsStore((s) => s.remoteApiTokenId);
  const remoteApiTokenSecret = useSettingsStore((s) => s.remoteApiTokenSecret);
  const remoteHostAgentPort = useSettingsStore((s) => s.remoteHostAgentPort);
  const showSimulationTools = useSettingsStore((s) => s.showSimulationTools);
  const toolbarDensity = useSettingsStore((s) => s.toolbarDensity);
  const patch = useSettingsStore((s) => s.patch);
  const applyEngineMode = useSettingsStore((s) => s.applyEngineMode);

  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  if (!open) return null;

  const onApplyEngine = async () => {
    setBusy(true);
    setErr(null);
    setMsg(null);
    try {
      await applyEngineMode();
      setMsg(
        engineMode === "local"
          ? "Motore impostato su locale (QEMU embedded)."
          : "Motore impostato su Proxmox remoto.",
      );
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true">
      <div className="modal settings-modal">
        <header className="modal-header">
          <h2>Impostazioni</h2>
          <button
            type="button"
            className="btn ghost"
            onClick={() => closeSettings()}
          >
            Chiudi
          </button>
        </header>
        <div className="modal-body settings-body">
          <section className="settings-section">
            <h3>Tema</h3>
            <p className="muted">
              CPT riprende il chrome Packet Tracer; New è un tema moderno
              distinto.
            </p>
            <div className="form-row theme-picker">
              <label className={`theme-card${theme === "cpt" ? " active" : ""}`}>
                <input
                  type="radio"
                  name="theme"
                  checked={theme === "cpt"}
                  onChange={() => patch({ theme: "cpt" satisfies UiTheme })}
                />
                <span>CPT</span>
              </label>
              <label className={`theme-card${theme === "new" ? " active" : ""}`}>
                <input
                  type="radio"
                  name="theme"
                  checked={theme === "new"}
                  onChange={() => patch({ theme: "new" satisfies UiTheme })}
                />
                <span>New</span>
              </label>
            </div>
          </section>

          <section className="settings-section">
            <h3>Motore</h3>
            <p className="muted">
              Il motore remoto Proxmox si configura qui dopo l&apos;onboarding
              locale obbligatorio.
            </p>
            <div className="form-row">
              <label>
                <input
                  type="radio"
                  name="engine"
                  checked={engineMode === "local"}
                  onChange={() =>
                    patch({ engineMode: "local" satisfies EngineModePref })
                  }
                />{" "}
                Locale (QEMU)
              </label>
              <label>
                <input
                  type="radio"
                  name="engine"
                  checked={engineMode === "remote_proxmox"}
                  onChange={() =>
                    patch({
                      engineMode: "remote_proxmox" satisfies EngineModePref,
                    })
                  }
                />{" "}
                Remoto Proxmox
              </label>
            </div>
            {engineMode === "remote_proxmox" && (
              <div className="settings-remote-grid">
                <label>
                  Endpoint
                  <input
                    value={remoteEndpoint}
                    onChange={(e) =>
                      patch({ remoteEndpoint: e.target.value })
                    }
                    placeholder="https://pve.example:8006"
                  />
                </label>
                <label>
                  Nodo
                  <input
                    value={remoteNodeName}
                    onChange={(e) =>
                      patch({ remoteNodeName: e.target.value })
                    }
                  />
                </label>
                <label>
                  Token ID
                  <input
                    value={remoteApiTokenId}
                    onChange={(e) =>
                      patch({ remoteApiTokenId: e.target.value })
                    }
                    autoComplete="off"
                  />
                </label>
                <label>
                  Token secret
                  <input
                    type="password"
                    value={remoteApiTokenSecret}
                    onChange={(e) =>
                      patch({ remoteApiTokenSecret: e.target.value })
                    }
                    autoComplete="off"
                  />
                </label>
                <label>
                  Host Agent port
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={remoteHostAgentPort}
                    onChange={(e) =>
                      patch({
                        remoteHostAgentPort: Number(e.target.value) || 7788,
                      })
                    }
                  />
                </label>
              </div>
            )}
            <button
              type="button"
              className="btn primary"
              disabled={busy}
              onClick={() => void onApplyEngine()}
            >
              Applica motore
            </button>
          </section>

          <section className="settings-section">
            <h3>Interfaccia</h3>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={showSimulationTools}
                onChange={(e) =>
                  patch({ showSimulationTools: e.target.checked })
                }
              />
              Mostra strumenti Simulation
            </label>
            <label>
              Densità toolbar
              <select
                value={toolbarDensity}
                onChange={(e) =>
                  patch({
                    toolbarDensity: e.target.value as ToolbarDensity,
                  })
                }
              >
                <option value="comfortable">Comoda</option>
                <option value="compact">Compatta</option>
              </select>
            </label>
            <p className="muted">Lingua interfaccia: Italiano</p>
          </section>

          {err && <p className="config-error">{err}</p>}
          {msg && <p className="config-info">{msg}</p>}
        </div>
        <footer className="modal-footer">
          <span className="muted">Scorciatoia: Ctrl+,</span>
          <button type="button" className="btn" onClick={() => closeSettings()}>
            Chiudi
          </button>
        </footer>
      </div>
    </div>
  );
}
