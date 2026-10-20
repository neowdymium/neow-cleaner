# 🐈‍⬛ Neow Cleaner v4.1

**Neow Cleaner** is a modern, high-performance, single-file Windows system utility built with Tauri (Rust + TypeScript/HTML/CSS) that provides system cleaning, optimization, network cleanup, and hardware insight tools.

Built with a native **Material You / Fluent Design** aesthetic (featuring Milky White & AMOLED Black themes), it blends seamlessly into Windows 11 while providing real-time hardware auto-detection and drive storage analytics.

---

## 🌟 Key Features

### System Cleaner

- Scan and clean temporary files, cache, logs, and leftover files from common locations.
- Safely purge `%TEMP%`, `C:\Windows\Temp`, Prefetch, Recycle Bin, and Chromium/Electron application caches (Discord, Chrome, Edge, Teams, etc.).
- Targets and clears DirectX 9, 10, 11, and 12 caches (NVIDIA, AMD, and Intel). Removes leftover Windows Update download files (`SoftwareDistribution\Download`).
- Module-based cleaning with selectable categories
- Skips system-locked files automatically without throwing crashes or unhandled error popups.
- Safe deletion with size estimation before removal

### System Optimizer

- System tweaks and performance optimizations
- Registry and system setting adjustments with safety checks
- Flush standby list memory and working sets using safe native Windows APIs.

### Network Cleaner

- Clear DNS cache, flush network connections, reset Winsock/IP as needed
- Network-related cleanup operations

### Hardware Info

- View CPU, GPU, memory, storage, and system hardware details
- Automatically detects CPU (Intel/AMD) and GPU (NVIDIA/AMD/Intel, including iGPU setups) and configures optimal cleaning targets.
- Real-time hardware monitoring information
- Donut charts displaying drive utilization and dynamic RAM metrics.

### Additional Capabilities

- Native Windows integration via Rust backend
- Fast, lightweight Tauri-based UI
- Modular architecture for extensible cleaning/optimization tasks
- The application is now updatable via Settings page.

---

## 🛡️ VirusTotal Analysis & Security

Neow Cleaner is completely open, safe, and free from malicious behavior. However, because standalone binary utilities built without an expensive code-signing certificate can sometimes trigger false positives on Windows Defender, we provide full transparency:

**VirusTotal Scan:** [View Official VirusTotal Report]

**Installer: (1/69 Detections) https://www.virustotal.com/gui/file/ba9b2c640ea5ee0492e12577f722d40e2d2f86d5df0b61531221f0f889af12b9**

**App: (1/71 Detections) https://www.virustotal.com/gui/file/022796dfd729320254d753581d3c692699031cfecfefa658cf8ad7ccd69c46ab**

---

## ⚙️ How to Add Neow Cleaner to Windows Security (Microsoft Defender) Exclusion List

Because **Neow Cleaner** performs deep system maintenance actions (clearing system caches, deleting temp files, flushing memory pools) and is distributed as an unsigned single `.exe`, **Windows Defender** or **SmartScreen** may occasionally flag or auto-quarantine it.

Follow these simple steps to add Neow Cleaner to your exclusions so it runs smoothly:

### Method 1: Add File Exclusion via Windows Settings (Recommended)

1. Open the **Start Menu** and click on **Settings** (or press `Win + I`).
2. Navigate to **Privacy & security** > **Windows Security**.
3. Click on **Virus & threat protection**.
4. Under *Virus & threat protection settings*, click **Manage settings**.
5. Scroll down to the **Exclusions** section and click **Add or remove exclusions**.
6. Click **+ Add an exclusion** and select **File**.
7. Browse to and select `Neow Cleaner.exe`.

---

### Method 2: Quick PowerShell Command (Administrator)

If you prefer using the terminal, you can add `Neow Cleaner.exe` to the Defender exclusion list in seconds:

1. Press `Win + X` and open **Terminal (Admin)** or **PowerShell (Admin)**.
2. Run the following command (replace `C:\Path\To\Neow Cleaner.exe` with your actual file path):

```powershell
Add-MpPreference -ExclusionPath "C:\Path\To\NeowCleaner.exe"
```

---

## 🔨 Building from Source

### Prerequisites

- [Node.js](https://nodejs.org/) (v18+ recommended)
- [Rust](https://rustup.rs/) (v1.82+ as specified in Cargo.toml)
- [Tauri CLI](https://v2.tauri.app/)
- [Python](https://www.python.org/downloads/) (v3.13+ recommended)
- Windows with WebView2 runtime (usually preinstalled on modern Windows)

### Build Steps

1. **Install frontend dependencies**

```bash
cd frontend
npm install
```

2. **Build frontend assets**

```bash
cd frontend
npm run build
```

3. **Build the Tauri application**

```bash
cd src-tauri
cargo tauri build
```

The built application will be output to src-tauri/target/release/bundle/ depending on the target platform and bundle format.

### Development

For development with hot reload:

```bash
cd src-tauri
cargo tauri dev
```

This will start both the frontend dev server and the Tauri app in development mode.

## License

See [LICENSE](LICENSE) if present, or check the repository for licensing information.
