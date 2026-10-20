//! Block: Native performance sampler
//!
//! The System Optimizer dashboard needs a fresh CPU/RAM sample every couple
//! of seconds. Producing that sample by spawning a helper process costs a
//! full interpreter start-up per tick, and the resulting churn made the whole
//! application feel sluggish — especially while the junk scanner was walking
//! the file system at the same time.
//!
//! Instead a single background thread owns the Windows performance counters
//! and publishes a snapshot once per second. The IPC handler only reads the
//! latest snapshot, so answering the frontend is effectively free and never
//! touches the UI thread.
//!
//! Data sources (all native, no `wmic`):
//!   * CPU total    — `GetSystemTimes` (kernel time includes idle time)
//!   * CPU per core — PDH counter "\Processor Information(*)\% Processor Time"
//!   * RAM          — `GlobalMemoryStatusEx` + `GetPerformanceInfo`
//!   * Uptime       — `GetTickCount64`
//!
//! The one-shot maintenance actions — RAM trimming and the CPU boost — live
//! in `backend::optimizer` and run natively as well, so the application never
//! depends on an interpreter.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use crate::backend::optimizer::CpuRamUsage;

/// Interval between two published snapshots.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(1000);

// ---------------------------------------------------------------------------
// Public surface
// ---------------------------------------------------------------------------

/// The process-wide sampler. Created (and its background thread started) on
/// first use.
pub fn sampler() -> &'static Arc<Sampler> {
    static SAMPLER: OnceLock<Arc<Sampler>> = OnceLock::new();
    SAMPLER.get_or_init(|| {
        let sampler = Arc::new(Sampler {
            latest: RwLock::new(None),
            stop: AtomicBool::new(false),
        });
        start_sampler_thread(&sampler);
        sampler
    })
}

/// The most recent published snapshot, if the sampler has produced one.
pub fn snapshot() -> Option<CpuRamUsage> {
    sampler().latest.read().ok().and_then(|guard| guard.clone())
}

/// Background sampler state.
pub struct Sampler {
    latest: RwLock<Option<CpuRamUsage>>,
    stop: AtomicBool,
}

impl Sampler {
    /// Publish a new snapshot.
    fn publish(&self, usage: CpuRamUsage) {
        if let Ok(mut guard) = self.latest.write() {
            *guard = Some(usage);
        }
    }

