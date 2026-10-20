//! Block: App controller + SPA router
//!
//! Owns application state, theme persistence, privilege polling, navigation,
//! and IPC bridging to the Rust backend. Mounts view modules into the shell.
//!
//! Responsiveness model
//! --------------------
//! The shell (sidebar + topbar) is rendered **once**. Navigating between
//! pages only swaps the content of `#view-content` and updates the header
//! text and the active nav item — the sidebar is never rebuilt, so the UI
//! stays instant.
//!
//! View modules are mounted **without being awaited**. A view such as the
//! System Cleaner kicks off a multi-second file-system scan; awaiting it
//! would keep the router busy and make navigation feel frozen. Instead the
//! view paints its skeleton synchronously and fills it in when its own
//! asynchronous work completes. A monotonically increasing token invalidates
//! late responses from a view that has already been replaced.

import { invoke } from "@tauri-apps/api/core";
import { renderShell } from "./components/shell";
import { renderPrivilegeBadge } from "./components/privilege-badge";
import { hardenWebview } from "./harden";
import { render as renderDashboard } from "./views/dashboard";
import { render as renderSystemCleaner } from "./views/system-cleaner";
import { render as renderNetworkCleaner } from "./views/network-cleaner";
import { render as renderSystemOptimizer } from "./views/system-optimizer";
import { render as renderSettings } from "./views/settings";

type ViewId = "dashboard" | "system-cleaner" | "network-cleaner" | "system-optimizer" | "settings";

const VIEWS: Record<ViewId, (container: HTMLElement, state: any, actions: any) => Promise<(() => void) | void>> = {
  dashboard: renderDashboard,
  "system-cleaner": renderSystemCleaner,
  "network-cleaner": renderNetworkCleaner,
  "system-optimizer": renderSystemOptimizer,
  settings: renderSettings,
};

/** Header text per view: `[title, subtitle]`. */
const VIEW_TITLES: Record<ViewId, [string, string]> = {
  dashboard: ["Dashboard", "System health overview"],
  "system-cleaner": ["System Cleaner", "Remove junk files and caches"],
  "network-cleaner": ["Network Cleaner", "DNS flush, cache clearing, DNS manager"],
  "system-optimizer": ["System Optimizer", "CPU/RAM tuning and boosts"],
  settings: ["Settings", "Theme, updates, about"],
};

/** Human-readable name of each theme, shown in the sidebar footer. */
const THEME_MAP: Record<string, string> = {
  dark: "Deep AMOLED Dark",
  light: "Pure White",
  black: "True Black",
};

const APP_VERSION = "4.1.0.1";

export class App {
  private root: HTMLElement;
  private activeView: ViewId = "dashboard";
  private admin = false;
  private privilegeLabel = "Standard User";
  private relaunchError = "";
  private theme = "dark";
  private viewCleanup: (() => void) | null = null;
  private viewToken = 0;
  private mountedView: ViewId | null = null;
  private content: HTMLElement | null = null;
  private state: any = {
    hardware: null,
    drives: [],
    categories: [],
    selected: new Set<string>(),
    providers: [],
    usage: null,
  };

  constructor(rootId = "app") {
    const el = document.getElementById(rootId);
    if (!el) throw new Error(`mount point #${rootId} not found`);
    this.root = el;
  }

  async init(): Promise<void> {
    // Block: Lock the webview down before anything is painted, so no browser
    // affordance (right-click menu, print dialog, Edge shortcuts) is ever
    // reachable.
    hardenWebview();

    // Block: Theme persistence (System Auto follows OS preference).
    this.applyStoredTheme();

    // Block: Initial render of the persistent shell.
    this.root.innerHTML = renderShell({
      activeView: this.activeView,
      themeLabel: THEME_MAP[this.theme],
      version: APP_VERSION,
    });
    this.content = this.root.querySelector("#view-content");
    this.wireNav();
    this.updateTopbar();
    this.updateNavActive();
    this.mountPrivilegeBadge();

    // Block: Hide the loading screen once the app is mounted.
    const ls = document.getElementById("loading-screen");
    if (ls) {
      ls.style.opacity = "0";
      setTimeout(() => ls.remove(), 300);
    }

    // Block: First view is mounted without blocking the event loop.
    this.mountView();
    // Block: Privilege read runs in the background — the UI is already
    // usable while the token is inspected.
    void this.refreshPrivilege().then(() => this.mountPrivilegeBadge());
  }

  /* ------------------------------------------------------------------ */
  // Privilege
  /* ------------------------------------------------------------------ */
  private async refreshPrivilege(): Promise<void> {
    try {
      const info: any = await invoke("get_privilege_info");
      this.admin = !!info?.is_admin;
      this.privilegeLabel = info?.label || (this.admin ? "Administrator" : "Standard User");
    } catch {
      // Fall back to the boolean command if the richer one is unavailable.
      try {
        this.admin = await invoke("is_admin");
      } catch {
        this.admin = false;
      }
      this.privilegeLabel = this.admin ? "Administrator" : "Standard User";
    }
  }

  /* ------------------------------------------------------------------ */
  // Navigation
  /* ------------------------------------------------------------------ */
  navigate(view: ViewId) {
    // Block: A view is only skipped when it is already *mounted*. If the first
    // mount of a view failed, clicking its menu entry has to retry — the
    // active id alone is not proof that something is on screen.
    if (view === this.activeView && this.mountedView === view) return;
    this.activeView = view;
    this.updateTopbar();
    this.updateNavActive();
    this.mountView();
  }

