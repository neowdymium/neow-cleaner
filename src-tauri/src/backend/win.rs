//! Block: Minimal Win32 API surface
//!
//! Neow Cleaner needs a handful of Windows entry points that the Rust
//! standard library does not expose: process-token inspection, elevation
//! through the shell, and registry reads for display adapter discovery.
//!
//! The bindings come from `windows-sys`, which exposes the raw `extern
//! "system"` declarations without pulling in the higher-level `windows` crate
//! (and without the code generation that would slow the build down).
//!
//! Covered APIs:
//!   * Token inspection — `OpenProcessToken` / `GetTokenInformation`
//!   * Shell elevation — `ShellExecuteW` with the `runas` verb
//!   * Registry reads   — `RegOpenKeyExW` / `RegEnumKeyExW` / `RegQueryValueExW`

#![allow(non_snake_case)]
#![allow(non_camel_case_types)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_SUCCESS, HANDLE, HWND,
};
#[cfg(windows)]
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TokenElevationType, TokenElevationTypeFull,
    TOKEN_ELEVATION, TOKEN_QUERY,
};
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_DWORD,
    REG_EXPAND_SZ, REG_QWORD, REG_SZ,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWDEFAULT;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Encode a string as a NUL-terminated UTF-16 buffer for the W-suffixed
/// Windows APIs.
#[cfg(windows)]
pub fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Encode a path as a NUL-terminated UTF-16 buffer using the Windows wide
/// (UTF-16) representation of the OS string, so non-ASCII paths survive.
#[cfg(windows)]
pub fn path_to_wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------------------
// Process token
// ---------------------------------------------------------------------------

/// The elevation state of the current process token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// The token is a full administrator token (UAC elevation succeeded).
    Elevated,
    /// The token is present but filtered / non-elevated — a standard user, or
    /// an administrator running without elevation.
    Limited,
    /// The token could not be inspected.
    Unknown,
}

/// Inspect the current process token and report its elevation state.
///
/// `TokenElevation` is the authoritative source: it reports 1 only for a full
/// administrator token. Group-membership heuristics (for example
/// `WindowsPrincipal.IsInRole`) report administrator status for a filtered,
/// non-elevated token and therefore mis-answer the question that actually
/// matters — "may this process change machine-wide state?".
#[cfg(windows)]
pub fn token_elevation() -> Elevation {
    use std::mem::size_of;

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Elevation::Unknown;
        }

        // TOKEN_ELEVATION { DWORD TokenIsElevated; }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut c_void,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );

        if ok != 0 {
            CloseHandle(token);
            return if elevation.TokenIsElevated != 0 {
                Elevation::Elevated
            } else {
                Elevation::Limited
            };
        }

        // Fallback: TokenElevationType reports the token flavour directly.
        let mut elevation_type: i32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevationType,
            &mut elevation_type as *mut i32 as *mut c_void,
            size_of::<i32>() as u32,
            &mut returned,
        );
        CloseHandle(token);

        if ok == 0 {
            return Elevation::Unknown;
        }
        if elevation_type == TokenElevationTypeFull {
            Elevation::Elevated
        } else {
            Elevation::Limited
        }
    }
}

#[cfg(not(windows))]
pub fn token_elevation() -> Elevation {
    Elevation::Unknown
}

// ---------------------------------------------------------------------------
// Shell execution
// ---------------------------------------------------------------------------

/// Launch `program` through the Windows `runas` verb, which raises the
/// standard UAC consent prompt and starts the process with an administrator
/// token.
///
/// Returns `Ok(())` once the elevated process has been handed off, an error
/// when the user declined the prompt or the shell could not start it.
#[cfg(windows)]
pub fn shell_execute_runas(program: &Path, parameters: &str) -> Result<(), String> {
    let verb = to_wide("runas");
    let file = path_to_wide(program);
    let arguments = if parameters.is_empty() {
        None
    } else {
        Some(to_wide(parameters))
    };
    let args = arguments
        .as_ref()
        .map(|buffer| buffer.as_ptr())
        .unwrap_or(std::ptr::null());

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut() as HWND,
            verb.as_ptr(),
            file.as_ptr(),
            args,
            std::ptr::null(),
            SW_SHOWDEFAULT,
        )
    };

    // ShellExecute returns a value <= 32 on failure.
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else if code == ERROR_CANCELLED as isize {
        Err("Administrator approval was declined.".to_string())
    } else {
        Err(format!(
            "Windows refused to start the elevated instance (code {code})."
        ))
    }
}

#[cfg(not(windows))]
pub fn shell_execute_runas(_program: &Path, _parameters: &str) -> Result<(), String> {
    Err("elevation is only supported on Windows".to_string())
}

// ---------------------------------------------------------------------------
// Running processes
// ---------------------------------------------------------------------------

