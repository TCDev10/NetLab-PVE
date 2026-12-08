import { useCallback, useEffect, useRef, useState } from "react";

import { checkSystemReadiness } from "./api/tauriClient";
import { ActivityWizardModal } from "./components/activity/ActivityWizardModal";
import { StudentActivityDrawer } from "./components/activity/StudentActivityDrawer";
import { BootSplash } from "./components/BootSplash";
import { DeviceCatalogSidebar } from "./components/DeviceCatalogSidebar";
import { DeviceDrawer } from "./components/DeviceDrawer";
import { LinkDegradationPopover } from "./components/LinkDegradationPopover";
import { LogicalCanvas } from "./components/LogicalCanvas";
import { FirstRunWizardModal } from "./components/onboarding/FirstRunWizardModal";
import { PortSelectModal } from "./components/PortSelectModal";
import { SettingsModal } from "./components/settings/SettingsModal";
import { ComplexPduModal } from "./components/simulation/ComplexPduModal";
import { InspectToolPopover } from "./components/simulation/InspectToolPopover";
import { PduInformationModal } from "./components/simulation/PduInformationModal";
import { ProtocolFilterModal } from "./components/simulation/ProtocolFilterModal";
import { SimulationPanel } from "./components/simulation/SimulationPanel";
import { StatusBar } from "./components/StatusBar";
import { TopToolbar } from "./components/TopToolbar";
import { useActivityStore } from "./store/useActivityStore";
import { useIotStore } from "./store/useIotStore";
import { useSettingsStore } from "./store/useSettingsStore";
import { useSimulationStore } from "./store/useSimulationStore";
import { useTopologyStore } from "./store/useTopologyStore";
import "./styles/app.css";

const BOOT_TIMEOUT_MS = 12_000;

type BootPhase = "loading" | "blocked" | "ready" | "error";