  setTheme(theme: string) {
    this.theme = theme;
    try {
      localStorage.setItem("neow-theme", theme);
    } catch {
      /* storage may be unavailable — the theme still applies for this session */
    }
    this.applyTheme(theme);
    // The Settings view owns a theme <select>; refresh it in place so it
    // reflects the active theme without rebuilding the whole view.
    const select = this.content?.querySelector("#theme-select") as HTMLSelectElement | null;
    if (select && select.value !== theme) select.value = theme;
  }

  private applyStoredTheme() {
    let stored: string | null = null;
    try {
      stored = localStorage.getItem("neow-theme");
    } catch {
      stored = null;
    }
    if (stored && THEME_MAP[stored]) {
      this.theme = stored;
    } else {
      this.theme = window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
    }
    this.applyTheme(this.theme);
  }

  private applyTheme(theme: string) {
    const html = document.documentElement;
    if (theme === "black") {
      html.dataset.theme = "black";
    } else if (theme === "light") {
      html.dataset.theme = "light";
    } else {
      html.dataset.theme = "dark";
    }
    this.state.theme = theme;

    // The sidebar footer names the active palette — keep it in sync.
    const label = this.root.querySelector("#sidebar-theme");
    if (label) label.textContent = THEME_MAP[theme] || THEME_MAP.dark;
  }

  /* ------------------------------------------------------------------ */
  // IPC helpers
  /* ------------------------------------------------------------------ */
  async relaunch() {
    try {
      // The backend raises the UAC prompt, starts the elevated instance and
      // then terminates this process — no ghost window is left behind.
      await invoke("relaunch_elevated");
    } catch (e: any) {
      this.relaunchError = `Failed to relaunch elevated: ${e}`;
      this.mountView();
    }
  }

  /* ------------------------------------------------------------------ */
  // Rendering
  /* ------------------------------------------------------------------ */
  private updateTopbar() {
    const [title, sub] = VIEW_TITLES[this.activeView];
    const tEl = this.root.querySelector("#topbar-title");
    const sEl = this.root.querySelector("#topbar-sub");
    if (tEl) tEl.textContent = title;
    if (sEl) sEl.textContent = sub;
  }

  private updateNavActive() {
    this.root.querySelectorAll<HTMLElement>("[data-nav]").forEach((el) => {
      el.classList.toggle("active", el.getAttribute("data-nav") === this.activeView);
    });
  }

  private mountPrivilegeBadge() {
    const host = this.root.querySelector("#priv-badge") as HTMLElement | null;
    if (!host) return;
    host.replaceChildren(
      renderPrivilegeBadge({
        admin: this.admin,
        onRelaunch: () => this.relaunch(),
      })
    );
  }

  /**
   * Mount the active view.
   *
   * The view is started but not awaited: it paints its own skeleton
   * synchronously and resolves later with a teardown function. A token
   * guards against a late-resolving view installing its teardown after it
   * has already been replaced.
   *
   * Every view gets a fresh wrapper element, so listeners a view attaches to
   * its container die with it instead of piling up on the shared host.
   */
  private mountView() {
    // Tear down the previous view so its timers and in-flight requests stop.
    this.viewCleanup?.();
    this.viewCleanup = null;

    const token = ++this.viewToken;
    const content = this.content;
    if (!content) return;

    const host = document.createElement("div");
    host.className = "view-host";
    content.replaceChildren(host);

    const viewFn = VIEWS[this.activeView];
    if (!viewFn) {
      this.mountedView = null;
      return;
    }
    this.mountedView = this.activeView;

    const actions = {
      setTheme: (t: string) => this.setTheme(t),
      relaunch: () => this.relaunch(),
      admin: this.admin,
      privilegeLabel: this.privilegeLabel,
      relaunchError: this.relaunchError,
    };

    // Block: A view that throws must not leave an empty window behind — the
    // error is reported in place and the app stays navigable.
    Promise.resolve()
      .then(() => viewFn(host, this.state, actions))
      .then((cleanup) => {
        // The view was replaced while it was loading — let it tear itself down.
        if (token !== this.viewToken) {
          if (typeof cleanup === "function") cleanup();
          return;
        }
        if (typeof cleanup === "function") this.viewCleanup = cleanup;
      })
      .catch((err) => {
        console.error("view failed to render", err);
        if (token !== this.viewToken) return;
        this.mountedView = null;
        host.innerHTML = `
          <div class="card elevated">
            <div class="card-title">This view could not be opened</div>
            <p style="font-size:13px;color:var(--color-on-surface-variant);margin:8px 0 0 0;">
              ${escapeText(String(err))}
            </p>
          </div>
        `;
      });
  }

  private wireNav() {
    this.root.querySelectorAll<HTMLElement>("[data-nav]").forEach((el) => {
      el.addEventListener("click", () => {
        const id = el.getAttribute("data-nav") as ViewId;
        this.navigate(id);
      });
      el.addEventListener("keydown", (ev: KeyboardEvent) => {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          const id = el.getAttribute("data-nav") as ViewId;
          this.navigate(id);
        }
      });
    });
  }
}

/** Escape a value that is written into the DOM as text. */
function escapeText(value: string): string {
  return value.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[c] || c);
}
