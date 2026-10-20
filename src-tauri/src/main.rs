#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Block: Application entry point (Rust backend / Tauri host)
//!
//! `main` builds the Tauri application, registers every IPC command exposed to
//! the TypeScript frontend, and starts the WebView2 event loop. The binary is
//! marked as a Windows GUI subsystem application (no console window) in release
//! builds via the `windows_subsystem` attribute above.

mod backend;
mod ipc;

use tauri::generate_context;

fn main() {
    // Block: Packaging helper mode.
    //
    // `Neow Cleaner.exe --seal-module <pack.json> [output-dir]` encrypts a
    // module pack and writes it next to the executable, so a portable
    // release can ship encrypted, pluggable modules.
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--seal-module" {
        match seal_module(&args[2], args.get(3).map(String::as_str)) {
            Ok(path) => {
                eprintln!("wrote {path}");
            }
            Err(message) => {
                eprintln!("error: {message}");
                std::process::exit(1);
            }
        }
        return;
    }

    // Block: Tauri builder + command registration
    //
    // generate_handler![...] wires each Rust function in ipc::commands to a
    // frontend-callable command of the same name (camelCase).
    let builder = tauri::Builder::default()
        .setup(|app| {
            // Block: Setup hook — could persist locale/window state here.
            // The privilege state is exposed to the frontend via the
            // `is_admin` command rather than baked into setup.
            let _ = app;

            // Block: Start the native performance sampler. It publishes a
            // CPU/RAM snapshot once per second on its own thread, so the
            // dashboard reads a cache instead of starting a helper process
            // for every sample.
            crate::backend::perf::sampler();

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // --- Privilege management ---
            ipc::commands::get_privilege_info,
            ipc::commands::is_admin,
            ipc::commands::relaunch_elevated,

            // --- Dashboard / hardware ---
            ipc::commands::get_hardware_summary,
            ipc::commands::get_drives,

            // --- System Cleaner ---
            ipc::commands::scan_junk_categories,
            ipc::commands::clean_category,

            // --- Network Cleaner ---
            ipc::commands::list_dns_providers,
            ipc::commands::flush_dns_resolver_cache,
            ipc::commands::clear_network_caches,
            ipc::commands::ping_host,
            ipc::commands::set_system_dns,

            // --- System Optimizer ---
            ipc::commands::get_cpu_ram_usage,
            ipc::commands::optimize_ram,
            ipc::commands::boost_cpu,

            // --- Settings / updater ---
            ipc::commands::check_for_update,

            // --- Portable application information ---
            ipc::commands::get_modules,
            ipc::commands::get_runtime_info,

            // --- Misc ---
            ipc::commands::open_url,
        ]);

    // Block: Run the application
    let app = builder
        .build(generate_context!())
        .expect("error while building the Neow Cleaner application");

    app.run(|_handle, event| {
        // Block: Shut the performance sampler down together with the app.
        if let tauri::RunEvent::Exit = event {
            crate::backend::perf::sampler().stop();
        }
    });
}

/// Encrypt a module pack and write it into the portable release folder.
///
/// `source` points at a JSON document in the module-pack format; `target`
/// is the directory that receives the `modules/` folder. When no target is
/// given the directory of the executable is used.
fn seal_module(source: &str, target: Option<&str>) -> Result<String, String> {
    let raw = std::fs::read(source).map_err(|e| format!("could not read {source}: {e}"))?;
    let pack: crate::backend::modules::ModulePack =
        serde_json::from_slice(&raw).map_err(|e| format!("{source} is not a valid pack: {e}"))?;

    let directory = match target {
        Some(path) => std::path::PathBuf::from(path),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .ok_or_else(|| "could not determine the executable directory".to_string())?,
    };

    let path = crate::backend::modules::write_pack(&directory, &pack)?;
    Ok(path.to_string_lossy().to_string())
}
