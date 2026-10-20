//! Block: Dashboard view
//!
//! Two panels:
//!   * Hardware & Multi-Drive — donut per connected drive with used/free bar.
//!   * System Identity — CPU/GPU brand+model, volume list, OS details.
//!
//! Loading model
//! -------------
//! The panel skeleton is painted synchronously and the telemetry is filled in
//! once the backend answers. Every backend call is a PowerShell round trip, so
//! blocking the render on them would freeze the window for the better part of
//! a second. Instead the panels show "Gathering information…" placeholders,
//! the two queries run in parallel, and the result is patched into the DOM
//! without re-rendering the shell.

import { invoke } from "@tauri-apps/api/core";
import { donutChart } from "../components/donut-chart";

/** Auto-refresh interval for the drive usage figures. */
const REFRESH_INTERVAL_MS = 15000;

export async function render(container: HTMLElement, state: any): Promise<(() => void) | void> {
  // `token` invalidates in-flight responses when the view is replaced.
  let token = 0;
  let timer: number | null = null;

  container.innerHTML = `
    <div class="dash-grid">
      <div class="card elevated">
        <div class="card-head">
          <div>
            <div class="card-title" style="margin-bottom:4px;">Hardware &amp; Multi-Drive</div>
            <div class="card-sub">All connected drives — NVMe, SATA SSD, SATA HDD and USB — with used/free space per volume.</div>
          </div>
          <button class="btn btn--ghost" id="btn-refresh" title="Re-read system telemetry">Refresh</button>
        </div>
        <div id="dash-drives" class="drive-grid">
          ${skeletonCards(3)}
        </div>
      </div>

      <div class="card elevated" style="height:fit-content;">
        <div class="card-title">System Identity</div>
        <div id="dash-identity">
          ${skeletonRows(6)}
        </div>
        <div style="margin-top:16px;">
          <div style="font-weight:600;font-size:13px;color:var(--color-on-surface-variant);margin-bottom:8px;display:flex;justify-content:space-between;">
            <span>Detected Volumes</span>
          </div>
          <div id="dash-volumes">
            ${skeletonRows(3)}
          </div>
        </div>
      </div>
    </div>
    <div id="dash-status" class="dash-status">Gathering information…</div>
  `;

  const status = (text: string, kind: "info" | "err" = "info") => {
    const el = container.querySelector("#dash-status");
    if (el) {
      el.textContent = text;
      el.className = `dash-status dash-status--${kind}`;
    }
  };

  // Block: Only one refresh may be in flight, so a slow telemetry read can
  // never stack up behind the periodic poll.
  let refreshing = false;

  const refresh = async () => {
    if (refreshing) return;
    refreshing = true;
    const current = ++token;
    status("Gathering information…");

    // Both queries are independent PowerShell round trips — run them
    // concurrently and patch the DOM when they land.
    const [hardware, drives] = await Promise.all([
      invoke("get_hardware_summary").catch(() => null),
      invoke("get_drives").catch(() => null),
    ]);

    refreshing = false;
    if (current !== token) return; // superseded by a newer refresh

    if (drives === null && hardware === null) {
      status("Could not gather system information.", "err");
      return;
    }

    if (Array.isArray(drives)) paintDrives(container, drives);
    if (hardware) paintIdentity(container, hardware);

    status(`Updated at ${new Date().toLocaleTimeString()}`);
  };

  container.querySelector("#btn-refresh")?.addEventListener("click", () => {
    void refresh();
  });

  await refresh();
  timer = window.setInterval(() => void refresh(), REFRESH_INTERVAL_MS) as unknown as number;

  return () => {
    token++; // ignore any response still in flight
    if (timer) window.clearInterval(timer);
  };
}

// ---------------------------------------------------------------------------
// Painting
// ---------------------------------------------------------------------------

function paintDrives(container: HTMLElement, drives: any[]): void {
  const host = container.querySelector("#dash-drives");
  if (!host) return;

  if (!drives.length) {
    host.innerHTML = `<p class="muted-note">No drives detected.</p>`;
    return;
  }

  host.innerHTML = drives
    .map((d) => {
      const usedPct = Number(d.used_percent) || 0;
      const freePct = Math.max(0, 100 - usedPct);
      const freeBytes = Number(d.free_bytes) || 0;
      const totalBytes = Number(d.total_bytes) || 0;
      const label = String(d.label || d.name || "");
      const sub = `${d.name ?? ""} · ${d.type ?? ""}`.trim();
      const model = d.model ? String(d.model) : "";
      const bus = d.bus && d.bus !== "Unknown" ? `<span class="chip chip--bus">${escapeHtml(d.bus)}</span>` : "";
      return `
        <div class="card drive-card">
          <div class="drive-head">
            <div class="drive-id">
              <div class="drive-title" title="${escapeHtml(label)}">${escapeHtml(label)}</div>
              <div class="drive-sub font-mono" title="${escapeHtml(sub)}">${escapeHtml(sub)}</div>
              <div class="drive-model" title="${escapeHtml(model)}">${escapeHtml(model)}</div>
            </div>
            <div class="drive-size font-mono" title="${escapeHtml(`${formatBytes(totalBytes - freeBytes)} used of ${formatBytes(totalBytes)}`)}">
              ${formatBytes(totalBytes - freeBytes)} / ${formatBytes(totalBytes)}
            </div>
          </div>
          <div class="drive-donut">
            ${donutChart({
              percent: usedPct,
              size: 116,
              stroke: 10,
              valueText: `${usedPct.toFixed(0)}%`,
              labelText: "used",
            })}
          </div>
          <div class="drive-bar">
            <div class="drive-bar-used" style="width:${usedPct.toFixed(2)}%"></div>
            <div class="drive-bar-free" style="width:${freePct.toFixed(2)}%"></div>
          </div>
          <div class="drive-foot font-mono">
            <span>Free ${formatBytes(freeBytes)}</span>
            <span>${bus}<span class="chip">${d.removable ? "Removable" : "Fixed"}</span><span class="chip">${mediaChip(d)}</span></span>
          </div>
        </div>
      `;
    })
    .join("");

  paintVolumes(container, drives);
}

