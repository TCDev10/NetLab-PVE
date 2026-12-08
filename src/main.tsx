import React from "react";
import ReactDOM from "react-dom/client";

import App from "./App";
import { AppErrorBoundary } from "./components/AppErrorBoundary";

try {
  const raw = localStorage.getItem("netlab.pve.settings.v1");
  let theme = "cpt";
  if (raw) {
    const parsed = JSON.parse(raw) as { theme?: string };
    if (parsed.theme === "new") theme = "new";
  }
  document.documentElement.setAttribute("data-theme", theme);
} catch {
  document.documentElement.setAttribute("data-theme", "cpt");
}

// Prevent external <a href="https://..."> from navigating the WebView away
// (Edge would show "can't reach this page" inside the app window).
document.addEventListener(
  "click",
  (e) => {
    const t = e.target;
    if (!(t instanceof Element)) return;
    const a = t.closest("a[href]");
    if (!a) return;
    const href = a.getAttribute("href") ?? "";
    if (/^https?:\/\//i.test(href) || href.startsWith("//")) {
      e.preventDefault();
      e.stopPropagation();
    }
  },
  true,
);

function hideHtmlSplash(): void {
  const el = document.getElementById("boot-splash");
  if (el) {
    el.setAttribute("hidden", "");
  }
}

const rootEl = document.getElementById("root");
if (!rootEl) {
  throw new Error("Elemento #root assente");
}

ReactDOM.createRoot(rootEl).render(
  <React.StrictMode>
    <AppErrorBoundary>
      <App />
    </AppErrorBoundary>
  </React.StrictMode>,
);

// Drop the static HTML splash once React has scheduled the first paint.
requestAnimationFrame(() => {
  hideHtmlSplash();
});