/// The executable image of every process that is currently running.
///
/// The cleaner uses this list to make sure it never removes a file Windows is
/// executing right now. Deleting the program file of a running application
/// does not stop the application — it leaves it alive but broken, and its
/// own updater may then try to repair the installation while the program is
/// still running, which fails.
///
/// The list comes from `EnumProcesses` and `QueryFullProcessImageNameW`, so it
/// works without any helper process.
#[cfg(windows)]
pub fn running_images() -> Vec<PathBuf> {
    use windows_sys::Win32::System::ProcessStatus::EnumProcesses;

    unsafe {
        let capacity = 4096usize;
        let mut pids = vec![0u32; capacity];
        let mut bytes: u32 = 0;
        if EnumProcesses(pids.as_mut_ptr(), (capacity * 4) as u32, &mut bytes) == 0 {
            return Vec::new();
        }

        let found = ((bytes as usize) / 4).min(capacity);
        let mut images = Vec::new();

        for pid in pids.iter().take(found).copied() {
            if pid == 0 {
                continue;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                continue;
            }

            let mut buffer = vec![0u16; 1024];
            let mut length = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length);
            CloseHandle(handle);

            if ok == 0 || length == 0 {
                continue;
            }
            let text = String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]);
            // The API answers with the extended-length form (`\\?\C:\…`).
            let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
            if !text.is_empty() {
                images.push(PathBuf::from(text));
            }
        }

        images
    }
}

#[cfg(not(windows))]
pub fn running_images() -> Vec<PathBuf> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Open a sub-key with read access. `None` when the key is missing or the
/// process is not allowed to read it.
#[cfg(windows)]
pub fn reg_open_key(root: HKEY, subkey: &str) -> Option<HKEY> {
    let wide = to_wide(subkey);
    let mut handle: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ, &mut handle) };
    if status == ERROR_SUCCESS {
        Some(handle)
    } else {
        None
    }
}

/// Close a key handle obtained from [`reg_open_key`].
#[cfg(windows)]
pub fn reg_close_key(handle: HKEY) {
    if !handle.is_null() {
        unsafe {
            RegCloseKey(handle);
        }
    }
}

/// List the direct sub-key names of an open key.
#[cfg(windows)]
pub fn reg_enum_subkeys(handle: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut buffer = vec![0u16; 512];
        let mut length: u32 = buffer.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                handle,
                index,
                buffer.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        let end = (length as usize).min(buffer.len());
        names.push(String::from_utf16_lossy(&buffer[..end]));
        index += 1;
        if index > 4096 {
            break;
        }
    }
    names
}

/// Read a raw registry value as `(type, raw bytes)`.
#[cfg(windows)]
pub fn reg_query_value(handle: HKEY, name: &str) -> Option<(u32, Vec<u8>)> {
    let wide = to_wide(name);
    let mut value_type: u32 = 0;
    let mut size: u32 = 0;

    let status = unsafe {
        RegQueryValueExW(
            handle,
            wide.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size == 0 {
        return None;
    }

    let mut buffer = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            handle,
            wide.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            buffer.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    buffer.truncate(size as usize);
    Some((value_type, buffer))
}

/// Read a string value (`REG_SZ` / `REG_EXPAND_SZ`).
#[cfg(windows)]
pub fn reg_query_string(handle: HKEY, name: &str) -> Option<String> {
    let (value_type, bytes) = reg_query_value(handle, name)?;
    if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Read an integer value. `REG_DWORD`, `REG_QWORD` and raw binary blobs of
/// 4 or 8 bytes are all accepted, because driver authors use all three for
/// the same kind of data.
#[cfg(windows)]
pub fn reg_query_u64(handle: HKEY, name: &str) -> Option<u64> {
    let (value_type, bytes) = reg_query_value(handle, name)?;
    match value_type {
        REG_QWORD if bytes.len() >= 8 => {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&bytes[..8]);
            Some(u64::from_le_bytes(buf))
        }
        REG_DWORD if bytes.len() >= 4 => {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&bytes[..4]);
            Some(u32::from_le_bytes(buf) as u64)
        }
        _ if bytes.len() >= 8 => {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&bytes[..8]);
            Some(u64::from_le_bytes(buf))
        }
        _ if bytes.len() >= 4 => {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&bytes[..4]);
            Some(u32::from_le_bytes(buf) as u64)
        }
        _ => None,
    }
}

#[cfg(not(windows))]
pub fn reg_open_key(_root: HKEY, _subkey: &str) -> Option<HKEY> {
    None
}

#[cfg(not(windows))]
pub fn reg_close_key(_handle: HKEY) {}

#[cfg(not(windows))]
pub fn reg_enum_subkeys(_handle: HKEY) -> Vec<String> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn reg_query_value(_handle: HKEY, _name: &str) -> Option<(u32, Vec<u8>)> {
    None
}

