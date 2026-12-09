import React from "react";
import ReactDOM from "react-dom/client";

import "@abstractframework/ui-kit/theme.css";
import { installViewportVars } from "@abstractframework/ui-kit";

// The conversation snapshot imported by app owns the complete shared chat CSS too.
// Loading an older installed copy alongside it resurrects removed avatar styles.
import { CodeWorkspace, WorkspaceErrorBoundary } from "./workspace/app";
import { installAppSignInRecovery } from "./workspace/app_sign_in";
import { installKeyboardFlag } from "./workspace/layout";
import "./workspace/workspace.css";

// Served by the gateway at /apps/code/: when the app's own gateway session ends while the page
// stays open, the gateway's app gate refuses every request (401 app_sign_in_required). Reload
// once (keeping the #… location) so the gateway console signs the app in again. Before the app
// renders: a kept location is restored before the app reads it.
installAppSignInRecovery();

// Dev DX: avoid "hard refresh" loops caused by a previously-installed service worker caching assets.
if (import.meta.env.DEV && "serviceWorker" in navigator) {
  navigator.serviceWorker
    .getRegistrations()
    .then((regs) => Promise.all(regs.map((r) => r.unregister())))
    .catch(() => {
      // Best-effort.
    });
  if ("caches" in window) {
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k.startsWith("abstractcode-web-")).map((k) => caches.delete(k))))
      .catch(() => {
        // Best-effort.
    });
  }
}

// The visible-viewport height (--vv-height, shrinks under the iOS keyboard) and
// --keyboard-inset, from the kit (idempotent across HMR). The shell sizes to
// var(--vv-height, var(--vh-full)) — see workspace.css.
installViewportVars();
// <html data-keyboard="open"> while --keyboard-inset > 0: CSS compacts the chrome while typing.
installKeyboardFlag();

// Prod: register the PWA shell service worker.
if (import.meta.env.PROD && "serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("sw.js").catch(() => {
      // Best-effort.
    });
  });
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <WorkspaceErrorBoundary><CodeWorkspace /></WorkspaceErrorBoundary>
  </React.StrictMode>
);
