/**
 * Typed Tauri IPC wrappers for NetLab PVE (engine + LabOrchestrator).
 */
import { Channel, invoke } from "@tauri-apps/api/core";

import type {
  EngineStatus,
  EngineTarget,
  HardwareModuleType,
  Link,
  LinkDegradation,
  Node,
  SimulationPacket,
  Topology,
} from "../types";
import type {
  ActivityPackage,
  ActivityRule,
  ActivitySessionView,
  EvaluationReport,
  UiLockFlags,
} from "../types/activity";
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

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (error) {
    throw new Error(formatInvokeError(error));
  }
}

// --- Engine / topology files -------------------------------------------------

export async function getEngineStatus(): Promise<EngineStatus> {
  return call("get_engine_status");
}

export async function createEmptyTopology(name?: string): Promise<Topology> {
  return call("create_empty_topology", { name: name ?? null });
}

export async function saveTopologyFile(
  path: string,
  topology?: Topology,
): Promise<Topology> {
  return call("save_topology_file", { path, topology: topology ?? null });
}

export async function loadTopologyFile(path: string): Promise<Topology> {
  return call("load_topology_file", { path });
}

export async function startEngine(): Promise<unknown> {
  return call("start_engine");
}

export async function stopEngine(): Promise<unknown> {
  return call("stop_engine");
}

export async function importApplianceImage(path: string): Promise<string> {
  return call("import_appliance_image", { path });
}

export async function setEngineTarget(target: EngineTarget): Promise<unknown> {
  return call("set_engine_target", { target });
}

export async function probePlatform(): Promise<unknown> {
  return call("probe_platform");
}

// --- First-run onboarding + custom images ------------------------------------

export type CheckStatus = "ok" | "warn" | "fail" | "pending";

export interface ReadinessCheck {
  id: string;
  title: string;
  status: CheckStatus;
  detail: string;
  actionable?: string | null;
  helpUrl?: string | null;
}

export interface SystemReadiness {
  platform: string;
  arch: string;
  checks: ReadinessCheck[];
  appliancePresent: boolean;
  appliancePath: string;
  applianceSizeHintGb: number;
  downloadUrl: string;
  qemuVersion?: string | null;
  accelerator: string;
  hardwareAccelOk: boolean;
  warmSnapshotReady: boolean;
  onboardingCompleted: boolean;
  onboardingSkipped: boolean;
  shouldShowWizard: boolean;
}

export interface DownloadProgress {
  bytesDownloaded: number;
  totalBytes?: number | null;
  percent?: number | null;
  phase: string;
}

export interface SmokeTestResult {
  success: boolean;
  message: string;
  warmSnapshot: boolean;
  durationMs: number;
}

export interface CustomDeviceSpec {
  id: string;
  label: string;
  kind: "qemu_disk" | "oci_container";
  category: "router" | "switch" | "firewall" | "app_host" | "other";
  nodeType: string;
  icon: string;
  imageRef: string;
  imageSha256?: string | null;
  ramMb: number;
  nicCount: number;
  serialConsole: boolean;
  notes?: string | null;
}

export async function checkSystemReadiness(): Promise<SystemReadiness> {
  return call("check_system_readiness");
}

export async function completeOnboarding(): Promise<unknown> {
  return call("complete_onboarding");
}

export async function skipOnboarding(): Promise<unknown> {
  return call("skip_onboarding");
}

export async function openAccelInstructions(): Promise<string> {
  return call("open_accel_instructions");
}

export async function tryInstallQemu(): Promise<string> {
  return call("try_install_qemu");
}

/** Download QEMU Windows installer with progress events, then launch it. */
export async function downloadAndInstallQemu(): Promise<string> {
  return call("download_and_install_qemu");
}

export async function runOnboardingSmoke(): Promise<SmokeTestResult> {
  return call("run_onboarding_smoke");
}

export async function downloadApplianceImage(): Promise<string> {
  return call("download_appliance_image");
}

export async function listCustomDevices(): Promise<CustomDeviceSpec[]> {
  return call("list_custom_devices");
}

export async function importCustomQemuDevice(request: {
  label: string;
  category: string;
  sourcePath: string;
  ramMb?: number;
  nicCount?: number;
  serialConsole?: boolean;
  notes?: string | null;
}): Promise<CustomDeviceSpec> {
  return call("import_custom_qemu_device", { request });
}

