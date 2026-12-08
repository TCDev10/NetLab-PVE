import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Channel } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

import {
  closeTerminal,
  openNodeTerminal,
  resizeTerminal,
  writeTerminalInput,
  type TerminalSessionInfo,
} from "../../../api/tauriClient";
import type { DesktopAppProps } from "./types";

export function SerialTerminalApp({ node, status }: DesktopAppProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const sessionRef = useRef<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const ready = status === "ready" || status === "booting";

  useEffect(() => {
    if (!ready || !hostRef.current) return;
    let cancelled = false;
    const host = hostRef.current;
    const term = new Terminal({
      cursorBlink: true,
      fontSize: 12,
      fontFamily: "Consolas, monospace",
      theme: { background: "#0b1016", foreground: "#e8eef6" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    fit.fit();
    termRef.current = term;
    fitRef.current = fit;

    const onOutput = new Channel<ArrayBuffer>();
    onOutput.onmessage = (chunk) => {
      const bytes =
        chunk instanceof ArrayBuffer ? new Uint8Array(chunk) : new Uint8Array();
      term.write(new TextDecoder().decode(bytes));
    };

    void openNodeTerminal(node.id, term.cols, term.rows, onOutput)
      .then((info: TerminalSessionInfo) => {
        if (cancelled) {
          void closeTerminal(info.sessionId);
          return;
        }
        sessionRef.current = info.sessionId;
        term.onData((data) => {
          void writeTerminalInput(info.sessionId, data);
        });
        fit.fit();
        void resizeTerminal(info.sessionId, term.cols, term.rows);
      })
      .catch((e) => {
        setError(e instanceof Error ? e.message : String(e));
      });

    const ro = new ResizeObserver(() => {
      try {
        fit.fit();
        if (sessionRef.current) {
          void resizeTerminal(sessionRef.current, term.cols, term.rows);
        }
      } catch {
        /* ignore */
      }
    });
    ro.observe(host);

    return () => {
      cancelled = true;
      ro.disconnect();
      const sid = sessionRef.current;
      sessionRef.current = null;
      if (sid) void closeTerminal(sid);
      term.dispose();
      termRef.current = null;
    };
  }, [node.id, ready]);

  if (!ready) {
    return (
      <div className="desktop-app">
        <p className="muted">Accendi il dispositivo per aprire il Serial Terminal.</p>
      </div>
    );
  }

  return (
    <div className="desktop-app serial-app">
      <p className="muted">
        Console seriale / shell guest via PTY ({node.name})
      </p>
      {error && <p className="config-error">{error}</p>}
      <div className="serial-xterm" ref={hostRef} />
    </div>
  );
}
