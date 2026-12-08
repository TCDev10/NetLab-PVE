import { useCallback, useEffect, useState } from "react";

import {
  configureService,
  runServiceAction,
  startStopService,
  type ServicePanelProps,
} from "./serviceApi";

export function FtpServicePanel(props: ServicePanelProps) {
  return <FtpTftpInner {...props} service="ftp" />;
}

export function TftpServicePanel(props: ServicePanelProps) {
  return <FtpTftpInner {...props} service="tftp" />;
}

function FtpTftpInner(
  props: ServicePanelProps & { service: "ftp" | "tftp" },
) {
  const { service } = props;
  const [root, setRoot] = useState(service === "ftp" ? "/srv/ftp" : "/srv/tftp");
  const [files, setFiles] = useState("");

  const refreshFiles = useCallback(async () => {
    try {
      if (service === "tftp") {
        const r = await runServiceAction(props.nodeId, { type: "tftp_list" });
        setFiles(r.stdout || "");
      } else {
        const r = await runServiceAction(props.nodeId, {
          type: "ftp_list",
          host: "127.0.0.1",
          port: 21,
          username: "cisco",
          password: "cisco",
          remotePath: "",
          rootHint: root,
        });
        setFiles(r.stdout || "");
      }
    } catch {
      /* ignore until service up */
    }
  }, [props.nodeId, root, service]);

  useEffect(() => {
    void refreshFiles();
  }, [refreshFiles, props.running]);

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      if (service === "ftp") {
        await configureService(props.nodeId, {
          service: "ftp",
          port: 21,
          root,
          username: "cisco",
          password: "cisco",
          anonymous: true,
        });
      } else {
        await configureService(props.nodeId, {
          service: "tftp",
          port: 69,
          root,
        });
      }
      props.onInfo(`${service.toUpperCase()} root ${root}`);
      await props.onStatusesChanged();
      await refreshFiles();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const toggle = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      if (!props.running) await apply();
      const result = await startStopService(
        props.nodeId,
        service,
        !props.running,
      );
      props.onInfo(result.message);
      await props.onStatusesChanged();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  return (
    <div className="svc-panel">
      <h3>
        {service === "ftp" ? "FTP (vsftpd / Python)" : "TFTP (dnsmasq / tftpd)"}
      </h3>
      <p className="muted">
        Directory confinata — path traversal bloccato · pacchetti reali in
        Simulation Mode
      </p>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <label className="config-field">
        <span>Root</span>
        <input
          value={root}
          disabled={props.busy}
          onChange={(e) => setRoot(e.target.value)}
        />
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva
        </button>
        <button
          type="button"
          disabled={props.busy}
          onClick={() => void refreshFiles()}
        >
          Elenco file
        </button>
      </div>
      <pre className="svc-log">{files || "(vuoto)"}</pre>
      <p className="muted">{props.details}</p>
    </div>
  );
}