export default function App() {
  const hydrateEngine = useTopologyStore((s) => s.hydrateEngine);
  const bindBackendEvents = useTopologyStore((s) => s.bindBackendEvents);
  const newProject = useTopologyStore((s) => s.newProject);
  const error = useTopologyStore((s) => s.error);
  const setError = useTopologyStore((s) => s.setError);
  const busy = useTopologyStore((s) => s.busy);
  const simEnabled = useSimulationStore((s) => s.enabled);
  const bindCaptureEvents = useSimulationStore((s) => s.bindCaptureEvents);
  const bindIotEvents = useIotStore((s) => s.bindEvents);
  const pollIot = useIotStore((s) => s.pollOnce);
  const brokerNodeId = useIotStore((s) => s.brokerNodeId);
  const hydrateActivity = useActivityStore((s) => s.hydrate);
  const hydrateSettings = useSettingsStore((s) => s.hydrate);
  const showSimulationTools = useSettingsStore((s) => s.showSimulationTools);

  const [bootPhase, setBootPhase] = useState<BootPhase>("loading");
  const [bootProgress, setBootProgress] = useState(5);
  const [bootLabel, setBootLabel] = useState("Avvio NetLab PVE…");
  const [bootError, setBootError] = useState<string | null>(null);
  const [bootToken, setBootToken] = useState(0);

  const unsubsRef = useRef<Array<() => void>>([]);

  const clearUnsubs = useCallback(() => {
    for (const u of unsubsRef.current) {
      try {
        u();
      } catch {
        /* ignore */
      }
    }
    unsubsRef.current = [];
  }, []);

  const runBoot = useCallback(async () => {
    clearUnsubs();
    hydrateSettings();
    setBootPhase("loading");
    setBootError(null);
    setBootProgress(8);
    setBootLabel("Connessione al motore…");

    let timedOut = false;
    const timer = window.setTimeout(() => {
      timedOut = true;
      setBootPhase("error");
      setBootError(
        "Avvio troppo lento (timeout 12s). Verifica WebView2 e riprova.",
      );
    }, BOOT_TIMEOUT_MS);

    try {
      await hydrateEngine();
      if (timedOut) return;
      setBootProgress(30);
      setBootLabel("Sessione attività…");

      await hydrateActivity();
      if (timedOut) return;
      setBootProgress(55);
      setBootLabel("Eventi backend…");

      const unEngine = await bindBackendEvents();
      const unCapture = await bindCaptureEvents();
      const unIot = await bindIotEvents();
      unsubsRef.current.push(unEngine, unCapture, unIot);
      if (timedOut) return;
      setBootProgress(75);
      setBootLabel("Prontezza sistema…");

      let shouldWizard = true;
      try {
        const readiness = await Promise.race([
          checkSystemReadiness(),
          new Promise<null>((resolve) => {
            window.setTimeout(() => resolve(null), 8_000);
          }),
        ]);
        if (readiness) {
          shouldWizard = Boolean(readiness.shouldShowWizard);
        }
      } catch {
        shouldWizard = true;
      }
      if (timedOut) return;
      setBootProgress(90);

      if (shouldWizard) {
        window.clearTimeout(timer);
        setBootLabel("Installazione dipendenze obbligatorie…");
        setBootProgress(100);
        setBootPhase("blocked");
        return;
      }

      setBootLabel("Preparazione laboratorio…");
      if (!useTopologyStore.getState().topology) {
        await newProject("Nuovo laboratorio");
      }
      if (timedOut) return;

      setBootProgress(100);
      setBootLabel("Pronto");
      setBootPhase("ready");
    } catch (e) {
      if (timedOut) return;
      setBootPhase("error");
      setBootError(
        e instanceof Error ? e.message : "Avvio interfaccia fallito",
      );
    } finally {
      window.clearTimeout(timer);
    }
  }, [
    bindBackendEvents,
    bindCaptureEvents,
    bindIotEvents,
    clearUnsubs,
    hydrateActivity,
    hydrateEngine,
    hydrateSettings,
    newProject,
  ]);

  useEffect(() => {
    void runBoot();
    return () => {
      clearUnsubs();
    };
  }, [bootToken, runBoot, clearUnsubs]);

  const enterShellAfterDeps = useCallback(async () => {
    setBootPhase("loading");
    setBootLabel("Preparazione laboratorio…");
    setBootProgress(92);
    try {
      if (!useTopologyStore.getState().topology) {
        await newProject("Nuovo laboratorio");
      }
      setBootProgress(100);
      setBootPhase("ready");
    } catch (e) {
      setBootPhase("error");
      setBootError(
        e instanceof Error ? e.message : "Impossibile aprire il laboratorio",
      );
    }
  }, [newProject]);

  useEffect(() => {
    if (!brokerNodeId || bootPhase !== "ready") return;
    const id = setInterval(() => void pollIot(), 2000);
    return () => clearInterval(id);
  }, [brokerNodeId, pollIot, bootPhase]);

  useEffect(() => {
    if (bootPhase !== "ready") return;
    const onKey = (ev: KeyboardEvent) => {
      const target = ev.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      if (
        tag === "input" ||
        tag === "textarea" ||
        tag === "select" ||
        target?.isContentEditable
      ) {
        return;
      }
      if (ev.key === "," && (ev.ctrlKey || ev.metaKey)) {
        ev.preventDefault();
        useSettingsStore.getState().openSettings();
        return;
      }
      const mod = ev.ctrlKey || ev.metaKey;
      if (!mod) return;
      const key = ev.key.toLowerCase();
      if (key === "z" && !ev.shiftKey) {
        ev.preventDefault();
        void useTopologyStore.getState().undo();
      } else if (key === "y" || (key === "z" && ev.shiftKey)) {
        ev.preventDefault();
        void useTopologyStore.getState().redo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [bootPhase]);

  if (bootPhase === "blocked") {
    return (
      <FirstRunWizardModal open onReady={() => void enterShellAfterDeps()} />
    );
  }

  if (bootPhase !== "ready") {
    return (
      <BootSplash
        progress={bootProgress}
        label={bootLabel}
        error={bootError}
        onRetry={() => setBootToken((n) => n + 1)}
      />
    );
  }

  return (
    <div className="app-shell">
      <TopToolbar />

      <div className="main-area">
        <DeviceCatalogSidebar />

        <section className="workspace" aria-label="Workspace topologia">
          {error ? (
            <div className="banner" role="alert">
              <span>{error}</span>
              <button type="button" onClick={() => setError(null)}>
                Chiudi
              </button>
            </div>
          ) : null}

          {busy ? (
            <div className="workspace-loading">Operazione IPC in corso…</div>
          ) : null}

          <div
            className={`workspace-canvas-row${simEnabled && showSimulationTools ? " with-sim" : ""}`}
          >
            <LogicalCanvas />
            {showSimulationTools ? <SimulationPanel /> : null}
          </div>
          <LinkDegradationPopover />
          <DeviceDrawer />
        </section>
      </div>

      <StatusBar />
      <PortSelectModal />
      <ComplexPduModal />
      <ProtocolFilterModal />
      <PduInformationModal />
      <InspectToolPopover />
      <ActivityWizardModal />
      <StudentActivityDrawer />
      <SettingsModal />
    </div>
  );
}
