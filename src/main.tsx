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
