import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";

import {
  checkSystemReadiness,
  completeOnboarding,
  downloadAndInstallQemu,
  downloadApplianceImage,
  EngineEvents,
  importApplianceImage,
  openAccelInstructions,
  runOnboardingSmoke,
  tryInstallQemu,
  type DownloadProgress,
  type SystemReadiness,
} from "../../api/tauriClient";
import { useTopologyStore } from "../../store/useTopologyStore";

function statusIcon(status: string): string {
  switch (status) {
    case "ok":
      return "OK";
    case "fail":
      return "!!";
    case "warn":
      return "!!";
    default:
      return "..";
  }
}

function depsReady(ready: SystemReadiness | null): boolean {
  if (!ready) return false;
  const qemuOk = ready.checks.find((c) => c.id === "qemu")?.status === "ok";
  const applianceOk =
    ready.checks.find((c) => c.id === "appliance")?.status === "ok";
  const smokeOk = ready.checks.find((c) => c.id === "smoke")?.status === "ok";
  return Boolean(
    qemuOk &&
      applianceOk &&
      smokeOk &&
      ready.appliancePresent &&
      ready.warmSnapshotReady,
  );
}

interface Props {
  open: boolean;
  /** Called only after deps OK + complete_onboarding. */
  onReady: () => void;
}

type AutoPhase =
  | "idle"
  | "qemu"
  | "appliance"
  | "smoke"
  | "done"
  | "manual";

