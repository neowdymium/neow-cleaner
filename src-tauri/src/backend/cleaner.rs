//! Block: System Cleaner — junk scanning & deletion
//!
//! Fully native: the scanner walks the well-known cache and temporary
//! locations with `walkdir` and the clean pass deletes the files it finds.
//! No interpreter and no helper process are involved, so the release build
//! is a single self-sufficient executable that runs on a machine without
//! Python (or any other language runtime) installed.
//!
//! Safety
//! ------
//! Only files *inside* the well-known cache/temporary roots listed in
//! [`CATEGORIES`] are ever touched. Symlinks are never followed, so a
//! reparse point cannot redirect the deletion outside its category.
//! Individual failures are collected and reported instead of aborting the
//! run.
//!
//! Two further rules keep the cleaner from breaking a running application:
//!
//!   1. **Application folders are never a target.** A Chromium or Electron
//!      program is installed in a versioned folder (`app-1.0.9262`) that its
//!      own updater owns. Deleting that folder leaves the program alive but
//!      broken, and its updater then fails with *"attempt to install host
//!      that is currently running"*. Only the disposable cache folders of
//!      such programs are cleaned.
//!   2. **A running program is never touched.** The images of all running
//!      processes are collected before the clean pass, and every file that is
//!      one of them — and every folder that holds one — is skipped.

use crate::backend::modules;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

// ---------------------------------------------------------------------------
// Data transfer objects
// ---------------------------------------------------------------------------

/// One junk category with an estimated size (returned by scan).
#[derive(Serialize, Clone, Debug)]
pub struct JunkCategory {
    pub id: String, // e.g. "temp", "prefetch", "directx", ...
    pub label: String,
    pub estimated_bytes: u64,
    pub estimated_size: String, // human readable, e.g. "290MB"
}

/// Result of a cleaning run for one category.
#[derive(Serialize, Clone, Debug)]
pub struct CleanResult {
    pub id: String,
    pub freed_bytes: u64,
    pub freed_size: String,
    pub files_removed: u64,
    /// Files that were left alone because a running program uses them.
    pub files_protected: u64,
    /// Files that were left alone because another program has them open.
    pub files_skipped: u64,
    pub errors: Vec<String>,
}

/// Full scan result across all categories.
#[derive(Serialize, Clone, Debug)]
pub struct ScanResult {
    pub categories: Vec<JunkCategory>,
    pub total_bytes: u64,
    pub total_size: String,
}

// ---------------------------------------------------------------------------
// Category table
// ---------------------------------------------------------------------------

/// A cleanable location: a display label plus the path templates it covers.
struct Category {
    id: String,
    label: String,
    /// `%VAR%` templates. `$RECYCLE_BIN` is a marker that expands to the
    /// recycle bin of every mounted volume.
    paths: Vec<String>,
}

