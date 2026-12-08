/**
 * Topology Undo/Redo history (max 50 steps).
 * Captures topology + canvas notes/subnet areas before mutating actions.
 */
import type { Topology } from "../types";
import type { CanvasNote, SubnetArea } from "./useTopologyStore";

export const HISTORY_LIMIT = 50;

export interface TopologyHistorySnapshot {
  topology: Topology | null;
  notes: CanvasNote[];
  subnetAreas: SubnetArea[];
}

export class TopologyHistory {
  private past: TopologyHistorySnapshot[] = [];
  private future: TopologyHistorySnapshot[] = [];
  private applying = false;

  get canUndo(): boolean {
    return this.past.length > 0;
  }

  get canRedo(): boolean {
    return this.future.length > 0;
  }

  get depth(): number {
    return this.past.length;
  }

  /** Skip recording while applying undo/redo. */
  get isApplying(): boolean {
    return this.applying;
  }

  clear(): void {
    this.past = [];
    this.future = [];
  }

  push(snapshot: TopologyHistorySnapshot): void {
    if (this.applying) return;
    this.past.push(cloneSnapshot(snapshot));
    if (this.past.length > HISTORY_LIMIT) {
      this.past.shift();
    }
    this.future = [];
  }

  undo(current: TopologyHistorySnapshot): TopologyHistorySnapshot | null {
    const prev = this.past.pop();
    if (!prev) return null;
    this.future.push(cloneSnapshot(current));
    if (this.future.length > HISTORY_LIMIT) {
      this.future.shift();
    }
    return cloneSnapshot(prev);
  }

  redo(current: TopologyHistorySnapshot): TopologyHistorySnapshot | null {
    const next = this.future.pop();
    if (!next) return null;
    this.past.push(cloneSnapshot(current));
    if (this.past.length > HISTORY_LIMIT) {
      this.past.shift();
    }
    return cloneSnapshot(next);
  }

  beginApply(): void {
    this.applying = true;
  }

  endApply(): void {
    this.applying = false;
  }
}

function cloneSnapshot(s: TopologyHistorySnapshot): TopologyHistorySnapshot {
  return {
    topology: s.topology
      ? (JSON.parse(JSON.stringify(s.topology)) as Topology)
      : null,
    notes: JSON.parse(JSON.stringify(s.notes)) as CanvasNote[],
    subnetAreas: JSON.parse(JSON.stringify(s.subnetAreas)) as SubnetArea[],
  };
}

/** Singleton used by the topology store. */
export const topologyHistory = new TopologyHistory();