function paintVolumes(container: HTMLElement, drives: any[]): void {
  const host = container.querySelector("#dash-volumes");
  if (!host) return;
  if (!drives.length) {
    host.innerHTML = `<p class="muted-note">No volumes detected.</p>`;
    return;
  }
  host.innerHTML = `
    <table class="table table--volumes">
      <thead><tr><th style="width:34%">Volume</th><th style="width:24%">Type</th><th style="text-align:right">Size</th><th style="text-align:right">Free</th></tr></thead>
      <tbody>
        ${drives
          .map(
            (d) => `
          <tr>
            <td class="font-mono">${escapeHtml(d.name)}</td>
            <td>${escapeHtml(d.type)}</td>
            <td style="text-align:right;font-family:var(--font-mono);">${formatBytes(d.total_bytes)}</td>
            <td style="text-align:right;font-family:var(--font-mono);">${formatBytes(d.free_bytes)}</td>
          </tr>`
          )
          .join("")}
      </tbody>
    </table>
  `;
}

function paintIdentity(container: HTMLElement, hardware: any): void {
  const host = container.querySelector("#dash-identity");
  if (!host) return;

  const gpus: any[] = Array.isArray(hardware.gpu) ? hardware.gpu : [];
  const gpuRows = gpus.length
    ? gpus
        .map(
          (g) => `
        <div class="identity-gpu">
          <div class="identity-gpu-name">${escapeHtml(g.name)}</div>
          <div class="identity-gpu-meta font-mono">
            ${g.provider ? escapeHtml(g.provider) : "Unknown vendor"}
            ${g.driver_version ? ` · driver ${escapeHtml(g.driver_version)}` : ""}
            ${g.vram_bytes ? ` · ${formatBytes(g.vram_bytes)} VRAM` : ""}
          </div>
        </div>`
        )
        .join("")
    : `<div class="identity-gpu"><div class="identity-gpu-name">Unknown GPU</div></div>`;

  host.innerHTML = `
    <div class="identity-cpu">
      <div>
        <div class="identity-cpu-name">${escapeHtml(hardware.cpu_brand || "Unknown CPU")}</div>
        <div class="identity-cpu-meta font-mono">
          ${hardware.cpu_cores ?? 0} logical / ${hardware.cpu_physical_cores ?? 0} physical cores
          ${hardware.cpu_max_clock_mhz ? ` · ${hardware.cpu_max_clock_mhz} MHz base` : ""}
        </div>
      </div>
    </div>
    <div class="identity-grid">
      ${identityRow("Memory", `${(hardware.ram_total_gb ?? 0).toFixed(2)} GB`)}
      ${identityRow("Operating System", hardware.os_name || "—")}
      ${identityRow("Version", hardware.os_version || "—")}
      ${identityRow("Build", hardware.os_build || "—")}
      ${identityRow("Architecture", hardware.os_arch || "—")}
      ${identityRow("System", [hardware.manufacturer, hardware.model].filter(Boolean).join(" ") || "—")}
    </div>
    <div class="identity-gpus">
      <div class="identity-label">Graphics</div>
      ${gpuRows}
    </div>
  `;
}

function identityRow(label: string, value: string): string {
  return `
    <div class="identity-cell">
      <span class="identity-label">${escapeHtml(label)}</span>
      <span class="identity-value font-mono">${escapeHtml(value)}</span>
    </div>
  `;
}

/**
 * Media chip for a drive.
 *
 * The backend already classifies the medium (`NVMe SSD`, `SATA SSD`,
 * `SATA HDD`, `USB SSD`, `USB Drive`), so the chip takes the last word of
 * that classification. A USB stick is reported as `USB Drive` — never as
 * `HDD`, because the medium type of removable media is unknown.
 */
function mediaChip(drive: any): string {
  const type = String(drive.type ?? "");
  const parts = type.split(" ").filter(Boolean);
  if (parts.length > 1) return parts[parts.length - 1];
  if (type) return type;
  return drive.is_ssd ? "SSD" : "HDD";
}

// ---------------------------------------------------------------------------
// Placeholders
// ---------------------------------------------------------------------------

function skeletonCards(count: number): string {
  return Array.from({ length: count })
    .map(
      () => `
    <div class="card drive-card drive-card--skeleton">
      <div class="skeleton skeleton--title"></div>
      <div class="skeleton skeleton--donut"></div>
      <div class="skeleton skeleton--bar"></div>
      <div class="gathering-label">Gathering information…</div>
    </div>`
    )
    .join("");
}

function skeletonRows(count: number): string {
  return Array.from({ length: count })
    .map(
      () => `
    <div class="identity-cell">
      <span class="skeleton skeleton--key"></span>
      <span class="skeleton skeleton--value"></span>
    </div>`
    )
    .join("");
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

function formatBytes(b: number): string {
  if (!b || b <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = b;
  let i = 0;
  while (size >= 1024 && i < units.length - 1) {
    size /= 1024;
    i++;
  }
  return i === 0 ? `${Math.round(size)} ${units[i]}` : `${size.toFixed(1)} ${units[i]}`;
}

function escapeHtml(s: any): string {
  if (s == null) return "";
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[c] || c);
}
