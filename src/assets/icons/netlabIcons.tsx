import type { CSSProperties, ReactElement, SVGProps } from "react";

import type { CatalogDevice } from "../../catalog/devices";
import type { CanvasTool } from "../../store/useTopologyStore";
import type { Node } from "../../types";

type SvgProps = SVGProps<SVGSVGElement> & { title?: string };

const base = (props: SvgProps): SVGProps<SVGSVGElement> => ({
  viewBox: "0 0 32 32",
  width: 22,
  height: 22,
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.6,
  strokeLinejoin: "round",
  strokeLinecap: "round",
  "aria-hidden": props.title ? undefined : true,
  role: props.title ? "img" : undefined,
  ...props,
});

export function IconRouter(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="4" y="10" width="24" height="12" rx="2" />
      <circle cx="10" cy="16" r="1.6" fill="currentColor" stroke="none" />
      <circle cx="16" cy="16" r="1.6" fill="currentColor" stroke="none" />
      <circle cx="22" cy="16" r="1.6" fill="currentColor" stroke="none" />
      <path d="M8 10V7M16 10V6M24 10V7" />
    </svg>
  );
}

export function IconSwitch(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="3" y="8" width="26" height="16" rx="2" />
      <path d="M7 14h4M13 14h4M19 14h4M7 18h4M13 18h4M19 18h4" />
    </svg>
  );
}

export function IconAp(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M16 22v-6" />
      <circle cx="16" cy="14" r="2.2" />
      <path d="M10 12a8 8 0 0 1 12 0M7 9a12 12 0 0 1 18 0" />
      <rect x="12" y="22" width="8" height="3" rx="1" />
    </svg>
  );
}

export function IconFirewall(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M16 4l10 4v7c0 7-4.5 11-10 13C10.5 26 6 22 6 15V8l10-4z" />
      <path d="M12 15h8M16 11v8" />
    </svg>
  );
}

export function IconPc(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="5" y="6" width="22" height="14" rx="1.5" />
      <path d="M12 24h8M16 20v4" />
    </svg>
  );
}

export function IconLaptop(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="6" y="7" width="20" height="12" rx="1.5" />
      <path d="M4 22h24l-2-3H6l-2 3z" />
    </svg>
  );
}

export function IconServer(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="7" y="4" width="18" height="8" rx="1.5" />
      <rect x="7" y="12" width="18" height="8" rx="1.5" />
      <rect x="7" y="20" width="18" height="8" rx="1.5" />
      <circle cx="11" cy="8" r="1" fill="currentColor" stroke="none" />
      <circle cx="11" cy="16" r="1" fill="currentColor" stroke="none" />
      <circle cx="11" cy="24" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconPhone(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="10" y="3" width="12" height="26" rx="2" />
      <path d="M13 7h6M14 25h4" />
    </svg>
  );
}

export function IconWlc(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="4" y="9" width="24" height="14" rx="2" />
      <path d="M8 16h4M14 16h4M20 16h4" />
      <path d="M16 9V6M12 7a5 5 0 0 1 8 0" />
    </svg>
  );
}

export function IconTower(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M16 4v24M10 28l6-10 6 10M12 10h8" />
      <path d="M9 7a10 10 0 0 1 14 0" />
    </svg>
  );
}

export function IconOnt(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="5" y="11" width="22" height="12" rx="2" />
      <path d="M9 17h4M16 17h7" />
      <circle cx="11" cy="17" r="1.2" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSensor(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <circle cx="16" cy="16" r="8" />
      <circle cx="16" cy="16" r="2.5" fill="currentColor" stroke="none" />
      <path d="M16 4v3M16 25v3M4 16h3M25 16h3" />
    </svg>
  );
}

export function IconActuator(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M16 6v8M10 12a6 6 0 1 0 12 0" />
      <rect x="12" y="20" width="8" height="6" rx="1" />
    </svg>
  );
}

export function IconCable(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M6 10c4 0 4 12 10 12s6-12 10-12" />
      <circle cx="6" cy="10" r="2" />
      <circle cx="26" cy="10" r="2" />
    </svg>
  );
}

export function IconSelect(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M8 4l4 22 5-7 8-2z" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconNote(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M8 5h12l4 4v18H8z" />
      <path d="M20 5v4h4M11 14h10M11 18h10M11 22h7" />
    </svg>
  );
}

export function IconDelete(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M8 10h16M12 10V8h8v2M11 10l1 14h8l1-14" />
    </svg>
  );
}

export function IconUndo(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M10 14H6l5-6 5 6h-4a8 8 0 1 1-2 10" />
    </svg>
  );
}

export function IconRedo(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M22 14h4l-5-6-5 6h4a8 8 0 1 0 2 10" />
    </svg>
  );
}

export function IconPlay(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M10 7l14 9-14 9z" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconPause(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="9" y="7" width="5" height="18" rx="1" fill="currentColor" stroke="none" />
      <rect x="18" y="7" width="5" height="18" rx="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSettings(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <circle cx="16" cy="16" r="3.5" />
      <path d="M16 5v3M16 24v3M5 16h3M24 16h3M8.5 8.5l2.1 2.1M21.4 21.4l2.1 2.1M23.5 8.5l-2.1 2.1M10.6 21.4l-2.1 2.1" />
    </svg>
  );
}

