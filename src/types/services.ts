/** Guest services_manager types (camelCase). */

export type ServiceKind =
  | "dhcp"
  | "dns"
  | "ca"
  | "http"
  | "wireguard"
  | "mqtt"
  | "radius"
  | "ntp"
  | "syslog"
  | "sip_pbx"
  | "email"
  | "ftp"
  | "tftp"
  | "netflow";

export interface ServiceStatus {
  service: ServiceKind;
  name: string;
  running: boolean;
  pid?: number | null;
  configDir: string;
  listenPorts: number[];
  details: string;
}

export interface WebFileEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
}

export interface MqttMessage {
  topic: string;
  payload: string;
  timestampUnixMs: number;
}

export const SERVICE_MENU: {
  id: ServiceKind;
  label: string;
}[] = [
  { id: "http", label: "HTTP / HTTPS / HTTP3" },
  { id: "ca", label: "Mini-CA ACME" },
  { id: "dhcp", label: "DHCP / DHCPv6" },
  { id: "dns", label: "DNS / DoH" },
  { id: "wireguard", label: "WireGuard VPN" },
  { id: "mqtt", label: "MQTT IoT Broker" },
  { id: "radius", label: "AAA RADIUS" },
  { id: "ntp", label: "NTP" },
  { id: "syslog", label: "Syslog" },
  { id: "sip_pbx", label: "PBX SIP (Asterisk)" },
  { id: "email", label: "Email (SMTP/POP3)" },
  { id: "ftp", label: "FTP" },
  { id: "tftp", label: "TFTP" },
  { id: "netflow", label: "NetFlow Collector" },
];

export function parseServiceStatuses(stdout: string | null | undefined): ServiceStatus[] {
  if (!stdout) return [];
  try {
    const parsed = JSON.parse(stdout) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.map((row) => {
      const r = row as Record<string, unknown>;
      return {
        service: String(r.service ?? r.name ?? "http") as ServiceKind,
        name: String(r.name ?? r.service ?? ""),
        running: Boolean(r.running),
        pid: (r.pid as number | null | undefined) ?? null,
        configDir: String(r.configDir ?? r.config_dir ?? ""),
        listenPorts: Array.isArray(r.listenPorts)
          ? (r.listenPorts as number[])
          : Array.isArray(r.listen_ports)
            ? (r.listen_ports as number[])
            : [],
        details: String(r.details ?? ""),
      };
    });
  } catch {
    return [];
  }
}
