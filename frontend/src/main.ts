//! Block: Frontend entry point
//!
//! Bootstraps the SPA inside the Tauri WebView2 window. The Tauri IPC bridge
//! (@tauri-apps/api) is bundled with this module by esbuild.

import { App } from "./app";

async function main() {
  const app = new App("app");
  await app.init();
}

main().catch((err) => {
  console.error("Neow Cleaner frontend failed to start", err);
  document.body.innerHTML = `<div style="padding:24px;font-family:var(--font-mono);color:var(--color-danger);">Failed to start Neow Cleaner: ${String(err)}</div>`;
});