export function IconInspect(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <circle cx="14" cy="14" r="7" />
      <path d="M19.5 19.5L26 26" strokeWidth="2.2" />
    </svg>
  );
}

export function IconPdu(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="5" y="9" width="18" height="12" rx="2" />
      <path d="M23 13l5 3-5 3" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSubnet(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="5" y="7" width="22" height="18" rx="2" strokeDasharray="3 2" />
      <circle cx="12" cy="16" r="2" />
      <circle cx="20" cy="16" r="2" />
    </svg>
  );
}

export function IconFiber(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <path d="M5 16h6M21 16h6" />
      <path d="M11 12h10v8H11z" />
      <circle cx="16" cy="16" r="1.5" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSerial(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="4" y="12" width="10" height="8" rx="1" />
      <rect x="18" y="12" width="10" height="8" rx="1" />
      <path d="M14 16h4" />
    </svg>
  );
}

export function IconPeer(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <circle cx="11" cy="12" r="4" />
      <circle cx="22" cy="12" r="4" />
      <path d="M4 26c1.5-5 5-7 7-7s5.5 2 7 7M15 26c1.5-5 5-7 7-7s4 1.5 5.5 5" />
    </svg>
  );
}

export function IconGeneric(p: SvgProps = {}): ReactElement {
  return (
    <svg {...base(p)}>
      {p.title ? <title>{p.title}</title> : null}
      <rect x="6" y="6" width="20" height="20" rx="3" />
      <path d="M11 16h10M16 11v10" />
    </svg>
  );
}

const KIND_ICONS: Record<CatalogDevice["kind"], (p?: SvgProps) => ReactElement> = {
  router: IconRouter,
  switch_l2: IconSwitch,
  switch_l3: IconSwitch,
  ap_wifi7: IconAp,
  lap: IconAp,
  firewall: IconFirewall,
  wlc: IconWlc,
  ip_phone: IconPhone,
  cell_tower: IconTower,
  central_office: IconServer,
  olt: IconOnt,
  ont: IconOnt,
  pc: IconPc,
  laptop: IconLaptop,
  server: IconServer,
  smartphone: IconPhone,
  tablet: IconLaptop,
  sniffer: IconInspect,
  mcu: IconSensor,
  sbc: IconSensor,
  sensor_temp: IconSensor,
  sensor_motion: IconSensor,
  sensor_light: IconSensor,
  actuator_lamp: IconActuator,
  actuator_door: IconActuator,
  actuator_fan: IconActuator,
  multiuser_peer: IconPeer,
};

export function DeviceKindIcon({
  kind,
  className,
  style,
  title,
}: {
  kind: CatalogDevice["kind"] | string;
  className?: string;
  style?: CSSProperties;
  title?: string;
}): ReactElement {
  const Comp = KIND_ICONS[kind as CatalogDevice["kind"]] ?? IconGeneric;
  return <Comp className={className} style={style} title={title} />;
}

export function ToolIcon({
  tool,
  className,
}: {
  tool: CanvasTool;
  className?: string;
}): ReactElement {
  switch (tool) {
    case "select":
      return <IconSelect className={className} />;
    case "cable_auto":
    case "copper":
      return <IconCable className={className} />;
    case "fiber":
      return <IconFiber className={className} />;
    case "serial":
      return <IconSerial className={className} />;
    case "note":
      return <IconNote className={className} />;
    case "subnet":
      return <IconSubnet className={className} />;
    case "delete":
      return <IconDelete className={className} />;
    default:
      return <IconGeneric className={className} />;
  }
}

/** Short Konva-friendly label kept for canvas Text (SVG overlay is catalog/toolbar). */
export function canvasIconGlyph(node: Node): string {
  if (node.nodeType === "access_point") {
    return node.wlc?.role === "lightweight_ap" ? "AP" : "AP";
  }
  if (node.nodeType === "router") return "R";
  if (node.nodeType === "switch") return "SW";
  if (node.nodeType === "firewall") return "FW";
  if (node.nodeType === "wlc") return "WC";
  if (node.nodeType === "ip_phone") return "IP";
  if (node.nodeType === "cell_tower") return "CT";
  if (node.nodeType === "central_office") return "CO";
  if (node.nodeType === "server") return "SV";
  if (node.nodeType === "ftth_olt") return "OL";
  if (node.nodeType === "ftth_ont") return "ON";
  if (node.nodeType === "multiuser_peer") return "MU";
  if (node.nodeType === "iot_mcu") return "MC";
  if (node.nodeType === "iot_sbc") return "SB";
  if (node.iot?.kind === "temp_sensor") return "°C";
  if (node.iot?.kind === "motion_sensor") return "MO";
  if (node.iot?.kind === "light_sensor") return "LX";
  if (node.iot?.kind === "lamp_actuator") return "LA";
  if (node.iot?.kind === "door_actuator") return "DR";
  if (node.iot?.kind === "fan_actuator") return "FN";
  if (node.nodeType === "host") return "PC";
  return "?";
}
