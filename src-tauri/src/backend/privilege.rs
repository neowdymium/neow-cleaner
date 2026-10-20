//! Block: Privilege Management
//!
//! Provides:
//!   * `elevation_state()` — reports the elevation state of the *current
//!     process token* (elevated / limited / unknown).
//!   * `is_admin()` — `true` only when the process actually holds a full
//!     administrator token.
//!   * `relaunch_elevated()` — starts a new, elevated instance of the app
//!     through the Windows `runas` verb (the standard UAC consent prompt).
//!
//! Why the token and not a group-membership test
//! ----------------------------------------------
//! An administrator account that has not been elevated still *belongs* to the
//! Administrators group, so membership checks (`IsInRole(Administrator)`,
//! `IsUserAnAdmin`, "is the user an admin?") report `true` even though the
//! process runs with a filtered, non-elevated token and cannot change
//! machine-wide state. The authoritative answer lives in the token itself:
//! `TokenElevation.TokenIsElevated` is 1 only for a full administrator token,
//! which is exactly the question the UI needs to ask.
//!
//! Re-launch and process hand-off
//! ------------------------------
//! `ShellExecuteW` with the `runas` verb raises the UAC prompt and starts the
//! elevated copy. The caller is responsible for terminating the current
//! instance afterwards (see `ipc::commands::relaunch_elevated`), so no ghost
//! window survives the hand-off.

use crate::backend::win;

/// Elevation state of the running process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationState {
    /// The token is a full administrator token.
    Elevated,
    /// The token is present but filtered / non-elevated. The app stays fully
    /// usable — only privileged operations are unavailable.
    Limited,
    /// The token could not be inspected.
    Unknown,
}

impl ElevationState {
    /// Human-readable label used by the frontend badge.
    pub fn label(self) -> &'static str {
        match self {
            ElevationState::Elevated => "Administrator",
            ElevationState::Limited => "Standard User",
            ElevationState::Unknown => "Unknown",
        }
    }
}

/// Inspect the current process token.
pub fn elevation_state() -> ElevationState {
    match win::token_elevation() {
        win::Elevation::Elevated => ElevationState::Elevated,
        win::Elevation::Limited => ElevationState::Limited,
        win::Elevation::Unknown => ElevationState::Unknown,
    }
}

/// Returns true when the process holds a full administrator token.
pub fn is_admin() -> bool {
    elevation_state() == ElevationState::Elevated
}

/// Start an elevated copy of the current executable.
///
/// The elevated instance is launched through the `runas` verb, so the user
/// sees the normal Windows UAC consent prompt. Any arguments the current
/// instance was started with are forwarded. The caller must terminate the
/// current process once this returns `Ok(())`.
pub fn relaunch_elevated() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("cannot locate current executable: {e}"))?;

    let arguments = std::env::args().skip(1).collect::<Vec<_>>().join(" ");

    win::shell_execute_runas(&exe, &arguments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_state_is_stable() {
        let first = elevation_state();
        let second = elevation_state();
        assert_eq!(first, second);
    }

    #[test]
    fn is_admin_matches_state() {
        assert_eq!(is_admin(), elevation_state() == ElevationState::Elevated);
    }

    #[test]
    fn labels_are_distinct() {
        assert_ne!(ElevationState::Elevated.label(), ElevationState::Limited.label());
    }
}
