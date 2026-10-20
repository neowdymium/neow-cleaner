//! Block: System Optimizer view
//!
//! Performance Dashboard (live CPU, per-core load, memory pressure and
//! process counters) plus optimization tools: RAM clean and CPU boost
//! (single-core / multi-core / multi-thread modes).
//!
//! The dashboard is painted immediately with "Gathering information…"
//! placeholders; the first telemetry sample arrives a moment later and every
//! subsequent sample patches the gauges in place, so the view never blocks.

import { invoke } from "@tauri-apps/api/core";
import { donutChart } from "../components/donut-chart";
import { sparkline } from "../components/sparkline";

/** Sampling interval for the live telemetry. */
const SAMPLE_INTERVAL_MS = 2000;

/** Number of samples kept for the history plot. */
const HISTORY_LENGTH = 60;

export async function render(container: HTMLElement, state: any): Promise<(() => void) | void> {
  let timer: number | null = null;
  let token = 0;
  let firstSample = true;

  const cpuHistory: number[] = [];
  const ramHistory: number[] = [];

  container.innerHTML = `
    <div class="card elevated">
      <div class="card-head">
        <div>
          <div class="card-title" style="margin-bottom:4px;">Performance Dashboard</div>
          <div class="card-sub">Live CPU, memory and process telemetry read from the Windows performance APIs.</div>
        </div>
        <div class="perf-status" id="perf-status">Gathering information…</div>
      </div>

      <div class="perf-gauges">
        <div class="perf-gauge">
          <div id="donut-cpu"></div>
          <div class="kpi">
            <div class="value" id="cpu-value">—%</div>
            <div class="label">CPU utilisation</div>
          </div>
        </div>
        <div class="perf-gauge">
          <div id="donut-ram"></div>
          <div class="kpi">
            <div class="value" id="ram-value">— MB</div>
            <div class="label">Memory in use</div>
          </div>
        </div>
        <div class="perf-stats" id="perf-stats">
          ${statTile("Processes", "—", "proc")}
          ${statTile("Threads", "—", "thread")}
          ${statTile("System cache", "—", "cache")}
          ${statTile("Uptime", "—", "uptime")}
        </div>
      </div>

      <div class="perf-section">
        <div class="perf-section-title">Per-core utilisation</div>
        <div class="core-grid" id="core-grid">
          <div class="gathering-label">Gathering information…</div>
        </div>
      </div>

      <div class="perf-section">
        <div class="perf-section-title">History</div>
        <div class="perf-history">
          <div class="perf-history-item">
            <span class="perf-history-label">CPU</span>
            <div class="perf-history-plot" id="spark-cpu"></div>
          </div>
          <div class="perf-history-item">
            <span class="perf-history-label">RAM</span>
            <div class="perf-history-plot" id="spark-ram"></div>
          </div>
        </div>
      </div>
    </div>

    <div class="card elevated" style="margin-top:16px;">
      <div class="card-title">Optimization Tools</div>
      <div class="card-sub" style="margin:-8px 0 16px 0;">
        Release memory back to the OS and raise the scheduler priority of this session.
      </div>
      <div class="opt-actions">
        <button class="btn btn--tonal" id="btn-ram-clean">
          <span class="btn-label">Clean RAM / Cached Memory</span>
        </button>
        <button class="btn btn--primary" id="btn-boost-single">
          <span class="btn-label">Boost: Single-Core</span>
        </button>
        <button class="btn btn--primary" id="btn-boost-multi">
          <span class="btn-label">Boost: Multi-Core</span>
        </button>
        <button class="btn btn--primary" id="btn-boost-mt">
          <span class="btn-label">Boost: Multi-Thread</span>
        </button>
      </div>
      <div id="opt-result" class="opt-result">Ready.</div>
    </div>
  `;

  // --- Painting helpers ----------------------------------------------------

  const setStatus = (text: string, kind: "info" | "ok" | "err" = "info") => {
    const el = container.querySelector("#perf-status");
    if (el) {
      el.textContent = text;
      el.className = `perf-status perf-status--${kind}`;
    }
  };

  const setStat = (id: string, value: string) => {
    const el = container.querySelector(`#stat-${id}`);
    if (el) el.textContent = value;
  };

  const paintCores = (cores: number[]) => {
    const host = container.querySelector("#core-grid");
    if (!host) return;
    if (!cores.length) {
      host.innerHTML = `<div class="gathering-label">Per-core counters are unavailable on this system.</div>`;
      return;
    }
    host.innerHTML = cores
      .map((value, index) => {
        const pct = Math.max(0, Math.min(100, Number(value) || 0));
        const tone = pct >= 80 ? "hot" : pct >= 50 ? "warm" : "cool";
        return `
          <div class="core-meter">
            <div class="core-meter-head">
              <span class="core-meter-name">Core ${index}</span>
              <span class="core-meter-value font-mono">${pct.toFixed(0)}%</span>
            </div>
            <div class="core-meter-track">
              <div class="core-meter-fill core-meter-fill--${tone}" style="width:${pct.toFixed(1)}%"></div>
            </div>
          </div>
        `;
      })
      .join("");
  };

  const paint = (usage: any) => {
    const cpu = Number(usage.cpu_percent) || 0;
    const ramPercent = Number(usage.ram_percent) || 0;
    const ramUsed = Number(usage.ram_used_mb) || 0;
    const ramTotal = Number(usage.ram_total_mb) || 0;

    const cpuValue = container.querySelector("#cpu-value");
    if (cpuValue) cpuValue.textContent = `${cpu.toFixed(1)}%`;
    const ramValue = container.querySelector("#ram-value");
    if (ramValue) ramValue.textContent = `${ramUsed.toLocaleString()} MB`;

    const cpuDonut = container.querySelector("#donut-cpu");
    if (cpuDonut) {
      cpuDonut.innerHTML = donutChart({
        percent: cpu,
        size: 128,
        stroke: 10,
        valueText: `${cpu.toFixed(0)}%`,
        labelText: "cpu",
      });
    }
    const ramDonut = container.querySelector("#donut-ram");
    if (ramDonut) {
      ramDonut.innerHTML = donutChart({
        percent: ramPercent,
        size: 128,
        stroke: 10,
        valueText: `${ramPercent.toFixed(0)}%`,
        labelText: "ram",
      });
    }

    setStat("proc", String(usage.process_count ?? 0));
    setStat("thread", String(usage.thread_count ?? 0));
    setStat("cache", usage.ram_cached_mb ? `${usage.ram_cached_mb} MB` : "—");
    setStat("uptime", formatUptime(usage.uptime_seconds));

    paintCores(Array.isArray(usage.cpu_cores) ? usage.cpu_cores : []);

    cpuHistory.push(cpu);
    ramHistory.push(ramPercent);
    while (cpuHistory.length > HISTORY_LENGTH) cpuHistory.shift();
    while (ramHistory.length > HISTORY_LENGTH) ramHistory.shift();

    const cpuSpark = container.querySelector("#spark-cpu");
    if (cpuSpark) {
      cpuSpark.innerHTML = sparkline({ values: cpuHistory, color: "var(--color-primary)" });
    }
    const ramSpark = container.querySelector("#spark-ram");
    if (ramSpark) {
      ramSpark.innerHTML = sparkline({ values: ramHistory, color: "var(--color-tertiary)" });
    }

    const detail = container.querySelector("#perf-detail");
    if (detail) {
      detail.textContent = `${ramUsed} MB of ${ramTotal} MB in use · ${usage.ram_available_mb ?? 0} MB available`;
    }
  };

  // --- Sampling ------------------------------------------------------------

  // Block: Only one sample may be in flight. The backend answers from a
  // background sampler thread, but a slow round trip must never pile up.
  let sampling = false;

  const sample = async () => {
    if (sampling) return;
    sampling = true;
    const current = ++token;
    try {
      const usage: any = await invoke("get_cpu_ram_usage");
      if (current !== token) return;
      paint(usage);
      if (firstSample) {
        firstSample = false;
        setStatus("Live", "ok");
      }
    } catch (e: any) {
      if (current !== token) return;
      setStatus(firstSample ? "Gathering information…" : "Telemetry unavailable", firstSample ? "info" : "err");
    } finally {
      sampling = false;
    }
  };

  // --- Optimization actions ------------------------------------------------

  const optResult = (text: string, kind: "ok" | "err" | "info" = "info") => {
    const el = container.querySelector("#opt-result");
    if (el) {
      el.textContent = text;
      el.className = `opt-result opt-result--${kind}`;
    }
  };

  const withBusy = async (button: Element | null, label: string, action: () => Promise<void>) => {
    const target = button?.querySelector(".btn-label");
    if (target) target.textContent = "Working…";
    button?.setAttribute("disabled", "disabled");
    try {
      await action();
    } finally {
      if (target) target.textContent = label;
      button?.removeAttribute("disabled");
    }
  };

  const ramButton = container.querySelector("#btn-ram-clean");
  ramButton?.addEventListener("click", () =>
    withBusy(ramButton, "Clean RAM / Cached Memory", async () => {
      optResult("Trimming process working sets…", "info");
      try {
        const res: any = await invoke("optimize_ram");
        const freed = res.freed_mb ? `${res.freed_mb} MB released` : "no measurable change";
        optResult(
          res.success
            ? res.output || `RAM clean complete — ${freed}.`
            : res.output || "RAM clean did not free any memory.",
          res.success ? "ok" : "err"
        );
      } catch (e: any) {
        optResult(`RAM clean failed: ${e}`, "err");
      }
    })
  );

  const boost = (mode: string, id: string, label: string) => async () => {
    const button = container.querySelector(`#${id}`);
    await withBusy(button, label, async () => {
      optResult("Applying CPU boost…", "info");
      try {
        const res: any = await invoke("boost_cpu", { mode });
        optResult(res.output || `CPU boosted (${mode}).`, res.success ? "ok" : "err");
      } catch (e: any) {
        optResult(`Boost failed: ${e}`, "err");
      }
    });
  };

  container.querySelector("#btn-boost-single")?.addEventListener("click", boost("single", "btn-boost-single", "Boost: Single-Core"));
  container.querySelector("#btn-boost-multi")?.addEventListener("click", boost("multi", "btn-boost-multi", "Boost: Multi-Core"));
  container.querySelector("#btn-boost-mt")?.addEventListener("click", boost("multithread", "btn-boost-mt", "Boost: Multi-Thread"));

  // --- Lifecycle -----------------------------------------------------------

  void sample();
  timer = window.setInterval(() => void sample(), SAMPLE_INTERVAL_MS) as unknown as number;

  return () => {
    token++; // ignore any response still in flight
    if (timer) window.clearInterval(timer);
  };
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function statTile(label: string, value: string, id: string): string {
  return `
    <div class="stat-tile">
      <div class="stat-tile-value font-mono" id="stat-${id}">${value}</div>
      <div class="stat-tile-label">${label}</div>
    </div>
  `;
}

function formatUptime(seconds: number): string {
  const total = Math.max(0, Math.floor(Number(seconds) || 0));
  const days = Math.floor(total / 86400);
  const hours = Math.floor((total % 86400) / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}
