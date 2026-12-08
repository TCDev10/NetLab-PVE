import { useEffect, useState } from "react";

import { useActivityStore } from "../store/useActivityStore";
import { useTopologyStore } from "../store/useTopologyStore";
import { EvpnWizardModal } from "./EvpnWizardModal";
import { MultiuserPeerModal } from "./MultiuserPeerModal";
import { AttributesTab } from "./device-panels/AttributesTab";
import { CliTerminalTab } from "./device-panels/CliTerminalTab";
import { ConfigTab } from "./device-panels/ConfigTab";
import { DesktopTab, supportsDesktop } from "./device-panels/DesktopTab";
import { FtthConfigPanel } from "./device-panels/FtthConfigPanel";
import { IotControlsPanel } from "./device-panels/IotControlsPanel";
import { ServicesTab, supportsServices } from "./device-panels/ServicesTab";
import { IpPhoneGuiView } from "./device-panels/IpPhoneGuiView";
import { WlcManagementPanel } from "./device-panels/WlcManagementPanel";

type DrawerTab =
  | "cli"
  | "config"
  | "desktop"
  | "services"
  | "attributes"
  | "iot"
  | "ftth"
  | "wlc"
  | "phone";

function deviceSubtitle(nodeType: string): string {
  switch (nodeType) {
    case "router":
      return " (Router FRR)";
    case "access_point":
      return " (OpenWrt Wi-Fi 7)";
    case "switch":
      return " (Switch L2/L3)";
    case "host":
      return " (End Device)";
    case "server":
      return " (Server)";
    case "wlc":
      return " (Wireless LAN Controller)";
    case "ip_phone":
      return " (IP Phone SIP)";
    case "cell_tower":
      return " (Cell Tower 4G/5G)";
    case "central_office":
      return " (Central Office)";
    case "iot_mcu":
      return " (IoT MCU)";
    case "iot_sbc":
      return " (IoT SBC)";
    case "sensor":
      return " (Sensore MQTT)";
    case "actuator":
      return " (Attuatore MQTT)";
    case "ftth_olt":
      return " (FTTH OLT)";
    case "ftth_ont":
      return " (FTTH ONT)";
    case "multiuser_peer":
      return " (Multiuser Peer WG/VXLAN)";
    default:
      return "";
  }
}

