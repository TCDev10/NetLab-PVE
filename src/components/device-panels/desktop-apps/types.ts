import type { Node } from "../../../types";
import type { NodeRuntimeStatus } from "../../../api/tauriClient";

export type DesktopAppId =
  | "ip_config"
  | "pc_wireless"
  | "command_prompt"
  | "serial_terminal"
  | "web_browser"
  | "wireguard"
  | "host_firewall"
  | "programming_ide"
  | "softphone"
  | "cellular"
  | "email"
  | "ftp_client"
  | "mib_browser"
  | "netflow_collector";

export interface DesktopAppProps {
  node: Node;
  status: NodeRuntimeStatus | undefined;
}

export const DESKTOP_APPS: {
  id: DesktopAppId;
  label: string;
  icon: string;
  description: string;
}[] = [
  {
    id: "ip_config",
    label: "IP Configuration",
    icon: "IP",
    description: "DHCP / Static IPv4 e IPv6",
  },
  {
    id: "pc_wireless",
    label: "PC Wireless",
    icon: "Wi",
    description: "Wi-Fi 6E/7 + MLO client",
  },
  {
    id: "command_prompt",
    label: "Command Prompt",
    icon: ">_",
    description: "ping, traceroute, ipconfig…",
  },
  {
    id: "serial_terminal",
    label: "Serial Terminal",
    icon: "TT",
    description: "Console seriale / PTY guest",
  },
  {
    id: "web_browser",
    label: "Web Browser",
    icon: "WB",
    description: "HTTP/HTTPS/HTTP3 nel namespace guest",
  },
  {
    id: "wireguard",
    label: "VPN Client",
    icon: "WG",
    description: "WireGuard client",
  },
  {
    id: "host_firewall",
    label: "Firewall Host",
    icon: "FW",
    description: "Regole nftables host",
  },
  {
    id: "programming_ide",
    label: "Programming IDE",
    icon: "</>",
    description: "Python / JavaScript nel container",
  },
  {
    id: "softphone",
    label: "IP Communicator",
    icon: "☎",
    description: "Softphone SIP/RTP",
  },
  {
    id: "cellular",
    label: "Cellular 4G/5G",
    icon: "📶",
    description: "Dati mobili APN / Cell Tower",
  },
  {
    id: "email",
    label: "Email",
    icon: "✉",
    description: "Client SMTP/POP3",
  },
  {
    id: "ftp_client",
    label: "FTP / TFTP",
    icon: "📁",
    description: "Trasferimento file e backup config",
  },
  {
    id: "mib_browser",
    label: "MIB Browser",
    icon: "MIB",
    description: "SNMP GET / WALK / SET",
  },
  {
    id: "netflow_collector",
    label: "NetFlow Collector",
    icon: "NF",
    description: "Analisi flussi NetFlow/IPFIX",
  },
];
