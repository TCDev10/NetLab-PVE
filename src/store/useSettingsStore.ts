import { create } from "zustand";

import { setEngineTarget } from "../api/tauriClient";

export type UiTheme = "cpt" | "new";
export type EngineModePref = "local" | "remote_proxmox";
export type ToolbarDensity = "comfortable" | "compact";

export interface AppSettings {
  theme: UiTheme;
  engineMode: EngineModePref;
  remoteEndpoint: string;
  remoteNodeName: string;
  remoteApiTokenId: string;
  remoteApiTokenSecret: string;
  remoteHostAgentPort: number;
  showSimulationTools: boolean;
  toolbarDensity: ToolbarDensity;
}

const STORAGE_KEY = "netlab.pve.settings.v1";

const DEFAULTS: AppSettings = {
  theme: "cpt",
  engineMode: "local",
  remoteEndpoint: "https://127.0.0.1:8006",
  remoteNodeName: "pve",
  remoteApiTokenId: "",
  remoteApiTokenSecret: "",
  remoteHostAgentPort: 7788,
  showSimulationTools: true,
  toolbarDensity: "comfortable",
};

function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULTS };
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return { ...DEFAULTS, ...parsed };
  } catch {
    return { ...DEFAULTS };
  }
}

function persist(settings: AppSettings): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
}

function applyTheme(theme: UiTheme): void {
  document.documentElement.setAttribute("data-theme", theme);
}

interface SettingsState extends AppSettings {
  settingsOpen: boolean;
  hydrated: boolean;
  hydrate: () => void;
  openSettings: () => void;
  closeSettings: () => void;
  patch: (partial: Partial<AppSettings>) => void;
  setTheme: (theme: UiTheme) => void;
  applyEngineMode: () => Promise<void>;
}

export const useSettingsStore = create<SettingsState>((set, get) => ({
  ...DEFAULTS,
  settingsOpen: false,
  hydrated: false,

  hydrate: () => {
    const s = loadSettings();
    applyTheme(s.theme);
    set({ ...s, hydrated: true });
  },

  openSettings: () => set({ settingsOpen: true }),
  closeSettings: () => set({ settingsOpen: false }),

  patch: (partial) => {
    const next = { ...get(), ...partial };
    const settings: AppSettings = {
      theme: next.theme,
      engineMode: next.engineMode,
      remoteEndpoint: next.remoteEndpoint,
      remoteNodeName: next.remoteNodeName,
      remoteApiTokenId: next.remoteApiTokenId,
      remoteApiTokenSecret: next.remoteApiTokenSecret,
      remoteHostAgentPort: next.remoteHostAgentPort,
      showSimulationTools: next.showSimulationTools,
      toolbarDensity: next.toolbarDensity,
    };
    persist(settings);
    if (partial.theme) applyTheme(partial.theme);
    set(settings);
  },

  setTheme: (theme) => get().patch({ theme }),

  applyEngineMode: async () => {
    const s = get();
    if (s.engineMode === "local") {
      await setEngineTarget({ type: "embedded_local" });
      return;
    }
    await setEngineTarget({
      type: "remote_proxmox",
      endpoint: s.remoteEndpoint,
      nodeName: s.remoteNodeName,
      apiTokenId: s.remoteApiTokenId,
      apiTokenSecret: s.remoteApiTokenSecret,
      hostAgentPort: s.remoteHostAgentPort,
    });
  },
}));
