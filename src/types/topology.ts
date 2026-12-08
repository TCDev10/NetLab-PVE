/** Canonical topology types mirrored from `src-tauri/src/models/`. */

export type EngineState =
  | "not_initialized"
  | "starting"
  | "ready"
  | "running"
  | "stopping"
  | "error";

export type EngineMode = "local" | "realtime" | "simulation";

export type EngineTarget =
  | { type: "embedded_local" }
  | {
      type: "remote_proxmox";
      endpoint: string;
      nodeName: string;
      apiTokenId: string;
      apiTokenSecret: string;
      hostAgentPort: number;
    };

export interface EngineStatus {
  state: EngineState;
  nodeCount: number;
  linkCount: number;
  mode: EngineMode;
  projectOpen: boolean;
  projectName: string | null;
  projectPath: string | null;
  message: string | null;
  target?: EngineTarget;
  accelerator?: string | null;
  sessionTokenPresent?: boolean;
}

export type NodeType =
  | "router"
  | "switch"
  | "host"
  | "access_point"
  | "server"
  | "firewall"
  | "cloud"
  | "iot_mcu"
  | "iot_sbc"
  | "sensor"
  | "actuator"
  | "ftth_olt"
  | "ftth_ont"
  | "multiuser_peer"
  | "wlc"
  | "ip_phone"
  | "cell_tower"
  | "central_office";

export type MultiuserRole = "host" | "join";
export type MultiuserTunnelStatus =
  | "disconnected"
  | "listening"
  | "connecting"
  | "connected"
  | "error";

export interface MultiuserPeerConfig {
  role: MultiuserRole;
  listenPort: number;
  publicEndpoint?: string | null;
  vlanId?: number | null;
  localTunnelCidr?: string | null;
  remoteTunnelCidr?: string | null;
  localPublicKey?: string | null;
  remotePublicKey?: string | null;
  remoteEndpoint?: string | null;
  vxlanVni?: number | null;
  status: MultiuserTunnelStatus;
  statusMessage?: string | null;
  latencyMs?: number | null;
}

export type IotDeviceKind =
  | "mcu"
  | "sbc"
  | "temp_sensor"
  | "motion_sensor"
  | "light_sensor"
  | "lamp_actuator"
  | "door_actuator"
  | "fan_actuator";

export interface DeviceAttributes {
  powerWatts: number;
  estimatedCost: number;
  mtbfHours: number;
}

export interface IotProfile {
  kind: IotDeviceKind;
  mqttTopic: string;
  brokerNodeId?: string | null;
  lastValue?: string | null;
}

export type FtthPonStandard = "gpon" | "xgs_pon";

export interface FtthProfile {
  standard: FtthPonStandard;
  serialNumber: string;
  authenticated: boolean;
  pairedPeerId?: string | null;
}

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

export type WlcRole = "controller" | "lightweight_ap";

export interface WlanProfile {
  id: string;
  name: string;
  ssid: string;
  vlanId?: number | null;
  band: WirelessBand;
  widthMhz: number;
  standard: WirelessStandard;
  security: WirelessSecurity;
  passphrase?: string | null;
  mloEnabled: boolean;
  mloLinks: MloLink[];
  fastTransition: boolean;
  ftOverDs: boolean;
  enabled: boolean;
}

export interface ManagedApEntry {
  nodeId: string;
  name: string;
  managementIp?: string | null;
  apGroup: string;
  channel5: number;
  channel6: number;
  txPowerDbm: number;
  clientCount: number;
  status: string;
}

export interface ApGroup {
  id: string;
  name: string;
  wlanIds: string[];
}

export interface WlcControllerConfig {
  mobilityDomain: string;
  wlans: WlanProfile[];
  managedAps: ManagedApEntry[];
  apGroups: ApGroup[];
  radiusServer?: string | null;
  radiusSecret?: string | null;
}

