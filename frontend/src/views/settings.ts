//! Block: Settings view
//!
//! Theme Engine (System Auto / Pure White / True Black), manual update check,
//! and the About Us section (developer, product, GitHub link, version, license).

import { invoke } from "@tauri-apps/api/core";

export async function render(container: HTMLElement, state: any, actions: { setTheme: (t: string) => void; relaunch: () => void; admin: boolean; privilegeLabel: string; relaunchError: string }): Promise<void> {
  const theme = state.theme || "dark";
  const currentVersion = "4.1.0.1";
  const admin = !!actions.admin;
  container.innerHTML = `
    <div class="card elevated">
      <div class="card-title">Theme Engine</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">Choose the application appearance. Deep AMOLED Dark is the default.</p>
      <div style="border:1px solid var(--color-outline); border-radius:var(--radius-lg); overflow:hidden; background:var(--color-surface-elev);">
        <div class="toggle-row">
          <span class="toggle-label">Theme</span>
          <select id="theme-select" style="background:transparent;border:none;color:inherit;font-weight:600;padding:8px 0;">
            <option value="dark" ${theme === "dark" ? "selected" : ""}>Deep AMOLED Dark</option>
            <option value="light" ${theme === "light" ? "selected" : ""}>Pure White</option>
            <option value="black" ${theme === "black" ? "selected" : ""}>True Black</option>
          </select>
          <span style="font-size:12px;color:var(--color-on-surface-variant);font-family:var(--font-mono);">JetBrains fonts · Material You 2</span>
        </div>
      </div>
    </div>

    <div class="card elevated" style="margin-top:16px;">
      <div class="card-title">Administrator Privileges</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">
        Neow Cleaner is fully functional as a standard user. Administrator rights are only needed for
        machine-wide changes such as switching the power plan or trimming other users' processes.
      </p>
      <div style="border:1px solid var(--color-outline); border-radius:var(--radius-lg); overflow:hidden; background:var(--color-surface-elev);">
        <div class="toggle-row">
          <span class="toggle-label">Current session</span>
          <span class="toggle-sub font-mono" id="priv-state">${admin ? "Administrator (elevated)" : "Standard User (not elevated)"}</span>
        </div>
      </div>
      <div style="display:flex;gap:10px;margin-top:14px;">
        <button class="btn btn--danger" id="btn-run-as-admin" ${admin ? "disabled" : ""}>
          ${admin ? "Already running as Administrator" : "Run as Administrator"}
        </button>
      </div>
      <div id="priv-result" style="margin-top:10px; font-size:12px; font-family:var(--font-mono); color:var(--color-on-surface-variant); min-height:20px;">
        ${actions.relaunchError ? escapeHtml(actions.relaunchError) : ""}
      </div>
    </div>

    <div class="card elevated" style="margin-top:16px;">
      <div class="card-title">Updates</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">Manually check for a new release of Neow Cleaner.</p>
      <div style="display:flex;gap:10px;">
        <button class="btn btn--tonal" id="btn-check-update">Check for Updates</button>
      </div>
      <div id="update-result" style="margin-top:10px; font-size:12px; font-family:var(--font-mono); color:var(--color-on-surface-variant); min-height:20px;">
        Current version: <span style="font-weight:600;">v${currentVersion}</span>
      </div>
    </div>

    <div class="card elevated about" style="margin-top:16px;">
      <div class="card-title">About Us</div>
      <div class="row">
        <span class="k">Developer</span>
        <span class="v">Neowdymium</span>
      </div>
      <div class="row">
        <span class="k">Product</span>
        <span class="v">Neow Cleaner</span>
      </div>
      <div class="row">
        <span class="k">Repository</span>
        <span class="v"><a href="#" id="link-repo" style="cursor:pointer;">github.com/neowdymium/neow-cleaner</a></span>
      </div>
      <div class="row">
        <span class="k">Version</span>
        <span class="v font-mono" id="about-version">${currentVersion}</span>
      </div>
      <div class="row">
        <span class="k">License</span>
        <span class="v">MIT</span>
      </div>
      <div class="row">
        <span class="k">Stack</span>
        <span class="v font-mono">Rust · TypeScript · Tailwind CSS · WebView2 (Tauri)</span>
      </div>
      <div class="row">
        <span class="k">Distribution</span>
        <span class="v" id="about-distribution">Portable — no runtime required</span>
      </div>
      <div class="row">
        <span class="k">Module pack</span>
        <span class="v font-mono" id="about-modules">Checking…</span>
      </div>
    </div>
  `;

  const updateResult = (text: string, kind: "ok" | "err" | "info" = "info") => {
    const el = container.querySelector("#update-result");
    if (el) { el.innerHTML = text; el.className = kind === "ok" ? "log-line ok" : (kind === "err" ? "log-line err" : "log-line info"); }
  };

  container.querySelector("#theme-select")?.addEventListener("change", (ev) => {
    const val = (ev.target as HTMLSelectElement).value;
    actions.setTheme(val);
  });

  container.querySelector("#link-repo")?.addEventListener("click", (ev) => {
    ev.preventDefault();
    invoke("open_url", { url: "https://github.com/neowdymium/neow-cleaner" }).catch(() => {});
  });

  const adminButton = container.querySelector("#btn-run-as-admin") as HTMLButtonElement | null;
  adminButton?.addEventListener("click", () => {
    if (adminButton.disabled) return;
    adminButton.disabled = true;
    adminButton.textContent = "Waiting for UAC approval…";
    actions.relaunch();
  });

  container.querySelector("#btn-check-update")?.addEventListener("click", async () => {
    updateResult("Checking for updates…", "info");
    try {
      const res: any = await invoke("check_for_update");
      if (res.update_available && res.latest_version) {
        updateResult(`Update available: v${res.current_version} → v${res.latest_version}. <a href="#" id="link-release" style="cursor:pointer;">View releases</a>`, "ok");
        container.querySelector("#link-release")?.addEventListener("click", (ev) => {
          ev.preventDefault();
          invoke("open_url", { url: res.release_url }).catch(() => {});
        });
      } else if (res.latest_version) {
        updateResult(`You are up to date (v${res.current_version}).`, "info");
      } else {
        // The release could not be read — the tag of a release is not always
        // a version number, so there is nothing to compare against.
        updateResult(
          `You are up to date (v${res.current_version}). The latest release is not published as a version number.`,
          "info"
        );
      }
    } catch (e: any) {
      updateResult(`Update check failed: ${e}`, "err");
    }
  });

  // Block: Report the installed module pack.
  void invoke("get_modules")
    .then((info: any) => {
      const el = container.querySelector("#about-modules");
      if (!el) return;
      el.textContent = info.installed
        ? `${info.name} v${info.version} (${info.cleaner_count} extra categories)`
        : "None installed";
    })
    .catch(() => {
      const el = container.querySelector("#about-modules");
      if (el) el.textContent = "None installed";
    });
}

function escapeHtml(s: any): string {
  if (s == null) return "";
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[c] || c);
}
