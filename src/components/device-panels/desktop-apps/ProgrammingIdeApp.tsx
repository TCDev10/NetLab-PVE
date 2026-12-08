import { useState } from "react";

import { executeGuestAction } from "../../../api/tauriClient";
import { isGuestActionResult } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

const PY_SAMPLE = `import urllib.request
print("NetLab Python IDE")
try:
    print(urllib.request.urlopen("http://127.0.0.1/", timeout=2).status)
except Exception as e:
    print("http check:", e)
`;

const JS_SAMPLE = `process.stdout.write("NetLab JS IDE\\n");
const http = require("http");
http.get("http://127.0.0.1/", (res) => {
  process.stdout.write("status " + res.statusCode + "\\n");
}).on("error", (e) => process.stdout.write("http check: " + e.message + "\\n"));
`;

export function ProgrammingIdeApp({ node }: DesktopAppProps) {
  const [lang, setLang] = useState<"python" | "javascript">("python");
  const [source, setSource] = useState(PY_SAMPLE);
  const [output, setOutput] = useState("");
  const [busy, setBusy] = useState(false);

  const switchLang = (next: "python" | "javascript") => {
    setLang(next);
    setSource(next === "python" ? PY_SAMPLE : JS_SAMPLE);
  };

  const run = async () => {
    setBusy(true);
    setOutput("");
    try {
      const raw = await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "run_guest_script",
          language: lang,
          source,
        },
      });
      if (isGuestActionResult(raw)) {
        const parts = [
          raw.message,
          raw.stdout || "",
          raw.stderr || "",
        ].filter(Boolean);
        setOutput(parts.join("\n"));
      } else {
        setOutput(JSON.stringify(raw, null, 2));
      }
    } catch (e) {
      setOutput(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="desktop-app ide-app">
      <div className="desktop-app-tabs">
        <button
          type="button"
          className={lang === "python" ? "active" : ""}
          onClick={() => switchLang("python")}
        >
          Python
        </button>
        <button
          type="button"
          className={lang === "javascript" ? "active" : ""}
          onClick={() => switchLang("javascript")}
        >
          JavaScript
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={busy}
          onClick={() => void run()}
        >
          Esegui nel container
        </button>
      </div>
      <textarea
        className="desktop-textarea ide-editor"
        value={source}
        onChange={(e) => setSource(e.target.value)}
        spellCheck={false}
        rows={10}
      />
      <pre className="ide-console">{output || "# output runtime guest"}</pre>
    </div>
  );
}