export async function importCustomOciDevice(request: {
  label: string;
  imageRef: string;
  ramMb?: number;
  nicCount?: number;
  notes?: string | null;
}): Promise<CustomDeviceSpec> {
  return call("import_custom_oci_device", { request });
}

export async function removeCustomDevice(id: string): Promise<void> {
  return call("remove_custom_device", { id });
}

// --- LabOrchestrator --------------------------------------------------------

export type NodeRuntimeStatus =
  | "creating"
  | "booting"
  | "ready"
  | "stopped"
  | "error";

export interface NodeStatusEvent {
  nodeId: string;
  vmid: number | null;
  status: NodeRuntimeStatus;
  message: string;
}

export interface ConnectNodesRequest {
  linkId: string;
  sourceNodeId: string;
  sourceIface: string;
  targetNodeId: string;
  targetIface: string;
  degradation?: LinkDegradation | null;
}

export interface GuestActionRequest {
  nodeId: string;
  action: Record<string, unknown>;
}

export interface WirelessPositionUpdate {
  nodeId: string;
  x: number;
  y: number;
}

export interface RuntimeTopology {
  nodes: Record<string, unknown>;
  links: Record<string, unknown>;
  vmidIndex: Record<string, string>;
  nextVmid: number;
}

export async function addNode(node: Node): Promise<NodeStatusEvent> {
  return call("add_node", { node });
}

export async function removeNode(nodeId: string): Promise<void> {
  return call("remove_node", { nodeId });
}

export async function setNodePower(
  nodeId: string,
  on: boolean,
): Promise<NodeStatusEvent> {
  return call("set_node_power", { nodeId, on });
}

export async function connectNodes(
  request: ConnectNodesRequest,
): Promise<Link> {
  return call("connect_nodes", { request });
}

export async function disconnectNodes(linkId: string): Promise<void> {
  return call("disconnect_nodes", { linkId });
}

export async function updateLinkDegradation(
  linkId: string,
  degradation: LinkDegradation,
): Promise<void> {
  return call("update_link_degradation", { linkId, degradation });
}

export async function updateWirelessPositions(
  positions: WirelessPositionUpdate[],
): Promise<void> {
  return call("update_wireless_positions", { positions });
}

export async function updateWirelessCoordinates(
  updates: WirelessPositionUpdate[],
): Promise<void> {
  return call("update_wireless_coordinates", { updates });
}

export interface InstallModuleRequest {
  nodeId: string;
  slotId: string;
  moduleType: HardwareModuleType;
}

export interface RemoveModuleRequest {
  nodeId: string;
  slotId: string;
}

export interface ModuleMutationResult {
  node: Node;
  message: string;
}

export async function installHardwareModule(
  request: InstallModuleRequest,
): Promise<ModuleMutationResult> {
  return call("install_hardware_module", { request });
}

export async function removeHardwareModule(
  request: RemoveModuleRequest,
): Promise<ModuleMutationResult> {
  return call("remove_hardware_module", { request });
}

export async function ensurePhysicalPlacement(): Promise<Topology> {
  return call("ensure_physical_placement");
}

// --- IoT / FTTH --------------------------------------------------------------

export interface IotTelemetryEventDto {
  topic: string;
  payload: string;
  timestampMs: number;
  sourceNodeId?: string | null;
}

export async function pollIotTelemetry(
  brokerNodeId: string,
  limit?: number,
): Promise<IotTelemetryEventDto[]> {
  return call("poll_iot_telemetry", { brokerNodeId, limit: limit ?? 50 });
}

export async function publishIotSensor(
  nodeId: string,
  topic: string,
  payload: string,
): Promise<unknown> {
  return call("publish_iot_sensor", { nodeId, topic, payload });
}

export async function applyFtthProfile(request: {
  oltNodeId: string;
  ontNodeId: string;
  linkId: string;
  standard: "gpon" | "xgs_pon";
  ontSerial: string;
}): Promise<{ olt: Node; ont: Node; message: string }> {
  return call("apply_ftth_profile", { request });
}

export async function executeGuestAction(
  request: GuestActionRequest,
): Promise<import("../types/guest").GuestActionResult | unknown> {
  return call("execute_guest_action", { request });
}

