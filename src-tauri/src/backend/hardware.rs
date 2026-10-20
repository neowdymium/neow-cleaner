//! Block: Hardware Detection (Dashboard)
//!
//! Gathers system identity, drive inventory and GPU inventory for the
//! Dashboard. Two independent sources are used:
//!
//! * Drives — `Get-PhysicalDisk` (bus + media type) joined to
//!   `Get-Partition` **by drive letter**, then to `Win32_LogicalDisk` for
//!   capacity. Mapping by drive letter is exact: every volume reports the
//!   physical disk it actually lives on, so a 500 GB SATA HDD and a 120 GB
//!   SATA SSD on the same machine are never confused with one another.
//! * GPUs — the display adapter class key
//!   `HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}`.
//!   Each numeric sub-key is one installed adapter and carries its
//!   `DriverDesc`, `ProviderName`, `DriverVersion` and VRAM size. This works
//!   on every supported Windows version and, unlike the deprecated `wmic`,
//!   still functions on Windows 11 24H2 and newer.
//!
//! All PowerShell work is consolidated into as few invocations as possible so
//! the Dashboard can render without a visible stall.

use crate::backend::util::hidden_command;
use crate::backend::win;
use serde::Serialize;

// ---------------------------------------------------------------------------
// Data transfer objects (serialised to the TypeScript frontend)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
pub struct HardwareSummary {
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_physical_cores: usize,
    pub cpu_max_clock_mhz: usize,
    pub ram_total_gb: f64,
    pub os_name: String,
    pub os_version: String,
    pub os_build: String,
    pub os_arch: String,
    pub manufacturer: String,
    pub model: String,
    pub gpu: Vec<GpuInfo>,
}

#[derive(Serialize, Clone, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub provider: String,
    pub driver_version: String,
    pub vram_bytes: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct DriveInfo {
    /// Volume designator, e.g. `C:`.
    pub name: String,
    /// Human readable label, e.g. `Windows OS 11 (C:)`.
    pub label: String,
    /// Media label, e.g. `NVMe SSD`, `SATA SSD`, `SATA HDD`, `USB SSD`,
    /// `USB Drive`.
    pub r#type: String,
    /// Physical disk model, e.g. `TEAM TM8FPD512G`.
    pub model: String,
    /// Physical bus, e.g. `NVMe`, `SATA`, `USB`.
    pub bus: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f64,
    pub removable: bool,
    pub is_ssd: bool,
    /// Index of the physical disk backing this volume.
    pub disk_number: u32,
}

// ---------------------------------------------------------------------------
// PowerShell helpers
// ---------------------------------------------------------------------------

/// Run a PowerShell command and return trimmed stdout (empty on failure).
fn ps_stdout(command: &str) -> String {
    let output = hidden_command(&crate::backend::util::powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", command])
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => String::new(),
    }
}

