//! Block: Network Cleaner view
//!
//! Optimization tools (flush DNS / clear network caches) and a DNS Manager
//! with provider list, per-provider ping/latency, and set-preferred-DNS.

import { invoke } from "@tauri-apps/api/core";

export async function render(container: HTMLElement, state: any): Promise<void> {
  let providers: any[] = [];

  // Block: Paint the page first — the provider list is filled in when the
  // backend answers, so the view is interactive straight away.
  container.innerHTML = `
    <div class="card elevated">
      <div class="card-title">Optimization Tools</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">Flush system caches and reset the DNS resolver.</p>
      <div style="display:flex;gap:10px;">
        <button class="btn btn--tonal" id="btn-flush-dns">Flush DNS Resolver Cache</button>
        <button class="btn btn--tonal" id="btn-clear-net">Clear Network Caches</button>
      </div>
      <div id="net-result" style="margin-top:10px; font-size:12px; font-family:var(--font-mono); color:var(--color-on-surface-variant); min-height:20px;"></div>
    </div>

    <div class="card elevated" style="margin-top:16px;">
      <div class="card-title">DNS Manager</div>
      <p style="font-size:13px;color:var(--color-on-surface-variant);margin:0 0 16px 0;">Secure DNS providers with latency/ping testing. Set preferred system DNS (requires Administrator).</p>
      <div style="border:1px solid var(--color-outline); border-radius:var(--radius-lg); overflow:hidden; background:var(--color-surface-elev);">
        <div style="overflow-x:auto;">
        <table class="table table--dns" style="margin:0;">
          <thead>
            <tr>
              <th style="width:19%">Provider</th>
              <th style="width:13%">Primary</th>
              <th style="width:13%">Secondary</th>
              <th style="width:27%">Description</th>
              <th style="width:9%">Latency</th>
              <th style="width:9%">Test</th>
              <th style="width:10%">Set DNS</th>
            </tr>
          </thead>
          <tbody id="dns-body">
            <tr><td colspan="7"><div class="gathering-label">Gathering information…</div></td></tr>
          </tbody>
        </table>
        </div>
      </div>
      <div id="dns-result" style="margin-top:10px; font-size:12px; font-family:var(--font-mono); color:var(--color-on-surface-variant); min-height:20px;"></div>
    </div>
  `;

  const dnsBody = container.querySelector("#dns-body");

  const paintProviders = () => {
    if (!dnsBody) return;
    if (!providers.length) {
      dnsBody.innerHTML = `<tr><td colspan="7"><div class="gathering-label">No DNS providers available.</div></td></tr>`;
      return;
    }
    dnsBody.innerHTML = providers
      .map(
        (p) => `
        <tr>
          <td style="font-weight:600;font-family:var(--font-mono);">${escapeHtml(p.name)}</td>
          <td class="dns-ip">${escapeHtml(p.primary)}</td>
          <td class="dns-ip">${escapeHtml(p.secondary)}</td>
          <td style="color:var(--color-on-surface-variant);font-size:13px;">${escapeHtml(p.description)}</td>
          <td id="lat-${p.id}" style="font-family:var(--font-mono);color:var(--color-on-surface-variant);">—</td>
          <td><button class="btn btn--ghost" data-ping="${p.id}" style="padding:4px 10px;font-size:12px;">Ping</button></td>
          <td><button class="btn btn--primary" data-set="${p.id}" style="padding:4px 10px;font-size:12px;">Set</button></td>
        </tr>`
      )
      .join("");
  };

  // Block: The provider list is fetched in the background; the table is
  // repainted when it arrives.
  void invoke("list_dns_providers")
    .then((list: any) => {
      providers = Array.isArray(list) ? list : [];
      state.providers = providers;
      paintProviders();
    })
    .catch((e) => {
      console.error("dns providers failed", e);
      if (dnsBody) {
        dnsBody.innerHTML = `<tr><td colspan="7"><div class="gathering-label">Could not load DNS providers.</div></td></tr>`;
      }
    });

  const setResult = (text: string, kind: "ok" | "err" | "info" = "info") => {
    const el = container.querySelector("#dns-result");
    if (el) { el.textContent = text; el.className = kind === "ok" ? "log-line ok" : (kind === "err" ? "log-line err" : "log-line info"); }
  };
  const setNetResult = (text: string, kind: "ok" | "err" | "info" = "info") => {
    const el = container.querySelector("#net-result");
    if (el) { el.textContent = text; el.className = kind === "ok" ? "log-line ok" : (kind === "err" ? "log-line err" : "log-line info"); }
  };

  container.querySelector("#btn-flush-dns")?.addEventListener("click", async () => {
    setNetResult("Flushing DNS resolver cache…", "info");
    try {
      const res: any = await invoke("flush_dns_resolver_cache");
      if (res.success) {
        setNetResult(res.output || "DNS cache flushed.", "ok");
      } else {
        setNetResult(describeFailure("DNS cache flush", res.output), "err");
      }
    } catch (e: any) { setNetResult(describeFailure("DNS cache flush", String(e)), "err"); }
  });

  container.querySelector("#btn-clear-net")?.addEventListener("click", async () => {
    setNetResult("Clearing network caches (DNS, NetBIOS, ARP)…", "info");
    try {
      const res: any = await invoke("clear_network_caches");
      const summary = (res.steps || []).join(" · ");
      if (res.success) {
        setNetResult(summary || "Network caches cleared.", "ok");
      } else {
        setNetResult(
          res.needs_elevation
            ? `${summary} — restart Neow Cleaner as Administrator to clear the remaining caches.`
            : summary || "The network caches could not be cleared.",
          "err"
        );
      }
    } catch (e: any) { setNetResult(describeFailure("Cache clearing", String(e)), "err"); }
  });

  // Block: Delegated listeners — the provider rows are painted after the
  // backend answers, so the handlers live on the container, not on the rows.
  container.addEventListener("click", async (ev) => {
    const target = (ev.target as HTMLElement)?.closest("button");
    if (!target) return;

    const pingId = (target as HTMLElement).dataset.ping;
    if (pingId) {
      ev.preventDefault();
      const p = providers.find((x) => x.id === pingId);
      if (!p) return;
      const latEl = container.querySelector(`#lat-${pingId}`);
      const btn = target as HTMLButtonElement;
      btn.textContent = "…";
      try {
        const res: any = await invoke("ping_host", { host: p.primary });
        const ms = res.latency_ms != null ? `${res.latency_ms} ms` : "failed";
        if (latEl) latEl.textContent = ms;
        if (latEl) latEl.className = res.ok ? "log-line ok font-mono" : "log-line err font-mono";
      } catch (e: any) {
        if (latEl) {
          latEl.textContent = "err";
          latEl.className = "log-line err font-mono";
        }
      } finally {
        btn.textContent = "Ping";
      }
      return;
    }

    const setId = (target as HTMLElement).dataset.set;
    if (setId) {
      ev.preventDefault();
      const btn = target as HTMLButtonElement;
      btn.textContent = "Setting…";
      try {
        // Block: Tauri converts the argument names of a command to
        // camelCase, so the key is `providerId` and not `provider_id`.
        const res: any = await invoke("set_system_dns", { providerId: setId });
        setResult(
          res.success ? (res.output || "DNS updated.") : describeFailure("Set DNS", res.output),
          res.success ? "ok" : "err"
        );
      } catch (e: any) {
        setResult(`Set DNS failed: ${e}`, "err");
      } finally {
        btn.textContent = "Set";
      }
    }
  });
}

function escapeHtml(s: any): string {
  if (s == null) return "";
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[c] || c);
}

/**
 * Turn a failed operation into a message the user can act on.
 *
 * Several Windows maintenance commands refuse to run without an elevated
 * token. That is not a bug in the application, so the message says what is
 * needed instead of repeating the raw error text.
 */
function describeFailure(action: string, detail: string): string {
  const text = String(detail || "").toLowerCase();
  if (text.includes("requires elevation") || text.includes("access is denied")) {
    return `${action} needs Administrator rights — use “Run as Administrator” in Settings to retry.`;
  }
  return `${action} failed: ${detail}`;
}