/** Bottom drawer: CLI + Config + Desktop + Services + Attributes/IoT/FTTH. */
export function DeviceDrawer() {
  const selectedNodeId = useTopologyStore((s) => s.selectedNodeId);
  const node = useTopologyStore((s) =>
    selectedNodeId ? s.getNode(selectedNodeId) : undefined,
  );
  const status = useTopologyStore((s) =>
    selectedNodeId ? s.nodeStatuses[selectedNodeId] : undefined,
  );
  const hideConfig = useActivityStore(
    (s) => s.session?.uiLocks.hideConfigTab ?? false,
  );
  const hideDesktop = useActivityStore(
    (s) => s.session?.uiLocks.hideDesktopTab ?? false,
  );
  const hideServices = useActivityStore(
    (s) => s.session?.uiLocks.hideServicesTab ?? false,
  );
  const [tab, setTab] = useState<DrawerTab>("cli");
  const [evpnOpen, setEvpnOpen] = useState(false);
  const [multiuserOpen, setMultiuserOpen] = useState(false);

  const configAllowed = !hideConfig;
  const desktopAllowed = !hideDesktop;
  const servicesAllowed = !hideServices;
  const wlcOk = node?.nodeType === "wlc";
  const phoneOk = node?.nodeType === "ip_phone";

  useEffect(() => {
    if (tab === "config" && !configAllowed) setTab("cli");
    if (tab === "desktop" && !desktopAllowed) setTab("cli");
    if (tab === "services" && !servicesAllowed) setTab("cli");
    if (tab === "wlc" && !wlcOk) setTab("cli");
    if (tab === "phone" && !phoneOk) setTab("cli");
  }, [tab, configAllowed, desktopAllowed, servicesAllowed, wlcOk, phoneOk]);

  useEffect(() => {
    if (wlcOk) setTab("wlc");
    else if (phoneOk) setTab("phone");
  }, [selectedNodeId, wlcOk, phoneOk]);

  if (!node) {
    return (
      <div className="device-drawer empty">
        Drawer Dispositivo: seleziona un nodo sul canvas
      </div>
    );
  }

  const desktopOk = supportsDesktop(node.nodeType) && desktopAllowed;
  const servicesOk = supportsServices(node.nodeType) && servicesAllowed;
  const iotOk = Boolean(node.iot);
  const ftthOk =
    node.nodeType === "ftth_olt" || node.nodeType === "ftth_ont";
  const evpnOk =
    node.nodeType === "router" ||
    node.nodeType === "switch" ||
    node.nodeType === "firewall";
  const multiuserOk = node.nodeType === "multiuser_peer";

  return (
    <div className="device-drawer">
      <div className="device-drawer-header">
        <strong>
          Dispositivo: {node.name}
          {node.nodeType === "ip_phone" && node.ipPhone?.extension
            ? ` (Interno: ${node.ipPhone.extension})`
            : deviceSubtitle(node.nodeType)}
        </strong>
        <span className="muted">
          {node.nodeType}
          {status ? ` · ${status.status}` : ""}
        </span>
        {evpnOk ? (
          <button
            type="button"
            className="evpn-launch"
            onClick={() => setEvpnOpen(true)}
          >
            Wizard VXLAN/EVPN
          </button>
        ) : null}
        {multiuserOk ? (
          <button
            type="button"
            className="evpn-launch"
            onClick={() => setMultiuserOpen(true)}
          >
            Connessione Multiuser
          </button>
        ) : null}
      </div>
      <div className="device-drawer-tabs" role="tablist">
        {(
          [
            ["cli", "Terminale CLI", true],
            ["wlc", "Gestione WLC", wlcOk],
            ["phone", "Telefono GUI", phoneOk],
            ["config", "Config", configAllowed && !wlcOk],
            ["desktop", "Desktop", desktopOk],
            ["services", "Services", servicesOk],
            ["attributes", "Attributes", true],
            ["iot", "IoT MQTT", iotOk],
            ["ftth", "FTTH", ftthOk],
          ] as const
        ).map(([id, label, enabled]) => (
          <button
            key={id}
            type="button"
            className={`tab${tab === id ? " active" : ""}`}
            role="tab"
            aria-selected={tab === id}
            disabled={!enabled}
            hidden={
              (id === "wlc" && !wlcOk) ||
              (id === "phone" && !phoneOk) ||
              (id === "config" && (!configAllowed || wlcOk)) ||
              (id === "desktop" && !desktopAllowed) ||
              (id === "services" && !servicesAllowed)
            }
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="device-drawer-body">
        {tab === "cli" && (
          <CliTerminalTab node={node} status={status?.status} />
        )}
        {tab === "wlc" && wlcOk && <WlcManagementPanel node={node} />}
        {tab === "phone" && phoneOk && <IpPhoneGuiView node={node} />}
        {tab === "config" && configAllowed && (
          <ConfigTab node={node} status={status?.status} />
        )}
        {tab === "desktop" && desktopOk && (
          <DesktopTab node={node} status={status?.status} />
        )}
        {tab === "services" && servicesOk && (
          <ServicesTab node={node} status={status?.status} />
        )}
        {tab === "attributes" && <AttributesTab node={node} />}
        {tab === "iot" && iotOk && <IotControlsPanel node={node} />}
        {tab === "ftth" && ftthOk && <FtthConfigPanel node={node} />}
      </div>
      {evpnOpen ? (
        <EvpnWizardModal node={node} onClose={() => setEvpnOpen(false)} />
      ) : null}
      {multiuserOpen ? (
        <MultiuserPeerModal
          node={node}
          onClose={() => setMultiuserOpen(false)}
        />
      ) : null}
    </div>
  );
}
