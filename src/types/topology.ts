/** Canonical topology types mirrored from `src-tauri/src/models/`. */

export type EngineState =
  | "not_initialized"
  | "starting"
  | "ready"
  | "running"
  | "stopping"
  | "error";

export type EngineMode = "local" | "realtime" | "simulation";

export interface EngineStatus {
  state: EngineState;
  nodeCount: number;
  linkCount: number;
  mode: EngineMode;
  projectOpen: boolean;
  projectName: string | null;
  projectPath: string | null;
  message: string | null;
}

export type NodeType =
  | "router"
  | "switch"
  | "host"
  | "access_point"
  | "server"
  | "firewall"
  | "cloud";

export type MediaType = "ethernet" | "wireless" | "serial";

export interface Position {
  x: number;
  y: number;
}

export interface Interface {
  id: string;
  name: string;
  mac?: string | null;
  ipv4?: string | null;
  ipv6?: string | null;
  media: MediaType;
  enabled: boolean;
  mtu: number;
}

export type WirelessBand = "band2_4" | "band5" | "band6";

export type WirelessStandard =
  | "wifi4"
  | "wifi5"
  | "wifi6"
  | "wifi6_e"
  | "wifi7";

export type WirelessSecurity =
  | "open"
  | "wpa2_psk"
  | "wpa3_sae"
  | "wpa3_enterprise";

export interface MloLink {
  band: WirelessBand;
  channel: number;
  widthMhz: number;
}

export interface WirelessParams {
  ssid: string;
  band: WirelessBand;
  channel: number;
  widthMhz: number;
  standard: WirelessStandard;
  mloEnabled: boolean;
  mloLinks: MloLink[];
  txPowerDbm: number;
  security: WirelessSecurity;
}

export type ServiceType =
  | "dhcp"
  | "dns"
  | "http"
  | "https"
  | "ssh"
  | "ftp"
  | "custom";

export interface ServiceConfig {
  id: string;
  name: string;
  serviceType: ServiceType;
  enabled: boolean;
  config: unknown;
}

export interface Node {
  id: string;
  name: string;
  nodeType: NodeType;
  position: Position;
  interfaces: Interface[];
  services: ServiceConfig[];
  wireless?: WirelessParams | null;
}

export type LinkType = "wired" | "wireless";

export interface LinkDegradation {
  latencyMs: number;
  jitterMs: number;
  packetLossPercent: number;
  bandwidthMbps?: number | null;
  corruptionPercent: number;
}

export interface Link {
  id: string;
  sourceNodeId: string;
  sourceInterfaceId: string;
  targetNodeId: string;
  targetInterfaceId: string;
  linkType: LinkType;
  degradation?: LinkDegradation | null;
}

export interface SimulationPacket {
  id: string;
  sourceNodeId: string;
  destinationNodeId: string;
  protocol: string;
  payloadSize: number;
  ttl: number;
  timestampMs: number;
  path: string[];
}

export type GradingRuleType =
  | "connectivity"
  | "configuration"
  | "protocol"
  | "custom";

export interface GradingRule {
  id: string;
  name: string;
  description: string;
  ruleType: GradingRuleType;
  points: number;
  criteria: unknown;
}

export interface TopologyMetadata {
  author?: string | null;
  description?: string | null;
  tags: string[];
}

export interface Topology {
  id: string;
  name: string;
  version: string;
  createdAt: string;
  updatedAt: string;
  nodes: Node[];
  links: Link[];
  gradingRules: GradingRule[];
  metadata: TopologyMetadata;
}

export interface ErrorPayload {
  code: string;
  message: string;
}

export function isErrorPayload(value: unknown): value is ErrorPayload {
  return (
    typeof value === "object" &&
    value !== null &&
    "code" in value &&
    "message" in value &&
    typeof (value as ErrorPayload).code === "string" &&
    typeof (value as ErrorPayload).message === "string"
  );
}