/// The built-in categories, in display order.
///
/// A path template may contain two kinds of placeholders:
///
///   * `%VARIABLE%` — an environment variable.
///   * `*` — exactly one directory level, so `…\User Data\*\Cache` finds
///     the cache folder of *every* browser profile and not just the default
///     one.
const BUILTIN_CATEGORIES: &[(&str, &str, &[&str])] = &[
    (
        "directx",
        "DirectX Shader Cache (DX9/10/11/12)",
        &["%LOCALAPPDATA%\\DxCache", "%LOCALAPPDATA%\\Microsoft\\DirectX"],
    ),
    ("gpu_amd", "AMD GPU Cache", &["%LOCALAPPDATA%\\AMD"]),
    (
        "gpu_nvidia",
        "NVIDIA GPU Cache",
        &[
            "%LOCALAPPDATA%\\NVIDIA\\DXCache",
            "%LOCALAPPDATA%\\NVIDIA\\GpuCache",
        ],
    ),
    (
        "gpu_intel",
        "Intel GPU Cache",
        &["%LOCALAPPDATA%\\Intel\\GfxCache"],
    ),
    ("temp_user", "%TEMP% (User Temp)", &["%TEMP%"]),
    ("temp_windows", "Windows Temp", &["%SystemRoot%\\Temp"]),
    ("prefetch", "Prefetch Data", &["%SystemRoot%\\Prefetch"]),
    ("recycle", "Recycle Bin", &["$RECYCLE_BIN"]),
    (
        "thumbnails",
        "System / Thumbnail Cache",
        &["%LOCALAPPDATA%\\Microsoft\\Windows\\Explorer"],
    ),
    (
        "windows_update",
        "Windows Update Staging",
        &["%SystemRoot%\\SoftwareDistribution\\Download"],
    ),
    // Block: Chromium and Electron applications.
    //
    // Only the disposable cache folders are listed. The program itself lives
    // in a versioned folder that the application owns (`Discord\app-1.0.9262`,
    // `Slack\app-…`), and the browser profile holds bookmarks, passwords and
    // cookies — none of that is junk. Touching it leaves a running program in
    // a broken state.
    (
        "chromium_electron",
        "Chromium / Electron App Caches",
        &[
            // Block: Chromium browsers — the cache of every profile.
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\GPUCache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\DawnCache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\Service Worker\\CacheStorage",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\ShaderCache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\GrShaderCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\GPUCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\DawnCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\Service Worker\\CacheStorage",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\ShaderCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\GrShaderCache",
            // Block: The other Chromium shells, same layout as Chrome.
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\GPUCache",
            "%LOCALAPPDATA%\\Vivaldi\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\Vivaldi\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\Vivaldi\\User Data\\*\\GPUCache",
            "%APPDATA%\\Opera Software\\Opera Stable\\Cache",
            "%APPDATA%\\Opera Software\\Opera Stable\\Code Cache",
            // Block: Electron applications — their cache folders only.
            "%APPDATA%\\discord\\Cache",
            "%APPDATA%\\discord\\Code Cache",
            "%APPDATA%\\discord\\GPUCache",
            "%APPDATA%\\discord\\DawnCache",
            "%APPDATA%\\discord\\DawnGraphiteCache",
            "%APPDATA%\\discord\\DawnWebGPUCache",
            "%APPDATA%\\discord\\blob_storage",
            "%APPDATA%\\discord\\Service Worker\\CacheStorage",
            "%APPDATA%\\Microsoft\\Teams\\Cache",
            "%APPDATA%\\Microsoft\\Teams\\Code Cache",
            "%APPDATA%\\Microsoft\\Teams\\GPUCache",
            "%LOCALAPPDATA%\\Microsoft\\Teams\\Cache",
            "%LOCALAPPDATA%\\Microsoft\\Teams\\Code Cache",
            "%LOCALAPPDATA%\\Microsoft\\Teams\\GPUCache",
            "%LOCALAPPDATA%\\Packages\\MSTeams_8wekyb3d8bbwe\\LocalCache\\Microsoft\\MSTeams\\Cache",
            "%APPDATA%\\Spotify\\Cache",
            "%APPDATA%\\Spotify\\Code Cache",
            "%APPDATA%\\slack\\Cache",
            "%APPDATA%\\slack\\Code Cache",
            "%APPDATA%\\slack\\GPUCache",
            "%APPDATA%\\Electron\\Cache",
            "%LOCALAPPDATA%\\electron\\Cache",
        ],
    ),
];

/// Marker that expands to the recycle bin of every mounted volume.
const RECYCLE_BIN_MARKER: &str = "$RECYCLE_BIN";

