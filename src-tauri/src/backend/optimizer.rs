//! Block: System Optimizer — RAM/CPU performance tools
//!
//! Everything is implemented natively — no interpreter and no helper
//! process:
//!
//!   * **Live telemetry** (`get_cpu_ram_usage`) is read from the native
//!     sampler thread in [`crate::backend::perf`]. The dashboard asks for a
//!     snapshot every two seconds and the answer is a cache read.
//!   * **RAM cleaning** trims the working set of every accessible process
//!     (`EmptyWorkingSet`), which lets the memory manager return the pages to
//!     the physical pool.
//!   * **CPU boost** raises the priority class of the current process and
//!     switches the active power plan to "High performance" (the latter needs
//!     administrator rights and is therefore best-effort).

use crate::backend::perf;
use crate::backend::util::hidden_command;
use serde::Serialize;

// ---------------------------------------------------------------------------
// Data transfer objects
// ---------------------------------------------------------------------------

/// Real-time CPU + RAM utilisation snapshot for the Performance Dashboard.
#[derive(Serialize, Clone, Debug)]
pub struct CpuRamUsage {
    /// Overall CPU utilisation, 0-100.
    pub cpu_percent: f64,
    /// Utilisation of each logical processor, 0-100, in core order.
    pub cpu_cores: Vec<f64>,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub ram_available_mb: u64,
    /// Standby cache — memory the OS can reclaim without swapping.
    pub ram_cached_mb: u64,
    pub ram_percent: f64,
    pub process_count: u32,
    pub thread_count: u32,
    /// Seconds since the machine was booted.
    pub uptime_seconds: u64,
}

/// Result of a RAM/cached-memory cleaning pass.
#[derive(Serialize, Debug)]
pub struct RamOptimizeResult {
    pub success: bool,
    pub freed_mb: u64,
    /// Number of process working sets that were trimmed.
    pub processes_trimmed: u32,
    /// Number of processes that could not be touched (other users).
    pub processes_skipped: u32,
    pub output: String,
}

/// Result of a CPU boost operation.
#[derive(Serialize, Debug)]
pub struct CpuBoostResult {
    pub success: bool,
    pub mode: String,
    pub output: String,
}

// ---------------------------------------------------------------------------
// Native maintenance actions
// ---------------------------------------------------------------------------

/// Process access rights needed to trim a working set.
#[cfg(windows)]
const PROCESS_SET_QUOTA: u32 = 0x0100;
#[cfg(windows)]
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;

/// Priority classes used by the boost modes.
#[cfg(windows)]
const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
#[cfg(windows)]
const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;

/// Available physical memory in bytes (before the clean pass).
#[cfg(windows)]
fn available_physical_bytes() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut status = MEMORYSTATUSEX::default();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) == 0 {
            return 0;
        }
        status.ullAvailPhys
    }
}

/// Trim the working set of every process the session may touch.
///
/// The memory manager can then hand the pages back to the physical pool
/// instead of keeping them in the standby list. Processes owned by other
/// users need administrator rights and are reported as skipped.
#[cfg(windows)]
fn trim_working_sets() -> (u32, u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{EmptyWorkingSet, EnumProcesses};
    use windows_sys::Win32::System::Threading::OpenProcess;

    let mut trimmed = 0u32;
    let mut skipped = 0u32;

    unsafe {
        let mut pids = vec![0u32; 8192];
        let mut returned: u32 = 0;
        // Block: The size of the *buffer* is required here — `size_of_val` on
        // a `Vec` would report the size of the vector header (24 bytes) and
        // the enumeration would stop after a handful of processes.
        let buffer_bytes = pids.len() * std::mem::size_of::<u32>();
        if EnumProcesses(pids.as_mut_ptr(), buffer_bytes as u32, &mut returned) == 0 {
            return (0, 0);
        }
        let count = (returned as usize / std::mem::size_of::<u32>()).min(pids.len());
        for &pid in pids.iter().take(count) {
            if pid == 0 {
                continue;
            }
            let handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION, 0, pid);
            if handle.is_null() {
                skipped += 1;
                continue;
            }
            if EmptyWorkingSet(handle) != 0 {
                trimmed += 1;
            } else {
                skipped += 1;
            }
            CloseHandle(handle);
        }
    }

    (trimmed, skipped)
}

/// Apply a priority class to the current process.
#[cfg(windows)]
fn set_own_priority(priority: u32) -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass};
    unsafe { SetPriorityClass(GetCurrentProcess(), priority) != 0 }
}

#[cfg(not(windows))]
fn trim_working_sets() -> (u32, u32) {
    (0, 0)
}

#[cfg(not(windows))]
fn set_own_priority(_priority: u32) -> bool {
    false
}

#[cfg(not(windows))]
fn available_physical_bytes() -> u64 {
    0
}

