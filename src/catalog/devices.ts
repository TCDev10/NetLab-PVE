import type {
  DeviceAttributes,
  FtthProfile,
  IotDeviceKind,
  IotProfile,
  MediaType,
  Node,
  NodeType,
  WirelessParams,
} from "../types";

/** Catalog entry shown in the sidebar (maps to a backend NodeType). */
export interface CatalogDevice {
  id: string;
  label: string;
  category: "network" | "end" | "iot";
  nodeType: NodeType;
  /** Extra UI subtype for icons / defaults */
  kind:
    | "router"
    | "switch_l2"
    | "switch_l3"
    | "ap_wifi7"
    | "lap"
    | "firewall"
    | "wlc"
    | "ip_phone"
    | "cell_tower"
    | "central_office"
    | "olt"
    | "ont"
    | "pc"
    | "laptop"
    | "server"
    | "smartphone"
    | "tablet"
    | "sniffer"
    | "mcu"
    | "sbc"
    | "sensor_temp"
    | "sensor_motion"
    | "sensor_light"
    | "actuator_lamp"
    | "actuator_door"
    | "actuator_fan"
    | "multiuser_peer";
  /** Icon key matching CatalogDevice.kind (rendered via original SVG set). */
  icon: string;
}

export const CATALOG_DEVICES: CatalogDevice[] = [
  // Network Devices
  { id: "router", label: "Router", category: "network", nodeType: "router", kind: "router", icon: "router" },
  { id: "switch_l2", label: "Switch L2", category: "network", nodeType: "switch", kind: "switch_l2", icon: "switch_l2" },
  { id: "switch_l3", label: "Switch L3", category: "network", nodeType: "switch", kind: "switch_l3", icon: "switch_l3" },
  { id: "ap_wifi7", label: "AP Wi-Fi 7", category: "network", nodeType: "access_point", kind: "ap_wifi7", icon: "ap_wifi7" },
  { id: "lap", label: "LAP", category: "network", nodeType: "access_point", kind: "lap", icon: "lap" },
  { id: "firewall", label: "Firewall", category: "network", nodeType: "firewall", kind: "firewall", icon: "firewall" },
  { id: "wlc", label: "WLC", category: "network", nodeType: "wlc", kind: "wlc", icon: "wlc" },
  { id: "cell_tower", label: "Cell Tower", category: "network", nodeType: "cell_tower", kind: "cell_tower", icon: "cell_tower" },
  { id: "central_office", label: "Central Office", category: "network", nodeType: "central_office", kind: "central_office", icon: "central_office" },
  { id: "olt", label: "FTTH OLT", category: "network", nodeType: "ftth_olt", kind: "olt", icon: "olt" },
  { id: "ont", label: "FTTH ONT", category: "network", nodeType: "ftth_ont", kind: "ont", icon: "ont" },
  {
    id: "multiuser_peer",
    label: "Multiuser Peer",
    category: "network",
    nodeType: "multiuser_peer",
    kind: "multiuser_peer",
    icon: "multiuser_peer",
  },
  // End Devices
  { id: "pc", label: "PC", category: "end", nodeType: "host", kind: "pc", icon: "pc" },
  { id: "laptop", label: "Laptop", category: "end", nodeType: "host", kind: "laptop", icon: "laptop" },
  { id: "server", label: "Server", category: "end", nodeType: "server", kind: "server", icon: "server" },
  { id: "ip_phone", label: "IP Phone", category: "end", nodeType: "ip_phone", kind: "ip_phone", icon: "ip_phone" },
  { id: "smartphone", label: "Smartphone", category: "end", nodeType: "host", kind: "smartphone", icon: "smartphone" },
  { id: "tablet", label: "Tablet", category: "end", nodeType: "host", kind: "tablet", icon: "tablet" },
  { id: "sniffer", label: "Sniffer", category: "end", nodeType: "host", kind: "sniffer", icon: "sniffer" },
  // IoT
  { id: "mcu", label: "IoT MCU", category: "iot", nodeType: "iot_mcu", kind: "mcu", icon: "mcu" },
  { id: "sbc", label: "IoT SBC", category: "iot", nodeType: "iot_sbc", kind: "sbc", icon: "sbc" },
  { id: "sensor_temp", label: "Sensore Temperatura", category: "iot", nodeType: "sensor", kind: "sensor_temp", icon: "sensor_temp" },
  { id: "sensor_motion", label: "Sensore Movimento", category: "iot", nodeType: "sensor", kind: "sensor_motion", icon: "sensor_motion" },
  { id: "sensor_light", label: "Sensore Luce", category: "iot", nodeType: "sensor", kind: "sensor_light", icon: "sensor_light" },
  { id: "actuator_lamp", label: "Lampada IoT", category: "iot", nodeType: "actuator", kind: "actuator_lamp", icon: "actuator_lamp" },
  { id: "actuator_door", label: "Porta IoT", category: "iot", nodeType: "actuator", kind: "actuator_door", icon: "actuator_door" },
  { id: "actuator_fan", label: "Ventola IoT", category: "iot", nodeType: "actuator", kind: "actuator_fan", icon: "actuator_fan" },
];

