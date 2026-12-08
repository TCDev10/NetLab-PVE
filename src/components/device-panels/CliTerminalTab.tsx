import { Channel } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";

import {
  EngineEvents,
  closeTerminal,
  openNodeTerminal,
  resizeTerminal,
  setNodePower,
  writeTerminalInput,
  type NodeRuntimeStatus,
  type TerminalSessionInfo,
} from "../../api/tauriClient";
import type { Node } from "../../types";

export interface CliTabDescriptor {
  nodeId: string;
  nodeName: string;
  nodeType: string;
  sessionId: string | null;
  shell: string;
  mock: boolean;
  alive: boolean;
  error: string | null;
}

interface Props {
  node: Node;
  status: NodeRuntimeStatus | undefined;
}

function isMac(): boolean {
  return (
    typeof navigator !== "undefined" &&
    /Mac|iPhone|iPad/.test(navigator.platform)
  );
}

function decoderChunk(data: ArrayBuffer | Uint8Array | string): string {
  if (typeof data === "string") return data;
  const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : data;
  return new TextDecoder("utf-8", { fatal: false }).decode(bytes);
}

export function CliTerminalTab({ node, status }: Props) {
  const [tabs, setTabs] = useState<CliTabDescriptor[]>([]);
  const [activeNodeId, setActiveNodeId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [powerBusy, setPowerBusy] = useState(false);

  const hostRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const sessionRef = useRef<string | null>(null);
  const buffersRef = useRef<Map<string, string>>(new Map());
  const tabsRef = useRef<CliTabDescriptor[]>([]);

  const ready = status === "ready" || status === "booting";
  const poweredOff = !status || status === "stopped";

  useEffect(() => {
    tabsRef.current = tabs;
  }, [tabs]);

  const disposeTerm = useCallback(() => {
    termRef.current?.dispose();
    termRef.current = null;
    fitRef.current = null;
  }, []);

  const attachXterm = useCallback(
    (sessionId: string, _nodeId: string) => {
      const host = hostRef.current;
      if (!host) return;
      disposeTerm();
      host.innerHTML = "";

      const term = new Terminal({
        cursorBlink: true,
        fontFamily:
          '"Cascadia Code", "Fira Code", Consolas, "Courier New", monospace',
        fontSize: 13,
        theme: {
          background: "#0b1016",
          foreground: "#e8eef6",
          cursor: "#3d8bfd",
          selectionBackground: "#3d8bfd55",
        },
        allowProposedApi: true,
        scrollback: 5000,
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.loadAddon(new WebLinksAddon());
      term.open(host);
      fit.fit();

      const buffered = buffersRef.current.get(sessionId) ?? "";
      if (buffered) term.write(buffered);

      term.onData((data) => {
        void writeTerminalInput(sessionId, data).catch(() => undefined);
      });

      term.attachCustomKeyEventHandler((ev) => {
        const mac = isMac();
        const mod = mac ? ev.metaKey : ev.ctrlKey && ev.shiftKey;
        if (mod && (ev.key === "c" || ev.key === "C")) {
          if (ev.type === "keydown") {
            const sel = term.getSelection();
            if (sel) void navigator.clipboard.writeText(sel);
          }
          return false;
        }
        if (mod && (ev.key === "v" || ev.key === "V")) {
          if (ev.type === "keydown") {
            void navigator.clipboard.readText().then((text) => {
              if (text) void writeTerminalInput(sessionId, text);
            });
          }
          return false;
        }
        return true;
      });

      termRef.current = term;
      fitRef.current = fit;
      sessionRef.current = sessionId;

      const pushResize = () => {
        try {
          fit.fit();
          void resizeTerminal(sessionId, term.cols, term.rows);
        } catch {
          /* host unmounted */
        }
      };
      pushResize();
      requestAnimationFrame(pushResize);
    },
    [disposeTerm],
  );

  const openForNode = useCallback(
    async (target: Node) => {
      setBusy(true);
      try {
        const existing = tabsRef.current.find(
          (t) => t.nodeId === target.id && t.alive,
        );
        if (existing?.sessionId) {
          setActiveNodeId(target.id);
          attachXterm(existing.sessionId, target.id);
          return;
        }

        const onOutput = new Channel<ArrayBuffer>();
        let sessionIdHolder = "";
        const earlyChunks: string[] = [];
        onOutput.onmessage = (chunk) => {
          const text = decoderChunk(chunk);
          const sid = sessionIdHolder;
          if (!sid) {
            earlyChunks.push(text);
            return;
          }
          const prev = buffersRef.current.get(sid) ?? "";
          buffersRef.current.set(sid, prev + text);
          if (sessionRef.current === sid && termRef.current) {
            termRef.current.write(text);
          }
        };

        const info: TerminalSessionInfo = await openNodeTerminal(
          target.id,
          80,
          24,
          onOutput,
        );
        sessionIdHolder = info.sessionId;
        if (earlyChunks.length > 0) {
          buffersRef.current.set(
            info.sessionId,
            (buffersRef.current.get(info.sessionId) ?? "") +
              earlyChunks.join(""),
          );
        }

        const desc: CliTabDescriptor = {
          nodeId: target.id,
          nodeName: target.name,
          nodeType: target.nodeType,
          sessionId: info.sessionId,
          shell: info.shell,
          mock: info.mock,
          alive: true,
          error: null,
        };
        setTabs((prev) => {
          const without = prev.filter((t) => t.nodeId !== target.id);
          return [...without, desc];
        });
        setActiveNodeId(target.id);
        queueMicrotask(() => {
          attachXterm(info.sessionId, target.id);
        });
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        setTabs((prev) => {
          const without = prev.filter((t) => t.nodeId !== target.id);
          return [
            ...without,
            {
              nodeId: target.id,
              nodeName: target.name,
              nodeType: target.nodeType,
              sessionId: null,
              shell: "",
              mock: false,
              alive: false,
              error: message,
            },
          ];
        });
        setActiveNodeId(target.id);
      } finally {
        setBusy(false);
      }
    },
    [attachXterm],
  );

  // When selected device changes and is ready, ensure a tab exists / is focused.
  useEffect(() => {
    if (!ready) return;
    const tab = tabsRef.current.find((t) => t.nodeId === node.id);
    if (tab?.alive && tab.sessionId) {
      setActiveNodeId(node.id);
      if (sessionRef.current !== tab.sessionId) {
        attachXterm(tab.sessionId, node.id);
      }
      return;
    }
    if (!tab && !busy) {
      void openForNode(node);
    }
  }, [node.id, ready, busy, attachXterm, openForNode, node]);

  // Close remote PTY when node is powered off / removed via events.
  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    void listen<{ nodeId: string; status: NodeRuntimeStatus }>(
      EngineEvents.nodeStatusChanged,
      (ev) => {
        const { nodeId, status: st } = ev.payload;
        if (st === "stopped" || st === "error") {
          setTabs((prev) => {
            const hit = prev.find((t) => t.nodeId === nodeId && t.sessionId);
            if (hit?.sessionId) {
              void closeTerminal(hit.sessionId);
              buffersRef.current.delete(hit.sessionId);
              if (sessionRef.current === hit.sessionId) {
                disposeTerm();
                sessionRef.current = null;
              }
            }
            return prev.map((t) =>
              t.nodeId === nodeId
                ? {
                    ...t,
                    alive: false,
                    sessionId: null,
                    error: "Dispositivo spento",
                  }
                : t,
            );
          });
        }
      },
    ).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [disposeTerm]);

  // ResizeObserver → FitAddon → TIOCSWINSZ
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const ro = new ResizeObserver(() => {
      const term = termRef.current;
      const fit = fitRef.current;
      const sid = sessionRef.current;
      if (!term || !fit || !sid) return;
      try {
        fit.fit();
        void resizeTerminal(sid, term.cols, term.rows);
      } catch {
        /* ignore */
      }
    });
    ro.observe(host);
    return () => ro.disconnect();
  }, [activeNodeId, ready]);

  // Cleanup all sessions on unmount.
  useEffect(() => {
    return () => {
      disposeTerm();
      for (const t of tabsRef.current) {
        if (t.sessionId) void closeTerminal(t.sessionId);
      }
    };
  }, [disposeTerm]);

  const closeTab = async (nodeId: string) => {
    const tab = tabs.find((t) => t.nodeId === nodeId);
    if (tab?.sessionId) {
      await closeTerminal(tab.sessionId);
      buffersRef.current.delete(tab.sessionId);
      if (sessionRef.current === tab.sessionId) {
        disposeTerm();
        sessionRef.current = null;
      }
    }
    const remaining = tabs.filter((t) => t.nodeId !== nodeId);
    setTabs(remaining);
    if (activeNodeId === nodeId) {
      const next = remaining[remaining.length - 1];
      setActiveNodeId(next?.nodeId ?? null);
      if (next?.sessionId) attachXterm(next.sessionId, next.nodeId);
    }
  };

  const clearAll = async () => {
    for (const t of tabs) {
      if (t.sessionId) await closeTerminal(t.sessionId);
    }
    buffersRef.current.clear();
    disposeTerm();
    sessionRef.current = null;
    setTabs([]);
    setActiveNodeId(null);
  };

  const copySelection = async () => {
    const sel = termRef.current?.getSelection() ?? "";
    if (sel) await navigator.clipboard.writeText(sel);
  };

  const pasteScript = async () => {
    const text = await navigator.clipboard.readText();
    const sid = sessionRef.current;
    if (text && sid) await writeTerminalInput(sid, text);
  };

  const onPowerOn = async () => {
    setPowerBusy(true);
    try {
      await setNodePower(node.id, true);
    } finally {
      setPowerBusy(false);
    }
  };

  const activeTab = tabs.find((t) => t.nodeId === activeNodeId);

  const onTabKey = (ev: ReactKeyboardEvent) => {
    ev.stopPropagation();
  };

  if (poweredOff && tabs.length === 0) {
    return (
      <div className="cli-panel offline">
        <p>Il dispositivo è spento.</p>
        <button
          type="button"
          className="btn primary"
          disabled={powerBusy}
          onClick={() => void onPowerOn()}
        >
          Accendi dispositivo per aprire la CLI
        </button>
      </div>
    );
  }

  return (
    <div className="cli-panel" onKeyDown={onTabKey}>
      <div className="cli-tab-bar">
        <div className="cli-tabs" role="tablist">
          {tabs.map((t) => (
            <button
              key={t.nodeId}
              type="button"
              role="tab"
              className={`cli-tab${t.nodeId === activeNodeId ? " active" : ""}${t.alive ? "" : " dead"}`}
              aria-selected={t.nodeId === activeNodeId}
              onClick={() => {
                setActiveNodeId(t.nodeId);
                if (t.sessionId) attachXterm(t.sessionId, t.nodeId);
              }}
            >
              <span>
                {t.nodeName}
                {t.shell ? ` (${t.shell})` : ""}
                {t.mock ? " · mock" : ""}
              </span>
              <span
                className="cli-tab-close"
                role="button"
                tabIndex={0}
                title="Chiudi tab"
                onClick={(e) => {
                  e.stopPropagation();
                  void closeTab(t.nodeId);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.stopPropagation();
                    void closeTab(t.nodeId);
                  }
                }}
              >
                ×
              </span>
            </button>
          ))}
        </div>
        <div className="cli-actions">
          {ready && !tabs.some((t) => t.nodeId === node.id && t.alive) && (
            <button
              type="button"
              className="btn"
              disabled={busy}
              onClick={() => void openForNode(node)}
            >
              Apri CLI {node.name}
            </button>
          )}
          <button
            type="button"
            className="btn"
            onClick={() => void copySelection()}
            title={isMac() ? "Cmd+C" : "Ctrl+Shift+C"}
          >
            Copia output
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => void pasteScript()}
            title={isMac() ? "Cmd+V" : "Ctrl+Shift+V"}
          >
            Incolla script
          </button>
          <button type="button" className="btn" onClick={() => void clearAll()}>
            Pulisci
          </button>
        </div>
      </div>

      {activeTab?.error && !activeTab.alive && (
        <div className="cli-error">
          {activeTab.error}
          {poweredOff && (
            <button
              type="button"
              className="btn primary"
              disabled={powerBusy}
              onClick={() => void onPowerOn()}
            >
              Accendi dispositivo per aprire la CLI
            </button>
          )}
          {ready && (
            <button
              type="button"
              className="btn"
              disabled={busy}
              onClick={() => void openForNode(node)}
            >
              Riprova
            </button>
          )}
        </div>
      )}

      <div
        className="cli-xterm-host"
        ref={hostRef}
        style={{ display: activeTab?.alive ? "block" : "none" }}
      />

      {!ready && tabs.length > 0 && !activeTab?.alive && (
        <div className="cli-panel offline">
          <p>Accendi il dispositivo per aprire la CLI.</p>
          <button
            type="button"
            className="btn primary"
            disabled={powerBusy}
            onClick={() => void onPowerOn()}
          >
            Accendi dispositivo
          </button>
        </div>
      )}
    </div>
  );
}