/// Every category the cleaner knows about: the built-in ones plus the
/// categories contributed by an installed module pack.
fn all_categories() -> &'static [Category] {
    static CATEGORIES: OnceLock<Vec<Category>> = OnceLock::new();
    CATEGORIES.get_or_init(|| {
        let mut list: Vec<Category> = BUILTIN_CATEGORIES
            .iter()
            .map(|(id, label, paths)| Category {
                id: id.to_string(),
                label: label.to_string(),
                paths: paths.iter().map(|p| p.to_string()).collect(),
            })
            .collect();

        // Module packs extend the cleaner with additional locations.
        if let Some(pack) = modules::load_installed() {
            for module in pack.cleaners {
                if list.iter().any(|c| c.id == module.id) {
                    continue; // a module may not shadow a built-in category
                }
                list.push(Category {
                    id: module.id,
                    label: module.label,
                    paths: module.paths,
                });
            }
        }

        list
    })
}

// ---------------------------------------------------------------------------
// Path expansion
// ---------------------------------------------------------------------------

/// Expand a `%VAR%` template into a concrete path.
fn expand(template: &str) -> PathBuf {
    if template == RECYCLE_BIN_MARKER {
        return PathBuf::new();
    }

    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        match rest[start + 1..].find('%') {
            Some(rel) => {
                let name = &rest[start + 1..start + 1 + rel];
                match std::env::var(name) {
                    Ok(value) => out.push_str(&value),
                    // Unknown variable — keep the token so the path simply
                    // does not resolve instead of silently pointing somewhere
                    // unexpected.
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &rest[start + rel + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    PathBuf::from(out)
}

/// Every root covered by a category.
fn roots_for(category: &Category) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for template in &category.paths {
        if template == RECYCLE_BIN_MARKER {
            roots.extend(recycle_bin_roots());
        } else {
            let path = expand(template);
            if !path.as_os_str().is_empty() {
                roots.extend(expand_wildcards(&path));
            }
        }
    }
    roots
}

/// Expand the `*` placeholders of a path into every concrete path.
///
/// A `*` matches exactly one directory level, so `…\User Data\*\Cache`
/// resolves to the cache folder of every profile the browser has — the
/// default profile as well as `Profile 1`, `Profile 2` and so on.
fn expand_wildcards(root: &Path) -> Vec<PathBuf> {
    let mut current = vec![root.to_path_buf()];

    for component in root.components() {
        if component.as_os_str() == "*" {
            let mut next = Vec::new();
            for base in &current {
                let Ok(entries) = std::fs::read_dir(base) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        next.push(path);
                    }
                }
            }
            current = next;
            if current.is_empty() {
                break;
            }
        } else {
            for base in current.iter_mut() {
                base.push(component);
            }
        }
    }

    current
}

/// The lower-cased image paths of the processes that are running right now.
fn running_images() -> Vec<String> {
    crate::backend::win::running_images()
        .iter()
        .map(|path| path.to_string_lossy().to_lowercase())
        .collect()
}

/// True when the path is the image of a running program, or holds one.
///
/// Windows paths are case-insensitive, so the comparison is done on the
/// lower-cased strings. A trailing separator is added to the folder case so
/// that `…\Discord` matches `…\Discord\app-1.0.9262\Discord.exe` but not
/// `…\DiscordBackup\…`.
fn holds_running_image(path: &Path, running: &[String]) -> bool {
    if running.is_empty() {
        return false;
    }
    let key = path.to_string_lossy().to_lowercase();
    let prefix = format!("{key}\\");
    running
        .iter()
        .any(|image| image == &key || image.starts_with(&prefix))
}

/// The recycle bin of every mounted volume (`X:\$Recycle.Bin`).
fn recycle_bin_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'A'..=b'Z' {
        let path = format!("{}:\\$Recycle.Bin", letter as char);
        let path = PathBuf::from(path);
        if path.is_dir() {
            roots.push(path);
        }
    }
    roots
}

// ---------------------------------------------------------------------------
// Scanning
// ---------------------------------------------------------------------------

/// Total size and file count of everything under `root`.
fn measure(root: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        // `is_file` is false for symlinks when links are not followed, so a
        // reparse point can never contribute a file from outside the root.
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            bytes += meta.len();
            files += 1;
        }
    }

    (bytes, files)
}

