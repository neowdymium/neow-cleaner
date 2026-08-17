# Neow Cleaner

**Neow Cleaner** is a modern, high-performance, single-file Windows utility designed to clean temporary files, flush system and shader caches, optimize memory, and keep your PC running at peak performance.

Built with a native **Material You / Fluent Design** aesthetic (featuring Mica & Acrylic visual effects), it blends seamlessly into Windows 11 while providing real-time hardware auto-detection and drive storage analytics.

---

## 🌟 Key Features

* **Shader Cache Cleaning:** Target and clear DirectX 9, 10, 11, and 12 caches (NVIDIA, AMD, and Intel).
* **System & Application Cleanup:** Safely purge `%TEMP%`, `C:\Windows\Temp`, Prefetch, Recycle Bin, and Chromium/Electron application caches (Discord, Chrome, Edge, Teams, etc.).
* **Windows Update Optimization:** Remove leftover Windows Update download files (`SoftwareDistribution\Download`).
* **RAM Optimization:** Flush standby list memory and working sets using safe native Windows APIs.
* **Smart Hardware Auto-Detection:** Automatically detects CPU (Intel/AMD) and GPU (NVIDIA/AMD/Intel, including iGPU setups) and configures optimal cleaning targets.
* **Real-time Drive & RAM Analytics:** Donut charts displaying drive utilization and dynamic RAM metrics.
* **Safe Silent Operations:** Skipped system-locked files automatically without throwing crashes or unhandled error popups.
* **UAC Elevation Control:** Built-in Administrator status detection with quick one-click UAC elevation.
* **Collapsible Log Console:** Live process tracking and skipped file output panel for transparency.

---

## 🛡️ VirusTotal Analysis & Security

Neow Cleaner is completely open, safe, and free from malicious behavior. However, because standalone binary utilities built without an expensive code-signing certificate can sometimes trigger false positives on Windows Defender, we provide full transparency:

* 🔍 **VirusTotal Scan:** [View Official VirusTotal Report](https://www.virustotal.com/gui/file/c0030e0bf19b81970d5d54fad70b0aa9e5fd2c89776b49e4aa45708da5d4f172/detection)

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
7. Browse to and select `NeowCleaner.exe`.

---

### Method 2: Quick PowerShell Command (Administrator)

If you prefer using the terminal, you can add `NeowCleaner.exe` to the Defender exclusion list in seconds:

1. Press `Win + X` and open **Terminal (Admin)** or **PowerShell (Admin)**.
2. Run the following command (replace `C:\Path\To\NeowCleaner.exe` with your actual file path):

```powershell
Add-MpPreference -ExclusionPath "C:\Path\To\NeowCleaner.exe"
