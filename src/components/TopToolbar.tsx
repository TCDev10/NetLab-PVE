import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";

import { exportYamlIacFile, importYamlIacFile } from "../api/tauriClient";
import {
  IconPause,
  IconPlay,
  IconRedo,
  IconSettings,
  IconUndo,
  IconInspect,
  IconPdu,
  ToolIcon,
} from "../assets/icons/netlabIcons";
import { useActivityStore } from "../store/useActivityStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { useSimulationStore } from "../store/useSimulationStore";
import { useTopologyStore, type CanvasTool } from "../store/useTopologyStore";
import { LabSnapshotsPopover } from "./LabSnapshotsPopover";
import { LabTemplatesGalleryModal } from "./LabTemplatesGalleryModal";

const TOOLS: { id: CanvasTool; label: string; title: string }[] = [
  { id: "select", label: "Seleziona", title: "Seleziona / sposta nodi" },
  { id: "cable_auto", label: "Cavo Auto", title: "Cavo Auto-Connect" },
  { id: "copper", label: "Rame", title: "Cavo rame (selezione porte)" },
  { id: "fiber", label: "Fibra", title: "Cavo fibra" },
  { id: "serial", label: "Seriale", title: "Cavo seriale" },
  { id: "note", label: "Nota", title: "Aggiungi nota" },
  { id: "subnet", label: "Area Subnet", title: "Area subnet colorata" },
  { id: "delete", label: "Elimina", title: "Elimina selezione" },
];