export const CATALOG_CATEGORIES: { id: CatalogDevice["category"]; label: string }[] = [
  { id: "network", label: "Network Devices" },
  { id: "end", label: "End Devices" },
  { id: "iot", label: "IoT" },
];

function iface(id: string, name: string, media: MediaType) {
  return { id, name, media, enabled: true, mtu: 1500 as const };
}

function wifi7Defaults(): WirelessParams {
  return {
    ssid: "NetLab-7",
    band: "band6",
    channel: 37,
    widthMhz: 160,
    standard: "wifi7",
    mloEnabled: true,
    mloLinks: [
      { band: "band5", channel: 36, widthMhz: 80 },
      { band: "band6", channel: 37, widthMhz: 160 },
    ],
    txPowerDbm: 20,
    security: "wpa3_sae",
  };
}

function attrs(watts: number, cost: number, mtbf: number): DeviceAttributes {
  return { powerWatts: watts, estimatedCost: cost, mtbfHours: mtbf };
}

function iotKindFromCatalog(kind: CatalogDevice["kind"]): IotDeviceKind | null {
  switch (kind) {
    case "mcu":
      return "mcu";
    case "sbc":
      return "sbc";
    case "sensor_temp":
      return "temp_sensor";
    case "sensor_motion":
      return "motion_sensor";
    case "sensor_light":
      return "light_sensor";
    case "actuator_lamp":
      return "lamp_actuator";
    case "actuator_door":
      return "door_actuator";
    case "actuator_fan":
      return "fan_actuator";
    default:
      return null;
  }
}

function defaultTopic(kind: IotDeviceKind, nodeId: string): string {
  const map: Record<IotDeviceKind, string> = {
    mcu: `netlab/iot/${nodeId}/telemetry`,
    sbc: `netlab/iot/${nodeId}/telemetry`,
    temp_sensor: `netlab/iot/${nodeId}/temperature`,
    motion_sensor: `netlab/iot/${nodeId}/motion`,
    light_sensor: `netlab/iot/${nodeId}/light`,
    lamp_actuator: `netlab/iot/${nodeId}/lamp`,
    door_actuator: `netlab/iot/${nodeId}/door`,
    fan_actuator: `netlab/iot/${nodeId}/fan`,
  };
  return map[kind];
}

let seq = 0;

