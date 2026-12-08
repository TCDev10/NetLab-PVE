/** Default geographic / building hierarchy for Physical Workspace. */

import {
  formatSpeedMbps,
  moduleCatalogEntry,
  NIC_MODULE_CATALOG,
  type NicModuleCatalogEntry,
} from "../../types/schemas";
import type { HardwareModuleType, Link, Node, SlotFormFactor } from "../../types";

export interface SiteNode {
  id: string;
  label: string;
  children?: SiteNode[];
  kind: "site" | "building" | "room";
  view?: "rack" | "floorplan";
}

export const PHYSICAL_SITE_TREE: SiteNode = {
  id: "intercity",
  label: "Intercity",
  kind: "site",
  children: [
    {
      id: "sede-centrale",
      label: "Sede Centrale",
      kind: "building",
      children: [
        {
          id: "sala-server",
          label: "Sala Server",
          kind: "room",
          view: "rack",
        },
        {
          id: "lab-wifi",
          label: "Lab Wireless",
          kind: "room",
          view: "floorplan",
        },
      ],
    },
  ],
};

/** Full NIC / transceiver palette (grouped in the chassis modal). */
export const MODULE_CATALOG: NicModuleCatalogEntry[] = NIC_MODULE_CATALOG;

export const RACK_UNITS = 42;

export function breadcrumbPath(
  roomId: string,
): { id: string; label: string }[] {
  const path: { id: string; label: string }[] = [
    { id: PHYSICAL_SITE_TREE.id, label: PHYSICAL_SITE_TREE.label },
  ];
  for (const b of PHYSICAL_SITE_TREE.children ?? []) {
    for (const r of b.children ?? []) {
      if (r.id === roomId) {
        path.push({ id: b.id, label: b.label });
        path.push({ id: r.id, label: r.label });
        return path;
      }
    }
  }
  path.push({ id: "sede-centrale", label: "Sede Centrale" });
  path.push({ id: roomId, label: roomId });
  return path;
}

export function slotFormFactorLabel(ff?: SlotFormFactor | null): string {
  switch (ff) {
    case "sfp":
      return "SFP";
    case "sfp_plus":
      return "SFP+";
    case "sfp28":
      return "SFP28";
    case "qsfp_plus":
      return "QSFP+";
    case "qsfp28":
      return "QSFP28";
    case "pcie_nic":
    default:
      return "PCIe NIC";
  }
}

export function moduleForInterface(
  node: Node,
  ifaceId: string,
): HardwareModuleType | null {
  const slots = node.physical?.chassisSlots ?? [];
  for (const s of slots) {
    if (s.interfaceId === ifaceId && s.module) return s.module;
  }
  const iface = node.interfaces.find((i) => i.id === ifaceId || i.name === ifaceId);
  if (!iface) return "copper_1_g";
  if (iface.media === "wireless") return "wifi7_mlo_card";
  if (iface.media === "serial") return "serial";
  return "copper_1_g";
}

/** Canvas cable label: `10G NIC → 1G Negotiated`. */
export function linkSpeedLabel(link: Link, nodes: Node[]): string {
  const a = nodes.find((n) => n.id === link.sourceNodeId);
  const b = nodes.find((n) => n.id === link.targetNodeId);
  if (!a || !b) {
    return link.negotiatedSpeedMbps
      ? `${formatSpeedMbps(link.negotiatedSpeedMbps)} Negotiated`
      : "";
  }
  const modA = moduleCatalogEntry(
    moduleForInterface(a, link.sourceInterfaceId) ?? undefined,
  );
  const modB = moduleCatalogEntry(
    moduleForInterface(b, link.targetInterfaceId) ?? undefined,
  );
  const maxA = modA?.maxSpeedMbps ?? 1000;
  const maxB = modB?.maxSpeedMbps ?? 1000;
  const cardMax = Math.max(maxA, maxB);
  const negotiated =
    link.negotiatedSpeedMbps ??
    link.degradation?.bandwidthMbps ??
    Math.min(maxA, maxB);
  if (!negotiated) return "";
  if (cardMax > negotiated) {
    return `${formatSpeedMbps(cardMax)} NIC → ${formatSpeedMbps(Number(negotiated))} Negotiated`;
  }
  return `${formatSpeedMbps(Number(negotiated))} Negotiated`;
}
