//! Block: Network Cleaner — DNS flush, ping, and system DNS management
//!
//! Implemented natively on top of the Windows tools that ship with the
//! operating system, so no interpreter and no helper process are required:
//!
//!   * `ipconfig /flushdns` — flushes the DNS resolver cache.
//!   * `ping` — one latency probe per provider.
//!   * `Set-DnsClientServerAddress` — writes the system DNS servers. The
//!     PowerShell cmdlet is used instead of `netsh interface ip set dns`,
//!     because the name of an interface often contains a space and `netsh`
//!     cannot be given such a name through the Windows argument escaping.
//!
//! The secure DNS provider list is defined here, which keeps the catalogue
//! in one place instead of splitting it across a script and the backend.

use crate::backend::util::hidden_command;
use serde::Serialize;
use std::process::Stdio;

// ---------------------------------------------------------------------------
// Data transfer objects
// ---------------------------------------------------------------------------

/// Secure DNS provider offered in the DNS Manager.
#[derive(Serialize, Clone, Debug)]
pub struct DnsProvider {
    pub id: String,
    pub name: String,
    pub primary: String,
    pub secondary: String,
    pub description: String,
    pub latency_ms: Option<u32>,
}

/// Result of flushing the DNS resolver cache.
#[derive(Serialize, Debug)]
pub struct FlushDnsResult {
    pub success: bool,
    pub output: String,
}

/// Result of a single ping latency test.
#[derive(Serialize, Debug)]
pub struct PingResult {
    pub host: String,
    pub latency_ms: Option<u32>,
    pub ok: bool,
}

/// Result of setting the system DNS.
#[derive(Serialize, Debug)]
pub struct SetDnsResult {
    pub success: bool,
    pub provider: String,
    pub output: String,
}

// ---------------------------------------------------------------------------
// Provider catalogue
// ---------------------------------------------------------------------------

/// The canonical secure DNS providers.
///
/// The catalogue covers the plain public resolvers, the malware and phishing
/// filters built on top of them, the family filters and the ad-blocking
/// resolvers — so the user can pick the behaviour they actually want instead
/// of four generic entries.
///
/// Both addresses of a pair are IPv4: `netsh interface ip set dns` writes
/// them to the IPv4 resolver of the adapter, and an IPv6 secondary would be
/// rejected by that command.
const PROVIDERS: &[(&str, &str, &str, &str, &str)] = &[
    // --- Cloudflare family ------------------------------------------------
    (
        "cloudflare",
        "Cloudflare",
        "1.1.1.1",
        "1.0.0.1",
        "Privacy-first resolver with DNS-over-HTTPS; fast global anycast.",
    ),
    (
        "cloudflare_security",
        "Cloudflare Security",
        "1.1.1.2",
        "1.0.0.2",
        "Cloudflare resolver with malware and phishing blocking.",
    ),
    (
        "cloudflare_family",
        "Cloudflare Family",
        "1.1.1.3",
        "1.0.0.3",
        "Cloudflare resolver that blocks malware and adult content.",
    ),
    // --- AdGuard ------------------------------------------------------------
    (
        "adguard",
        "AdGuard DNS",
        "94.140.14.14",
        "94.140.15.15",
        "Blocks ads and trackers; the general-purpose AdGuard servers.",
    ),
    (
        "adguard_family",
        "AdGuard Family",
        "94.140.14.15",
        "94.140.15.16",
        "AdGuard servers with adult content blocked as well.",
    ),
    (
        "adguard_nonfiltered",
        "AdGuard Unfiltered",
        "94.140.14.140",
        "94.140.14.141",
        "AdGuard servers without any filtering — fastest AdGuard option.",
    ),
    // --- Google -------------------------------------------------------------
    (
        "google",
        "Google Public DNS",
        "8.8.8.8",
        "8.8.4.4",
        "Large anycast DNS service operated by Google; strong uptime.",
    ),
    // --- Quad9 --------------------------------------------------------------
    (
        "quad9",
        "Quad9",
        "9.9.9.9",
        "149.112.112.112",
        "Security-focused DNS with malware and phishing blocking.",
    ),
    (
        "quad9_unfiltered",
        "Quad9 Unfiltered",
        "9.9.9.10",
        "9.9.9.11",
        "Still DNSSEC-validated and malware-blocked, without content filtering.",
    ),
    // --- OpenDNS ------------------------------------------------------------
    (
        "opendns",
        "OpenDNS",
        "208.67.222.222",
        "208.67.220.220",
        "Cisco OpenDNS with optional content filtering.",
    ),
    (
        "opendns_family",
        "OpenDNS FamilyShield",
        "208.67.222.123",
        "208.67.220.123",
        "OpenDNS with adult content blocked.",
    ),
    (
        "opendns_malware",
        "OpenDNS Malware Blocking",
        "208.67.222.136",
        "208.67.220.136",
        "OpenDNS variant that blocks malware and phishing.",
    ),
    // --- CleanBrowsing ------------------------------------------------------
    (
        "cleanbrowsing",
        "CleanBrowsing Security",
        "185.228.168.9",
        "185.228.169.9",
        "CleanBrowsing security filter — malware and phishing domains blocked.",
    ),
    (
        "cleanbrowsing_family",
        "CleanBrowsing Family",
        "185.228.168.168",
        "185.228.169.168",
        "CleanBrowsing family filter — malware and adult content blocked.",
    ),
    // --- Other filters ------------------------------------------------------
    (
        "comodo",
        "Comodo Secure DNS",
        "8.26.56.26",
        "8.20.247.20",
        "Comodo resolver with malware and phishing blocking.",
    ),
    (
        "nextdns",
        "NextDNS",
        "45.90.28.0",
        "45.90.30.0",
        "NextDNS default profile — blocks trackers, ads and malware.",
    ),
    (
        "dns_watch",
        "DNS.WATCH",
        "84.200.69.80",
        "84.200.70.40",
        "Unfiltered German resolver with DNSSEC validation.",
    ),
    (
        "yandex",
        "Yandex DNS",
        "77.88.8.8",
        "77.88.8.1",
        "Yandex resolver with an adult-content filter option.",
    ),
    (
        "level3",
        "Level3 DNS",
        "4.2.2.1",
        "4.2.2.2",
        "CenturyLink / Level3 resolver — a plain, fast anycast resolver.",
    ),
    (
        "neustar",
        "Neustar UltraRecursive",
        "156.154.70.1",
        "156.154.71.1",
        "Neustar resolver with DNSSEC validation and threat blocking.",
    ),
];