export function createNodeFromCatalog(
  device: CatalogDevice,
  position: { x: number; y: number },
): Node {
  seq += 1;
  const id = `${device.kind}-${seq}-${Date.now().toString(36)}`;
  const name = `${device.label}-${seq}`;

  const interfaces =
    device.kind === "ap_wifi7" ||
    device.kind === "lap" ||
    device.kind === "laptop" ||
    device.kind === "smartphone" ||
    device.kind === "tablet"
      ? [iface("eth0", "eth0", "ethernet"), iface("wlan0", "wlan0", "wireless")]
      : device.kind === "ip_phone"
        ? [iface("sw", "SW", "ethernet"), iface("pc", "PC", "ethernet")]
        : device.kind === "cell_tower"
          ? [iface("s1", "s1", "ethernet"), iface("rf0", "rf0", "wireless")]
          : device.kind === "central_office" || device.kind === "wlc"
            ? [iface("eth0", "eth0", "ethernet"), iface("eth1", "eth1", "ethernet")]
            : device.kind === "router" || device.kind === "firewall"
              ? [iface("eth0", "eth0", "ethernet"), iface("eth1", "eth1", "ethernet")]
              : device.kind === "switch_l2" || device.kind === "switch_l3"
                ? [
                    iface("Gi0/0", "Gi0/0", "ethernet"),
                    iface("Gi0/1", "Gi0/1", "ethernet"),
                    iface("Gi0/2", "Gi0/2", "ethernet"),
                    iface("Gi0/3", "Gi0/3", "ethernet"),
                  ]
                : device.kind === "olt" || device.kind === "ont"
                  ? [iface("pon0", "pon0", "ethernet"), iface("eth0", "eth0", "ethernet")]
                  : device.kind === "multiuser_peer"
                    ? [iface("peer0", "peer0", "ethernet")]
                    : [iface("eth0", "eth0", "ethernet")];

  const rackable =
    device.nodeType === "router" ||
    device.nodeType === "switch" ||
    device.nodeType === "firewall" ||
    device.nodeType === "server" ||
    device.nodeType === "wlc" ||
    device.nodeType === "central_office" ||
    device.nodeType === "ftth_olt";

  const iotK = iotKindFromCatalog(device.kind);
  const iot: IotProfile | null = iotK
    ? {
        kind: iotK,
        mqttTopic: defaultTopic(iotK, id),
        brokerNodeId: null,
        lastValue: iotK.includes("sensor") ? "0" : "off",
      }
    : null;

  const ftth: FtthProfile | null =
    device.kind === "olt" || device.kind === "ont"
      ? {
          standard: "gpon",
          serialNumber: device.kind === "ont" ? `ONT${seq.toString().padStart(8, "0")}` : "",
          authenticated: false,
          pairedPeerId: null,
        }
      : null;

  const attributes = iot
    ? attrs(0.5, 15, 80_000)
    : ftth
      ? attrs(device.kind === "olt" ? 45 : 8, device.kind === "olt" ? 1200 : 80, 100_000)
      : attrs(12, 120, 50_000);

  const mobilityDomain = (() => {
    let hash = 0x811c9dc5;
    for (let i = 0; i < id.length; i++) {
      hash ^= id.charCodeAt(i);
      hash = Math.imul(hash, 0x01000193);
    }
    return (hash & 0xffff).toString(16).padStart(4, "0");
  })();

  return {
    id,
    name,
    nodeType: device.nodeType,
    position,
    interfaces,
    services: [],
    wireless:
      device.kind === "ap_wifi7" ||
      device.kind === "lap" ||
      device.kind === "laptop" ||
      device.kind === "smartphone"
        ? wifi7Defaults()
        : null,
    wlc:
      device.kind === "wlc"
        ? {
            role: "controller",
            controller: {
              mobilityDomain,
              wlans: [],
              managedAps: [],
              apGroups: [{ id: "default", name: "default", wlanIds: [] }],
            },
          }
        : device.kind === "lap"
          ? {
              role: "lightweight_ap",
              controllerId: null,
              controllerName: null,
              apGroup: "default",
            }
          : null,
    ipPhone:
      device.kind === "ip_phone"
        ? {
            extension: String(1000 + seq),
            displayName: name,
            pbxNodeId: null,
            pbxAddress: null,
            voiceVlan: 100,
            dataVlan: 10,
            registered: false,
            callState: "idle",
            peerExtension: null,
          }
        : null,
    cellTower:
      device.kind === "cell_tower"
        ? {
            technology: "nr5g",
            coverageRadiusM: 250,
            centralOfficeId: null,
            earfcn: 6200,
            txPowerDbm: 40,
          }
        : null,
    centralOffice:
      device.kind === "central_office"
        ? {
            ipPoolCidr: "10.64.0.0/16",
            apnList: ["internet", "internet.4g", "ims"],
            wanGateway: null,
          }
        : null,
    physical: rackable
      ? {
          siteId: "intercity",
          buildingId: "sede-centrale",
          roomId: "sala-server",
          rackId: "rack-01",
          rackUnit: ((seq - 1) % 40) + 1,
          rackHeightU:
            device.nodeType === "server" ||
            device.nodeType === "wlc" ||
            device.nodeType === "ftth_olt"
              ? 2
              : 1,
          chassisSlots:
            device.nodeType === "server" || device.nodeType === "host"
              ? [
                  {
                    id: "pcie-0",
                    label: "PCIe Slot 0 (onboard)",
                    formFactor: "pcie_nic" as const,
                    module: "copper_1_g" as const,
                    interfaceId: "nic-onboard-gi0",
                  },
                  {
                    id: "pcie-1",
                    label: "PCIe Slot 1",
                    formFactor: "pcie_nic" as const,
                    module: null,
                    interfaceId: null,
                  },
                  {
                    id: "pcie-2",
                    label: "PCIe Slot 2",
                    formFactor: "pcie_nic" as const,
                    module: null,
                    interfaceId: null,
                  },
                ]
              : [
                  {
                    id: "cage-0",
                    label: "Cage 0 (SFP+)",
                    formFactor: "sfp_plus" as const,
                    module: null,
                    interfaceId: null,
                  },
                  {
                    id: "cage-1",
                    label: "Cage 1 (SFP+)",
                    formFactor: "sfp_plus" as const,
                    module: null,
                    interfaceId: null,
                  },
                  {
                    id: "cage-2",
                    label: "Cage 2 (SFP28)",
                    formFactor: "sfp28" as const,
                    module: null,
                    interfaceId: null,
                  },
                  {
                    id: "cage-3",
                    label: "Cage 3 (QSFP28)",
                    formFactor: "qsfp28" as const,
                    module: null,
                    interfaceId: null,
                  },
                ],
          floorX: position.x,
          floorY: position.y,
        }
      : {
          siteId: "intercity",
          buildingId: "sede-centrale",
          roomId: "lab-wifi",
          rackId: null,
          rackUnit: null,
          rackHeightU: 0,
          chassisSlots: [
            {
              id: "pcie-0",
              label: "PCIe Slot 0 (onboard)",
              formFactor: "pcie_nic" as const,
              module: "copper_1_g" as const,
              interfaceId: "nic-onboard-gi0",
            },
            {
              id: "pcie-1",
              label: "PCIe Slot 1",
              formFactor: "pcie_nic" as const,
              module: null,
              interfaceId: null,
            },
            {
              id: "pcie-2",
              label: "PCIe Slot 2",
              formFactor: "pcie_nic" as const,
              module: null,
              interfaceId: null,
            },
          ],
          floorX: position.x,
          floorY: position.y,
        },
    attributes,
    iot,
    ftth,
    multiuser:
      device.kind === "multiuser_peer"
        ? {
            role: "host",
            listenPort: 51820,
            publicEndpoint: null,
            vlanId: null,
            localTunnelCidr: null,
            remoteTunnelCidr: null,
            localPublicKey: null,
            remotePublicKey: null,
            remoteEndpoint: null,
            vxlanVni: null,
            status: "disconnected",
            statusMessage: null,
            latencyMs: null,
          }
        : null,
  };
}

export function deviceByKind(kind: string): CatalogDevice | undefined {
  return CATALOG_DEVICES.find((d) => d.kind === kind || d.id === kind);
}
