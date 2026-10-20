//! Block: Backend module declarations
//!
//! Each file below is a functional block with detailed inline comments.
//!
//!   privilege.rs   — Admin detection + elevated relaunch
//!   hardware.rs    — CPU/GPU/disk/OS detection (Dashboard)
//!   cleaner.rs     — Junk scanning + deletion orchestration (System Cleaner)
//!   network.rs     — DNS flush / ping / set system DNS (Network Cleaner)
//!   optimizer.rs   — RAM/CPU optimization (System Optimizer)
//!   perf.rs        — Native CPU/RAM sampler thread (Performance Dashboard)
//!   modules.rs     — Encrypted, pluggable module container
//!   runtime.rs     — WebView2 (Chromium) runtime detection
//!   updater.rs     — Manual update check (Settings)
//!   win.rs         — Minimal Win32 API surface (token / shell / registry)

pub mod cleaner;
pub mod hardware;
pub mod modules;
pub mod network;
pub mod optimizer;
pub mod perf;
pub mod privilege;
pub mod runtime;
pub mod updater;
pub mod util;
pub mod win;
