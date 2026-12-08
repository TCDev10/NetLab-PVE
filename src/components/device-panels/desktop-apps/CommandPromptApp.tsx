import { useRef, useState, type FormEvent, type KeyboardEvent } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

function mapLine(line: string): { kind: string; target?: string; count?: number } | null {
  const trimmed = line.trim();
  if (!trimmed) return null;
  const parts = trimmed.split(/\s+/);
  const cmd = parts[0].toLowerCase();
  if (cmd === "help" || cmd === "?") {
    return { kind: "help" };
  }
  if (cmd === "cls" || cmd === "clear") {
    return { kind: "clear" };
  }
  if (cmd === "ping") {
    return { kind: "ping", target: parts[1], count: 4 };
  }
  if (cmd === "tracert" || cmd === "traceroute") {
    return { kind: "traceroute", target: parts[1] };
  }
  if (cmd === "ipconfig" || (cmd === "ip" && parts[1] === "addr")) {
    return { kind: "ip_addr" };
  }
  if (cmd === "nslookup") {
    return { kind: "nslookup", target: parts[1] };
  }
  if (cmd === "arp" && (parts[1] === "-a" || parts.length === 1)) {
    return { kind: "arp" };
  }
  return null;
}

export function CommandPromptApp({ node }: DesktopAppProps) {
  const [lines, setLines] = useState<string[]>([
    `NetLab Command Prompt [${node.name}]`,
    "Comandi: ping, tracert, ipconfig, nslookup, arp -a, help, cls",
    "",
  ]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const historyRef = useRef<string[]>([]);
  const histIdx = useRef(-1);

  const append = (chunk: string) => {
    setLines((prev) => [...prev, ...chunk.replace(/\r/g, "").split("\n")]);
    requestAnimationFrame(() => bottomRef.current?.scrollIntoView({ block: "end" }));
  };

  const run = async (line: string) => {
    const mapped = mapLine(line);
    append(`${node.name}> ${line}`);
    if (!mapped) {
      append("Comando non riconosciuto. Digita help.");
      return;
    }
    if (mapped.kind === "help") {
      append(
        "ping <host> | tracert <host> | ipconfig | nslookup <host> | arp -a | cls",
      );
      return;
    }
    if (mapped.kind === "clear") {
      setLines([]);
      return;
    }
    setBusy(true);
    try {
      const action: Record<string, unknown> = {
        type: "run_desktop_command",
        kind: mapped.kind,
      };
      if (mapped.target) action.target = mapped.target;
      if (mapped.count) action.count = mapped.count;
      const raw = await executeGuestAction({ nodeId: node.id, action });
      if (isGuestActionResult(raw)) {
        if (raw.stdout) append(raw.stdout);
        if (raw.stderr) append(raw.stderr);
        if (!raw.stdout && !raw.stderr) append(raw.message || "(nessun output)");
      } else {
        append(JSON.stringify(raw));
      }
    } catch (e) {
      append(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const onSubmit = (ev: FormEvent) => {
    ev.preventDefault();
    const line = input.trim();
    if (!line || busy) return;
    historyRef.current.push(line);
    histIdx.current = historyRef.current.length;
    setInput("");
    void run(line);
  };

  const onKey = (ev: KeyboardEvent<HTMLInputElement>) => {
    if (ev.key === "ArrowUp") {
      ev.preventDefault();
      const h = historyRef.current;
      if (!h.length) return;
      histIdx.current = Math.max(0, histIdx.current - 1);
      setInput(h[histIdx.current] ?? "");
    } else if (ev.key === "ArrowDown") {
      ev.preventDefault();
      const h = historyRef.current;
      histIdx.current = Math.min(h.length, histIdx.current + 1);
      setInput(h[histIdx.current] ?? "");
    }
  };

  return (
    <div className="desktop-app cmd-app">
      <pre className="cmd-output">
        {lines.join("\n")}
        <div ref={bottomRef} />
      </pre>
      <form className="cmd-input-row" onSubmit={onSubmit}>
        <span>{node.name}&gt;</span>
        <input
          value={input}
          disabled={busy}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={onKey}
          autoFocus
          spellCheck={false}
        />
      </form>
    </div>
  );
}