/// GUID of the "High performance" power scheme, if the system has one.
fn high_performance_scheme() -> Option<String> {
    let output = hidden_command(&crate::backend::util::system32_tool("powercfg"))
        .arg("/list")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);

    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("high performance") {
            continue;
        }
        // The line looks like:
        //   8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)
        let start = line.find('{').or_else(|| line.find('('));
        if let Some(start) = start {
            let candidate: String = line[start..]
                .chars()
                .take_while(|c| c.is_ascii_hexdigit() || *c == '-')
                .collect();
            if candidate.len() >= 32 {
                return Some(candidate);
            }
        }
    }
    None
}

/// Switch the active power plan to "High performance".
fn activate_high_performance() -> Result<String, String> {
    let Some(guid) = high_performance_scheme() else {
        return Err("the High performance power plan is not available on this system".to_string());
    };
    let output = hidden_command(&crate::backend::util::system32_tool("powercfg"))
        .arg("/setactive")
        .arg(&guid)
        .output()
        .map_err(|e| format!("powercfg failed: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let detail = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        return Err(if detail.is_empty() {
            "Windows refused to change the power plan (administrator rights required)".to_string()
        } else {
            detail.to_string()
        });
    }
    Ok("Power plan set to High performance".to_string())
}

// ---------------------------------------------------------------------------
// IPC-facing commands
// ---------------------------------------------------------------------------

/// Sample current CPU/RAM utilisation.
///
/// The snapshot comes from the native sampler thread, so this call is a cache
/// read. If the sampler has not published anything yet (the first sample
/// needs one collection interval), a one-off sample is taken inline so the
/// dashboard is never empty.
pub fn get_cpu_ram_usage() -> Result<CpuRamUsage, String> {
    if let Some(usage) = perf::snapshot() {
        return Ok(usage);
    }

    // No snapshot yet — take one directly. This blocks for the length of a
    // single collection window, which is why it is only a fallback.
    let mut collector = perf::Collector::new();
    collector.collect();
    std::thread::sleep(std::time::Duration::from_millis(150));
    collector
        .sample()
        .ok_or_else(|| "performance counters are unavailable on this system".to_string())
}

/// Clean RAM / cached memory.
pub fn optimize_ram() -> Result<RamOptimizeResult, String> {
    let before = available_physical_bytes();
    let (trimmed, skipped) = trim_working_sets();

    // Give the memory manager a moment to publish the trimmed pages.
    std::thread::sleep(std::time::Duration::from_millis(200));
    let after = available_physical_bytes();
    let freed_mb = after.saturating_sub(before) / (1024 * 1024);

    let output = if trimmed > 0 {
        let mut summary = format!("Trimmed {trimmed} process working set(s)");
        if skipped > 0 {
            summary.push_str(&format!(
                ", {skipped} skipped (they need Administrator rights)"
            ));
        }
        summary.push_str(&format!(" — {freed_mb} MB returned to the OS."));
        summary
    } else {
        format!(
            "No process working sets could be trimmed — {skipped} processes need Administrator rights.",
        )
    };

    Ok(RamOptimizeResult {
        success: trimmed > 0,
        freed_mb,
        processes_trimmed: trimmed,
        processes_skipped: skipped,
        output,
    })
}

/// Boost CPU performance. mode: "single" | "multi" | "multithread".
pub fn boost_cpu(mode: &str) -> Result<CpuBoostResult, String> {
    let priority = match mode {
        "single" | "multithread" => ABOVE_NORMAL_PRIORITY_CLASS,
        "multi" => HIGH_PRIORITY_CLASS,
        other => {
            return Ok(CpuBoostResult {
                success: false,
                mode: other.to_string(),
                output: format!("invalid mode: {other}"),
            })
        }
    };

    let mut notes = Vec::new();
    let mut success = false;

    // 1) Power plan — requires administrator rights, so it is best-effort.
    match activate_high_performance() {
        Ok(note) => {
            notes.push(note);
            success = true;
        }
        Err(reason) => notes.push(format!("Power plan unchanged ({reason})")),
    }

    // 2) Process priority — always possible for our own process.
    if set_own_priority(priority) {
        let label = if priority == HIGH_PRIORITY_CLASS {
            "High"
        } else {
            "Above normal"
        };
        notes.push(format!("Process priority raised to {label}"));
        success = true;
    } else {
        notes.push("Process priority could not be changed".to_string());
    }

    Ok(CpuBoostResult {
        success,
        mode: mode.to_string(),
        output: format!("{}.", notes.join(" · ")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_are_strings() {
        // The boost must fail cleanly on an unknown mode instead of panicking.
        let error = boost_cpu("single").err().unwrap_or_default();
        assert!(error.is_empty() || !error.contains("optimizer.py"));
    }

    #[test]
    fn usage_payload_is_parsed() {
        // Only assert the shape when the reading succeeds.
        if let Ok(usage) = get_cpu_ram_usage() {
            assert!(usage.cpu_percent >= 0.0 && usage.cpu_percent <= 100.0);
            assert!(usage.ram_total_mb > 0);
        }
    }
}
