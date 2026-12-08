/**
 * Frontend mirror of `shared/schemas/nic-modules.schema.json` and Rust
 * `models::physical` NIC / slot catalog.
 */

export type {
  HardwareModuleType,
  HardwareSlot,
  NicModuleSpec,
  PhysicalMedium,
  PhysicalPlacement,
  SlotFormFactor,
} from "./topology";

export interface NicModuleCatalogEntry {
  type: import("./topology").NicModuleSpec;
  label: string;
  badge: string;
  connector: string;
  standard: string;
  maxSpeedMbps: number;
  medium: import("./topology").PhysicalMedium;
  group: "copper" | "fiber" | "wifi" | "converter" | "serial";
}

export const NIC_MODULE_CATALOG: NicModuleCatalogEntry[] = [
  {
    type: "copper_100_m",
    label: "100BASE-TX",
    badge: "100M",
    connector: "RJ45",
    standard: "100BASE-TX",
    maxSpeedMbps: 100,
    medium: "copper",
    group: "copper",
  },
  {
    type: "copper_1_g",
    label: "1000BASE-T",
    badge: "1G",
    connector: "RJ45",
    standard: "1000BASE-T",
    maxSpeedMbps: 1000,
    medium: "copper",
    group: "copper",
  },
  {
    type: "copper_2_5_g",
    label: "2.5GBASE-T",
    badge: "2.5G",
    connector: "RJ45",
    standard: "2.5GBASE-T",
    maxSpeedMbps: 2500,
    medium: "copper",
    group: "copper",
  },
  {
    type: "copper_5_g",
    label: "5GBASE-T",
    badge: "5G",
    connector: "RJ45",
    standard: "5GBASE-T",
    maxSpeedMbps: 5000,
    medium: "copper",
    group: "copper",
  },
  {
    type: "copper_10_g",
    label: "10GBASE-T",
    badge: "10G",
    connector: "RJ45",
    standard: "10GBASE-T",
    maxSpeedMbps: 10000,
    medium: "copper",
    group: "copper",
  },
  {
    type: "sfp_1_g_fiber",
    label: "SFP 1G Fiber",
    badge: "1G",
    connector: "LC Fiber",
    standard: "1000BASE-SX/LX",
    maxSpeedMbps: 1000,
    medium: "fiber",
    group: "fiber",
  },
  {
    type: "sfp_plus_10_g_fiber",
    label: "SFP+ 10G Fiber",
    badge: "10G",
    connector: "LC Fiber",
    standard: "10GBASE-SR/LR",
    maxSpeedMbps: 10000,
    medium: "fiber",
    group: "fiber",
  },
  {
    type: "sfp28_25_g_fiber",
    label: "SFP28 25G Fiber",
    badge: "25G",
    connector: "LC Fiber",
    standard: "25GBASE-SR",
    maxSpeedMbps: 25000,
    medium: "fiber",
    group: "fiber",
  },
  {
    type: "qsfp_plus_40_g_fiber",
    label: "QSFP+ 40G Fiber",
    badge: "40G",
    connector: "MPO Fiber",
    standard: "40GBASE-SR4",
    maxSpeedMbps: 40000,
    medium: "fiber",
    group: "fiber",
  },
  {
    type: "qsfp28_100_g_fiber",
    label: "QSFP28 100G Fiber",
    badge: "100G",
    connector: "MPO Fiber",
    standard: "100GBASE-SR4/LR4",
    maxSpeedMbps: 100000,
    medium: "fiber",
    group: "fiber",
  },
  {
    type: "wifi7_mlo_card",
    label: "Wi-Fi 7 MLO",
    badge: "Wi-Fi 7",
    connector: "Antenna",
    standard: "802.11be",
    maxSpeedMbps: 46080,
    medium: "wireless",
    group: "wifi",
  },
  {
    type: "media_converter_10_g_copper_to_sfp_plus",
    label: "Media Converter 10G Cu↔SFP+",
    badge: "10G",
    connector: "RJ45↔LC",
    standard: "10G Cu↔SFP+",
    maxSpeedMbps: 10000,
    medium: "media_converter",
    group: "converter",
  },
  {
    type: "serial",
    label: "Serial",
    badge: "Serial",
    connector: "DB9",
    standard: "RS-232",
    maxSpeedMbps: 0,
    medium: "serial",
    group: "serial",
  },
];

export function formatSpeedMbps(mbps: number): string {
  if (mbps >= 1000) {
    const g = mbps / 1000;
    return Number.isInteger(g) ? `${g}G` : `${g}G`;
  }
  return `${mbps}M`;
}

export function moduleCatalogEntry(
  type: string | null | undefined,
): NicModuleCatalogEntry | undefined {
  if (!type) return undefined;
  const legacy: Record<string, NicModuleCatalogEntry["type"]> = {
    ethernet1g: "copper_1_g",
    multi_gigabit: "copper_2_5_g",
    sfp_plus: "sfp_plus_10_g_fiber",
    sfp28_10g: "sfp_plus_10_g_fiber",
    wifi7_card: "wifi7_mlo_card",
  };
  const normalized = legacy[type] ?? (type as NicModuleCatalogEntry["type"]);
  return NIC_MODULE_CATALOG.find((m) => m.type === normalized);
}

// --- Layer-2 switching (STP / EtherChannel / Port Security / LLDP) ---

export type StpMode = "off" | "stp" | "rstp";

export type StpPortState =
  | "disabled"
  | "blocking"
  | "listening"
  | "learning"
  | "forwarding"
  | "err_disabled";

export type StpPortRole =
  | "disabled"
  | "root"
  | "designated"
  | "alternate"
  | "backup"
  | "unknown";

export interface StpPortStatus {
  interface: string;
  state: StpPortState;
  role: StpPortRole;
  pathCost?: number | null;
  portSecurityEnabled?: boolean;
  secureMacCount?: number | null;
  maxMac?: number | null;
}

export interface StpBridgeStatus {
  bridge: string;
  mode: StpMode;
  priority: number;
  bridgeId: string;
  rootId: string;
  isRoot: boolean;
  ports: StpPortStatus[];
}

export type EtherChannelMode = "802_3ad" | "balance_rr";

export interface EtherChannelMember {
  interface: string;
  speedMbps?: number | null;
  medium?: string | null;
}

export interface EtherChannelGroup {
  bond: string;
  mode: EtherChannelMode;
  members: EtherChannelMember[];
  aggregatedSpeedMbps?: number | null;
}

export type PortSecurityViolationAction = "shutdown" | "restrict" | "protect";

export interface PortSecurityConfig {
  interface: string;
  enabled: boolean;
  maxMac: number;
  sticky: boolean;
  violationAction: PortSecurityViolationAction;
  stickyMacs: string[];
}

export interface LldpNeighbor {
  localInterface: string;
  chassisId?: string | null;
  systemName?: string | null;
  portId?: string | null;
  portDescription?: string | null;
  managementIp?: string | null;
  via: string;
}

export interface L2SwitchingSnapshot {
  stp?: StpBridgeStatus | null;
  etherchannels?: EtherChannelGroup[];
  portSecurity?: PortSecurityConfig[];
  errDisabled?: string[];
}

/** Packet Tracer–style cable-end status color from STP / err-disabled. */
export function portStatusColor(state: StpPortState | string | undefined): string {
  switch (state) {
    case "forwarding":
      return "#3ecf8e";
    case "blocking":
    case "listening":
    case "learning":
      return "#f0a020";
    case "err_disabled":
    case "disabled":
      return "#e85d6c";
    default:
      return "#7a8ca0";
  }
}
