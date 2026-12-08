import { useCallback, useEffect, useMemo, useState } from "react";

import {
  executeGuestAction,
  fetchGuestState,
  type NodeRuntimeStatus,
} from "../../api/tauriClient";
import { useTopologyStore } from "../../store/useTopologyStore";
import type { Node } from "../../types";
import {
  isGuestActionResult,
  isLiveGuestState,
  parseIpAddrJson,
  parseIpRouteJson,
  type GuestActionResult,
  type LiveGuestState,
} from "../../types/guest";
import { EquivalentCommandsLog } from "./config/EquivalentCommandsLog";
import { GlobalSettingsView } from "./config/GlobalSettingsView";
import { RoutingConfigView } from "./config/RoutingConfigView";
import { SnmpConfigView } from "./config/SnmpConfigView";
import { SwitchingL2View } from "./config/SwitchingL2View";
import { VlanDatabaseView, type VlanRow } from "./config/VlanDatabaseView";
import { WiredInterfaceView } from "./config/WiredInterfaceView";
import { WirelessApInterfaceView } from "./config/WirelessApInterfaceView";
import {
  FirewallConfigViews,
  FirewallSecurityNav,
  type FwNav,
} from "./FirewallConfigViews";

type NavKey =
  | "global"
  | "routing"
  | "switching"
  | "stp"
  | "etherchannel"
  | "portsec"
  | "snmp"
  | `fw:${FwNav}`
  | `iface:${string}`;

interface Props {
  node: Node;
  status: NodeRuntimeStatus | undefined;
}