export function FirstRunWizardModal({ open: isOpen, onReady }: Props) {
  const startOrStopEngine = useTopologyStore((s) => s.startOrStopEngine);
  const [ready, setReady] = useState<SystemReadiness | null>(null);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);
  const [autoPhase, setAutoPhase] = useState<AutoPhase>("idle");
  const [autoLog, setAutoLog] = useState<string[]>([]);
  const autoStarted = useRef(false);

  const appendLog = useCallback((line: string) => {
    setAutoLog((prev) => [...prev.slice(-40), line]);
  }, []);

  const refresh = useCallback(async (): Promise<SystemReadiness | null> => {
    setChecking(true);
    setError(null);
    try {
      const r = await Promise.race([
        checkSystemReadiness(),
        new Promise<never>((_, reject) => {
          window.setTimeout(
            () =>
              reject(
                new Error(
                  "Timeout verifica sistema (20s). Controlla Host Agent / QEMU.",
                ),
              ),
            20_000,
          );
        }),
      ]);
      setReady(r);
      return r;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return null;
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    setReady(null);
    autoStarted.current = false;
    setAutoPhase("idle");
    setAutoLog([]);
    void refresh();
  }, [isOpen, refresh]);

  useEffect(() => {
    if (!isOpen) return;
    let un: (() => void) | undefined;
    void listen<DownloadProgress>(EngineEvents.downloadProgress, (ev) => {
      setProgress(ev.payload);
    }).then((fn) => {
      un = fn;
    });
    return () => un?.();
  }, [isOpen]);

  const runAutoInstall = useCallback(
    async (initial: SystemReadiness) => {
      setBusy(true);
      setError(null);
      try {
        let current = initial;

        const qemuOk =
          current.checks.find((c) => c.id === "qemu")?.status === "ok";
        if (!qemuOk) {
          setAutoPhase("qemu");
          appendLog("Download installer QEMU…");
          setProgress({
            bytesDownloaded: 0,
            totalBytes: null,
            percent: 0,
            phase: "starting",
          });
          try {
            const msg = await downloadAndInstallQemu();
            appendLog(msg);
          } catch (e) {
            appendLog(
              `Download QEMU fallito: ${e instanceof Error ? e.message : String(e)}. Provo winget…`,
            );
            const msg = await tryInstallQemu();
            appendLog(msg);
          }
          setProgress(null);
          const next = await refresh();
          if (!next) return;
          current = next;
          if (current.checks.find((c) => c.id === "qemu")?.status !== "ok") {
            setAutoPhase("manual");
            setError(
              "QEMU non ancora rilevato. Completa l'installer scaricato (o winget), poi usa «Riprova installazione».",
            );
            return;
          }
        }

        const applianceOk =
          current.checks.find((c) => c.id === "appliance")?.status === "ok";
        if (!applianceOk) {
          setAutoPhase("appliance");
          appendLog("Download appliance NetLab…");
          setProgress({
            bytesDownloaded: 0,
            totalBytes: null,
            percent: 0,
            phase: "starting",
          });
          const dest = await downloadApplianceImage();
          appendLog(`Appliance verificata: ${dest}`);
          setProgress(null);
          const next = await refresh();
          if (!next) return;
          current = next;
          if (
            current.checks.find((c) => c.id === "appliance")?.status !== "ok"
          ) {
            setAutoPhase("manual");
            setError(
              "Appliance non pronta. Scarica di nuovo o importa un .qcow2 locale.",
            );
            return;
          }
        }

        const smokeOk =
          current.checks.find((c) => c.id === "smoke")?.status === "ok";
        if (!smokeOk) {
          setAutoPhase("smoke");
          appendLog("Verifica avvio rapido (smoke)…");
          const r = await runOnboardingSmoke();
          appendLog(r.message);
          if (!r.success) {
            setAutoPhase("manual");
            setError(r.message);
            await refresh();
            return;
          }
          await refresh();
        }

        setAutoPhase("done");
        appendLog("Dipendenze locali pronte.");
        setInfo("Sistema pronto. Premi «Avvia NetLab» per entrare.");
      } catch (e) {
        setAutoPhase("manual");
        setError(e instanceof Error ? e.message : String(e));
        appendLog(`Errore: ${e instanceof Error ? e.message : String(e)}`);
      } finally {
        setBusy(false);
        setProgress(null);
      }
    },
    [appendLog, refresh],
  );

  useEffect(() => {
    if (!isOpen || !ready || autoStarted.current || checking) return;
    if (depsReady(ready)) {
      setAutoPhase("done");
      return;
    }
    autoStarted.current = true;
    void runAutoInstall(ready);
  }, [isOpen, ready, checking, runAutoInstall]);

  if (!isOpen) return null;

  const onImportLocal = async () => {
    setBusy(true);
    setError(null);
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "QEMU disk", extensions: ["qcow2", "img", "raw"] }],
      });
      if (!selected || Array.isArray(selected)) return;
      const dest = await importApplianceImage(selected);
      setInfo(`Importato: ${dest}`);
      appendLog(`Importato: ${dest}`);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const onDownload = async () => {
    setBusy(true);
    setError(null);
    setProgress({
      bytesDownloaded: 0,
      totalBytes: null,
      percent: 0,
      phase: "starting",
    });
    try {
      const dest = await downloadApplianceImage();
      setInfo(`Scaricato e verificato SHA-256: ${dest}`);
      appendLog(`Scaricato: ${dest}`);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  const onDownloadQemu = async () => {
    setBusy(true);
    setError(null);
    setProgress({
      bytesDownloaded: 0,
      totalBytes: null,
      percent: 0,
      phase: "starting",
    });
    try {
      const msg = await downloadAndInstallQemu();
      setInfo(msg);
      appendLog(msg);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      appendLog(
        `Errore download QEMU: ${e instanceof Error ? e.message : String(e)}`,
      );
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  const onSmoke = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await runOnboardingSmoke();
      setInfo(r.message);
      appendLog(r.message);
      if (r.success) await refresh();
      else setError(r.message);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const onLaunch = async () => {
    if (!depsReady(ready)) {
      setError("Completa installazione QEMU, appliance e smoke prima di avviare.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await completeOnboarding();
      try {
        await startOrStopEngine();
      } catch {
        /* engine start may fail until user starts manually — shell still OK */
      }
      onReady();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const mb =
    progress && progress.totalBytes
      ? `${(progress.bytesDownloaded / (1024 * 1024)).toFixed(1)} / ${(progress.totalBytes / (1024 * 1024)).toFixed(1)} MB`
      : progress
        ? `${(progress.bytesDownloaded / (1024 * 1024)).toFixed(1)} MB`
        : null;

  const platform = ready?.platform ?? "Windows";
  const canLaunch = depsReady(ready) && !busy && !checking;
  const phaseLabel =
    autoPhase === "qemu"
      ? "Download / installazione QEMU…"
      : autoPhase === "appliance"
        ? "Download appliance…"
        : autoPhase === "smoke"
          ? "Smoke test…"
          : autoPhase === "done"
            ? "Pronto"
            : autoPhase === "manual"
              ? "Intervento manuale richiesto"
              : "Preparazione…";

  return (
    <div className="deps-gate" role="dialog" aria-modal="true">
      <div className="modal first-run-wizard deps-wizard">
        <header className="modal-header">
          <h2>Dipendenze obbligatorie — NetLab PVE ({platform})</h2>
          <p className="muted">
            L&apos;applicazione si apre solo dopo QEMU, appliance e verifica
            avvio. Installazione automatica in corso dove possibile.
          </p>
        </header>
        <div className="modal-body">
          <div className="wizard-auto-status">
            <strong>{phaseLabel}</strong>
            {busy && (
              <div
                className="boot-progress-track"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={
                  progress?.percent != null
                    ? Math.min(100, progress.percent)
                    : 55
                }
              >
                <div
                  className={`boot-progress-fill${progress?.percent == null ? " boot-progress-pulse" : ""}`}
                  style={{
                    width: `${progress?.percent != null ? Math.min(100, progress.percent) : 55}%`,
                  }}
                />
              </div>
            )}
          </div>

          {!ready && (
            <div className="wizard-check-loading">
              <p className="muted">Verifica sistema in corso…</p>
            </div>
          )}
          {ready && checking ? (
            <p className="muted">Aggiornamento verifica…</p>
          ) : null}
          {ready?.checks.map((c) => (
            <div key={c.id} className={`wizard-check status-${c.status}`}>
              <span className="wizard-badge">[{statusIcon(c.status)}]</span>
              <div className="wizard-check-body">
                <strong>
                  {c.id === "accel" && "1. "}
                  {c.id === "qemu" && "2. "}
                  {c.id === "appliance" && "3. "}
                  {c.id === "smoke" && "4. "}
                  {c.title}: {c.detail}
                </strong>
                {c.actionable && <p className="muted">{c.actionable}</p>}
                {c.id === "accel" && c.status !== "ok" && (
                  <button
                    type="button"
                    className="btn"
                    disabled={busy}
                    onClick={() =>
                      void openAccelInstructions().then((m) => setInfo(m))
                    }
                  >
                    Istruzioni / Abilita WHPX
                  </button>
                )}
                {c.id === "qemu" && c.status !== "ok" && (
                  <div className="form-row">
                    <button
                      type="button"
                      className="btn primary"
                      disabled={busy}
                      onClick={() => void onDownloadQemu()}
                    >
                      Scarica QEMU
                    </button>
                    <button
                      type="button"
                      className="btn"
                      disabled={busy}
                      onClick={() =>
                        void tryInstallQemu().then((m) => {
                          setInfo(m);
                          appendLog(m);
                          void refresh();
                        })
                      }
                    >
                      Installa via winget
                    </button>
                  </div>
                )}
                {c.id === "appliance" && c.status !== "ok" && (
                  <div className="form-row appliance-actions">
                    <button
                      type="button"
                      className="btn primary"
                      disabled={busy}
                      onClick={() => void onDownload()}
                    >
                      Scarica Appliance ({ready.applianceSizeHintGb} GB)
                    </button>
                    <button
                      type="button"
                      className="btn"
                      disabled={busy}
                      onClick={() => void onImportLocal()}
                    >
                      Importa .qcow2 Locale
                    </button>
                    {ready.downloadUrl ? (
                      <p className="muted appliance-source">
                        Sorgente:{" "}
                        <a
                          href={ready.downloadUrl}
                          target="_blank"
                          rel="noreferrer"
                        >
                          {ready.downloadUrl}
                        </a>
                      </p>
                    ) : null}
                  </div>
                )}
                {c.id === "smoke" &&
                  ready.appliancePresent &&
                  c.status !== "ok" && (
                    <button
                      type="button"
                      className="btn"
                      disabled={busy}
                      onClick={() => void onSmoke()}
                    >
                      Esegui verifica avvio rapido
                    </button>
                  )}
              </div>
            </div>
          ))}

          {progress && (
            <div className="wizard-progress">
              <div className="wizard-progress-bar">
                <div
                  style={{
                    width: `${Math.min(100, progress.percent ?? 0)}%`,
                  }}
                />
              </div>
              <span className="muted">
                {progress.phase}
                {mb ? ` · ${mb}` : ""}
                {progress.percent != null
                  ? ` · ${progress.percent.toFixed(0)}%`
                  : ""}
              </span>
            </div>
          )}

          {autoLog.length > 0 && (
            <pre className="wizard-auto-log" aria-live="polite">
              {autoLog.join("\n")}
            </pre>
          )}

          {error && <p className="config-error">{error}</p>}
          {info && <p className="config-info">{info}</p>}
        </div>
        <footer className="modal-footer wizard-footer">
          <p className="muted wizard-hard-hint">
            Nessuna modalità «salta»: chiudi la finestra dell&apos;app per
            uscire.
          </p>
          <div className="form-row">
            <button
              type="button"
              className="btn"
              disabled={busy || checking}
              onClick={() => {
                autoStarted.current = false;
                void refresh().then((r) => {
                  if (r && !depsReady(r)) {
                    autoStarted.current = true;
                    void runAutoInstall(r);
                  }
                });
              }}
            >
              Riprova installazione
            </button>
            <button
              type="button"
              className="btn primary"
              disabled={!canLaunch}
              onClick={() => void onLaunch()}
            >
              Avvia NetLab PVE
            </button>
          </div>
        </footer>
      </div>
    </div>
  );
}