export async function fetchGuestState(
  nodeId: string,
): Promise<import("../types/guest").LiveGuestState | unknown> {
  return call("fetch_guest_state", { nodeId });
}

export async function fetchNodeTables(nodeId: string): Promise<unknown> {
  return call("fetch_node_tables", { nodeId });
}

export async function fastForwardTime(): Promise<unknown> {
  return call("fast_forward_time");
}

export async function getRuntimeTopology(): Promise<RuntimeTopology> {
  return call("get_runtime_topology");
}

export async function provisionTopology(): Promise<NodeStatusEvent[]> {
  return call("provision_topology");
}

// --- PTY / CLI terminal ------------------------------------------------------

export interface TerminalSessionInfo {
  sessionId: string;
  nodeId: string;
  shell: string;
  mock: boolean;
}

export async function openNodeTerminal(
  nodeId: string,
  cols: number,
  rows: number,
  onOutput: Channel<ArrayBuffer>,
): Promise<TerminalSessionInfo> {
  return call("open_node_terminal", { nodeId, cols, rows, onOutput });
}

export async function writeTerminalInput(
  sessionId: string,
  data: string,
): Promise<void> {
  return call("write_terminal_input", { sessionId, data });
}

export async function resizeTerminal(
  sessionId: string,
  cols: number,
  rows: number,
): Promise<void> {
  return call("resize_terminal", { sessionId, cols, rows });
}

export async function closeTerminal(sessionId: string): Promise<void> {
  return call("close_terminal", { sessionId });
}

// --- Container HTTP proxy (Desktop Web Browser) ------------------------------

export interface ContainerHttpFetchRequest {
  nodeId: string;
  url: string;
  method?: string;
  headers?: Record<string, string>;
  body?: string | null;
  preferHttp3?: boolean;
}

export interface ContainerHttpFetchResponse {
  status: number;
  headers: Record<string, string>;
  body: string;
  finalUrl: string;
  protocol: string;
  tlsVersion?: string | null;
  usedHttp3: boolean;
}

export async function containerHttpFetch(
  request: ContainerHttpFetchRequest,
): Promise<ContainerHttpFetchResponse> {
  return call("container_http_fetch", { request });
}

// --- Simulation Mode ---------------------------------------------------------

export type ComplexPduKind = "icmp" | "tcp" | "udp" | "dns" | "http";

export interface SimplePduRequest {
  srcNodeId: string;
  dstNodeId: string;
  count?: number | null;
}

export interface ComplexPduSpec {
  srcNodeId: string;
  dstNodeId: string;
  kind: ComplexPduKind;
  target: string;
  port?: number | null;
  ttl?: number | null;
  size?: number | null;
  count?: number | null;
}

export async function setSimulationMode(
  enabled: boolean,
): Promise<EngineStatus> {
  return call("set_simulation_mode", { enabled });
}

export async function sendSimplePdu(
  request: SimplePduRequest,
): Promise<unknown> {
  return call("send_simple_pdu", { request });
}

export async function sendComplexPdu(
  request: ComplexPduSpec,
): Promise<unknown> {
  return call("send_complex_pdu", { request });
}

export async function getCapturedPackets(): Promise<SimulationPacket[]> {
  return call("get_captured_packets");
}

export async function ingestCaptureLine(
  line: string,
): Promise<SimulationPacket | null> {
  return call("ingest_capture_line", { line });
}

// --- Activity Wizard / Grading ----------------------------------------------

export async function captureAnswerNetwork(): Promise<{
  suggestedRules: ActivityRule[];
  topology: Topology;
}> {
  return call("capture_answer_network");
}

export async function exportActivityPackage(
  path: string,
  package_: ActivityPackage,
  password?: string,
): Promise<ActivityPackage> {
  return call("export_activity_package", {
    request: { path, package: package_, password: password ?? null },
  });
}

export async function loadActivityPackage(
  path: string,
  studentMode = true,
): Promise<ActivitySessionView> {
  return call("load_activity_package_cmd", { path, studentMode });
}

export async function evaluateCurrentActivity(): Promise<EvaluationReport> {
  return call("evaluate_current_activity");
}

export async function unlockActivityWizard(
  password: string,
): Promise<ActivitySessionView> {
  return call("unlock_activity_wizard", { password });
}

export async function getActivitySession(): Promise<ActivitySessionView> {
  return call("get_activity_session");
}