/// Scan every category and report the estimated junk size.
pub fn scan_junk_categories() -> Result<ScanResult, String> {
    let mut categories = Vec::new();
    let mut total = 0u64;

    for category in all_categories() {
        let mut bytes = 0u64;
        for root in roots_for(category) {
            let (root_bytes, _) = measure(&root);
            bytes += root_bytes;
        }
        total += bytes;
        categories.push(JunkCategory {
            id: category.id.clone(),
            label: category.label.clone(),
            estimated_bytes: bytes,
            estimated_size: format_bytes(bytes),
        });
    }

    Ok(ScanResult {
        categories,
        total_bytes: total,
        total_size: format_bytes(total),
    })
}

// ---------------------------------------------------------------------------
// Cleaning
// ---------------------------------------------------------------------------

/// Delete the contents of one category.
pub fn clean_category(category_id: &str) -> Result<CleanResult, String> {
    let category = all_categories()
        .iter()
        .find(|c| c.id == category_id)
        .ok_or_else(|| format!("unknown category: {category_id}"))?;

    let mut freed = 0u64;
    let mut files = 0u64;
    let mut protected = 0u64;
    let mut skipped = 0u64;
    let mut errors = Vec::new();

    // Block: The images of the running programs are collected once, before
    // anything is deleted.
    let running = running_images();

    for root in roots_for(category) {
        let (root_freed, root_files, root_protected, root_skipped, root_errors) =
            clean_root(&root, &running);
        freed += root_freed;
        files += root_files;
        protected += root_protected;
        skipped += root_skipped;
        errors.extend(root_errors);
    }

    Ok(CleanResult {
        id: category.id.clone(),
        freed_bytes: freed,
        freed_size: format_bytes(freed),
        files_removed: files,
        files_protected: protected,
        files_skipped: skipped,
        errors,
    })
}

/// True when the error means "another program has this file open".
///
/// A browser that is running keeps its cache files open, so they cannot be
/// deleted. That is the expected behaviour, not a failure of the clean —
/// and reporting thousands of them would drown the log of the clean.
fn is_locked(error: &std::io::Error) -> bool {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock => true,
        _ => {
            // ERROR_SHARING_VIOLATION — the file is open in another program.
            error.raw_os_error() == Some(32)
        }
    }
}

