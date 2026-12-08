import { invoke } from "@tauri-apps/api/core";

import type { EngineStatus, Topology } from "../types";
import { isErrorPayload } from "../types";

function formatInvokeError(error: unknown): string {
  if (isErrorPayload(error)) {
    return error.message;
  }
  if (typeof error === "string") {
    try {
      const parsed: unknown = JSON.parse(error);
      if (isErrorPayload(parsed)) {
        return parsed.message;
      }
    } catch {
      return error;
    }
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "Errore sconosciuto";
}

export async function getEngineStatus(): Promise<EngineStatus> {
  try {
    return await invoke<EngineStatus>("get_engine_status");
  } catch (error) {
    throw new Error(formatInvokeError(error));
  }
}

export async function createEmptyTopology(
  name?: string,
): Promise<Topology> {
  try {
    return await invoke<Topology>("create_empty_topology", {
      name: name ?? null,
    });
  } catch (error) {
    throw new Error(formatInvokeError(error));
  }
}

export async function saveTopologyFile(
  path: string,
  topology?: Topology,
): Promise<Topology> {
  try {
    return await invoke<Topology>("save_topology_file", {
      path,
      topology: topology ?? null,
    });
  } catch (error) {
    throw new Error(formatInvokeError(error));
  }
}

export async function loadTopologyFile(path: string): Promise<Topology> {
  try {
    return await invoke<Topology>("load_topology_file", { path });
  } catch (error) {
    throw new Error(formatInvokeError(error));
  }
}