export async function setActivityDraft(
  package_: ActivityPackage,
): Promise<ActivitySessionView> {
  return call("set_activity_draft", { package: package_ });
}

export async function clearActivitySession(): Promise<ActivitySessionView> {
  return call("clear_activity_session");
}

export async function getEffectiveUiLocks(): Promise<UiLockFlags> {
  return call("get_effective_ui_locks");
}

// --- YAML IaC + Multiuser Peer ----------------------------------------------

export async function exportYamlIacFile(
  path: string,
  topology?: Topology | null,
): Promise<string> {
  return call("export_yaml_iac_file", {
    path,
    topology: topology ?? null,
  });
}

export async function importYamlIacFile(
  path: string,
  apply = true,
): Promise<Topology> {
  return call("import_yaml_iac_file", { path, apply });
}

export async function replaceLabTopology(topology: Topology): Promise<Topology> {
  return call("replace_lab_topology", { topology });
}

// --- Lab snapshots + builtin gallery ----------------------------------------

export interface LabSnapshotMeta {
  id: string;
  name: string;
  createdUnixMs: number;
  nodeCount: number;
  linkCount: number;
  note?: string | null;
}

export async function listLabSnapshots(): Promise<LabSnapshotMeta[]> {
  return call("list_lab_snapshots");
}

export async function createLabSnapshot(
  name: string,
  note?: string | null,
  captureGuestState = true,
): Promise<LabSnapshotMeta> {
  return call("create_lab_snapshot", {
    name,
    note: note ?? null,
    captureGuestState,
  });
}

export async function restoreLabSnapshot(id: string): Promise<Topology> {
  return call("restore_lab_snapshot", { id });
}

export async function deleteLabSnapshot(id: string): Promise<void> {
  return call("delete_lab_snapshot", { id });
}

export interface BuiltinLabInfo {
  id: string;
  filename: string;
  name: string;
  description: string;
  level: string;
  nodeCount: number;
  tags: string[];
}

export async function listBuiltinLabs(): Promise<BuiltinLabInfo[]> {
  return call("list_builtin_labs");
}

export async function loadBuiltinLab(id: string): Promise<Topology> {
  return call("load_builtin_lab", { id });
}

export interface MultiuserSessionResult {
  node: Node;
  invite?: string | null;
  status: string;
  message: string;
  latencyMs?: number | null;
  hostCli?: string[];
}

export async function hostMultiuserSession(request: {
  nodeId: string;
  listenPort: number;
  publicEndpoint: string;
  vlanId?: number | null;
}): Promise<MultiuserSessionResult> {
  return call("host_multiuser_session", { request });
}

export async function joinMultiuserSession(request: {
  nodeId: string;
  invite: string;
  listenPort?: number;
  publicEndpoint?: string;
}): Promise<MultiuserSessionResult> {
  return call("join_multiuser_session", { request });
}

export async function disconnectMultiuserPeer(
  nodeId: string,
): Promise<unknown> {
  return call("disconnect_multiuser_peer", { nodeId });
}

export async function multiuserPeerStatus(nodeId: string): Promise<unknown> {
  return call("multiuser_peer_status", { nodeId });
}

export interface WlcSyncResult {
  wlc: Node;
  updatedLaps: string[];
  mobilityDomain: string;
  message: string;
  equivalentCli?: string[];
}

export async function applyWlcConfig(request: {
  wlcNodeId: string;
  config: import("../types").WlcControllerConfig;
}): Promise<WlcSyncResult> {
  return call("apply_wlc_config", { request });
}

export async function registerLapToWlc(request: {
  wlcNodeId: string;
  lapNodeId: string;
  apGroup?: string;
  channel5?: number;
  channel6?: number;
  txPowerDbm?: number;
}): Promise<WlcSyncResult> {
  return call("register_lap_to_wlc", { request });
}

export async function wlcDashboard(
  wlcNodeId: string,
): Promise<Record<string, unknown>> {
  return call("wlc_dashboard", { wlcNodeId });
}

/** Event names emitted by the Rust backend. */
export const EngineEvents = {
  stateChanged: "engine://state-changed",
  downloadProgress: "engine://download-progress",
  nodeStatusChanged: "node://status-changed",
  terminalSessionClosed: "terminal://session-closed",
  packetCaptured: "simulation://packet-captured",
} as const;
