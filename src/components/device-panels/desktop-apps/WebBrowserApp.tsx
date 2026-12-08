import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  containerHttpFetch,
  type ContainerHttpFetchResponse,
} from "../../../api/tauriClient";
import type { DesktopAppProps } from "./types";

export function WebBrowserApp({ node }: DesktopAppProps) {
  const [url, setUrl] = useState("https://server.lab/");
  const [history, setHistory] = useState<string[]>([]);
  const [histIdx, setHistIdx] = useState(-1);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [resp, setResp] = useState<ContainerHttpFetchResponse | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const blobUrlRef = useRef<string | null>(null);

  const revokeBlob = () => {
    if (blobUrlRef.current) {
      URL.revokeObjectURL(blobUrlRef.current);
      blobUrlRef.current = null;
    }
  };

  useEffect(() => () => revokeBlob(), []);

  const navigate = useCallback(
    async (target: string, pushHistory: boolean) => {
      let normalized = target.trim();
      if (!normalized) return;
      if (!/^https?:\/\//i.test(normalized)) {
        normalized = `https://${normalized}`;
      }
      setBusy(true);
      setError(null);
      setUrl(normalized);
      try {
        const result = await containerHttpFetch({
          nodeId: node.id,
          url: normalized,
          method: "GET",
          preferHttp3: true,
        });
        setResp(result);
        revokeBlob();
        const type =
          result.headers["content-type"] ||
          result.headers["Content-Type"] ||
          "text/html; charset=utf-8";
        const blob = new Blob([result.body], { type });
        const blobUrl = URL.createObjectURL(blob);
        blobUrlRef.current = blobUrl;
        if (iframeRef.current) {
          iframeRef.current.src = blobUrl;
        }
        if (pushHistory) {
          setHistory((prev) => {
            const next = prev.slice(0, histIdx + 1);
            next.push(result.finalUrl || normalized);
            setHistIdx(next.length - 1);
            return next;
          });
        }
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      } finally {
        setBusy(false);
      }
    },
    [node.id, histIdx],
  );

  const lockBadge = useMemo(() => {
    if (!resp) return null;
    const tls = resp.tlsVersion || (resp.finalUrl.startsWith("https") ? "TLS" : null);
    const proto = resp.usedHttp3 || resp.protocol.includes("3") ? "HTTP/3" : resp.protocol;
    if (!tls && !proto) return null;
    return `${tls ? `${tls} · ` : ""}${proto}${resp.usedHttp3 ? " ✓" : ""}`;
  }, [resp]);

  return (
    <div className="desktop-app browser-app">
      <div className="browser-toolbar">
        <button
          type="button"
          className="btn"
          disabled={busy || histIdx <= 0}
          onClick={() => {
            const prev = history[histIdx - 1];
            if (!prev) return;
            setHistIdx((i) => i - 1);
            void navigate(prev, false);
          }}
          title="Indietro"
        >
          ←
        </button>
        <button
          type="button"
          className="btn"
          disabled={busy}
          onClick={() => void navigate(url, false)}
          title="Ricarica"
        >
          ↻
        </button>
        <form
          className="browser-url-form"
          onSubmit={(e) => {
            e.preventDefault();
            void navigate(url, true);
          }}
        >
          <input
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            spellCheck={false}
            aria-label="URL"
          />
          <button type="submit" className="btn primary" disabled={busy}>
            Vai
          </button>
        </form>
        {lockBadge && (
          <span className="browser-lock" title="Sicurezza trasporto">
            🔒 {lockBadge}
          </span>
        )}
        {resp && (
          <span className="muted browser-status">{resp.status}</span>
        )}
      </div>
      {error && <p className="config-error">{error}</p>}
      <iframe
        ref={iframeRef}
        className="browser-frame"
        title={`Browser ${node.name}`}
        sandbox="allow-forms allow-scripts"
        referrerPolicy="no-referrer"
      />
    </div>
  );
}
