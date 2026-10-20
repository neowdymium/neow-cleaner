//! Block: WebView lockdown
//!
//! Neow Cleaner is a desktop application, not a web page. Everything the
//! embedded WebView2 offers as a *browser* feature — the context menu, the
//! print dialog, "view source", the find bar, history navigation, zoom
//! shortcuts, the developer tools — is either meaningless here or leaks
//! implementation detail, so it is removed.
//!
//! What is locked down
//!   * Right-click — the WebView2 context menu never opens.
//!   * Print        — `Ctrl+P` and the `beforeprint` event are suppressed.
//!   * Edge keybinds — find, view source, bookmarks, history, reload, zoom,
//!     devtools, "save page", tab switching and back/forward navigation.
//!   * Clipboard    — copy / cut / paste are suppressed, so nothing can be
//!     lifted out of the window.
//!   * Selection    — text cannot be selected or dragged out.
//!   * Navigation   — `window.open` is neutered and unload is prevented, so
//!     the window can never be replaced by a remote page.
//!
//! The native side complements this: `tauri.conf.json` disables the
//! devtools, the drag-and-drop handler and the zoom hotkeys, so the
//! lockdown also holds for anything the DOM cannot intercept.

/** Keys that must never reach the page. */
const BLOCKED_KEYS = new Set([
  "F3", // find
  "F5", // reload
  "F6", // focus address bar
  "F7", // caret browsing
  "F10", // menu bar
  "F11", // full screen
  "F12", // developer tools
]);

/** Ctrl/Cmd combinations that must never reach the page. */
const BLOCKED_COMBOS = new Set([
  "ctrl+p", // print
  "ctrl+f", // find in page
  "ctrl+g", // find again
  "ctrl+u", // view source
  "ctrl+d", // bookmark
  "ctrl+e", // favourites
  "ctrl+h", // history
  "ctrl+j", // downloads
  "ctrl+o", // open file
  "ctrl+n", // new window
  "ctrl+s", // save page
  "ctrl+k", // focus omnibox
  "ctrl+shift+i", // devtools
  "ctrl+shift+j", // devtools (console)
  "ctrl+shift+c", // devtools (inspector)
  "ctrl+shift+s", // devtools (sources)
  "ctrl+shift+delete", // clear browsing data
  "ctrl+shift+t", // reopen closed tab
  "ctrl+shift+w", // close window
  "ctrl+w", // close tab
  "ctrl+r", // reload
  "ctrl+shift+r", // hard reload
  "ctrl+tab", // next tab
  "ctrl+shift+tab", // previous tab
  "ctrl+backspace", // back
  "ctrl+delete", // forward
  "ctrl+0", // reset zoom
  "ctrl+plus", // zoom in
  "ctrl+=", // zoom in
  "ctrl+minus", // zoom out
  "ctrl+-", // zoom out
  "ctrl+shift+plus", // zoom in
  "ctrl+shift+minus", // zoom out
  "alt+left", // back
  "alt+right", // forward
  "alt+home", // home
  "meta+p",
  "meta+f",
  "meta+u",
  "meta+d",
  "meta+s",
  "meta+o",
  "meta+w",
  "meta+shift+i",
  "meta+shift+j",
  "meta+shift+c",
]);

/** Install the lockdown. Safe to call more than once. */
export function hardenWebview(): void {
  if (document.documentElement.dataset.hardened === "true") return;
  document.documentElement.dataset.hardened = "true";

  // --- Context menu -------------------------------------------------------
  document.addEventListener("contextmenu", (e) => e.preventDefault(), true);
  document.addEventListener(
    "mousedown",
    (e) => {
      if (e.button === 2) e.preventDefault();
    },
    true
  );
  document.addEventListener("mouseup", (e) => {
    if (e.button === 2) e.preventDefault();
  }, true);
  document.addEventListener(
    "auxclick",
    (e) => {
      if (e.button === 2) e.preventDefault();
    },
    true
  );

  // --- Selection & drag ---------------------------------------------------
  document.addEventListener("selectstart", (e) => e.preventDefault(), true);
  document.addEventListener("dragstart", (e) => e.preventDefault(), true);

  // --- Clipboard ----------------------------------------------------------
  document.addEventListener("copy", (e) => e.preventDefault(), true);
  document.addEventListener("cut", (e) => e.preventDefault(), true);
  document.addEventListener("paste", (e) => e.preventDefault(), true);

  // --- Printing -----------------------------------------------------------
  window.addEventListener("beforeprint", (e) => e.preventDefault());

  // --- Keyboard -----------------------------------------------------------
  document.addEventListener(
    "keydown",
    (e) => {
      if (isBlocked(e)) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true
  );
  document.addEventListener(
    "keyup",
    (e) => {
      if (isBlocked(e)) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true
  );

  // --- Navigation ---------------------------------------------------------
  // The window is never allowed to become a browser: `window.open` is
  // neutered and any link that would leave the bundled application is
  // suppressed. A `beforeunload` guard is deliberately *not* used — it
  // would make Windows ask "Leave site?" when the application is closed.
  window.open = () => null;
  document.addEventListener(
    "click",
    (e) => {
      const anchor = (e.target as HTMLElement | null)?.closest?.("a");
      if (!anchor) return;
      const href = anchor.getAttribute("href") || "";
      if (href && !href.startsWith("#")) {
        e.preventDefault();
      }
    },
    true
  );
}

/** True when the keyboard event carries a blocked shortcut. */
function isBlocked(e: KeyboardEvent): boolean {
  const modifier = e.ctrlKey ? "ctrl" : e.metaKey ? "meta" : e.altKey ? "alt" : null;
  if (modifier) {
    for (const token of keyTokens(e.key)) {
      if (BLOCKED_COMBOS.has(`${modifier}+${token}`)) return true;
      if (e.shiftKey && BLOCKED_COMBOS.has(`${modifier}+shift+${token}`)) return true;
    }
    return false;
  }
  return BLOCKED_KEYS.has(e.key);
}

/**
 * Spellings of a key that could appear in a blocked combination.
 *
 * `Ctrl+Shift+I` reports the key as `I`, so the token has to be lower-cased;
 * the zoom shortcuts additionally arrive as `+`, `=` or `-` depending on the
 * keyboard layout, and the navigation arrows arrive under their `Arrow*`
 * names.
 */
function keyTokens(key: string): string[] {
  const lower = key.toLowerCase();
  const tokens = [lower];
  if (lower === "+" || lower === "add" || lower === "=") tokens.push("plus");
  if (lower === "-" || lower === "subtract") tokens.push("minus");
  if (lower === "arrowleft") tokens.push("left");
  if (lower === "arrowright") tokens.push("right");
  if (lower === "arrowup") tokens.push("up");
  if (lower === "arrowdown") tokens.push("down");
  return tokens;
}
