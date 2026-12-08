/** Live guest-agent `/state` and action result types (camelCase). */

import type { L2SwitchingSnapshot } from "./schemas";

export type SecurityZone = "wan" | "lan" | "dmz" | "mgmt";
export type FwAction = "accept" | "drop" | "reject";
export type SuricataMode = "ids" | "ips";

export interface ZoneInterfaceAssignment {
  interface: string;
  zone: SecurityZone;
}

export interface ZonePolicyRule {
  id: number;
  sourceZone: SecurityZone;
  destZone: SecurityZone;
  protocol: string;
  dport?: number | null;
  action: FwAction;
  comment?: string | null;
  packets?: number | null;
  bytes?: number | null;
}

export interface PerimeterNatRule {
  id: number;
  kind: "masquerade" | "dnat" | string;
  wanInterface?: string | null;
  protocol?: string | null;
  wanPort?: number | null;
  toAddress?: string | null;
  toPort?: number | null;
  comment?: string | null;
}

export interface IpsecTunnelConfig {
  name: string;
  localEndpoint: string;
  remoteEndpoint: string;
  preSharedKey?: string | null;
  localCert?: string | null;
  remoteCert?: string | null;
  localSubnet: string;
  remoteSubnet: string;
  localId?: string;
  remoteId?: string;
  espProposal?: string;
  ikeProposal?: string;
}

export interface SuricataConfig {
  mode: SuricataMode;
  interface: string;
  enabled: boolean;
}

export interface SuricataAlert {
  timestamp: string;
  severity: number;
  signature: string;
  category?: string | null;
  srcIp?: string | null;
  destIp?: string | null;
  proto?: string | null;
  action?: string | null;
}

export interface IpsecSaStatus {
  name: string;
  state: string;
  localHost?: string | null;
  remoteHost?: string | null;
}

export interface PerimeterFirewallSnapshot {
  config?: {
    zones?: ZoneInterfaceAssignment[];
    rules?: ZonePolicyRule[];
    natRules?: PerimeterNatRule[];
    ipsecTunnels?: IpsecTunnelConfig[];
    suricata?: SuricataConfig | null;
  };
  rulesWithCounters?: ZonePolicyRule[];
  ipsecSas?: IpsecSaStatus[];
  suricataAlerts?: SuricataAlert[];
}

export interface DnsState {
  nameservers: string[];
  search: string[];
  raw: string;
}

export interface RadioTelemetry {
  interface: string;
  presence: "ready" | "radio_pending";
  connectedSsid?: string | null;
  bssid?: string | null;
  freqMhz?: number | null;
  channel?: number | null;
  band?: "band2_4" | "band5" | "band6" | null;
  rssiDbm?: number | null;
  txBitrateMbps?: number | null;
  rxBitrateMbps?: number | null;
  mloLinks: Array<{
    band: string;
    freqMhz: number;
    widthMhz?: number | null;
    rssiDbm?: number | null;
  }>;
  message?: string | null;
}

export interface LiveGuestState {
  nodeId?: string;
  role?: string;
  addresses: unknown;
  routesV4: unknown;
  routesV6: unknown;
  dns?: DnsState;
  nftables?: string;
  ipForwardV4?: boolean | null;
  ipForwardV6?: boolean | null;
  frrRunningConfig?: string | null;
  radios?: RadioTelemetry[];
  /** STP / EtherChannel / Port Security live snapshot */
  l2?: L2SwitchingSnapshot | null;
  /** Perimeter firewall zones / counters / IPSec / Suricata */
  perimeter?: PerimeterFirewallSnapshot | null;
  collectedAtUnixMs?: number;
  source?: string;
  /** Present on older mocks */
  vmid?: number;
}

export interface GuestActionResult {
  success: boolean;
  action: string;
  message: string;
  equivalentCliCommands: string[];
  stdout?: string | null;
  stderr?: string | null;
}

export type GuestSecurity =
  | "open"
  | "owe"
  | "wpa2_psk"
  | "wpa3_sae"
  | "wpa3_enterprise";

export function isGuestActionResult(value: unknown): value is GuestActionResult {
  if (!value || typeof value !== "object") return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v.success === "boolean" &&
    typeof v.action === "string" &&
    Array.isArray(v.equivalentCliCommands)
  );
}

export function isLiveGuestState(value: unknown): value is LiveGuestState {
  if (!value || typeof value !== "object") return false;
  return "addresses" in (value as object) || "source" in (value as object);
}

/** Parse `ip -j addr` JSON into a simple map iface → { mac, ipv4[], ipv6[], up }. */
export interface ParsedIface {
  name: string;
  mac: string | null;
  up: boolean;
  ipv4: string[];
  ipv6: string[];
}

export function parseIpAddrJson(addresses: unknown): ParsedIface[] {
  if (!Array.isArray(addresses)) return [];
  const out: ParsedIface[] = [];
  for (const entry of addresses) {
    if (!entry || typeof entry !== "object") continue;
    const e = entry as Record<string, unknown>;
    const name = typeof e.ifname === "string" ? e.ifname : null;
    if (!name || name === "lo") continue;
    const flags = Array.isArray(e.flags)
      ? e.flags.map(String)
      : typeof e.operstate === "string"
        ? [e.operstate]
        : [];
    const up =
      flags.includes("UP") ||
      String(e.operstate ?? "").toUpperCase() === "UP";
    const mac =
      typeof e.address === "string" && e.address !== "00:00:00:00:00:00"
        ? e.address
        : null;
    const ipv4: string[] = [];
    const ipv6: string[] = [];
    const addrInfo = Array.isArray(e.addr_info) ? e.addr_info : [];
    for (const a of addrInfo) {
      if (!a || typeof a !== "object") continue;
      const ai = a as Record<string, unknown>;
      const local = typeof ai.local === "string" ? ai.local : null;
      const prefix = typeof ai.prefixlen === "number" ? ai.prefixlen : null;
      if (!local || prefix === null) continue;
      const cidr = `${local}/${prefix}`;
      if (ai.family === "inet" || ai.family === 2) ipv4.push(cidr);
      else if (ai.family === "inet6" || ai.family === 10) {
        if (!local.toLowerCase().startsWith("fe80:")) ipv6.push(cidr);
      }
    }
    out.push({ name, mac, up, ipv4, ipv6 });
  }
  return out;
}

export interface ParsedRoute {
  dst: string;
  gateway?: string;
  dev?: string;
  metric?: number;
  default: boolean;
}

export function parseIpRouteJson(routes: unknown): ParsedRoute[] {
  if (!Array.isArray(routes)) return [];
  const out: ParsedRoute[] = [];
  for (const entry of routes) {
    if (!entry || typeof entry !== "object") continue;
    const e = entry as Record<string, unknown>;
    const dst =
      typeof e.dst === "string"
        ? e.dst
        : e.dst === undefined
          ? "default"
          : String(e.dst);
    const isDefault = dst === "default" || dst === "0.0.0.0/0" || dst === "::/0";
    out.push({
      dst: isDefault ? "default" : dst,
      gateway: typeof e.gateway === "string" ? e.gateway : undefined,
      dev: typeof e.dev === "string" ? e.dev : undefined,
      metric: typeof e.metric === "number" ? e.metric : undefined,
      default: isDefault,
    });
  }
  return out;
}
