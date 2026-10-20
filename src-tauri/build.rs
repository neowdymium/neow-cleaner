// src-tauri/build.rs
//
// Block: Build script
//
// Responsibilities:
//   1. Embed the application manifest. The manifest activates Common Controls
//      v6; without it the loader cannot resolve `TaskDialogIndirect` (imported
//      by the Tauri window/dialog layer) and the process dies at start-up
//      with STATUS_ENTRYPOINT_NOT_FOUND. Two routes are used:
//        * a Windows resource compiler compiles `resources/neow-cleaner.rc`
//          (manifest + version string table + icon) into a COFF `.res`; the
//          MSVC linker then embeds it;
//        * when no resource compiler is available the MSVC linker embeds the
//          manifest directly through `/MANIFEST:EMBED`.
//   2. Locate a resource compiler. `rc.exe` ships with the Windows SDK but is
//      usually *not* on PATH outside a Visual Studio developer shell, so the
//      Windows Kits directory is searched as well.
//   3. Emit `cargo:rustc-link-arg=<res>` so the linker embeds the resources
//      into neow-cleaner.exe (CompanyName, FileVersion, icon, manifest).
//
// If no resource compiler is found the build still succeeds: the manifest is
// embedded through the linker so the application remains startable, only the
// PE version string table and the custom icon are missing.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A resource compiler able to turn an `.rc` script into a `.res` object.
struct ResourceCompiler {
    /// Executable path.
    program: PathBuf,
    /// Extra include directories passed to the compiler.
    include_dirs: Vec<PathBuf>,
    /// True for `rc.exe`, false for GNU `windres`.
    is_msvc_rc: bool,
}

fn main() {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    // The version/icon resource lives at the repo root under resources/ (one
    // level above the src-tauri crate directory).
    let repo_root = manifest_dir.parent().expect("manifest directory has a parent");
    let rc_source = repo_root.join("resources").join("neow-cleaner.rc");
    let app_manifest = repo_root.join("resources").join("neow-cleaner.manifest");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_res = out_dir.join("neow-cleaner.res");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let is_msvc = target_env == "msvc";

    let mut embedded_manifest = false;

    if let Some(compiler) = find_resource_compiler() {
        if rc_source.exists() {
            match compile_resources(&compiler, &rc_source, &rc_res) {
                Ok(()) => {
                    // The linker embeds the compiled resource object.
                    println!("cargo:rustc-link-arg={}", rc_res.display());
                    embedded_manifest = true;
                    eprintln!(
                        "[build] Embedded resources from {} into {} (via {})",
                        rc_source.display(),
                        rc_res.display(),
                        compiler.program.display()
                    );
                }
                Err(message) => {
                    eprintln!(
                        "[build] warning: resource compiler {:?} failed ({message}); \
                         falling back to linker-embedded manifest",
                        compiler.program
                    );
                }
            }
        }
    }

    // Fallback: let the MSVC linker embed the manifest itself. This needs no
    // resource compiler at all, and it is what keeps the application startable
    // on machines without the Windows SDK tooling on PATH.
    if !embedded_manifest && is_msvc && app_manifest.exists() {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", app_manifest.display());
        embedded_manifest = true;
        eprintln!(
            "[build] Embedded application manifest through the linker (no resource compiler available)"
        );
    }

    if !embedded_manifest {
        eprintln!(
            "[build] warning: no Windows resource compiler found and/or {} missing; \
             the application manifest could not be embedded. Install the Windows SDK \
             build tools (rc.exe) or MinGW (windres) to embed the Common Controls v6 \
             dependency, the PE version string table and the application icon.",
            app_manifest.display()
        );
    }

    // Re-run the build script when these inputs change.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", rc_source.display());
    println!("cargo:rerun-if-changed={}", app_manifest.display());
}

/// Compile the `.rc` script into a COFF resource object.
fn compile_resources(
    compiler: &ResourceCompiler,
    rc_source: &Path,
    rc_res: &Path,
) -> Result<(), String> {
    let mut command = Command::new(&compiler.program);

    if compiler.is_msvc_rc {
        command.arg("/nologo");
        command.arg(format!("/fo{}", rc_res.display()));
        for dir in &compiler.include_dirs {
            command.arg(format!("/I{}", dir.display()));
        }
    } else {
        command.arg("-O").arg("coff");
        command.arg("-i").arg(rc_source);
        command.arg("-o").arg(rc_res);
    }

    // Relative resource paths inside the script are resolved against the
    // script's own directory.
    command.current_dir(
        rc_source
            .parent()
            .ok_or_else(|| "resource script has no parent directory".to_string())?,
    );

    if compiler.is_msvc_rc {
        command.arg(rc_source);
    }

    let output = command
        .output()
        .map_err(|e| format!("could not run the resource compiler: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_string());
    }
    Ok(())
}

/// Locate a resource compiler: `rc.exe` (Windows SDK) or GNU `windres`.
fn find_resource_compiler() -> Option<ResourceCompiler> {
    let sdk = find_windows_sdk();

    // 1. Already on PATH.
    for (program, is_msvc_rc) in [("rc.exe", true), ("windres", false)] {
        if let Some(path) = which(program) {
            let include_dirs = if is_msvc_rc {
                sdk.as_ref()
                    .map(|(root, version)| sdk_include_dirs(root, version))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            return Some(ResourceCompiler {
                program: path,
                include_dirs,
                is_msvc_rc,
            });
        }
    }

    // 2. Windows Kits — `rc.exe` is installed with the SDK but is only on
    //    PATH inside a Visual Studio developer shell.
    if let Some((root, version)) = sdk {
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else if cfg!(target_arch = "x86") {
            "x86"
        } else {
            "x64"
        };
        let candidate = root
            .join("bin")
            .join(&version)
            .join(arch)
            .join("rc.exe");
        if candidate.is_file() {
            return Some(ResourceCompiler {
                program: candidate,
                include_dirs: sdk_include_dirs(&root, &version),
                is_msvc_rc: true,
            });
        }
    }

    None
}

/// Locate the newest installed Windows SDK: `(root, version)`.
fn find_windows_sdk() -> Option<(PathBuf, String)> {
    let program_files_x86 = env::var("ProgramFiles(x86)").ok()?;
    let kits = PathBuf::from(program_files_x86).join("Windows Kits").join("10");
    let include_root = kits.join("Include");
    if !include_root.is_dir() {
        return None;
    }

    let mut versions: Vec<String> = std::fs::read_dir(&include_root)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    versions.sort();

    versions
        .last()
        .cloned()
        .map(|version| (kits.clone(), version))
}

/// Include directories that let `rc.exe` resolve `<winver.h>` and friends.
fn sdk_include_dirs(root: &Path, version: &str) -> Vec<PathBuf> {
    let base = root.join("Include").join(version);
    vec![base.join("um"), base.join("shared")]
        .into_iter()
        .filter(|dir| dir.is_dir())
        .collect()
}

/// Find an executable on PATH.
fn which(cmd: &str) -> Option<PathBuf> {
    let path = env::var("PATH").unwrap_or_default();
    for entry in path.split(';').filter(|e| !e.is_empty()) {
        let p = Path::new(entry).join(cmd);
        if p.is_file() {
            return Some(p);
        }
        let p = Path::new(entry).join(format!("{cmd}.exe"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
