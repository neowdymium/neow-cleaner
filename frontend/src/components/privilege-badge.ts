//! Block: Privilege badge component
//!
//! Top-corner indicator showing whether Neow Cleaner is running with an
//! elevated (Administrator) token. When the process is not elevated the badge
//! offers a manual "Run as Administrator" action — the app stays fully
//! usable without elevation, so the elevation is never requested
//! automatically.

export function renderPrivilegeBadge({
  admin,
  onRelaunch,
}: { admin: boolean; onRelaunch: () => void }): HTMLElement {
  const el = document.createElement("div");
  el.className = "priv-wrap";

  if (admin) {
    el.innerHTML = `
      <div class="priv-badge priv-badge--admin" title="Running with an elevated Administrator token">
        <span>●</span> Administrator
      </div>
    `;
    return el;
  }

  el.innerHTML = `
    <div class="priv-badge priv-badge--user" title="Running with a standard token — every feature stays available, Administrator rights are only needed for machine-wide changes">
      <span>⚠</span> Standard User
    </div>
    <button class="btn btn--danger" id="btn-relaunch" style="padding:6px 14px;font-size:12px;">
      Run as Administrator
    </button>
  `;

  const btn = el.querySelector("#btn-relaunch") as HTMLButtonElement | null;
  btn?.addEventListener("click", (ev) => {
    ev.preventDefault();
    if (btn.disabled) return;
    btn.disabled = true;
    btn.textContent = "Relaunching…";
    onRelaunch();
  });

  return el;
}