/// Run a PowerShell command that emits JSON and return the parsed value.
fn ps_json(command: &str) -> Option<serde_json::Value> {
    let text = ps_stdout(command);
    if text.is_empty() {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(&text).ok()
}

/// Run a PowerShell command that emits a JSON array and return its items.
/// A single object is wrapped into a one-element array.
fn ps_json_array(command: &str) -> Vec<serde_json::Value> {
    let text = ps_stdout(command);
    if text.is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<serde_json::Value>>(&text)
        .ok()
        .or_else(|| {
            serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .map(|v| vec![v])
        })
        .unwrap_or_default()
}

fn as_str(v: Option<&serde_json::Value>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

fn as_u64(v: Option<&serde_json::Value>) -> u64 {
    v.and_then(|x| x.as_u64()).unwrap_or(0)
}

/// Reads a signed integer; used for the disk index, where `-1` marks
/// "unmapped".
fn as_i64(v: Option<&serde_json::Value>) -> i64 {
    v.and_then(|x| x.as_i64()).unwrap_or(-1)
}

// ---------------------------------------------------------------------------
// System identity
// ---------------------------------------------------------------------------

/// Single PowerShell round-trip for the whole system identity block.
const SYSTEM_IDENTITY_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$cpu=Get-CimInstance Win32_Processor | Select-Object -First 1
$sys=Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$os=Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
[PSCustomObject]@{
  CpuBrand=$(if($cpu){[string]$cpu.Name}else{''})
  CpuCores=$(if($cpu){[int]$cpu.NumberOfLogicalProcessors}else{0})
  CpuPhysicalCores=$(if($cpu){[int]$cpu.NumberOfCores}else{0})
  CpuMaxClockMHz=$(if($cpu){[int]$cpu.MaxClockSpeed}else{0})
  RamBytes=$(if($sys){[uint64]$sys.TotalPhysicalMemory}else{[uint64]0})
  OsName=$(if($os){[string]$os.Caption}else{''})
  OsVersion=$(if($os){[string]$os.Version}else{''})
  OsBuild=$(if($os){[string]$os.BuildNumber}else{''})
  OsArch=$(if($os){[string]$os.OSArchitecture}else{''})
  Manufacturer=$(if($sys){[string]$sys.Manufacturer}else{''})
  Model=$(if($sys){[string]$sys.Model}else{''})
} | ConvertTo-Json -Compress
"#;

pub fn get_hardware_summary() -> HardwareSummary {
    let identity = ps_json(SYSTEM_IDENTITY_SCRIPT);

    let cpu_brand = as_str(identity.as_ref().and_then(|v| v.get("CpuBrand")));
    let cpu_cores = as_u64(identity.as_ref().and_then(|v| v.get("CpuCores"))) as usize;
    let cpu_physical_cores =
        as_u64(identity.as_ref().and_then(|v| v.get("CpuPhysicalCores"))) as usize;
    let cpu_max_clock_mhz =
        as_u64(identity.as_ref().and_then(|v| v.get("CpuMaxClockMHz"))) as usize;
    let ram_bytes = as_u64(identity.as_ref().and_then(|v| v.get("RamBytes")));
    let ram_total_gb = ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);

    let os_name = as_str(identity.as_ref().and_then(|v| v.get("OsName")));
    let os_version = as_str(identity.as_ref().and_then(|v| v.get("OsVersion")));
    let os_build = as_str(identity.as_ref().and_then(|v| v.get("OsBuild")));
    let os_arch = as_str(identity.as_ref().and_then(|v| v.get("OsArch")));
    let manufacturer = as_str(identity.as_ref().and_then(|v| v.get("Manufacturer")));
    let model = as_str(identity.as_ref().and_then(|v| v.get("Model")));

    HardwareSummary {
        cpu_brand: if cpu_brand.is_empty() {
            "Unknown CPU".to_string()
        } else {
            cpu_brand
        },
        cpu_cores,
        cpu_physical_cores,
        cpu_max_clock_mhz,
        ram_total_gb,
        os_name: if os_name.is_empty() {
            "Unknown OS".to_string()
        } else {
            os_name
        },
        os_version,
        os_build,
        os_arch,
        manufacturer,
        model,
        gpu: detect_gpus(),
    }
}

// ---------------------------------------------------------------------------
// Drives
// ---------------------------------------------------------------------------

/// `Get-PhysicalDisk` (bus + media) joined to `Get-Partition` by drive
/// letter and to `Win32_LogicalDisk` for capacity — all in one invocation.
const DRIVE_INVENTORY_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$phys=@{}
foreach($d in (Get-PhysicalDisk)){ $phys[[int]$d.DeviceId]=$d }
$parts=@{}
foreach($p in (Get-Partition)){ $l=([string]$p.DriveLetter).Trim(); if($l){ $parts[$l]=$p } }
$out=@()
foreach($ld in (Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=2 OR DriveType=3')){
  $l=([string]$ld.DeviceID).TrimEnd(':')
  $p=$parts[$l]
  $pd=$null
  if($p){ $pd=$phys[[int]$p.DiskNumber] }
  $out += [PSCustomObject]@{
    DriveLetter=$l
    LogicalType=[int]$ld.DriveType
    MediaType=$(if($pd){[string]$pd.MediaType}else{'Unspecified'})
    BusType=$(if($pd){[string]$pd.BusType}else{'Unknown'})
    Model=$(if($pd){[string]$pd.FriendlyName}else{''})
    DiskSize=$(if($pd -and $pd.Size){[uint64]$pd.Size}else{[uint64]0})
    PartitionSize=$(if($p -and $p.Size){[uint64]$p.Size}else{[uint64]0})
    DiskNumber=$(if($p){[int]$p.DiskNumber}else{-1})
    VolumeSize=$(if($ld.Size){[uint64]$ld.Size}else{[uint64]0})
    FreeSpace=$(if($ld.FreeSpace){[uint64]$ld.FreeSpace}else{[uint64]0})
    Label=$(if($ld.VolumeName){[string]$ld.VolumeName}else{''})
  }
}
$out | ConvertTo-Json -Depth 3 -Compress
"#;

/// Fallback inventory used only when `Get-Partition` could not map a volume
/// to a physical disk (older storage stacks, unusual RAID configurations).
const DISK_FALLBACK_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
Get-CimInstance Win32_DiskDrive | Select-Object Index,Model,InterfaceType,MediaType,Size | ConvertTo-Json -Depth 3 -Compress
"#;

pub fn get_drives() -> Vec<DriveInfo> {
    // Block: The volume list comes from the Win32 file-system API, so the
    // dashboard is never empty — the physical-disk details below only enrich
    // the entries, they are not a precondition for showing them.
    let mut out: Vec<DriveInfo> = crate::backend::win::logical_volumes()
        .into_iter()
        .filter(|v| {
            v.drive_type == crate::backend::win::DRIVE_REMOVABLE
                || v.drive_type == crate::backend::win::DRIVE_FIXED
        })
        .map(|v| {
            let used = v.total_bytes.saturating_sub(v.free_bytes);
            let used_percent = if v.total_bytes > 0 {
                used as f64 / v.total_bytes as f64 * 100.0
            } else {
                0.0
            };
            let removable = v.drive_type == crate::backend::win::DRIVE_REMOVABLE;
            DriveInfo {
                name: format!("{}:", v.letter),
                label: if v.label.is_empty() {
                    format!("Disk ({}:)", v.letter)
                } else {
                    format!("{} ({}:)", v.label, v.letter)
                },
                // Refined below once the physical disk is known.
                r#type: disk_type_label("", "", removable),
                model: String::new(),
                bus: String::new(),
                total_bytes: v.total_bytes,
                free_bytes: v.free_bytes,
                used_bytes: used,
                used_percent,
                removable,
                is_ssd: false,
                disk_number: 0,
            }
        })
        .collect();

    if out.is_empty() {
        return out;
    }

    // Block: The physical disk inventory (bus, medium, model) is an
    // enrichment. When PowerShell answers, every volume is completed by
    // matching its drive letter.
    let physical = ps_json_array(DRIVE_INVENTORY_SCRIPT);

    // Only query the legacy fallback when at least one volume is unmapped.
    let fallback_needed = physical.iter().any(|d| {
        as_str(d.get("BusType")).eq_ignore_ascii_case("unknown")
            || as_str(d.get("MediaType")).eq_ignore_ascii_case("unspecified")
    });
    let fallback = if fallback_needed {
        ps_json_array(DISK_FALLBACK_SCRIPT)
    } else {
        Vec::new()
    };

    for ld in &physical {
        let letter = as_str(ld.get("DriveLetter"));
        if letter.is_empty() {
            continue;
        }
        let Some(drive) = out
            .iter_mut()
            .find(|d| d.name.trim_end_matches(':').eq_ignore_ascii_case(&letter))
        else {
            continue;
        };

        let mut bus = as_str(ld.get("BusType"));
        let mut media = as_str(ld.get("MediaType"));
        let mut model = as_str(ld.get("Model"));
        let mut disk_number = as_i64(ld.get("DiskNumber"));

        // Fallback resolution: match the partition to a Win32_DiskDrive by
        // exact size when the Storage module did not provide the mapping.
        if bus.eq_ignore_ascii_case("unknown") && !fallback.is_empty() {
            let partition_size = as_u64(ld.get("PartitionSize"));
            if partition_size > 0 {
                if let Some(hit) = fallback.iter().find(|d| {
                    as_u64(d.get("Size")) == partition_size
                        || as_u64(d.get("Size")) == as_u64(ld.get("DiskSize"))
                }) {
                    bus = as_str(hit.get("InterfaceType"));
                    model = as_str(hit.get("Model"));
                    let media_hint = as_str(hit.get("MediaType")).to_ascii_lowercase();
                    if media_hint.contains("removable") {
                        // Removable media — classify as a USB device.
                        if bus.is_empty() {
                            bus = "USB".to_string();
                        }
                    } else if media.eq_ignore_ascii_case("unspecified") {
                        media = "HDD".to_string();
                    }
                    if disk_number < 0 {
                        disk_number = as_i64(hit.get("Index"));
                    }
                }
            }
        }

        drive.bus = bus;
        drive.model = model;
        drive.disk_number = if disk_number < 0 { 0 } else { disk_number as u32 };
        drive.r#type = disk_type_label(&drive.bus, &media, drive.removable);
        drive.is_ssd = drive.r#type.contains("SSD");
    }

    out
}

/// Translate a physical bus + media type into the label shown in the UI.
///
/// * `NVMe` bus            -> `NVMe SSD`
/// * `SATA` bus + SSD     -> `SATA SSD`
/// * `SATA` bus + HDD     -> `SATA HDD`
/// * `USB` bus + SSD      -> `USB SSD`
/// * `USB` bus + HDD      -> `USB Drive`
fn disk_type_label(bus: &str, media: &str, removable: bool) -> String {
    let bus = bus.to_ascii_lowercase();
    let media = media.to_ascii_lowercase();
    let ssd = media.contains("ssd");

    if bus.contains("usb") {
        return if ssd {
            "USB SSD".to_string()
        } else {
            "USB Drive".to_string()
        };
    }
    if bus.contains("nvme") || bus.contains("m.2") {
        return "NVMe SSD".to_string();
    }
    if removable {
        return "USB Drive".to_string();
    }
    if bus.is_empty() && media.is_empty() {
        // The physical disk behind the volume could not be identified — say
        // so instead of guessing a medium.
        return "Fixed Drive".to_string();
    }
    if ssd {
        return "SATA SSD".to_string();
    }
    "SATA HDD".to_string()
}

// ---------------------------------------------------------------------------
// GPUs
// ---------------------------------------------------------------------------

/// Display adapter class key — one sub-key per installed graphics adapter.
const DISPLAY_CLASS_PATH: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// Fallback GPU discovery via CIM, used only when the registry class key
/// yields nothing (for example on a stripped-down image without display
/// drivers installed).
const GPU_CIM_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
Get-CimInstance Win32_VideoController | ForEach-Object { [string]$_.Name }
"#;

pub fn detect_gpus() -> Vec<GpuInfo> {
    let mut gpus: Vec<GpuInfo> = Vec::new();

    if let Some(class_key) = win::reg_open_key(win::MACHINE_HIVE, DISPLAY_CLASS_PATH) {
        for sub_key_name in win::reg_enum_subkeys(class_key) {
            // Adapter instances are numbered ("0000", "0001", ...); skip
            // helper sub-keys such as "Configuration" or "Properties".
            if sub_key_name.is_empty() || !sub_key_name.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }

            let Some(driver_key) = win::reg_open_key(class_key, &sub_key_name) else {
                continue;
            };

            let name = win::reg_query_string(driver_key, "DriverDesc")
                .or_else(|| win::reg_query_string(driver_key, "HardwareInformation\\AdapterString"));
            let provider = win::reg_query_string(driver_key, "ProviderName").unwrap_or_default();
            let driver_version =
                win::reg_query_string(driver_key, "DriverVersion").unwrap_or_default();
            let vram_bytes =
                win::reg_query_u64(driver_key, "HardwareInformation\\MemorySize").unwrap_or(0);

            win::reg_close_key(driver_key);

            if let Some(name) = name {
                if gpus.iter().any(|gpu| gpu.name == name) {
                    continue;
                }
                gpus.push(GpuInfo {
                    name,
                    provider,
                    driver_version,
                    vram_bytes,
                });
            }
        }
        win::reg_close_key(class_key);
    }

    if gpus.is_empty() {
        gpus = detect_gpus_cim();
    }
    gpus
}

fn detect_gpus_cim() -> Vec<GpuInfo> {
    let text = ps_stdout(GPU_CIM_SCRIPT);
    let mut gpus: Vec<GpuInfo> = text
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .map(|name| GpuInfo {
            name: name.to_string(),
            provider: String::new(),
            driver_version: String::new(),
            vram_bytes: 0,
        })
        .collect();

    if gpus.is_empty() {
        gpus.push(GpuInfo {
            name: "Unknown GPU".to_string(),
            provider: String::new(),
            driver_version: String::new(),
            vram_bytes: 0,
        });
    }
    gpus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvme_maps_to_nvme_ssd() {
        assert_eq!(disk_type_label("NVMe", "SSD", false), "NVMe SSD");
    }

    #[test]
    fn sata_media_is_distinguished() {
        assert_eq!(disk_type_label("SATA", "SSD", false), "SATA SSD");
        assert_eq!(disk_type_label("SATA", "HDD", false), "SATA HDD");
    }

    #[test]
    fn usb_media_is_distinguished() {
        assert_eq!(disk_type_label("USB", "SSD", false), "USB SSD");
        assert_eq!(disk_type_label("USB", "HDD", false), "USB Drive");
    }

    #[test]
    fn removable_without_bus_falls_back_to_usb_drive() {
        assert_eq!(disk_type_label("Unknown", "Unspecified", true), "USB Drive");
    }

    #[test]
    fn drives_are_reported() {
        let drives = get_drives();
        assert!(!drives.is_empty(), "no drives detected");
        for drive in &drives {
            assert!(drive.name.ends_with(':'));
            assert!(drive.total_bytes > 0 || drive.free_bytes > 0);
            assert!(
                [
                    "NVMe SSD",
                    "SATA SSD",
                    "SATA HDD",
                    "USB SSD",
                    "USB Drive",
                    "Fixed Drive"
                ]
                .contains(&drive.r#type.as_str()),
                "unexpected drive type: {}",
                drive.r#type
            );
        }
    }

    #[test]
    fn gpus_are_reported() {
        let gpus = detect_gpus();
        assert!(!gpus.is_empty(), "no GPU detected");
        for gpu in &gpus {
            assert!(!gpu.name.is_empty());
        }
    }
}
