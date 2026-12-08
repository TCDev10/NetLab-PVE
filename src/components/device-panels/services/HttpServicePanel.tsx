import { useCallback, useEffect, useState } from "react";

import {
  configureService,
  listWebFiles,
  readWebFile,
  startStopService,
  writeWebFile,
  type ServicePanelProps,
} from "./serviceApi";
import type { WebFileEntry } from "../../../types/services";

export function HttpServicePanel(props: ServicePanelProps) {
  const [httpOn, setHttpOn] = useState(true);
  const [httpsOn, setHttpsOn] = useState(true);
  const [http3, setHttp3] = useState(true);
  const [hostname, setHostname] = useState("lab.locale");
  const [certLabel, setCertLabel] = useState("lab.locale (Mini-CA)");
  const [files, setFiles] = useState<WebFileEntry[]>([]);
  const [selected, setSelected] = useState("index.html");
  const [content, setContent] = useState(
    "<!DOCTYPE html>\n<html><body><h1>NetLab OK</h1></body></html>\n",
  );
  const [newName, setNewName] = useState("");

  const refreshFiles = useCallback(async () => {
    try {
      const entries = await listWebFiles(props.nodeId, "");
      setFiles(entries.filter((e) => !e.isDir));
    } catch {
      /* mock / empty */
    }
  }, [props.nodeId]);

  useEffect(() => {
    void refreshFiles();
  }, [refreshFiles]);

  const openFile = async (path: string) => {
    props.onBusy(true);
    props.onError(null);
    try {
      const body = await readWebFile(props.nodeId, path);
      setSelected(path);
      setContent(body);
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const saveFile = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await writeWebFile(props.nodeId, selected, content);
      props.onInfo(`Salvato ${selected}`);
      await refreshFiles();
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      props.onBusy(false);
    }
  };

  const apply = async () => {
    props.onBusy(true);
    props.onError(null);
    try {
      await configureService(props.nodeId, {
        service: "http",
        hostname,
        listenHttp: httpOn ? 80 : 0,
        listenHttps: httpsOn ? 443 : 0,
        enableHttp3: http3 && httpsOn,
        tlsCertFile: null,
        tlsKeyFile: null,
      });
      props.onInfo("HTTP/Caddy configurato");
      await props.onStatusesChanged();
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
      if (!props.running) {
        await apply();
      }
      const result = await startStopService(props.nodeId, "http", !props.running);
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
      <h3>HTTP / HTTPS / HTTP3 (Caddy + TLS 1.3)</h3>
      <label className="config-check">
        <input
          type="checkbox"
          checked={props.running}
          disabled={props.busy}
          onChange={() => void toggle()}
        />
        Servizio {props.running ? "ON" : "OFF"}
      </label>
      <div className="config-vlan-pills">
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={httpOn}
            onChange={(e) => setHttpOn(e.target.checked)}
          />
          HTTP (Porta 80)
        </label>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={httpsOn}
            onChange={(e) => setHttpsOn(e.target.checked)}
          />
          HTTPS/H3 (443)
        </label>
        <label className="config-check inline">
          <input
            type="checkbox"
            checked={http3}
            disabled={!httpsOn}
            onChange={(e) => setHttp3(e.target.checked)}
          />
          HTTP/3
        </label>
      </div>
      <label className="config-field">
        <span>Hostname</span>
        <input value={hostname} onChange={(e) => setHostname(e.target.value)} />
      </label>
      <label className="config-field">
        <span>Certificato TLS</span>
        <select value={certLabel} onChange={(e) => setCertLabel(e.target.value)}>
          <option>lab.locale (Mini-CA)</option>
          <option>www.lab.locale (Mini-CA)</option>
        </select>
      </label>
      <div className="config-actions">
        <button
          type="button"
          className="btn primary"
          disabled={props.busy}
          onClick={() => void apply()}
        >
          Salva config HTTP
        </button>
      </div>

      <h4>File Manager Webroot (/var/www/html)</h4>
      <div className="svc-webroot">
        <div className="svc-web-list">
          {files.map((f) => (
            <button
              key={f.path}
              type="button"
              className={selected === f.path ? "active" : ""}
              onClick={() => void openFile(f.path)}
            >
              {f.name}
            </button>
          ))}
          <div className="config-row">
            <input
              placeholder="nuovo.html"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
            />
            <button
              type="button"
              className="btn"
              onClick={() => {
                if (!newName.trim()) return;
                setSelected(newName.trim());
                setContent("");
                setFiles((prev) =>
                  prev.some((p) => p.path === newName.trim())
                    ? prev
                    : [
                        ...prev,
                        {
                          name: newName.trim(),
                          path: newName.trim(),
                          isDir: false,
                          size: 0,
                        },
                      ],
                );
                setNewName("");
              }}
            >
              + Nuovo
            </button>
          </div>
        </div>
        <div className="svc-web-editor">
          <textarea
            className="desktop-textarea"
            rows={8}
            value={content}
            onChange={(e) => setContent(e.target.value)}
            spellCheck={false}
          />
          <button
            type="button"
            className="btn primary"
            disabled={props.busy}
            onClick={() => void saveFile()}
          >
            Salva File
          </button>
        </div>
      </div>
      <p className="muted">{props.details}</p>
    </div>
  );
}
