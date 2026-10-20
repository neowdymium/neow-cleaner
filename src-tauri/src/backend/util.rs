//! Block: Shared utilities for the Rust backend
//!
//! Provides:
//!   * `hidden_command` — spawns a process with the Windows CREATE_NO_WINDOW
//!     flag so no console/terminal window pops up (used by every subsystem).
//!   * `open_url` — hands a URL to the system's default browser.
//!
//! The application deliberately has **no** script-resolution helper any more:
//! every feature is implemented natively, so the release build is a single
//! self-sufficient executable that does not depend on an interpreter, a
//! helper script or any other file next to it.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// CREATE_NO_WINDOW — prevents console windows from appearing.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Build a Command that will not spawn a visible console window.
pub fn hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

// ---------------------------------------------------------------------------
// Locating the tools that ship with Windows
// ---------------------------------------------------------------------------

/// The Windows directory, e.g. `C:\Windows`.
pub fn system_root() -> String {
    std::env::var("SystemRoot")
        .or_else(|_| std::env::var("windir"))
        .unwrap_or_else(|_| r"C:\Windows".to_string())
}

/// Resolve a tool that ships with Windows to its full path.
///
/// `ipconfig`, `ping`, `netsh` and `powercfg` all live in
/// `%SystemRoot%\System32`. Resolving them by full path means the
/// application keeps working when the `PATH` is stripped down, replaced or
/// points at a directory that shadows the real tools.
pub fn system32_tool(name: &str) -> String {
    let file = if name.to_ascii_lowercase().ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    let candidate = format!("{}\\{}", system_root(), format_args!("System32\\{file}"));
    if Path::new(&candidate).exists() {
        candidate
    } else {
        file
    }
}

/// Resolve Windows PowerShell to its full path.
///
/// PowerShell is **not** on the `PATH` of every environment — it lives in
/// `%SystemRoot%\System32\WindowsPowerShell\v1.0` — so a bare
/// `powershell.exe` only works by luck. The full path is preferred and the
/// bare name is kept as a fallback for unusual installations.
pub fn powershell_exe() -> String {
    static CACHED: OnceLock<String> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let candidate = format!(
                "{}\\{}",
                system_root(),
                r"System32\WindowsPowerShell\v1.0\powershell.exe"
            );
            if Path::new(&candidate).exists() {
                candidate
            } else {
                "powershell.exe".to_string()
            }
        })
        .clone()
}

/// Open a URL in the system's default browser (Windows).
pub fn open_url(url: &str) -> Result<(), String> {
    hidden_command("cmd")
        .args(["/C", "start", "", url])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open url: {e}"))
}