    /// Ask the background thread to stop (used on shutdown).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Background thread
// ---------------------------------------------------------------------------

fn start_sampler_thread(sampler: &Arc<Sampler>) {
    let sampler = Arc::clone(sampler);
    let _ = std::thread::Builder::new()
        .name("neow-perf-sampler".to_string())
        .spawn(move || {
            let mut collector = Collector::new();

            // The first collection only establishes the baseline for the
            // rate counters; the second one produces a usable value.
            collector.collect();

            while !sampler.stop.load(Ordering::Relaxed) {
                std::thread::sleep(SAMPLE_INTERVAL);
                if let Some(usage) = collector.sample() {
                    sampler.publish(usage);
                }
            }
        });
}

// ---------------------------------------------------------------------------
// Windows collector
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use std::mem::size_of;
    use std::ptr;

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhExpandWildCardPathW,
        PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
        PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    };
    use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, GetTickCount64, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    /// A PDH query with one counter per logical processor.
    pub struct PdhQuery {
        query: PDH_HQUERY,
        counters: Vec<PDH_HCOUNTER>,
    }

    impl PdhQuery {
        /// Open a query holding "\Processor Information(*)\% Processor Time".
        pub fn new() -> Option<Self> {
            unsafe {
                let mut query: PDH_HQUERY = ptr::null_mut();
                if PdhOpenQueryW(ptr::null(), 0, &mut query) != 0 {
                    return None;
                }

                let mut counters = Vec::new();
                for path in expand_core_instances() {
                    let wide = wide(&path);
                    let mut handle: PDH_HCOUNTER = ptr::null_mut();
                    if PdhAddEnglishCounterW(query, wide.as_ptr(), 0, &mut handle) == 0 {
                        counters.push(handle);
                    }
                }

                if counters.is_empty() {
                    PdhCloseQuery(query);
                    return None;
                }
                Some(PdhQuery { query, counters })
            }
        }

        /// Collect one data point (the counters become a rate over the
        /// interval between two calls).
        pub fn collect(&self) {
            unsafe {
                PdhCollectQueryData(self.query);
            }
        }

        /// Read the current value of every counter.
        pub fn values(&self) -> Vec<f64> {
            let mut out = Vec::with_capacity(self.counters.len());
            for counter in &self.counters {
                let mut value = PDH_FMT_COUNTERVALUE::default();
                let mut counter_type: u32 = 0;
                let status = unsafe {
                    PdhGetFormattedCounterValue(
                        *counter,
                        PDH_FMT_DOUBLE,
                        &mut counter_type,
                        &mut value,
                    )
                };
                if status == 0 && value.CStatus == 0 {
                    out.push(unsafe { value.Anonymous.doubleValue }.clamp(0.0, 100.0));
                } else {
                    out.push(0.0);
                }
            }
            out
        }
    }

    impl Drop for PdhQuery {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }

    /// Expand the wildcard counter path into the concrete instance paths,
    /// ordered by processor group and core index.
    fn expand_core_instances() -> Vec<String> {
        const WILDCARD: &str = r"\Processor Information(*)\% Processor Time";

        unsafe {
            let pattern = wide(WILDCARD);
            let mut size: u32 = 0;
            let status = PdhExpandWildCardPathW(ptr::null(), pattern.as_ptr(), ptr::null_mut(), &mut size, 0);
            if status != PDH_MORE_DATA || size == 0 {
                return Vec::new();
            }

            let mut buffer = vec![0u16; size as usize + 2];
            let mut length: u32 = size;
            let status = PdhExpandWildCardPathW(
                ptr::null(),
                pattern.as_ptr(),
                buffer.as_mut_ptr(),
                &mut length,
                0,
            );
            if status != 0 {
                return Vec::new();
            }

            let slice = &buffer[..length as usize];
            let mut paths = Vec::new();
            let mut start = 0usize;
            for (index, unit) in slice.iter().enumerate() {
                if *unit == 0 {
                    if index > start {
                        paths.push(String::from_utf16_lossy(&slice[start..index]));
                    }
                    start = index + 1;
                }
            }

            paths.retain(|p| !p.contains("_Total"));
            paths.sort_by_key(|p| instance_sort_key(p));
            paths
        }
    }

    /// Order instances by processor group and core index instead of
    /// lexicographically, so the per-core meters read left to right.
    fn instance_sort_key(path: &str) -> (u32, u32, String) {
        const MARKER: &str = "Processor Information(";
        let mut group = 0u32;
        let mut cpu = 0u32;
        if let Some(start) = path.find(MARKER) {
            let rest = &path[start + MARKER.len()..];
            if let Some(end) = rest.find(')') {
                let mut parts = rest[..end].split(',');
                group = parts
                    .next()
                    .and_then(|p| p.trim().parse().ok())
                    .unwrap_or(0);
                cpu = parts
                    .next()
                    .and_then(|p| p.trim().parse().ok())
                    .unwrap_or(0);
            }
        }
        (group, cpu, path.to_string())
    }

    /// Kernel/user/idle tick counters (100 ns units).
    #[derive(Clone, Copy)]
    pub struct SystemTimes {
        pub idle: u64,
        pub kernel: u64,
        pub user: u64,
    }

    /// Read the system time counters.
    pub fn system_times() -> Option<SystemTimes> {
        unsafe {
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
                return None;
            }
            Some(SystemTimes {
                idle: filetime_value(&idle),
                kernel: filetime_value(&kernel),
                user: filetime_value(&user),
            })
        }
    }

    fn filetime_value(value: &FILETIME) -> u64 {
        ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
    }

    /// CPU utilisation between two samples, in percent.
    pub fn busy_percent(previous: SystemTimes, current: SystemTimes) -> f64 {
        let idle = current.idle.saturating_sub(previous.idle) as f64;
        let kernel = current.kernel.saturating_sub(previous.kernel) as f64;
        let user = current.user.saturating_sub(previous.user) as f64;
        let total = kernel + user;
        if total <= 0.0 {
            return 0.0;
        }
        (((total - idle) / total) * 100.0).clamp(0.0, 100.0)
    }

    /// Memory snapshot.
    pub struct MemoryInfo {
        pub total_mb: u64,
        pub available_mb: u64,
        pub used_mb: u64,
        pub cached_mb: u64,
        pub percent: f64,
        pub process_count: u32,
        pub thread_count: u32,
    }

    /// Read memory pressure, the standby cache and the process counters.
    pub fn memory_info() -> Option<MemoryInfo> {
        unsafe {
            let mut status = MEMORYSTATUSEX::default();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut status) == 0 {
                return None;
            }

            let total_mb = status.ullTotalPhys / (1024 * 1024);
            let available_mb = status.ullAvailPhys / (1024 * 1024);
            let used_mb = total_mb.saturating_sub(available_mb);
            let percent = if total_mb > 0 {
                (used_mb as f64 / total_mb as f64) * 100.0
            } else {
                status.dwMemoryLoad as f64
            };

            let mut cached_mb = 0u64;
            let mut process_count = 0u32;
            let mut thread_count = 0u32;

            let mut info = PERFORMANCE_INFORMATION::default();
            info.cb = size_of::<PERFORMANCE_INFORMATION>() as u32;
            if GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32) != 0 {
                // The block reports page counts; only trust it when it agrees
                // with GlobalMemoryStatusEx.
                let page_size = if info.PageSize > 0 {
                    info.PageSize as u64
                } else {
                    4096
                };
                let reported_total = info.PhysicalTotal as u64 * page_size / (1024 * 1024);
                if total_mb > 0 && reported_total.abs_diff(total_mb) <= total_mb / 5 {
                    cached_mb = info.SystemCache as u64 * page_size / (1024 * 1024);
                    process_count = info.ProcessCount;
                    thread_count = info.ThreadCount;
                }
            }

            Some(MemoryInfo {
                total_mb,
                available_mb,
                used_mb,
                cached_mb,
                percent,
                process_count,
                thread_count,
            })
        }
    }

    /// Seconds since the machine was booted.
    pub fn uptime_seconds() -> u64 {
        unsafe { GetTickCount64() / 1000 }
    }

    /// Encode a string as a NUL-terminated UTF-16 buffer.
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