#[cfg(not(windows))]
pub fn reg_query_string(_handle: HKEY, _name: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn reg_query_u64(_handle: HKEY, _name: &str) -> Option<u64> {
    None
}

/// Re-export of the machine hive root so callers do not need to depend on
/// `windows-sys` directly.
#[cfg(windows)]
pub use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE as MACHINE_HIVE;

// ---------------------------------------------------------------------------
// Volumes
// ---------------------------------------------------------------------------

/// Drive type: removable media (a USB stick or a card reader).
pub const DRIVE_REMOVABLE: u32 = 2;
/// Drive type: a fixed disk.
pub const DRIVE_FIXED: u32 = 3;

/// A volume that Windows exposes through a drive letter.
#[derive(Clone, Debug)]
pub struct Volume {
    /// The drive letter without the colon, e.g. `C`.
    pub letter: String,
    /// The volume label, e.g. `Windows`. Empty when the volume has none.
    pub label: String,
    /// The `GetDriveTypeW` classification.
    pub drive_type: u32,
    /// Total size of the volume in bytes.
    pub total_bytes: u64,
    /// Bytes that are free on the volume.
    pub free_bytes: u64,
}

/// Enumerate every mounted volume that carries a drive letter.
///
/// The list comes from `GetLogicalDriveStringsW`, the capacity from
/// `GetDiskFreeSpaceExW`, the label from `GetVolumeInformationW` and the
/// kind from `GetDriveTypeW` — plain Win32 calls, so the drive list is
/// available even when no helper process can be started.
#[cfg(windows)]
pub fn logical_volumes() -> Vec<Volume> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
    };

    unsafe {
        // The first call reports how many characters the buffer needs.
        let needed = GetLogicalDriveStringsW(0, std::ptr::null_mut());
        if needed == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; needed as usize];
        let written = GetLogicalDriveStringsW(needed, buffer.as_mut_ptr());
        if written == 0 {
            return Vec::new();
        }

        let mut volumes = Vec::new();
        let mut start = 0usize;
        while start < written as usize {
            let slice = &buffer[start..written as usize];
            let Some(end) = slice.iter().position(|c| *c == 0) else {
                break;
            };
            let root = &slice[..end];
            if root.len() >= 2 {
                let letter = String::from_utf16_lossy(&root[..1]).to_string();
                let root_path: Vec<u16> = root.iter().copied().chain(std::iter::once(0)).collect();

                let mut total = 0u64;
                let mut free = 0u64;
                let mut available = 0u64;
                GetDiskFreeSpaceExW(root_path.as_ptr(), &mut available, &mut total, &mut free);

                let mut label_buffer = [0u16; 261];
                let mut serial = 0u32;
                let mut max_component = 0u32;
                let mut flags = 0u32;
                let mut fs_buffer = [0u16; 261];
                let mut label = String::new();
                if GetVolumeInformationW(
                    root_path.as_ptr(),
                    label_buffer.as_mut_ptr(),
                    label_buffer.len() as u32,
                    &mut serial,
                    &mut max_component,
                    &mut flags,
                    fs_buffer.as_mut_ptr(),
                    fs_buffer.len() as u32,
                ) != 0
                {
                    let text: Vec<u16> = label_buffer
                        .iter()
                        .copied()
                        .take_while(|c| *c != 0)
                        .collect();
                    label = String::from_utf16_lossy(&text);
                }

                let drive_type = GetDriveTypeW(root_path.as_ptr());

                volumes.push(Volume {
                    letter,
                    label,
                    drive_type,
                    total_bytes: total,
                    free_bytes: free,
                });
            }
            start += end + 1;
        }
        volumes
    }
}

#[cfg(not(windows))]
pub fn logical_volumes() -> Vec<Volume> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_wide_is_nul_terminated() {
        #[cfg(windows)]
        {
            let wide = to_wide("ok");
            assert_eq!(wide.last().copied(), Some(0));
            assert_eq!(&wide[..2], &[b'o' as u16, b'k' as u16]);
        }
    }

    #[test]
    fn token_elevation_is_deterministic() {
        let first = token_elevation();
        let second = token_elevation();
        assert_eq!(first, second);
    }

    #[test]
    fn display_class_key_can_be_enumerated() {
        let path = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let Some(class) = reg_open_key(MACHINE_HIVE, path) else {
            // No display class key on this machine — nothing to assert.
            return;
        };
        let subkeys = reg_enum_subkeys(class);
        assert!(!subkeys.is_empty(), "display class key has no sub-keys");
        reg_close_key(class);
    }

    #[test]
    fn volumes_are_enumerated_natively() {
        let volumes = logical_volumes();
        assert!(!volumes.is_empty(), "no volumes found");
        for volume in &volumes {
            assert_eq!(volume.letter.len(), 1);
            assert!(volume.total_bytes > 0, "volume {} has no size", volume.letter);
        }
    }

    #[test]
    fn running_images_are_absolute_paths() {
        let images = running_images();
        assert!(!images.is_empty(), "no running process found");
        for image in &images {
            assert!(image.is_absolute(), "not absolute: {image:?}");
        }
    }
}
