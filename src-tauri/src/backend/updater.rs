//! Block: Settings — manual update check
//!
//! The check reads the latest GitHub release of the project and compares it
//! with the version that is compiled into the application.
//!
//! Release tags are not necessarily version numbers — the project has shipped
//! a release tagged `cleaner` — so the version is extracted from the tag
//! *or* from the release title, and a release without a recognisable version
//! is reported as "no update information" instead of "an update is
//! available".

use serde::Serialize;

/// Version of the shipped application. Kept in one place so the About panel,
/// the update check and the PE version string cannot drift apart.
pub const PRODUCT_VERSION: &str = "4.1.0.1";

/// Update-check response.
#[derive(Serialize, Debug)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: String,
    /// The release title as published on GitHub, if the release was found.
    pub release_name: Option<String>,
}

/// Check for updates manually. Returns the local version and (when network is
/// available) the latest GitHub release version.
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let current = PRODUCT_VERSION.to_string();
    let url = "https://api.github.com/repos/neowdymium/neow-cleaner/releases/latest";

    // Best-effort network fetch; failure (offline / rate-limited) is not an
    // error — we simply report no update information.
    let release = ureq::get(url)
        .call()
        .ok()
        .and_then(|resp| resp.into_string().ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());

    let release_name = release
        .as_ref()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()))
        .map(|s| s.to_string());

    // The version may live in the tag (`v4.1.1`) or in the release title
    // (`Neow Cleaner v3.1`) — the tag is not always a version.
    let latest = release
        .as_ref()
        .and_then(|v| v.get("tag_name").and_then(|t| t.as_str()))
        .and_then(|tag| extract_version(tag))
        .or_else(|| release_name.as_deref().and_then(extract_version));

    let update_available = latest
        .as_ref()
        .map(|v| is_newer(v, &current))
        .unwrap_or(false);

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest,
        update_available,
        release_url: "https://github.com/neowdymium/neow-cleaner/releases".to_string(),
        release_name,
    })
}

/// Pull a dotted version out of a string.
///
/// `v4.1.1` -> `4.1.1`, `Neow Cleaner v3.1` -> `3.1`, `cleaner` -> `None`.
fn extract_version(text: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut seen_digit = false;

    for ch in text.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
            seen_digit = true;
        } else if ch == '.' && seen_digit && !current.ends_with('.') {
            current.push(ch);
        } else if seen_digit {
            parts.push(std::mem::take(&mut current));
            seen_digit = false;
        } else {
            current.clear();
        }
    }
    if seen_digit {
        parts.push(current);
    }

    let cleaned: Vec<&str> = parts
        .iter()
        .map(|p| p.trim_end_matches('.'))
        .filter(|p| !p.is_empty())
        .collect();

    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.join("."))
    }
}

/// True when `candidate` is a strictly newer version than `current`.
fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |text: &str| -> Vec<u64> {
        text.split('.')
            .map(|p| p.trim().parse::<u64>().unwrap_or(0))
            .collect()
    };
    let a = parse(candidate);
    let b = parse(current);
    let length = a.len().max(b.len());
    for index in 0..length {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_extracted_from_tags_and_titles() {
        assert_eq!(extract_version("v4.1.1").as_deref(), Some("4.1.1"));
        assert_eq!(extract_version("4.1.0.1").as_deref(), Some("4.1.0.1"));
        assert_eq!(extract_version("Neow Cleaner v3.1").as_deref(), Some("3.1"));
        assert_eq!(extract_version("vcleaner"), None);
        assert_eq!(extract_version("cleaner"), None);
        assert_eq!(extract_version(""), None);
    }

    #[test]
    fn newer_releases_are_detected() {
        assert!(is_newer("4.1.1", "4.1.0.1"));
        assert!(is_newer("4.2.0", "4.1.0.1"));
        assert!(is_newer("5.0.0", "4.1.0.1"));
        assert!(!is_newer("4.1.0.1", "4.1.0.1"));
        assert!(!is_newer("3.1", "4.1.0.1"));
        assert!(!is_newer("4.1.0", "4.1.0.1"));
    }
}