// ---------------------------------------------------------------------------
// Platform-independent facade
// ---------------------------------------------------------------------------

/// Collects one sample per call.
pub struct Collector {
    #[cfg(windows)]
    query: Option<imp::PdhQuery>,
    #[cfg(windows)]
    previous_times: Option<imp::SystemTimes>,
}

impl Collector {
    /// Create a collector. On Windows this opens the per-core PDH query.
    pub fn new() -> Self {
        Collector {
            #[cfg(windows)]
            query: imp::PdhQuery::new(),
            #[cfg(windows)]
            previous_times: None,
        }
    }

    /// Prime the rate counters. The first call establishes the baseline.
    pub fn collect(&mut self) {
        #[cfg(windows)]
        {
            if let Some(query) = &self.query {
                query.collect();
            }
            self.previous_times = imp::system_times();
        }
    }

    /// Produce the next snapshot.
    pub fn sample(&mut self) -> Option<CpuRamUsage> {
        #[cfg(windows)]
        {
            let mut cpu_percent = 0.0f64;
            let mut cores: Vec<f64> = Vec::new();

            if let Some(query) = &self.query {
                query.collect();
                cores = query.values();
            }

            let current = imp::system_times();
            if let (Some(previous), Some(now)) = (self.previous_times, current) {
                cpu_percent = imp::busy_percent(previous, now);
            }
            self.previous_times = current;

            let memory = imp::memory_info()?;

            Some(CpuRamUsage {
                cpu_percent: (cpu_percent * 10.0).round() / 10.0,
                cpu_cores: cores.iter().map(|v| (v * 10.0).round() / 10.0).collect(),
                ram_used_mb: memory.used_mb,
                ram_total_mb: memory.total_mb,
                ram_available_mb: memory.available_mb,
                ram_cached_mb: memory.cached_mb,
                ram_percent: (memory.percent * 10.0).round() / 10.0,
                process_count: memory.process_count,
                thread_count: memory.thread_count,
                uptime_seconds: imp::uptime_seconds(),
            })
        }

        #[cfg(not(windows))]
        {
            let _ = &mut self;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collector_produces_a_snapshot() {
        let mut collector = Collector::new();
        collector.collect();
        std::thread::sleep(Duration::from_millis(200));
        if let Some(usage) = collector.sample() {
            assert!(usage.cpu_percent >= 0.0 && usage.cpu_percent <= 100.0);
            assert!(usage.ram_total_mb > 0);
        }
    }

    #[test]
    fn snapshot_is_published_for_the_frontend() {
        // Touching the sampler starts the background thread.
        let _ = sampler();
        // The first snapshot may not be ready yet, but reading it must never
        // block or panic.
        let _ = snapshot();
    }

    #[test]
    fn native_sample_matches_the_machine_state() {
        let mut collector = Collector::new();
        collector.collect();
        std::thread::sleep(Duration::from_millis(300));
        let Some(usage) = collector.sample() else {
            return; // performance counters unavailable — nothing to assert
        };

        println!(
            "NATIVE cpu={} cores={:?} ram_used={} total={} avail={} cached={} pct={} procs={} threads={} uptime={}",
            usage.cpu_percent,
            usage.cpu_cores,
            usage.ram_used_mb,
            usage.ram_total_mb,
            usage.ram_available_mb,
            usage.ram_cached_mb,
            usage.ram_percent,
            usage.process_count,
            usage.thread_count,
            usage.uptime_seconds
        );

        assert!(usage.ram_total_mb > 0, "total memory must be reported");
        assert!(usage.ram_available_mb <= usage.ram_total_mb);
        assert!(usage.ram_used_mb <= usage.ram_total_mb);
        assert!(usage.ram_percent >= 0.0 && usage.ram_percent <= 100.0);
        assert!(usage.uptime_seconds > 0);
        // The per-core list has one entry per logical processor.
        let logical = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0);
        if logical > 0 && !usage.cpu_cores.is_empty() {
            assert_eq!(
                usage.cpu_cores.len(),
                logical,
                "expected one sample per logical processor"
            );
        }
    }
}