export function TopToolbar() {
  const tool = useTopologyStore((s) => s.tool);
  const uiMode = useTopologyStore((s) => s.uiMode);
  const busy = useTopologyStore((s) => s.busy);
  const engineBusy = useTopologyStore((s) => s.engineBusy);
  const engineState = useTopologyStore((s) => s.engineStatus?.state);
  const topology = useTopologyStore((s) => s.topology);
  const projectPath = useTopologyStore((s) => s.engineStatus?.projectPath);
  const historyEpoch = useTopologyStore((s) => s.historyEpoch);
  const undo = useTopologyStore((s) => s.undo);
  const redo = useTopologyStore((s) => s.redo);
  const canUndo = useTopologyStore((s) => s.canUndo);
  const canRedo = useTopologyStore((s) => s.canRedo);

  const setTool = useTopologyStore((s) => s.setTool);
  const newProject = useTopologyStore((s) => s.newProject);
  const openProject = useTopologyStore((s) => s.openProject);
  const saveProject = useTopologyStore((s) => s.saveProject);
  const startOrStopEngine = useTopologyStore((s) => s.startOrStopEngine);
  const fastForward = useTopologyStore((s) => s.fastForward);
  const deleteSelection = useTopologyStore((s) => s.deleteSelection);

  const [galleryOpen, setGalleryOpen] = useState(false);
  const [snapshotsOpen, setSnapshotsOpen] = useState(false);
  void historyEpoch;

  const simEnabled = useSimulationStore((s) => s.enabled);
  const simBusy = useSimulationStore((s) => s.busy);
  const interaction = useSimulationStore((s) => s.interaction);
  const simplePduSourceId = useSimulationStore((s) => s.simplePduSourceId);
  const setEnabled = useSimulationStore((s) => s.setEnabled);
  const setInteraction = useSimulationStore((s) => s.setInteraction);
  const openComplexModal = useSimulationStore((s) => s.openComplexModal);
  const showSimulationTools = useSettingsStore((s) => s.showSimulationTools);
  const toolbarDensity = useSettingsStore((s) => s.toolbarDensity);
  const openSettings = useSettingsStore((s) => s.openSettings);

  const openWizard = useActivityStore((s) => s.openWizard);
  const openStudentPackage = useActivityStore((s) => s.openStudentPackage);
  const topologyLocked = useActivityStore(
    (s) => Boolean(s.session?.uiLocks?.lockTopologyEdit),
  );
  const activityMode = useActivityStore((s) => s.session?.mode);

  const engineRunning = engineState === "ready" || engineState === "running";
  const anyBusy = busy || simBusy;

  const handleOpen = async () => {
    const selected = await open({
      multiple: false,
      filters: [
        {
          name: "NetLab Topology",
          extensions: ["netlab.json", "netlab.yaml", "json", "yaml", "yml"],
        },
      ],
    });
    if (!selected || Array.isArray(selected)) return;
    await openProject(selected);
  };

  const handleSave = async (saveAs = false) => {
    if (!topology) return;
    let path = !saveAs ? projectPath : null;
    if (!path) {
      path = await save({
        defaultPath: `${topology.name}.netlab.json`,
        filters: [
          { name: "NetLab JSON", extensions: ["netlab.json"] },
          { name: "NetLab YAML", extensions: ["netlab.yaml"] },
        ],
      });
    }
    if (!path) return;
    await saveProject(path);
  };

  const handleExportYamlIac = async () => {
    if (!topology) return;
    const path = await save({
      defaultPath: `${topology.name}.netlab.yaml`,
      filters: [{ name: "NetLab YAML IaC", extensions: ["netlab.yaml", "yaml"] }],
    });
    if (!path) return;
    await exportYamlIacFile(path, topology);
  };

  const handleImportYamlIac = async () => {
    const selected = await open({
      multiple: false,
      filters: [
        {
          name: "NetLab YAML IaC",
          extensions: ["netlab.yaml", "yaml", "yml"],
        },
      ],
    });
    if (!selected || Array.isArray(selected)) return;
    const topo = await importYamlIacFile(selected, true);
    useTopologyStore.setState({
      topology: topo,
      selectedNodeId: null,
      selectedLinkId: null,
      error: null,
    });
  };

  const handleOpenActivity = async () => {
    const selected = await open({
      multiple: false,
      filters: [
        {
          name: "NetLab Activity",
          extensions: ["nlpka.json", "nlpka.yaml", "json", "yaml"],
        },
      ],
    });
    if (!selected || Array.isArray(selected)) return;
    const initial = await openStudentPackage(selected);
    if (initial) {
      useTopologyStore.setState({
        topology: initial,
        selectedNodeId: null,
        selectedLinkId: null,
        error: null,
      });
    }
  };

  return (
    <header
      className={`toolbar cpt-toolbar density-${toolbarDensity}`}
      role="toolbar"
      aria-label="Barra strumenti NetLab"
    >
      <div className="toolbar-brand" title="NetLab PVE">
        NetLab
      </div>

      <div className="toolbar-group" role="group" aria-label="File">
        <button
          type="button"
          disabled={anyBusy || topologyLocked}
          onClick={() => void newProject()}
        >
          Nuovo
        </button>
        <button
          type="button"
          disabled={anyBusy}
          onClick={() => void handleOpen()}
        >
          Apri
        </button>
        <button
          type="button"
          disabled={anyBusy || !topology}
          onClick={() => void handleSave(false)}
        >
          Salva
        </button>
        <button
          type="button"
          disabled={anyBusy || !topology}
          title="Esporta YAML dichiarativo (Containerlab-style)"
          onClick={() => void handleExportYamlIac()}
        >
          YAML IaC
        </button>
        <button
          type="button"
          disabled={anyBusy}
          title="Importa YAML dichiarativo e applica configurazioni"
          onClick={() => void handleImportYamlIac()}
        >
          Importa YAML
        </button>
        <button
          type="button"
          disabled={anyBusy}
          title="File > Apri Laboratorio di Esempio"
          onClick={() => setGalleryOpen(true)}
        >
          Lab di Esempio
        </button>
      </div>

      <div className="toolbar-group" role="group" aria-label="Cronologia">
        <button
          type="button"
          className="tool-icon-btn"
          disabled={anyBusy || topologyLocked || !canUndo()}
          title="Annulla (Ctrl+Z)"
          onClick={() => void undo()}
        >
          <IconUndo />
          <span className="tool-label">Undo</span>
        </button>
        <button
          type="button"
          className="tool-icon-btn"
          disabled={anyBusy || topologyLocked || !canRedo()}
          title="Ripeti (Ctrl+Y)"
          onClick={() => void redo()}
        >
          <IconRedo />
          <span className="tool-label">Redo</span>
        </button>
        <button
          type="button"
          disabled={anyBusy || !topology}
          title="Snapshot Laboratorio — checkpoint topologia + stato guest"
          onClick={() => setSnapshotsOpen((v) => !v)}
        >
          Snapshot
        </button>
      </div>

      <div className="toolbar-group tools" role="group" aria-label="Strumenti">
        {TOOLS.map((t) => (
          <button
            key={t.id}
            type="button"
            title={t.title}
            className={`tool-icon-btn${tool === t.id ? " active" : ""}`}
            disabled={anyBusy || (topologyLocked && t.id !== "select")}
            onClick={() => {
              if (t.id === "delete") {
                if (topologyLocked) return;
                void deleteSelection();
                return;
              }
              setInteraction("none");
              setTool(t.id);
            }}
          >
            <ToolIcon tool={t.id} />
            <span className="tool-label">{t.label}</span>
          </button>
        ))}
      </div>

      <div className="mode-toggle" role="group" aria-label="Modalità">
        <button
          type="button"
          className={!simEnabled && uiMode !== "simulation" ? "active" : ""}
          disabled={anyBusy}
          onClick={() => void setEnabled(false)}
        >
          Realtime
        </button>
        <button
          type="button"
          className={simEnabled || uiMode === "simulation" ? "active" : ""}
          disabled={anyBusy}
          onClick={() => void setEnabled(true)}
        >
          Simulation
        </button>
      </div>

      {simEnabled && showSimulationTools ? (
        <div
          className="toolbar-group sim-tools"
          role="group"
          aria-label="Simulation tools"
        >
          <button
            type="button"
            title={
              interaction === "simple_pdu" && simplePduSourceId
                ? "Clicca il nodo destinazione"
                : "Simple PDU — clicca sorgente poi destinazione"
            }
            className={`tool-icon-btn${interaction === "simple_pdu" ? " active" : ""}`}
            disabled={anyBusy || !topology}
            onClick={() => {
              setTool("select");
              setInteraction(
                interaction === "simple_pdu" ? "none" : "simple_pdu",
              );
            }}
          >
            <IconPdu />
            <span className="tool-label">Simple PDU</span>
          </button>
          <button
            type="button"
            title="Complex PDU — protocollo, porte, TTL, size"
            className="tool-icon-btn"
            disabled={anyBusy || !topology}
            onClick={() => {
              setInteraction("none");
              openComplexModal(true);
            }}
          >
            <IconPdu />
            <span className="tool-label">Complex PDU</span>
          </button>
          <button
            type="button"
            title="Inspect Tool (Lente) — tabelle ARP/MAC/Routing/NAT"
            className={`tool-icon-btn${interaction === "inspect" ? " active" : ""}`}
            disabled={anyBusy || !topology}
            onClick={() => {
              setTool("select");
              setInteraction(interaction === "inspect" ? "none" : "inspect");
            }}
          >
            <IconInspect />
            <span className="tool-label">Lente</span>
          </button>
        </div>
      ) : null}

      <button
        type="button"
        disabled={anyBusy || !topology}
        title="Aggiorna convergenza/lease su tutti i nodi"
        onClick={() => void fastForward()}
      >
        Fast Forward
      </button>

      <div className="toolbar-group" role="group" aria-label="Attività">
        <button
          type="button"
          disabled={anyBusy || !topology}
          title="Activity Wizard — crea laboratorio valutato (.nlpka)"
          onClick={() => topology && openWizard(topology)}
        >
          Activity Wizard
        </button>
        <button
          type="button"
          disabled={anyBusy}
          title="Apri attività studente (.nlpka)"
          onClick={() => void handleOpenActivity()}
        >
          Apri Attività
        </button>
        {activityMode && activityMode !== "none" ? (
          <span className="muted activity-mode-badge">{activityMode}</span>
        ) : null}
      </div>

      <div className="toolbar-spacer" />

      <button
        type="button"
        className="tool-icon-btn"
        title="Impostazioni (Ctrl+,)"
        onClick={() => openSettings()}
      >
        <IconSettings />
        <span className="tool-label">Impostazioni</span>
      </button>

      <button
        type="button"
        className="primary tool-icon-btn engine-btn"
        disabled={engineBusy}
        onClick={() => void startOrStopEngine()}
      >
        {engineRunning ? <IconPause /> : <IconPlay />}
        <span className="tool-label">
          {engineBusy
            ? "Motore…"
            : engineRunning
              ? "Sospendi Motore"
              : "Avvia Motore"}
        </span>
      </button>

      {snapshotsOpen ? (
        <LabSnapshotsPopover
          open={snapshotsOpen}
          onClose={() => setSnapshotsOpen(false)}
        />
      ) : null}
      <LabTemplatesGalleryModal
        open={galleryOpen}
        onClose={() => setGalleryOpen(false)}
      />
    </header>
  );
}
