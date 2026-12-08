import { save } from "@tauri-apps/plugin-dialog";

import { useActivityStore } from "../../store/useActivityStore";
import { useTopologyStore } from "../../store/useTopologyStore";

export function ActivityWizardModal() {
  const open = useActivityStore((s) => s.wizardOpen);
  const draft = useActivityStore((s) => s.draft);
  const selected = useActivityStore((s) => s.selectedRuleIds);
  const password = useActivityStore((s) => s.password);
  const busy = useActivityStore((s) => s.busy);
  const error = useActivityStore((s) => s.error);
  const closeWizard = useActivityStore((s) => s.closeWizard);
  const captureSolution = useActivityStore((s) => s.captureSolution);
  const captureInitial = useActivityStore((s) => s.captureInitial);
  const savePackage = useActivityStore((s) => s.savePackage);
  const toggleRule = useActivityStore((s) => s.toggleRule);
  const setRulePoints = useActivityStore((s) => s.setRulePoints);
  const setPassword = useActivityStore((s) => s.setPassword);
  const setUiLock = useActivityStore((s) => s.setUiLock);
  const setInstructions = useActivityStore((s) => s.setInstructions);
  const setTitle = useActivityStore((s) => s.setTitle);
  const setTimerMinutes = useActivityStore((s) => s.setTimerMinutes);
  const topology = useTopologyStore((s) => s.topology);

  if (!open || !draft) return null;

  const totalPts = draft.rules
    .filter((r) => selected.has(r.id))
    .reduce((a, r) => a + r.points, 0);

  const handleSave = async () => {
    const path = await save({
      defaultPath: `${draft.metadata.title || "attivita"}.nlpka.json`,
      filters: [
        { name: "NetLab Activity JSON", extensions: ["nlpka.json"] },
        { name: "NetLab Activity YAML", extensions: ["nlpka.yaml"] },
      ],
    });
    if (!path) return;
    await savePackage(path);
  };

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        className="modal modal-wide activity-wizard"
        role="dialog"
        aria-labelledby="activity-wizard-title"
      >
        <h3 id="activity-wizard-title">
          Activity Wizard — Configurazione Laboratorio Valutato
        </h3>

        {error ? (
          <div className="banner" role="alert">
            {error}
          </div>
        ) : null}

        <div className="activity-wizard-meta">
          <label>
            Titolo
            <input
              type="text"
              value={draft.metadata.title}
              onChange={(e) => setTitle(e.target.value)}
            />
          </label>
          <label className="activity-instructions">
            Traccia / istruzioni (Markdown o HTML)
            <textarea
              rows={4}
              value={draft.metadata.instructions}
              onChange={(e) => setInstructions(e.target.value)}
              placeholder="Descrivi l'esercizio per lo studente…"
            />
          </label>
        </div>

        <div className="activity-wizard-grid">
          <section>
            <h4>Criteri di Valutazione (Tot: {totalPts}pt)</h4>
            <ul className="activity-rule-list">
              {draft.rules.length === 0 ? (
                <li className="muted">
                  Cattura la soluzione per rilevare requisiti dalla rete.
                </li>
              ) : (
                draft.rules.map((rule) => (
                  <li key={rule.id}>
                    <label className="activity-rule-row">
                      <input
                        type="checkbox"
                        checked={selected.has(rule.id)}
                        onChange={() => toggleRule(rule.id)}
                      />
                      <span className="activity-rule-name">{rule.name}</span>
                      <input
                        type="number"
                        min={0}
                        className="activity-pts"
                        value={rule.points}
                        onChange={(e) =>
                          setRulePoints(rule.id, Number(e.target.value) || 0)
                        }
                        aria-label={`Punti per ${rule.name}`}
                      />
                      <span className="muted">pt</span>
                    </label>
                  </li>
                ))
              )}
            </ul>
          </section>

          <section>
            <h4>Vincoli Interfaccia Studente</h4>
            <label className="activity-lock-row">
              <input
                type="checkbox"
                checked={draft.uiLocks.hideConfigTab}
                onChange={(e) => setUiLock("hideConfigTab", e.target.checked)}
              />
              Nascondi scheda Config (solo CLI)
            </label>
            <label className="activity-lock-row">
              <input
                type="checkbox"
                checked={draft.uiLocks.hideDesktopTab}
                onChange={(e) => setUiLock("hideDesktopTab", e.target.checked)}
              />
              Nascondi scheda Desktop
            </label>
            <label className="activity-lock-row">
              <input
                type="checkbox"
                checked={draft.uiLocks.hideServicesTab}
                onChange={(e) => setUiLock("hideServicesTab", e.target.checked)}
              />
              Nascondi scheda Services
            </label>
            <label className="activity-lock-row">
              <input
                type="checkbox"
                checked={draft.uiLocks.lockTopologyEdit}
                onChange={(e) =>
                  setUiLock("lockTopologyEdit", e.target.checked)
                }
              />
              Blocca modifica cavi/nodi
            </label>

            <div className="activity-timer-pwd">
              <label>
                Timer (min)
                <input
                  type="number"
                  min={0}
                  value={draft.metadata.timerMinutes ?? ""}
                  onChange={(e) => {
                    const v = e.target.value;
                    setTimerMinutes(v === "" ? null : Number(v) || null);
                  }}
                />
              </label>
              <label>
                Pwd docente
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="******"
                  autoComplete="new-password"
                />
              </label>
            </div>
          </section>
        </div>

        <div className="modal-actions">
          <button
            type="button"
            disabled={busy || !topology}
            onClick={() => topology && captureInitial(topology)}
          >
            Cattura Stato Iniziale
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void captureSolution()}
          >
            Cattura Soluzione
          </button>
          <button
            type="button"
            className="primary"
            disabled={busy || selected.size === 0}
            onClick={() => void handleSave()}
          >
            Salva Attività .nlpka
          </button>
          <button type="button" disabled={busy} onClick={closeWizard}>
            Chiudi
          </button>
        </div>
      </div>
    </div>
  );
}
