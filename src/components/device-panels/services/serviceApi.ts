import { executeGuestAction } from "../../../api/tauriClient";
import {
  isGuestActionResult,
  type GuestActionResult,
} from "../../../types/guest";
import {
  parseServiceStatuses,
  type ServiceKind,
  type ServiceStatus,
  type WebFileEntry,
} from "../../../types/services";

export async function runServiceAction(
  nodeId: string,
  action: Record<string, unknown>,
): Promise<GuestActionResult> {
  const raw = await executeGuestAction({ nodeId, action });
  if (isGuestActionResult(raw)) {
    if (!raw.success) {
      throw new Error(raw.message || raw.stderr || "Azione servizio fallita");
    }
    return raw;
  }
  throw new Error("Risposta guest non valida");
}

export async function refreshServiceStatuses(
  nodeId: string,
): Promise<ServiceStatus[]> {
  const result = await runServiceAction(nodeId, { type: "list_services" });
  return parseServiceStatuses(result.stdout);
}

export async function startStopService(
  nodeId: string,
  service: ServiceKind,
  on: boolean,
): Promise<GuestActionResult> {
  return runServiceAction(nodeId, {
    type: on ? "start_service" : "stop_service",
    service,
  });
}

export async function configureService(
  nodeId: string,
  config: Record<string, unknown>,
): Promise<GuestActionResult> {
  return runServiceAction(nodeId, {
    type: "configure_service",
    ...config,
  });
}

export async function listWebFiles(
  nodeId: string,
  path = "",
): Promise<WebFileEntry[]> {
  const result = await runServiceAction(nodeId, {
    type: "list_web_files",
    path,
  });
  if (!result.stdout) return [];
  try {
    const parsed = JSON.parse(result.stdout) as WebFileEntry[];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export async function readWebFile(nodeId: string, path: string): Promise<string> {
  const result = await runServiceAction(nodeId, {
    type: "read_web_file",
    path,
  });
  return result.stdout ?? "";
}

export async function writeWebFile(
  nodeId: string,
  path: string,
  content: string,
): Promise<void> {
  await runServiceAction(nodeId, {
    type: "write_web_file",
    path,
    content,
  });
}

export interface ServicePanelProps {
  nodeId: string;
  running: boolean;
  details: string;
  busy: boolean;
  onBusy: (v: boolean) => void;
  onError: (msg: string | null) => void;
  onInfo: (msg: string | null) => void;
  onStatusesChanged: () => Promise<void>;
}
