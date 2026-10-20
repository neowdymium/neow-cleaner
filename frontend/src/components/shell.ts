//! Block: App shell — sidebar navigation + topbar + privilege badge
//!
//! Renders the persistent frame (sidebar nav + topbar) around view content.
//! Returns an HTML string; the caller mounts it and wires navigation clicks.
import { renderPrivilegeBadge } from "./privilege-badge";
const NAV: { id: string; label: string; icon: string }[] = [
  { id: "dashboard", label: "Dashboard", icon: "dashboard" },
  { id: "system-cleaner", label: "System Cleaner", icon: "system-cleaner" },
  { id: "network-cleaner", label: "Network Cleaner", icon: "network-cleaner" },
  { id: "system-optimizer", label: "System Optimizer", icon: "system-optimizer" },
  { id: "settings", label: "Settings", icon: "settings" },
];

/**
 * Menu icon for a navigation entry.
 *
 * Two variants ship for every icon: a black one for the light palettes and a
 * white one for the dark palettes. Both are placed in the DOM and the
 * stylesheet picks the right one, so switching the theme swaps the glyph
 * without reloading the icon.
 */
function navIcon(name: string): string {
  return `
    <span class="nav-icon">
      <img class="nav-icon-img nav-icon-img--black" src="./icons/${name}-black.png" alt="" aria-hidden="true" />
      <img class="nav-icon-img nav-icon-img--white" src="./icons/${name}-white.png" alt="" aria-hidden="true" />
    </span>
  `;
}

export function renderShell({
  activeView,
  themeLabel,
  version,
}: {
  activeView: string;
  themeLabel: string;
  version: string;
}): string {
  const nav = NAV.map((n) => {
    const active = n.id === activeView ? ' class="nav-item active"' : ' class="nav-item"';
    return `
      <div${active} data-nav="${n.id}" role="button" tabindex="0">
        ${navIcon(n.icon)}
        <span class="label">${n.label}</span>
      </div>
    `;
  }).join("");

  return `
    <div class="app-shell">
      <aside class="sidebar">
        <div class="sidebar-brand">
          <img class="brand-mark" src="./icon.png" alt="" aria-hidden="true" />
          <div class="brand-block">
            <div class="brand-text">Neow Cleaner</div>
            <div class="brand-sub">System Utility · v${version}</div>
          </div>
        </div>
        <ul class="nav">${nav}</ul>
        <div class="nav-divider"></div>
        <div class="sidebar-foot">
          Built with Rust · TypeScript · Tauri<br />
          Material You 2 · <span id="sidebar-theme">${themeLabel}</span>
        </div>
      </aside>
      <main class="main">
        <header class="topbar">
          <div class="topbar-heading">
            <div id="topbar-title" class="view-title">Dashboard</div>
            <div id="topbar-sub" class="view-sub">System health overview</div>
          </div>
          <div class="topbar-actions">
            <div id="priv-badge"></div>
          </div>
        </header>
        <div id="view-content" class="view-content"></div>
      </main>
    </div>
  `;
}
