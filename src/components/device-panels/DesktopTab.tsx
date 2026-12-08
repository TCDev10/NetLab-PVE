import { useMemo, useState } from "react";

import type { NodeRuntimeStatus } from "../../api/tauriClient";
import type { Node, NodeType } from "../../types";
import { CellularSettingsApp } from "./desktop-apps/CellularSettingsApp";
import { CommandPromptApp } from "./desktop-apps/CommandPromptApp";
import { DesktopLauncher } from "./desktop-apps/DesktopLauncher";
import { EmailClientApp } from "./desktop-apps/EmailClientApp";
import { FtpClientApp } from "./desktop-apps/FtpClientApp";
import { HostFirewallApp } from "./desktop-apps/HostFirewallApp";
import { IpConfigurationApp } from "./desktop-apps/IpConfigurationApp";
import { MibBrowserApp } from "./desktop-apps/MibBrowserApp";
import { NetFlowCollectorApp } from "./desktop-apps/NetFlowCollectorApp";
import { PcWirelessApp } from "./desktop-apps/PcWirelessApp";
import { ProgrammingIdeApp } from "./desktop-apps/ProgrammingIdeApp";
import { SerialTerminalApp } from "./desktop-apps/SerialTerminalApp";
import { SoftphoneApp } from "./desktop-apps/SoftphoneApp";
import { DESKTOP_APPS, type DesktopAppId } from "./desktop-apps/types";
import { WebBrowserApp } from "./desktop-apps/WebBrowserApp";
import { WireGuardClientApp } from "./desktop-apps/WireGuardClientApp";

interface Props {
  node: Node;
  status: NodeRuntimeStatus | undefined;
}

const END_DEVICE_TYPES: NodeType[] = [
  "host",
  "server",
  "iot_mcu",
  "iot_sbc",
  "sensor",
  "actuator",
  "ip_phone",
];

export function supportsDesktop(nodeType: NodeType): boolean {
  return END_DEVICE_TYPES.includes(nodeType);
}

export function DesktopTab({ node, status }: Props) {
  const [openApp, setOpenApp] = useState<DesktopAppId | null>(null);

  const title = useMemo(() => {
    if (!openApp) return null;
    return DESKTOP_APPS.find((a) => a.id === openApp)?.label ?? openApp;
  }, [openApp]);

  if (!supportsDesktop(node.nodeType)) {
    return (
      <div className="desktop-tab offline">
        <p>
          La scheda Desktop è disponibile sugli End Device (PC, Laptop, Server,
          Smartphone, Tablet).
        </p>
      </div>
    );
  }

  const ready = status === "ready" || status === "booting";
  if (!ready) {
    return (
      <div className="desktop-tab offline">
        <p>Accendi il dispositivo per usare le applicazioni Desktop guest.</p>
      </div>
    );
  }

  return (
    <div className="desktop-tab">
      <div className="desktop-chrome">
        {openApp ? (
          <>
            <button
              type="button"
              className="btn"
              onClick={() => setOpenApp(null)}
            >
              ← Desktop
            </button>
            <span className="desktop-open-title">App aperta: {title}</span>
          </>
        ) : (
          <span className="muted">Desktop — {node.name}</span>
        )}
      </div>
      <div className="desktop-body">
        {!openApp && <DesktopLauncher onOpen={setOpenApp} />}
        {openApp === "ip_config" && (
          <IpConfigurationApp node={node} status={status} />
        )}
        {openApp === "pc_wireless" && (
          <PcWirelessApp node={node} status={status} />
        )}
        {openApp === "command_prompt" && (
          <CommandPromptApp node={node} status={status} />
        )}
        {openApp === "serial_terminal" && (
          <SerialTerminalApp node={node} status={status} />
        )}
        {openApp === "web_browser" && (
          <WebBrowserApp node={node} status={status} />
        )}
        {openApp === "wireguard" && (
          <WireGuardClientApp node={node} status={status} />
        )}
        {openApp === "host_firewall" && (
          <HostFirewallApp node={node} status={status} />
        )}
        {openApp === "programming_ide" && (
          <ProgrammingIdeApp node={node} status={status} />
        )}
        {openApp === "softphone" && (
          <SoftphoneApp node={node} status={status} />
        )}
        {openApp === "cellular" && (
          <CellularSettingsApp node={node} status={status} />
        )}
        {openApp === "email" && <EmailClientApp node={node} status={status} />}
        {openApp === "ftp_client" && (
          <FtpClientApp node={node} status={status} />
        )}
        {openApp === "mib_browser" && (
          <MibBrowserApp node={node} status={status} />
        )}
        {openApp === "netflow_collector" && (
          <NetFlowCollectorApp node={node} status={status} />
        )}
      </div>
    </div>
  );
}
