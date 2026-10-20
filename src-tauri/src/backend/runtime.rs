//! Block: WebView2 runtime detection
//!
//! Neow Cleaner renders its interface in a Chromium web view. On Windows
//! that web view is the **WebView2 Runtime**, which is the very same
//! Chromium engine that ships with Edge and Chrome (Blink, V8, the
//! `*.pak` resources, the Vulkan loader) — Microsoft simply distributes and
//! updates it as an operating-system component instead of per application.
//!
//! Two consequences shape this design:
//!
//!   1. The runtime costs **zero bytes** in the release folder, which is why
//!      the portable build stays small. Bundling a private copy of Chromium
//!      (CEF, Electron) instead would add 150–300 MB to every download.
//!   2. On a machine where the runtime is missing, the application must
//!      explain that clearly instead of failing with an empty window.
//!
//! The check below reads the registry key that the WebView2 runtime
//! installer maintains.

use serde::Serialize;

/// Registry key that holds the installed runtime versions.
const CLIENT_KEY: &str = r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const CLIENT_KEY_NATIVE: &str = r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// Result of the runtime probe.
#[derive(Serialize, Clone, Debug)]
pub struct WebviewRuntime {
    /// `true` when a usable WebView2 runtime was found.
    pub available: bool,
    /// Version string of the installed runtime, if any.
    pub version: Option<String>,
    /// Human readable name of the engine.
    pub engine: String,
    /// Action the user has to take when the runtime is missing.
    pub guidance: Option<String>,
    /// Version of the application itself.
    pub app_version: String,
}

/// Probe the machine for an installed WebView2 runtime.
pub fn detect() -> WebviewRuntime {
    let version = installed_version();

    match version {
        Some(version) => WebviewRuntime {
            available: true,
            version: Some(version),
            engine: "Chromium (WebView2 Runtime)".to_string(),
            guidance: None,
            app_version: crate::backend::updater::PRODUCT_VERSION.to_string(),
        },
        None => WebviewRuntime {
            available: false,
            version: None,
            engine: "Chromium (WebView2 Runtime)".to_string(),
            guidance: Some(
                "The Microsoft Edge WebView2 Runtime is not installed on this machine. \
                 Install the Evergreen Runtime from Microsoft's website and start \
                 Neow Cleaner again."
                    .to_string(),
            ),
            app_version: crate::backend::updater::PRODUCT_VERSION.to_string(),
        },
    }
}

/// Read the installed runtime version from the registry.
fn installed_version() -> Option<String> {
    #[cfg(windows)]
    {
        for path in [CLIENT_KEY, CLIENT_KEY_NATIVE] {
            if let Some(key) = crate::backend::win::reg_open_key(
                crate::backend::win::MACHINE_HIVE,
                path,
            ) {
                let version =
                    crate::backend::win::reg_query_string(key, "pv").unwrap_or_default();
                crate::backend::win::reg_close_key(key);
                if !version.is_empty() {
                    return Some(version);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_does_not_panic() {
        let runtime = detect();
        assert!(!runtime.engine.is_empty());
        if !runtime.available {
            assert!(runtime.guidance.is_some());
        }
    }
}
