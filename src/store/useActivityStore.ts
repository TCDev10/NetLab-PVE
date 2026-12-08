import { create } from "zustand";

import {
  captureAnswerNetwork,
  clearActivitySession,
  evaluateCurrentActivity,
  exportActivityPackage,
  getActivitySession,
  loadActivityPackage,
  setActivityDraft,
  unlockActivityWizard,
} from "../api/tauriClient";
import {
  EMPTY_UI_LOCKS,
  emptyActivityPackage,
  type ActivityPackage,
  type ActivityRule,
  type ActivitySessionView,
  type EvaluationReport,
  type UiLockFlags,
} from "../types/activity";
import type { Topology } from "../types";

interface ActivityState {
  session: ActivitySessionView | null;
  wizardOpen: boolean;
  studentDrawerOpen: boolean;
  draft: ActivityPackage | null;
  selectedRuleIds: Set<string>;
  password: string;
  busy: boolean;
  error: string | null;
  lastReport: EvaluationReport | null;

  openWizard: (topology: Topology) => void;
  closeWizard: () => void;
  setStudentDrawerOpen: (open: boolean) => void;
  setDraft: (pkg: ActivityPackage) => void;
  toggleRule: (id: string) => void;
  setRulePoints: (id: string, points: number) => void;
  setPassword: (pwd: string) => void;
  setUiLock: (key: keyof UiLockFlags, value: boolean) => void;
  setInstructions: (text: string) => void;
  setTitle: (title: string) => void;
  setTimerMinutes: (mins: number | null) => void;

  hydrate: () => Promise<void>;
  captureSolution: () => Promise<void>;
  captureInitial: (topology: Topology) => void;
  savePackage: (path: string) => Promise<void>;
  openStudentPackage: (path: string) => Promise<Topology | null>;
  evaluate: () => Promise<EvaluationReport | null>;
  unlock: (password: string) => Promise<boolean>;
  clear: () => Promise<void>;

  effectiveLocks: () => UiLockFlags;
  topologyEditLocked: () => boolean;
}

const defaultSession = (): ActivitySessionView => ({
  mode: "none",
  package: null,
  teacherUnlocked: false,
  startedAtUnixMs: null,
  lastReport: null,
  uiLocks: EMPTY_UI_LOCKS,
});

export const useActivityStore = create<ActivityState>((set, get) => ({
  session: null,
  wizardOpen: false,
  studentDrawerOpen: true,
  draft: null,
  selectedRuleIds: new Set(),
  password: "",
  busy: false,
  error: null,
  lastReport: null,

  openWizard: (topology) => {
    const draft = emptyActivityPackage(
      topology.name || "Attività valutata",
      structuredClone(topology),
    );
    set({
      wizardOpen: true,
      draft,
      selectedRuleIds: new Set(),
      password: "",
      error: null,
    });
  },

  closeWizard: () => set({ wizardOpen: false }),

  setStudentDrawerOpen: (open) => set({ studentDrawerOpen: open }),

  setDraft: (pkg) => set({ draft: pkg }),

  toggleRule: (id) => {
    set((s) => {
      const next = new Set(s.selectedRuleIds);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return { selectedRuleIds: next };
    });
  },

  setRulePoints: (id, points) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          rules: s.draft.rules.map((r) =>
            r.id === id ? { ...r, points: Math.max(0, points) } : r,
          ),
        },
      };
    });
  },

  setPassword: (pwd) => set({ password: pwd }),

  setUiLock: (key, value) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          uiLocks: { ...s.draft.uiLocks, [key]: value },
        },
      };
    });
  },

  setInstructions: (text) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          metadata: { ...s.draft.metadata, instructions: text },
        },
      };
    });
  },

  setTitle: (title) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          metadata: { ...s.draft.metadata, title },
        },
      };
    });
  },

  setTimerMinutes: (mins) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          metadata: { ...s.draft.metadata, timerMinutes: mins },
        },
      };
    });
  },

  hydrate: async () => {
    try {
      const session = await getActivitySession();
      set({
        session,
        lastReport: session.lastReport,
        studentDrawerOpen: session.mode === "student",
      });
    } catch {
      set({ session: defaultSession() });
    }
  },

  captureSolution: async () => {
    set({ busy: true, error: null });
    try {
      const captured = await captureAnswerNetwork();
      const rules: ActivityRule[] = captured.suggestedRules;
      set((s) => {
        const draft = s.draft
          ? { ...s.draft, rules }
          : emptyActivityPackage("Attività", captured.topology);
        draft.rules = rules;
        return {
          draft: { ...draft, rules },
          selectedRuleIds: new Set(rules.map((r) => r.id)),
        };
      });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Cattura soluzione fallita",
      });
    } finally {
      set({ busy: false });
    }
  },

  captureInitial: (topology) => {
    set((s) => {
      if (!s.draft) return s;
      return {
        draft: {
          ...s.draft,
          initialTopology: structuredClone(topology),
        },
      };
    });
  },

  savePackage: async (path) => {
    const { draft, selectedRuleIds, password } = get();
    if (!draft) return;
    set({ busy: true, error: null });
    try {
      const filtered: ActivityPackage = {
        ...draft,
        rules: draft.rules.filter((r) => selectedRuleIds.has(r.id)),
      };
      const saved = await exportActivityPackage(
        path,
        filtered,
        password || undefined,
      );
      await setActivityDraft(saved);
      const session = await getActivitySession();
      set({ session, wizardOpen: false, draft: saved });
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Salvataggio attività fallito",
      });
    } finally {
      set({ busy: false });
    }
  },

  openStudentPackage: async (path) => {
    set({ busy: true, error: null });
    try {
      const session = await loadActivityPackage(path, true);
      set({
        session,
        studentDrawerOpen: true,
        lastReport: null,
      });
      return session.package?.initialTopology ?? null;
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Apertura attività fallita",
      });
      return null;
    } finally {
      set({ busy: false });
    }
  },

  evaluate: async () => {
    set({ busy: true, error: null });
    try {
      const report = await evaluateCurrentActivity();
      const session = await getActivitySession();
      set({ lastReport: report, session });
      return report;
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Valutazione fallita",
      });
      return null;
    } finally {
      set({ busy: false });
    }
  },

  unlock: async (password) => {
    try {
      const session = await unlockActivityWizard(password);
      set({ session, error: null });
      return true;
    } catch (e) {
      set({
        error: e instanceof Error ? e.message : "Sblocco fallito",
      });
      return false;
    }
  },

  clear: async () => {
    const session = await clearActivitySession();
    set({
      session,
      draft: null,
      lastReport: null,
      selectedRuleIds: new Set(),
      wizardOpen: false,
    });
  },

  effectiveLocks: () => get().session?.uiLocks ?? EMPTY_UI_LOCKS,

  topologyEditLocked: () =>
    Boolean(get().session?.uiLocks.lockTopologyEdit),
}));
