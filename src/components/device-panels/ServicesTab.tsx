import { useCallback, useEffect, useMemo, useState } from "react";

import type { NodeRuntimeStatus } from "../../api/tauriClient";
import type { Node, NodeType } from "../../types";
import {
  SERVICE_MENU,
  type ServiceKind,
  type ServiceStatus,
} from "../../types/services";
import { DhcpServicePanel } from "./services/DhcpServicePanel";
import { DnsServicePanel } from "./services/DnsServicePanel";
import { HttpServicePanel } from "./services/HttpServicePanel";
import { MiniCaServicePanel } from "./services/MiniCaServicePanel";
import { MqttServicePanel } from "./services/MqttServicePanel";
import { NtpServicePanel } from "./services/NtpServicePanel";
import { RadiusServicePanel } from "./services/RadiusServicePanel";
import { refreshServiceStatuses } from "./services/serviceApi";
import { EmailServicePanel } from "./services/EmailServicePanel";
import {
  FtpServicePanel,
  TftpServicePanel,
} from "./services/FtpTftpServicePanel";
import { NetflowServicePanel } from "./services/NetflowServicePanel";
import { SipPbxServicePanel } from "./services/SipPbxServicePanel";
import { SyslogServicePanel } from "./services/SyslogServicePanel";
import { WireGuardServicePanel } from "./services/WireGuardServicePanel";

interface Props {
  node: Node;
  status: NodeRuntimeStatus | undefined;
}

export function supportsServices(nodeType: NodeType): boolean {
  return nodeType === "server";
}

export function ServicesTab({ node, status }: Props) {
  const [selected, setSelected] = useState<ServiceKind>("http");
  const [statuses, setStatuses] = useState<ServiceStatus[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const ready = status === "ready" || status === "booting";

  const statusMap = useMemo(() => {
    const map = new Map<ServiceKind, ServiceStatus>();
    for (const s of statuses) map.set(s.service, s);
    return map;
  }, [statuses]);

  const refresh = useCallback(async () => {
    if (!ready) return;
    setLoading(true);
    try {
      const list = await refreshServiceStatuses(node.id);
      setStatuses(list);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [node.id, ready]);

  useEffect(() => {
    void refresh();
    const t = window.setInterval(() => void refresh(), 5000);
    return () => window.clearInterval(t);
  }, [refresh]);

  const panelProps = {
    nodeId: node.id,
    running: statusMap.get(selected)?.running ?? false,
    details: statusMap.get(selected)?.details ?? "",
    busy,
    onBusy: setBusy,
    onError: setError,
    onInfo: setInfo,
    onStatusesChanged: refresh,
  };

  if (!supportsServices(node.nodeType)) {
    return (
      <div className="services-tab offline">
        <p>La scheda Services è disponibile sui nodi Server.</p>
      </div>
    );
  }

  if (!ready) {
    return (
      <div className="services-tab offline">
        <p>Accendi il server per gestire i demoni guest.</p>
      </div>
    );
  }

  return (
    <div className="services-tab">
      <aside className="svc-nav" aria-label="Servizi server">
        <div className="config-nav-title">SERVIZI SERVER</div>
        {SERVICE_MENU.map((item) => {
          const st = statusMap.get(item.id);
          const on = st?.running ?? false;
          return (
            <button
              key={item.id}
              type="button"
              className={selected === item.id ? "active" : ""}
              onClick={() => {
                setSelected(item.id);
                setError(null);
                setInfo(null);
              }}
            >
              <span>{item.label}</span>
              <span className={`svc-pill ${on ? "on" : "off"}`}>
                {on ? "ON" : "OFF"}
              </span>
            </button>
          );
        })}
        {loading && <span className="muted config-nav-empty">Aggiornamento…</span>}
      </aside>
      <div className="svc-main">
        {error && <p className="config-error">{error}</p>}
        {info && <p className="config-info">{info}</p>}
        {selected === "dhcp" && <DhcpServicePanel {...panelProps} />}
        {selected === "dns" && <DnsServicePanel {...panelProps} />}
        {selected === "ca" && <MiniCaServicePanel {...panelProps} />}
        {selected === "http" && <HttpServicePanel {...panelProps} />}
        {selected === "wireguard" && <WireGuardServicePanel {...panelProps} />}
        {selected === "mqtt" && <MqttServicePanel {...panelProps} />}
        {selected === "radius" && <RadiusServicePanel {...panelProps} />}
        {selected === "ntp" && <NtpServicePanel {...panelProps} />}
        {selected === "syslog" && <SyslogServicePanel {...panelProps} />}
        {selected === "sip_pbx" && <SipPbxServicePanel {...panelProps} />}
        {selected === "email" && <EmailServicePanel {...panelProps} />}
        {selected === "ftp" && <FtpServicePanel {...panelProps} />}
        {selected === "tftp" && <TftpServicePanel {...panelProps} />}
        {selected === "netflow" && <NetflowServicePanel {...panelProps} />}
      </div>
    </div>
  );
}