/// Delete every file below `root`, then remove the directories that became
/// empty. Returns the freed bytes, the number of removed files, the number of
/// protected files, the number of files that were in use and the errors that
/// occurred.
fn clean_root(root: &Path, running: &[String]) -> (u64, u64, u64, u64, Vec<String>) {
    let mut freed = 0u64;
    let mut files = 0u64;
    let mut protected = 0u64;
    let mut skipped = 0u64;
    let mut errors = Vec::new();

    if !root.is_dir() {
        return (0, 0, 0, 0, errors);
    }

    // Collect first: deleting while iterating the walker is not safe.
    let entries: Vec<_> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .collect();

    let mut directories: Vec<PathBuf> = Vec::new();

    for entry in entries {
        let path = entry.path();
        if entry.file_type().is_file() {
            // Block: A file that is the image of a running program is left
            // alone — removing it would break the running application.
            if holds_running_image(&path, running) {
                protected += 1;
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            match std::fs::remove_file(path) {
                Ok(()) => {
                    freed += size;
                    files += 1;
                }
                Err(e) => {
                    if is_locked(&e) {
                        skipped += 1;
                    } else {
                        errors.push(format!("{}: {e}", path.display()));
                    }
                }
            }
        } else if entry.file_type().is_dir() && path != root {
            // The root itself is kept — deleting it would take a live system
            // path such as `%TEMP%` with it.
            //
            // A folder that holds a running program is kept as well: it is
            // the home of an application that is still in use.
            if holds_running_image(&path, running) {
                protected += 1;
                continue;
            }
            directories.push(path.to_path_buf());
        }
    }

    // Deepest directories first, so a parent becomes empty only after its
    // children were removed.
    directories.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for directory in directories {
        // `remove_dir` only succeeds on an empty directory, so a directory
        // that still holds live files is simply left alone.
        let _ = std::fs::remove_dir(&directory);
    }

    (freed, files, protected, skipped, errors)
}

// ---------------------------------------------------------------------------
// Human-readable byte formatting
// ---------------------------------------------------------------------------

fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    if bytes == 0 {
        return "0B".to_string();
    }
    let mut size = bytes as f64;
    let mut idx = 0;
    while size >= 1024.0 && idx < UNITS.len() - 1 {
        size /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{}B", bytes)
    } else {
        format!("{:.1}{}", size, UNITS[idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_zero() {
        assert_eq!(format_bytes(0), "0B");
    }

    #[test]
    fn format_bytes_megabytes() {
        assert_eq!(format_bytes(290 * 1024 * 1024), "290.0MB");
    }

    #[test]
    fn templates_expand_to_absolute_paths() {
        let expanded = expand("%LOCALAPPDATA%\\Test");
        assert!(
            expanded.is_absolute(),
            "expanded path must be absolute: {expanded:?}"
        );
        assert!(expanded.to_string_lossy().contains("Test"));
    }

    #[test]
    fn unknown_variables_are_preserved() {
        let expanded = expand("%NEOW_DEFINITELY_NOT_SET%\\x");
        assert!(expanded.to_string_lossy().contains("NEOW_DEFINITELY_NOT_SET"));
    }

    #[test]
    fn every_category_has_a_unique_id() {
        let mut ids: Vec<&str> = all_categories().iter().map(|c| c.id.as_str()).collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count, "duplicate category id");
    }

    #[test]
    fn scan_reports_every_category() {
        let result = scan_junk_categories().expect("scan");
        assert_eq!(result.categories.len(), all_categories().len());
        for category in &result.categories {
            assert!(!category.label.is_empty());
        }
    }

    #[test]
    fn unknown_category_is_rejected() {
        assert!(clean_category("does-not-exist").is_err());
    }

    #[test]
    fn application_folders_are_never_a_target() {
        // Block: The cleaner must not touch the folder a Chromium or Electron
        // program is installed in — deleting it breaks a running application.
        let category = all_categories()
            .iter()
            .find(|c| c.id == "chromium_electron")
            .expect("category");
        for template in &category.paths {
            let lowered = template.to_lowercase();
            for forbidden in [
                "\\discord",
                "\\ms-teams",
                "\\slack",
                "user data",
                "user data\\*",
            ] {
                assert!(
                    !lowered.ends_with(forbidden),
                    "{template} would delete an application folder"
                );
            }
        }
    }

    #[test]
    fn wildcards_expand_to_every_matching_folder() {
        let root = PathBuf::from("C:\\Windows\\System32\\*");
        // The expansion is driven by the file system, so on a machine without
        // the folder the result is simply empty.
        let expanded = expand_wildcards(&root);
        for path in &expanded {
            assert!(path.is_dir(), "{path:?} is not a folder");
        }
    }

    #[test]
    fn running_programs_are_protected() {
        let running = vec!["c:\\program files\\demo\\demo.exe".to_string()];
        assert!(holds_running_image(
            Path::new("C:\\Program Files\\demo\\demo.exe"),
            &running
        ));
        assert!(holds_running_image(
            Path::new("C:\\Program Files\\demo"),
            &running
        ));
        // A sibling folder with a similar name must not match.
        assert!(!holds_running_image(
            Path::new("C:\\Program Files\\demo-backup"),
            &running
        ));
        assert!(!holds_running_image(Path::new("C:\\Windows\\temp"), &running));
    }
}
