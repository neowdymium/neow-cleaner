//! Block: IPC command handlers (Rust <-> TypeScript bridge)
//!
//! Every function here is a Tauri command callable from the frontend. They
//! delegate to the backend functional blocks and return JSON-serialisable
//! results. Errors are returned as `Result<T, String>` so the frontend can
//! render user-visible messages.
//!
//! Threading
//! ---------
//! A synchronous Tauri command runs on the **main thread** — the same thread
//! that owns the WebView2 event loop. A command that spawns a process (the
//! junk scanner, the DNS tools, the optimizer's maintenance actions) or that
//! talks to the network would therefore freeze the whole window while it
//! runs.
//!
//! Every command that can take longer than a millisecond is marked
//! `#[tauri::command(async)]`, which moves its body onto the async
//! runtime's blocking thread pool. The webview keeps painting, the
//! navigation stays clickable, and the UI thread is never blocked.

use crate::backend::cleaner;
use crate::backend::hardware;
use crate::backend::network;
use crate::backend::optimizer;
use crate::backend::privilege;
use crate::backend::updater;
use serde::Serialize;

// --- Privilege management ---

/// Privilege information for the top-bar badge.
#[derive(Serialize, Clone, Debug)]
pub struct PrivilegeInfo {
    /// True only when the process holds a full administrator token.
    pub is_admin: bool,
    /// `Elevated`, `Limited` or `Unknown`.
    pub state: String,
    /// Human readable badge label.
    pub label: String,
}

#[tauri::command]
pub fn get_privilege_info() -> PrivilegeInfo {
    let state = privilege::elevation_state();
    PrivilegeInfo {
        is_admin: state == privilege::ElevationState::Elevated,
        state: format!("{state:?}"),
        label: state.label().to_string(),
    }
}

#[tauri::command]
pub fn is_admin() -> bool {
    privilege::is_admin()
}

/// Start an elevated copy of the application and hand the session over to it.
///
/// `ShellExecuteW` with the `runas` verb raises the UAC consent prompt; once
/// the elevated instance has been launched, this process terminates itself so
/// that no ghost window is left on screen.
///
/// The command runs off the main thread: `ShellExecuteW` does not return
/// until the user has answered the consent prompt, and the window must stay
/// responsive while that dialog is open.
#[tauri::command(async)]
pub fn relaunch_elevated(app: tauri::AppHandle) -> Result<(), String> {
    privilege::relaunch_elevated()?;

    std::thread::spawn(move || {
        // Give the elevated instance a moment to claim the foreground before
        // the current window disappears.
        std::thread::sleep(std::time::Duration::from_millis(600));
        app.exit(0);
    });

    Ok(())
}

// --- Dashboard / hardware ---

#[tauri::command(async)]
pub fn get_hardware_summary() -> hardware::HardwareSummary {
    hardware::get_hardware_summary()
}

#[tauri::command(async)]
pub fn get_drives() -> Vec<hardware::DriveInfo> {
    hardware::get_drives()
}

// --- System Cleaner ---

#[tauri::command(async)]
pub fn scan_junk_categories() -> Result<cleaner::ScanResult, String> {
    cleaner::scan_junk_categories()
}

#[tauri::command(async)]
pub fn clean_category(category: String) -> Result<cleaner::CleanResult, String> {
    cleaner::clean_category(&category)
}

// --- Network Cleaner ---

#[tauri::command(async)]
pub fn list_dns_providers() -> Result<Vec<network::DnsProvider>, String> {
    network::list_dns_providers()
}

#[tauri::command(async)]
pub fn flush_dns_resolver_cache() -> Result<network::FlushDnsResult, String> {
    network::flush_dns_resolver_cache()
}

#[tauri::command(async)]
pub fn clear_network_caches() -> Result<network::ClearCachesResult, String> {
    network::clear_network_caches()
}

#[tauri::command(async)]
pub fn ping_host(host: String) -> Result<network::PingResult, String> {
    network::ping_host(&host)
}

#[tauri::command(async)]
pub fn set_system_dns(provider_id: String) -> Result<network::SetDnsResult, String> {
    network::set_system_dns(&provider_id)
}

// --- System Optimizer ---

#[tauri::command(async)]
pub fn get_cpu_ram_usage() -> Result<optimizer::CpuRamUsage, String> {
    optimizer::get_cpu_ram_usage()
}

#[tauri::command(async)]
pub fn optimize_ram() -> Result<optimizer::RamOptimizeResult, String> {
    optimizer::optimize_ram()
}

#[tauri::command(async)]
pub fn boost_cpu(mode: String) -> Result<optimizer::CpuBoostResult, String> {
    optimizer::boost_cpu(&mode)
}
// --- Settings / updater ---

#[tauri::command(async)]
pub fn check_for_update() -> Result<updater::UpdateInfo, String> {
    updater::check_for_update()
}

// --- Portable application information ---

/// Description of the installed module pack, if there is one.
#[derive(Serialize, Clone, Debug)]
pub struct ModuleInfo {
    /// `true` when an encrypted module pack was found and decrypted.
    pub installed: bool,
    /// Name of the pack.
    pub name: String,
    /// Version of the pack.
    pub version: String,
    /// Number of extra cleaning categories the pack contributes.
    pub cleaner_count: usize,
}

/// Report the module pack that ships next to the executable.
#[tauri::command]
pub fn get_modules() -> ModuleInfo {
    match crate::backend::modules::load_installed() {
        Some(pack) => ModuleInfo {
            installed: true,
            name: pack.name,
            version: pack.version,
            cleaner_count: pack.cleaners.len(),
        },
        None => ModuleInfo {
            installed: false,
            name: String::new(),
            version: String::new(),
            cleaner_count: 0,
        },
    }
}

/// Report the web view engine and whether its runtime is installed.
#[tauri::command]
pub fn get_runtime_info() -> crate::backend::runtime::WebviewRuntime {
    crate::backend::runtime::detect()
}

// --- Misc ---

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    crate::backend::util::open_url(&url)
}