/// Return the catalogue of secure DNS providers.
pub fn list_dns_providers() -> Result<Vec<DnsProvider>, String> {
    Ok(PROVIDERS
        .iter()
        .map(|(id, name, primary, secondary, description)| DnsProvider {
            id: id.to_string(),
            name: name.to_string(),
            primary: primary.to_string(),
            secondary: secondary.to_string(),
            description: description.to_string(),
            latency_ms: None,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Network caches
// ---------------------------------------------------------------------------

/// Result of clearing the network caches.
#[derive(Serialize, Clone, Debug)]
pub struct ClearCachesResult {
    /// `true` when every step succeeded.
    pub success: bool,
    /// One line per step, describing what happened.
    pub steps: Vec<String>,
    /// Set when the operation needs an elevated token.
    pub needs_elevation: bool,
}

/// Flush the DNS resolver cache (`ipconfig /flushdns`).
pub fn flush_dns_resolver_cache() -> Result<FlushDnsResult, String> {
    let output = hidden_command(&crate::backend::util::system32_tool("ipconfig"))
        .arg("/flushdns")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("ipconfig failed: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let success = output.status.success();

    let text = if !stdout.trim().is_empty() {
        stdout.trim().to_string()
    } else if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else if success {
        "DNS resolver cache flushed".to_string()
    } else {
        "flush failed".to_string()
    };

    Ok(FlushDnsResult {
        success,
        output: text,
    })
}

/// Clear the Windows network caches.
///
/// Three stores are addressed:
///   * the DNS resolver cache — `ipconfig /flushdns`
///   * the NetBIOS name cache — `nbtstat -p`
///   * the ARP table — `arp -d *`
///
/// The last two need an elevated token, so the result reports that
/// explicitly instead of pretending the caches were cleared.
pub fn clear_network_caches() -> Result<ClearCachesResult, String> {
    let mut steps: Vec<String> = Vec::new();
    let mut needs_elevation = false;
    let mut all_ok = true;

    // Block: DNS resolver cache.
    match run_cache_tool("ipconfig", &["/flushdns"], "DNS resolver cache") {
        CacheOutcome::Done(line) => steps.push(line),
        CacheOutcome::NeedsElevation => {
            needs_elevation = true;
            all_ok = false;
            steps.push("DNS resolver cache — requires Administrator rights".to_string());
        }
        CacheOutcome::Failed(message) => {
            all_ok = false;
            steps.push(format!("DNS resolver cache — {message}"));
        }
    }

    // Block: NetBIOS name cache. `nbtstat -R` purges and reloads the remote
    // name table; `-p` is not a valid switch and makes nbtstat print its
    // whole help text.
    match run_cache_tool("nbtstat", &["-R"], "NetBIOS name cache") {
        CacheOutcome::Done(line) => steps.push(line),
        CacheOutcome::NeedsElevation => {
            needs_elevation = true;
            all_ok = false;
            steps.push("NetBIOS name cache — requires Administrator rights".to_string());
        }
        CacheOutcome::Failed(message) => {
            all_ok = false;
            steps.push(format!("NetBIOS name cache — {message}"));
        }
    }

    // Block: ARP table.
    match run_cache_tool("arp", &["-d", "*"], "ARP table") {
        CacheOutcome::Done(line) => steps.push(line),
        CacheOutcome::NeedsElevation => {
            needs_elevation = true;
            all_ok = false;
            steps.push("ARP table — requires Administrator rights".to_string());
        }
        CacheOutcome::Failed(message) => {
            all_ok = false;
            steps.push(format!("ARP table — {message}"));
        }
    }

    Ok(ClearCachesResult {
        success: all_ok,
        steps,
        needs_elevation,
    })
}

/// Outcome of a single cache-clearing command.
enum CacheOutcome {
    Done(String),
    NeedsElevation,
    Failed(String),
}

/// Run one cache-clearing tool and classify the result.
fn run_cache_tool(tool: &str, args: &[&str], label: &str) -> CacheOutcome {
    let output = match hidden_command(&crate::backend::util::system32_tool(tool))
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(o) => o,
        Err(e) => return CacheOutcome::Failed(format!("{tool} could not be started ({e})")),
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout} {stderr}").to_ascii_lowercase();

    if output.status.success() {
        return CacheOutcome::Done(format!("{label} — cleared"));
    }
    if combined.contains("requires elevation")
        || combined.contains("access is denied")
        || combined.contains("requested operation requires elevation")
    {
        return CacheOutcome::NeedsElevation;
    }

    let detail = if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else if !stdout.trim().is_empty() {
        stdout.trim().to_string()
    } else {
        "the command reported no detail".to_string()
    };
    // Block: Windows tools sometimes print a whole screen of help text — only
    // the first meaningful line is of interest in the interface.
    let first_line = detail
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("the command reported no detail");
    let mut summary = first_line.to_string();
    if summary.chars().count() > 120 {
        summary = format!("{}…", summary.chars().take(117).collect::<String>());
    }
    CacheOutcome::Failed(summary)
}

// ---------------------------------------------------------------------------
// Latency probe
// ---------------------------------------------------------------------------

/// Ping a host and report the round-trip time in milliseconds.
pub fn ping_host(host: &str) -> Result<PingResult, String> {
    let output = hidden_command(&crate::backend::util::system32_tool("ping"))
        .args(["-n", "4", "-w", "3000", host])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("ping failed: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let ok = output.status.success();
    let latency_ms = parse_latency(&stdout);

    Ok(PingResult {
        host: host.to_string(),
        latency_ms,
        ok,
    })
}

/// Extract the average round-trip time from the `ping` output.
///
/// Windows prints `Minimum = 12ms, Maximum = 45ms, Average = 23ms`; the
/// per-packet `time=12ms` form is used as a fallback.
fn parse_latency(output: &str) -> Option<u32> {
    let lower = output.to_ascii_lowercase();

    if let Some(index) = lower.find("average") {
        let tail = &lower[index + "average".len()..];
        let digits: String = tail
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(value) = digits.parse::<u32>() {
            return Some(value);
        }
    }

    // Fall back to the first "time=12ms" packet.
    let mut search = lower.as_str();
    while let Some(index) = search.find("time") {
        let tail = &search[index + 4..];
        let digits: String = tail
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(value) = digits.parse::<u32>() {
            return Some(value);
        }
        search = &search[index + 4..];
    }

    None
}

// ---------------------------------------------------------------------------
// System DNS configuration
// ---------------------------------------------------------------------------

/// Set the system DNS to a provider (requires administrator rights).
pub fn set_system_dns(provider_id: &str) -> Result<SetDnsResult, String> {
    let Some((_, name, primary, secondary, _)) = PROVIDERS.iter().find(|(id, ..)| *id == provider_id)
    else {
        return Ok(SetDnsResult {
            success: false,
            provider: provider_id.to_string(),
            output: format!("unknown provider: {provider_id}"),
        });
    };

    let interfaces = network_interfaces();
    if interfaces.is_empty() {
        return Ok(SetDnsResult {
            success: false,
            provider: provider_id.to_string(),
            output: "no network interfaces discovered".to_string(),
        });
    }

    // Block: Changing the resolver of an adapter is a machine-wide change —
    // it needs an Administrator token.
    if !crate::backend::privilege::is_admin() {
        return Ok(SetDnsResult {
            success: false,
            provider: provider_id.to_string(),
            output: "changing the DNS servers needs Administrator rights — restart \
                     Neow Cleaner as administrator and try again"
                .to_string(),
        });
    }

    let mut ok = true;
    let mut messages: Vec<String> = Vec::new();

    for interface in &interfaces {
        if let Err(reason) = set_interface_resolvers(interface, primary, secondary) {
            ok = false;
            messages.push(format!("{interface}: could not set the resolver ({reason})"));
        }
    }

    let output = if messages.is_empty() {
        format!(
            "DNS set to {name} ({primary}, {secondary}) on {} interface(s)",
            interfaces.len()
        )
    } else {
        messages.join("; ")
    };

    Ok(SetDnsResult {
        success: ok,
        provider: provider_id.to_string(),
        output,
    })
}

/// Names of the IPv4-capable network interfaces.
fn network_interfaces() -> Vec<String> {
    let Ok(output) = hidden_command(&crate::backend::util::system32_tool("netsh"))
        .args(["interface", "show", "interface"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    else {
        return Vec::new();
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let mut interfaces = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        // Rows look like:  Admin  State    Type        Interface Name
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && (parts[0] == "Enabled" || parts[0] == "Disabled") {
            let name = parts[3..].join(" ");
            if !name.is_empty() && !name.eq_ignore_ascii_case("interface name") {
                interfaces.push(name);
            }
        }
    }

    interfaces
}

/// Set the resolvers of one network interface.
///
/// The work is done by `Set-DnsClientServerAddress` instead of `netsh`,
/// because the name of an interface often contains a space ("Radmin VPN",
/// "Local Area Connection") and `netsh` only accepts such a name when it is
/// quoted. Windows escapes the quotes of a command argument, so the name
/// never reaches `netsh` intact — it answers "Element not found". The
/// PowerShell cmdlet takes the name as a value and has no such problem.
///
/// The name is put in single quotes, which is how PowerShell quotes a
/// literal string.
fn set_interface_resolvers(
    interface: &str,
    primary: &str,
    secondary: &str,
) -> Result<(), String> {
    let script = format!(
        "try {{ Set-DnsClientServerAddress -InterfaceAlias '{interface}' \
         -ServerAddresses @('{primary}','{secondary}') -ErrorAction Stop }} \
         catch {{ Write-Output $_.Exception.Message; exit 1 }}"
    );

    let output = hidden_command(&crate::backend::util::powershell_exe())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .output();

    match output {
        Ok(result) => {
            if result.status.success() {
                Ok(())
            } else {
                let text = String::from_utf8_lossy(&result.stdout);
                let text = text.trim();
                if text.is_empty() {
                    Err("the DNS servers could not be written".to_string())
                } else {
                    Err(text.lines().next().unwrap_or(text).trim().to_string())
                }
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_are_reported() {
        let providers = list_dns_providers().expect("providers");
        assert!(providers.len() >= 4);
        for provider in &providers {
            assert!(!provider.id.is_empty());
            assert!(!provider.primary.is_empty());
        }
    }

    #[test]
    fn latency_is_parsed_from_the_ping_summary() {
        let output = "\r\nPing statistics for 1.1.1.1:\r\n    Minimum = 12ms, Maximum = 45ms, Average = 23ms\r\n";
        assert_eq!(parse_latency(output), Some(23));
    }

    #[test]
    fn latency_falls_back_to_the_packet_time() {
        let output = "Reply from 8.8.8.8: bytes=32 time=17ms TTL=117";
        assert_eq!(parse_latency(output), Some(17));
    }

    #[test]
    fn unknown_latency_is_reported_as_none() {
        assert_eq!(parse_latency("Request timed out."), None);
    }

    #[test]
    fn unknown_provider_is_rejected() {
        let result = set_system_dns("not-a-provider").expect("result");
        assert!(!result.success);
    }
}