export interface WlcProfile {
  role: WlcRole;
  controller?: WlcControllerConfig | null;
  controllerId?: string | null;
  controllerName?: string | null;
  apGroup?: string | null;
  managementIp?: string | null;
}

export interface IpPhoneProfile {
  extension: string;
  displayName?: string | null;
  pbxNodeId?: string | null;
  pbxAddress?: string | null;
  voiceVlan: number;
  dataVlan: number;
  registered: boolean;
  callState: string;
  peerExtension?: string | null;
}

export type CellularTech = "lte" | "nr5g";

export interface CellTowerProfile {
  technology: CellularTech;
  coverageRadiusM: number;
  centralOfficeId?: string | null;
  earfcn: number;
  txPowerDbm: number;
}

export interface CentralOfficeProfile {
  ipPoolCidr: string;
  apnList: string[];
  wanGateway?: string | null;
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

/** NIC / transceiver catalog (`NicModuleSpec`). Legacy aliases accepted from older saves. */
export type HardwareModuleType =
  | "copper_100_m"
  | "copper_1_g"
  | "copper_2_5_g"
  | "copper_5_g"
  | "copper_10_g"
  | "sfp_1_g_fiber"
  | "sfp_plus_10_g_fiber"
  | "sfp28_25_g_fiber"
  | "qsfp_plus_40_g_fiber"
  | "qsfp28_100_g_fiber"
  | "wifi7_mlo_card"
  | "media_converter_10_g_copper_to_sfp_plus"
  | "serial"
  // Legacy (still readable from old topologies)
  | "sfp28_10g"
  | "sfp_plus"
  | "wifi7_card"
  | "multi_gigabit"
  | "ethernet1g";

export type NicModuleSpec = HardwareModuleType;

export type SlotFormFactor =
  | "pcie_nic"
  | "sfp"
  | "sfp_plus"
  | "sfp28"
  | "qsfp_plus"
  | "qsfp28";

export type PhysicalMedium =
  | "copper"
  | "fiber"
  | "wireless"
  | "serial"
  | "media_converter";

export interface HardwareSlot {
  id: string;
  label: string;
  formFactor?: SlotFormFactor;
  module?: HardwareModuleType | null;
  interfaceId?: string | null;
}

export interface PhysicalPlacement {
  siteId: string;
  buildingId: string;
  roomId: string;
  rackId?: string | null;
  rackUnit?: number | null;
  rackHeightU: number;
  chassisSlots: HardwareSlot[];
  floorX?: number | null;
  floorY?: number | null;
}

export interface Node {
  id: string;
  name: string;
  nodeType: NodeType;
  position: Position;
  interfaces: Interface[];
  services: ServiceConfig[];
  wireless?: WirelessParams | null;
  physical?: PhysicalPlacement | null;
  attributes?: DeviceAttributes | null;
  iot?: IotProfile | null;
  ftth?: FtthProfile | null;
  multiuser?: MultiuserPeerConfig | null;
  wlc?: WlcProfile | null;
  ipPhone?: IpPhoneProfile | null;
  cellTower?: CellTowerProfile | null;
  centralOffice?: CentralOfficeProfile | null;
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
  /** Effective line rate after NIC auto-negotiation (Mbps). */
  negotiatedSpeedMbps?: number | null;
}

export type LayerDirection = "inbound" | "outbound";

export interface OsiLayer {
  number: number;
  name: string;
  direction: LayerDirection;
  fields: Record<string, string>;
}

export interface PacketHop {
  nodeId: string;
  linkId?: string | null;
  iface?: string | null;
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
  linkId?: string | null;
  srcMac?: string | null;
  dstMac?: string | null;
  srcIp?: string | null;
  dstIp?: string | null;
  vlanId?: number | null;
  summary?: string;
  hops?: PacketHop[];
  inboundLayers?: OsiLayer[];
  outboundLayers?: OsiLayer[];
  rawEk?: unknown;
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
