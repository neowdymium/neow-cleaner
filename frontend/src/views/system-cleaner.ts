//! Block: System Cleaner view
//!
//! Checklist of cleanable categories with estimated sizes, Toggle All / Clean
//! Now controls, and a live engine log (estimates + terminal-style output).

import { invoke } from "@tauri-apps/api/core";

const CATEGORIES: { id: string; label: string }[] = [
  { id: "directx", label: "DirectX Shader Cache (DX9/10/11/12)" },
  { id: "gpu_amd", label: "AMD GPU Cache" },
  { id: "gpu_nvidia", label: "NVIDIA GPU Cache" },
  { id: "gpu_intel", label: "Intel GPU Cache" },
  { id: "temp_user", label: "%TEMP% (User Temp)" },
  { id: "temp_windows", label: "Windows Temp" },
  { id: "prefetch", label: "Prefetch Data" },
  { id: "recycle", label: "Recycle Bin" },
  { id: "thumbnails", label: "System / Thumbnail Cache" },
  { id: "windows_update", label: "Windows Update Staging" },
  { id: "chromium_electron", label: "Chromium / Electron App Caches" },
];

/**
 * Every category the backend knows about.
 *
 * The built-in list is shown before the first scan; afterwards the backend
 * is the source of truth, so additional categories contributed by an
 * installed module pack appear in the checklist as well.
 */
function knownCategories(state: any): { id: string; label: string }[] {
  const known = CATEGORIES.slice();
  const seen = new Set(known.map((c) => c.id));

  for (const entry of state.categories || []) {
    if (seen.has(entry.id)) {
      const existing = known.find((c) => c.id === entry.id);
      if (existing && entry.label) existing.label = entry.label;
      continue;
    }
    seen.add(entry.id);
    known.push({ id: entry.id, label: entry.label || entry.id });
  }

  return known;
}