function downloadText(text: string, filename: string) {
  const blob = new Blob([text], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

export function ConfigTab({ node, status }: Props) {
  const renameNode = useTopologyStore((s) => s.renameNode);
  const patchNodeInterface = useTopologyStore((s) => s.patchNodeInterface);

  const [nav, setNav] = useState<NavKey>("global");
  const [guest, setGuest] = useState<LiveGuestState | null>(null);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [cmdLog, setCmdLog] = useState<string[]>([]);
  const [vlans, setVlans] = useState<VlanRow[]>([{ id: 1, name: "default" }]);

  const ready = status === "ready" || status === "booting";
  const isFirewall = node.nodeType === "firewall";
  const isL3 =
    node.nodeType === "router" ||
    isFirewall ||
    node.nodeType === "switch";
  const isSwitch = node.nodeType === "switch";
  const snmpOk =
    node.nodeType === "router" ||
    node.nodeType === "switch" ||
    node.nodeType === "server" ||
    node.nodeType === "firewall";
  const ifaces = useMemo(() => {
    const fromTopo = node.interfaces.map((i) => i.name);
    const fromLive = parseIpAddrJson(guest?.addresses).map((i) => i.name);
    return Array.from(new Set([...fromTopo, ...fromLive])).filter(
      (n) => n && n !== "lo",
    );
  }, [node.interfaces, guest]);

  const liveIfaces = useMemo(
    () => parseIpAddrJson(guest?.addresses),
    [guest],
  );
  const routes = useMemo(
    () => parseIpRouteJson(guest?.routesV4),
    [guest],
  );

  const refreshState = useCallback(async () => {
    if (!ready) {
      setGuest(null);
      return;
    }
    setLoading(true);
    setLoadError(null);
    try {
      const raw = await fetchGuestState(node.id);
      if (isLiveGuestState(raw)) setGuest(raw);
      else setGuest(raw as LiveGuestState);
    } catch (err) {
      setLoadError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [node.id, ready]);

  useEffect(() => {
    void refreshState();
  }, [refreshState, nav]);

  const appendCommands = (result: GuestActionResult) => {
    const stamp = new Date().toLocaleTimeString();
    const header = `# [${stamp}] ${result.action} — ${result.message || ""}`;
    const lines = result.equivalentCliCommands ?? [];
    setCmdLog((prev) => [...prev, header, ...lines, ""]);
  };

  const onApply = async (
    action: Record<string, unknown>,
  ): Promise<GuestActionResult | null> => {
    setApplying(true);
    try {
      const raw = await executeGuestAction({ nodeId: node.id, action });
      if (!isGuestActionResult(raw)) {
        const fallback: GuestActionResult = {
          success: true,
          action: String(action.type ?? "action"),
          message: "ok",
          equivalentCliCommands: [],
        };
        appendCommands(fallback);
        await refreshState();
        return fallback;
      }
      appendCommands(raw);
      if (!raw.success) {
        throw new Error(raw.message || "Azione fallita");
      }
      // Reflect IPv4 into topology store when applicable.
      if (
        action.type === "configure_ipv4_static" &&
        typeof action.interface === "string" &&
        typeof action.addressCidr === "string"
      ) {
        patchNodeInterface(node.id, action.interface, {
          ipv4: action.addressCidr,
          enabled: true,
        });
      }
      await refreshState();
      return raw;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCmdLog((prev) => [...prev, `# ERROR: ${message}`, ""]);
      return null;
    } finally {
      setApplying(false);
    }
  };

  const selectedIface =
    typeof nav === "string" && nav.startsWith("iface:")
      ? nav.slice("iface:".length)
      : null;

  const liveForSelected =
    selectedIface != null
      ? liveIfaces.find((i) => i.name === selectedIface) ?? null
      : null;

  const isWirelessIface = (name: string) =>
    name.startsWith("wlan") ||
    node.interfaces.find((i) => i.name === name)?.media === "wireless";

  if (!ready) {
    return (
      <div className="config-tab offline">
        <p>Accendi il dispositivo per sincronizzare la configurazione dal kernel.</p>
      </div>
    );
  }

  return (
    <div className="config-tab">
      <aside className="config-nav" aria-label="Impostazioni">
        <div className="config-nav-title">IMPOSTAZIONI</div>
        <button
          type="button"
          className={nav === "global" ? "active" : ""}
          onClick={() => setNav("global")}
        >
          Global Settings
        </button>
        {isL3 && (
          <button
            type="button"
            className={nav === "routing" ? "active" : ""}
            onClick={() => setNav("routing")}
          >
            Routing — Static / OSPF
          </button>
        )}
        {snmpOk && (
          <button
            type="button"
            className={nav === "snmp" ? "active" : ""}
            onClick={() => setNav("snmp")}
          >
            SNMP / NetFlow / TFTP
          </button>
        )}
        {isFirewall && (
          <FirewallSecurityNav
            nav={nav}
            setNav={(section) => setNav(`fw:${section}`)}
          />
        )}
        {isSwitch && (
          <>
            <div className="config-nav-title">Switching</div>
            <button
              type="button"
              className={nav === "switching" ? "active" : ""}
              onClick={() => setNav("switching")}
            >
              VLAN Database
            </button>
            <button
              type="button"
              className={nav === "stp" ? "active" : ""}
              onClick={() => setNav("stp")}
            >
              STP / RSTP
            </button>
            <button
              type="button"
              className={nav === "etherchannel" ? "active" : ""}
              onClick={() => setNav("etherchannel")}
            >
              EtherChannel
            </button>
            <button
              type="button"
              className={nav === "portsec" ? "active" : ""}
              onClick={() => setNav("portsec")}
            >
              Port Security
            </button>
          </>
        )}
        <div className="config-nav-title">Interface</div>
        {ifaces.map((name) => (
          <button
            key={name}
            type="button"
            className={nav === `iface:${name}` ? "active" : ""}
            onClick={() => setNav(`iface:${name}`)}
          >
            {name}
            {isWirelessIface(name) ? " (Wi-Fi)" : ""}
          </button>
        ))}
        {ifaces.length === 0 && (
          <span className="muted config-nav-empty">Nessuna interfaccia</span>
        )}
      </aside>

      <div className="config-main">
        {loading && <p className="muted">Sincronizzazione stato guest…</p>}
        {loadError && <p className="config-error">{loadError}</p>}

        {nav === "global" && (
          <GlobalSettingsView
            node={node}
            state={guest}
            applying={applying}
            onApply={onApply}
            onRename={(name) => renameNode(node.id, name)}
            onExportText={downloadText}
          />
        )}
        {nav === "routing" && (
          <RoutingConfigView
            applying={applying}
            routes={routes}
            onApply={onApply}
          />
        )}
        {nav === "snmp" && snmpOk && (
          <SnmpConfigView node={node} applying={applying} onApply={onApply} />
        )}
        {nav === "switching" && (
          <VlanDatabaseView
            applying={applying}
            vlans={vlans}
            onApply={onApply}
            onLocalChange={setVlans}
          />
        )}
        {(nav === "stp" || nav === "etherchannel" || nav === "portsec") && (
          <SwitchingL2View
            applying={applying}
            state={guest}
            ifaces={ifaces}
            onApply={onApply}
          />
        )}
        {typeof nav === "string" && nav.startsWith("fw:") && (
          <FirewallConfigViews
            applying={applying}
            state={guest}
            ifaces={ifaces}
            section={nav.slice(3) as FwNav}
            onApply={onApply}
            onRefresh={refreshState}
          />
        )}
        {selectedIface &&
          (isWirelessIface(selectedIface) ? (
            <WirelessApInterfaceView
              ifaceName={selectedIface}
              wireless={node.wireless}
              applying={applying}
              managedByWlc={
                node.wlc?.role === "lightweight_ap" && node.wlc.controllerId
                  ? node.wlc.controllerName || node.wlc.controllerId
                  : null
              }
              onApply={onApply}
            />
          ) : (
            <WiredInterfaceView
              ifaceName={selectedIface}
              nodeType={node.nodeType}
              live={liveForSelected}
              applying={applying}
              knownVlans={vlans.map((v) => v.id)}
              onApply={onApply}
            />
          ))}

        <EquivalentCommandsLog
          lines={cmdLog}
          onClear={() => setCmdLog([])}
        />
      </div>
    </div>
  );
}