export async function render(container: HTMLElement, state: any): Promise<void> {
  // Block: Restore persisted selection from localStorage.
  try {
    const saved = JSON.parse(localStorage.getItem("neow-cleaner-selected") || "null");
    if (Array.isArray(saved)) {
      state.selected = new Set(saved);
    } else if (!state.selected) {
      state.selected = new Set(CATEGORIES.map(c => c.id));
    }
  } catch {
    if (!state.selected) state.selected = new Set(CATEGORIES.map(c => c.id));
  }
  if (!state.selected || state.selected.size === 0) {
    state.selected = new Set(CATEGORIES.map(c => c.id));
  }

  const estimates = new Map<string, { bytes: number; label: string }>();
  state.categories?.forEach((c: any) => estimates.set(c.id, { bytes: c.estimated_bytes, label: c.label }));

  /**
   * Draw the checklist. Called again after a scan so that categories
   * contributed by a module pack show up.
   */
  const renderChecklist = () => {
    const checklistHost = container.querySelector("#clean-list");
    if (!checklistHost) return;
    const rows = knownCategories(state)
      .map((c) => {
        const est = estimates.get(c.id);
        const sizeChip = est
          ? `<span class="chip chip--estimate">${formatBytes(est.bytes)}</span>`
          : `<span class="chip">not scanned</span>`;
        return `
          <div class="toggle-row">
            <div style="display:flex;flex-direction:column;gap:2px;">
              <div style="display:flex;align-items:center;gap:8px;">
                <input type="checkbox" class="cb" data-cat="${c.id}" ${state.selected?.has(c.id) ? "checked" : ""} />
                <span class="toggle-label">${escapeHtml(c.label)}</span>
              </div>
              <div style="margin-left:24px;">${sizeChip}</div>
            </div>
          </div>
        `;
      })
      .join("");
    checklistHost.innerHTML = rows || "<p style='padding:16px;color:var(--color-on-surface-variant);'>No categories.</p>";
  };

  container.innerHTML = `
    <div class="card elevated">
      <div class="card-title">Selection Interface</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">Select the locations to clean. Estimated junk sizes update after a scan.</p>
      <div style="display:flex;gap:8px;margin-bottom:16px;flex-wrap:wrap;">
        <button class="btn btn--tonal" id="btn-scan" style="padding:6px 12px;font-size:12px;">Scan for Junk</button>
        <button class="btn btn--primary" id="btn-toggle-all" style="padding:6px 12px;font-size:12px;">Toggle All</button>
        <button class="btn btn--danger" id="btn-clean" style="padding:6px 12px;font-size:12px;">Clean Now</button>
      </div>
      <div id="clean-list" style="border:1px solid var(--color-outline); border-radius:var(--radius-lg); background:var(--color-surface-elev); max-height:340px; overflow-y:auto;">
      </div>
    </div>

    <div class="card elevated" style="margin-top:16px;">
      <div class="card-title">Live Engine Log</div>
      <div id="cleaner-log" class="log-panel">
        <div class="log-line info">Ready. Click <b>Scan for Junk</b> to estimate sizes.</div>
      </div>
    </div>
  `;

  const log = (text: string, kind: "info" | "ok" | "err" | "warn" = "info") => {
    const panel = container.querySelector("#cleaner-log");
    const line = document.createElement("div");
    line.className = `log-line ${kind}`;
    line.textContent = `[${new Date().toLocaleTimeString()}] ${text}`;
    panel?.appendChild(line);
    if (panel) panel.scrollTop = panel.scrollHeight;
  };

  const clearLog = () => {
    const panel = container.querySelector("#cleaner-log");
    if (panel) panel.innerHTML = "";
  };

  // Block: Only one scan may be in flight at a time — a second click is
  // ignored rather than queueing another multi-second file-system walk.
  let scanning = false;

  /**
   * Re-scan the file system and refresh the checklist.
   *
   * `keepLog` leaves the current log untouched — the clean action uses it so
   * that its summary survives the rescan that follows it.
   */
  const refreshSizes = async (keepLog: boolean = false) => {
    if (scanning) return;
    scanning = true;
    const scanButton = container.querySelector("#btn-scan") as HTMLButtonElement | null;
    if (scanButton) {
      scanButton.disabled = true;
      scanButton.textContent = "Scanning…";
    }
    if (!keepLog) {
      clearLog();
      log("Scanning file system for junk…", "info");
    } else {
      log("Refreshing the remaining junk estimate…", "info");
    }
    try {
      const result: any = await invoke("scan_junk_categories");
      state.categories = result.categories;

      // The backend is the source of truth: it knows the categories (and
      // their sizes) for this machine, including the ones a module pack
      // contributed.
      estimates.clear();
      for (const cat of result.categories) {
        estimates.set(cat.id, { bytes: cat.estimated_bytes, label: cat.label });
      }
      renderChecklist();

      for (const cat of result.categories) {
        log(`${cat.label}: estimated ${formatBytes(cat.estimated_bytes)}`, "info");
      }
      log(`Total estimated junk: ${result.total_size}`, "ok");
    } catch (e: any) {
      log(`Scan failed: ${e}`, "err");
    } finally {
      scanning = false;
      if (scanButton) {
        scanButton.disabled = false;
        scanButton.textContent = "Scan for Junk";
      }
    }
  };

  const runClean = async () => {
    const checked = Array.from(container.querySelectorAll<HTMLInputElement>("input.cb:checked")).map(i => i.dataset.cat).filter(Boolean);
    if (checked.length === 0) { log("No categories selected.", "warn"); return; }
    clearLog();
    log(`Starting clean for ${checked.length} selected category/categories…`, "info");
    for (const id of checked) {
      log(`Cleaning ${id}…`, "info");
      try {
        const res: any = await invoke("clean_category", { category: id });
        log(`${id}: freed ${res.freed_size} (${res.files_removed} files)`, "ok");
        if (res.files_protected) {
          log(`${id}: ${res.files_protected} file(s) left alone — a running program uses them.`, "warn");
        }
        if (res.files_skipped) {
          log(`${id}: ${res.files_skipped} file(s) are in use by another program.`, "warn");
        }
        for (const err of res.errors || []) log(`${id}: ${err}`, "err");
      } catch (e: any) {
        log(`${id}: failed — ${e}`, "err");
      }
    }
    log("Clean operation complete.", "ok");
    // Block: The checklist is refreshed, but the log keeps the summary of
    // what was just removed.
    await refreshSizes(true);
  };

  const saveSelections = () => {
    const checked = Array.from(container.querySelectorAll<HTMLInputElement>("input.cb:checked"))
      .map(i => i.dataset.cat).filter(Boolean);
    state.selected = new Set(checked);
    try { localStorage.setItem("neow-cleaner-selected", JSON.stringify(checked)); } catch {}
  };
  // Block: Delegated listener — the checklist is re-rendered after every
  // scan, so per-row listeners would not survive.
  container.addEventListener("change", (ev) => {
    if ((ev.target as HTMLElement)?.classList?.contains("cb")) saveSelections();
  });

  container.querySelector("#btn-scan")?.addEventListener("click", () => {
    void refreshSizes();
  });
  container.querySelector("#btn-toggle-all")?.addEventListener("click", () => {
    const boxes = container.querySelectorAll<HTMLInputElement>("input.cb");
    const allChecked = boxes.length > 0 && Array.from(boxes).every(b => b.checked);
    boxes.forEach(b => b.checked = !allChecked);
    saveSelections();
  });
  container.querySelector("#btn-clean")?.addEventListener("click", runClean);

  // Block: Initial scan runs in the background — the checklist is already
  // interactive and the app stays responsive while the file system is walked.
  void refreshSizes();
}

function formatBytes(b: number): string {
  if (b === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = b;
  let i = 0;
  while (size >= 1024 && i < units.length - 1) { size /= 1024; i++; }
  return i === 0 ? `${Math.round(size)} ${units[i]}` : `${size.toFixed(1)} ${units[i]}`;
}

function escapeHtml(s: any): string {
  if (s == null) return "";
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[c] || c);
}
