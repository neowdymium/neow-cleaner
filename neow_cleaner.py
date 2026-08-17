"""
====================================================================
NEOW CLEANER - VERSION 3.1
Standalone Windows Maintenance, Multi-Partition Classifier & Memory Suite
Flawless Light/Dark Themes / Custom App Icon / Scrollable 2-Col Grid
====================================================================
"""
import os
import sys
import time
import math
import shutil
import ctypes
import winreg
import platform
import threading
import subprocess
import traceback
import tkinter as tk
from tkinter import font as tkfont
from ctypes import wintypes
try:
    from PIL import Image, ImageTk
    HAS_PIL = True
except ImportError:
    HAS_PIL = False
# Explicit AppUserModelID ensures Windows Taskbar displays our custom icon
try:
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("Neow.Cleaner.v3.1")
except Exception:
    pass
kernel32 = ctypes.windll.kernel32
shell32 = ctypes.windll.shell32
user32 = ctypes.windll.user32
psapi = ctypes.windll.psapi
dwmapi = ctypes.windll.dwmapi
DWMWA_USE_IMMERSIVE_DARK_MODE = 20
DWMWA_WINDOW_CORNER_PREFERENCE = 33
DWMWCP_ROUND = 2
class MEMORYSTATUSEX(ctypes.Structure):
    _fields_ = [
        ("dwLength", ctypes.c_ulong),
        ("dwMemoryLoad", ctypes.c_ulong),
        ("ullTotalPhys", ctypes.c_ulonglong),
        ("ullAvailPhys", ctypes.c_ulonglong),
        ("ullTotalPageFile", ctypes.c_ulonglong),
        ("ullAvailPageFile", ctypes.c_ulonglong),
        ("ullTotalVirtual", ctypes.c_ulonglong),
        ("ullAvailVirtual", ctypes.c_ulonglong),
        ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
    ]
# ==================================================================
# HARDWARE & MULTI-PARTITION STORAGE DETECTION
# ==================================================================
def is_admin():
    try:
        return shell32.IsUserAnAdmin() != 0
    except Exception:
        return False
def elevate_to_admin():
    try:
        executable = sys.executable if getattr(sys, 'frozen', False) else sys.executable
        params = "" if getattr(sys, 'frozen', False) else f'"{os.path.abspath(__file__)}"'
        shell32.ShellExecuteW(None, "runas", executable, params, None, 1)
        sys.exit(0)
    except Exception as e:
        print(f"Elevation error: {e}")
def get_ram_usage():
    try:
        stat = MEMORYSTATUSEX()
        stat.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
        kernel32.GlobalMemoryStatusEx(ctypes.byref(stat))
        tot = stat.ullTotalPhys
        avail = stat.ullAvailPhys
        used = tot - avail
        return (used / (1024**3), avail / (1024**3), tot / (1024**3), stat.dwMemoryLoad)
    except Exception:
        return (0.0, 0.0, 0.0, 0)
DISK_TECH_CACHE = {}
def update_partition_map_background():
    global DISK_TECH_CACHE
    try:
        cmd = (
            'powershell -NoProfile -Command "'
            '$disks = @{}; '
            'Get-PhysicalDisk | ForEach-Object { $disks[[string]$_.DeviceId] = $_ }; '
            'Get-Partition | Where-Object { $_.DriveLetter } | ForEach-Object { '
            '  $d = $disks[[string]$_.DiskNumber]; '
            '  if ($d) { '
            '    [string]$_.DriveLetter + \':\' + \',\' + [string]$d.BusType + \',\' + [string]$d.MediaType + \',\' + [string]$d.FriendlyName '
            '  } '
            '}"'
        )
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=4, creationflags=0x08000000)
        lines = [l.strip() for l in res.stdout.strip().split('\n') if l.strip()]
        new_cache = {}
        for l in lines:
            parts = l.split(',')
            if len(parts) >= 3:
                letter = parts[0].upper()
                btype = parts[1].strip()
                mtype = parts[2].strip()
                if "USB" in btype:
                    tech = "USB Drive" if "SSD" not in mtype else "USB SSD"
                elif "NVMe" in btype:
                    tech = "NVMe SSD"
                elif "SSD" in mtype:
                    tech = "SATA SSD"
                elif "HDD" in mtype:
                    tech = "SATA HDD"
                else:
                    tech = f"{btype} {mtype}".strip()
                new_cache[letter] = tech
        if new_cache:
            DISK_TECH_CACHE = new_cache
    except Exception:
        pass
def detect_all_drives():
    drives_list = []
    bitmask = kernel32.GetLogicalDrives()
    for i in range(26):
        if bitmask & (1 << i):
            letter = f"{chr(65 + i)}:"
            drive_root = f"{letter}\\"
            dtype = kernel32.GetDriveTypeW(ctypes.c_wchar_p(drive_root))
            
            if dtype in (3, 2):  # Fixed or Removable
                vol_buf = ctypes.create_unicode_buffer(261)
                fs_buf = ctypes.create_unicode_buffer(261)
                kernel32.GetVolumeInformationW(
                    ctypes.c_wchar_p(drive_root),
                    vol_buf, 260, None, None, None, fs_buf, 260
                )
                label = vol_buf.value or ("Local Disk" if dtype == 3 else "USB Storage")
                free_b = ctypes.c_ulonglong(0)
                tot_b = ctypes.c_ulonglong(0)
                total_free_b = ctypes.c_ulonglong(0)
                kernel32.GetDiskFreeSpaceExW(
                    ctypes.c_wchar_p(drive_root),
                    ctypes.byref(free_b),
                    ctypes.byref(tot_b),
                    ctypes.byref(total_free_b)
                )
                tot = tot_b.value
                fre = free_b.value
                usd = tot - fre
                pct = int((usd / tot * 100)) if tot > 0 else 0
                if letter in DISK_TECH_CACHE:
                    tech = DISK_TECH_CACHE[letter]
                elif dtype == 2:
                    tech = "USB Drive"
                elif letter in ("C:", "D:"):
                    tech = "NVMe SSD"
                else:
                    tech = "SATA SSD"
                drives_list.append({
                    "letter": letter,
                    "label": label,
                    "tech": tech,
                    "used_gb": usd / (1024**3),
                    "free_gb": fre / (1024**3),
                    "total_gb": tot / (1024**3),
                    "percent": pct
                })
    return drives_list
def detect_hardware_specs():
    cpu_name = "Generic Processor"
    gpu_name = "Hardware Video Controller"
    try:
        k = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        cpu_name, _ = winreg.QueryValueEx(k, "ProcessorNameString")
        winreg.CloseKey(k)
    except Exception:
        cpu_name = platform.processor() or "AMD / Intel CPU"
    try:
        vk = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}")
        sub_count, _, _ = winreg.QueryInfoKey(vk)
        for i in range(sub_count):
            try:
                sn = winreg.EnumKey(vk, i)
                if sn.isdigit():
                    dk = winreg.OpenKey(vk, sn)
                    try:
                        desc, _ = winreg.QueryValueEx(dk, "DriverDesc")
                        if desc and "Basic" not in desc:
                            gpu_name = desc
                            winreg.CloseKey(dk)
                            break
                    except Exception:
                        pass
                    winreg.CloseKey(dk)
            except Exception:
                pass
        winreg.CloseKey(vk)
    except Exception:
        pass
    if "AMD" in gpu_name and "Vega" in gpu_name:
        gpu_name += " (iGPU)"
    elif "Intel" in gpu_name and ("Iris" in gpu_name or "UHD" in gpu_name or "HD" in gpu_name):
        gpu_name += " (iGPU)"
    return cpu_name.strip(), gpu_name.strip()
# ==================================================================
# CLEANING ENGINE & SAFE MEMORY OPTIMIZATION
# ==================================================================
class CleanEngine:
    def __init__(self, log_fn):
        self.log = log_fn
        self.is_running = False
    def purge_folder(self, folder, name):
        if not os.path.exists(folder):
            return 0
        freed = 0
        count = 0
        for root, dirs, files in os.walk(folder, topdown=False):
            for file in files:
                p = os.path.join(root, file)
                try:
                    sz = os.path.getsize(p)
                    os.remove(p)
                    freed += sz
                    count += 1
                except (PermissionError, OSError):
                    self.log(f"SKIP [LOCKED]: {file} (In use)")
                except Exception:
                    pass
            for d in dirs:
                dp = os.path.join(root, d)
                try:
                    os.rmdir(dp)
                except Exception:
                    pass
        if count > 0:
            self.log(f"CLEANED: {name} [{count} files, {freed / (1024*1024):.1f} MB freed]")
        return freed
    def clean_shader_caches(self):
        local = os.environ.get("LOCALAPPDATA", "")
        paths = [
            (os.path.join(local, "D3DSCache"), "DirectX D3D Shader Cache"),
            (os.path.join(local, "NVIDIA", "DXCache"), "NVIDIA DX Cache"),
            (os.path.join(local, "NVIDIA", "GLCache"), "NVIDIA GL Cache"),
            (os.path.join(local, "AMD", "DxCache"), "AMD DirectX Cache"),
            (os.path.join(local, "AMD", "GLCache"), "AMD OpenGL Cache"),
            (os.path.join(local, "Intel", "ShaderCache"), "Intel Graphics Shader Cache"),
        ]
        return sum(self.purge_folder(p, d) for p, d in paths)
    def clean_temp_files(self):
        u_tmp = os.environ.get("TEMP", "")
        w_tmp = r"C:\Windows\Temp"
        freed = self.purge_folder(u_tmp, "%TEMP% Directory")
        if os.path.exists(w_tmp):
            freed += self.purge_folder(w_tmp, "Windows Temp")
        return freed
    def clean_prefetch(self):
        if not is_admin():
            self.log("SKIP: Prefetch requires Administrator rights.")
            return 0
        return self.purge_folder(r"C:\Windows\Prefetch", "Prefetch Data")
    def empty_recycle_bin(self):
        try:
            res = shell32.SHEmptyRecycleBinW(None, None, 7)
            if res == 0:
                self.log("CLEANED: Windows Recycle Bin Emptied")
            else:
                self.log("INFO: Recycle Bin already clean")
        except Exception as e:
            self.log(f"Recycle bin error: {e}")
        return 0
    def clean_system_cache(self):
        local = os.environ.get("LOCALAPPDATA", "")
        exp = os.path.join(local, "Microsoft", "Windows", "Explorer")
        freed = 0
        if os.path.exists(exp):
            for f in os.listdir(exp):
                if f.startswith("thumbcache_") and f.endswith(".db"):
                    fp = os.path.join(exp, f)
                    try:
                        sz = os.path.getsize(fp)
                        os.remove(fp)
                        freed += sz
                    except Exception:
                        pass
        self.log(f"CLEANED: Explorer Thumbnail Cache [{freed / (1024*1024):.1f} MB freed]")
        return freed
    def clean_update_files(self):
        if not is_admin():
            self.log("SKIP: Windows Update Cache requires Administrator rights.")
            return 0
        return self.purge_folder(r"C:\Windows\SoftwareDistribution\Download", "Windows Update Cache")
    def clean_chromium_electron(self):
        local = os.environ.get("LOCALAPPDATA", "")
        roam = os.environ.get("APPDATA", "")
        apps = [
            (os.path.join(local, "Google", "Chrome", "User Data", "Default", "Cache"), "Chrome Cache"),
            (os.path.join(local, "Microsoft", "Edge", "User Data", "Default", "Cache"), "Edge Cache"),
            (os.path.join(roam, "discord", "Cache"), "Discord Cache"),
            (os.path.join(roam, "discord", "Code Cache"), "Discord Code Cache"),
            (os.path.join(roam, "Microsoft", "Teams", "Cache"), "Teams Cache"),
            (os.path.join(roam, "Spotify", "Storage"), "Spotify Cache"),
            (os.path.join(roam, "Code", "Cache"), "VSCode Cache"),
        ]
        return sum(self.purge_folder(p, d) for p, d in apps)
    def boost_ram(self):
        self.log("OPTIMIZE: Flushing working sets across active processes...")
        trimmed = 0
        try:
            pids = (ctypes.c_ulong * 1024)()
            cbNeeded = ctypes.c_ulong()
            if psapi.EnumProcesses(ctypes.byref(pids), ctypes.sizeof(pids), ctypes.byref(cbNeeded)):
                count = cbNeeded.value // ctypes.sizeof(ctypes.c_ulong)
                for i in range(count):
                    pid = pids[i]
                    if pid == 0:
                        continue
                    hProc = kernel32.OpenProcess(0x0400 | 0x0100, False, pid)
                    if hProc:
                        if psapi.EmptyWorkingSet(hProc):
                            trimmed += 1
                        kernel32.CloseHandle(hProc)
            self.log(f"OPTIMIZE: Memory trimmed across {trimmed} processes.")
        except Exception as e:
            self.log(f"RAM Boost error: {e}")
        return 0
    def run_cleaning(self, options, on_done):
        if self.is_running:
            return
        self.is_running = True
        def worker():
            self.log(">>> [START] NEOW CLEANER MAINTENANCE TASK RUNNING <<<")
            t0 = time.time()
            total_freed = 0
            pipeline = [
                (options.get("shader"), self.clean_shader_caches, "Shader Caches"),
                (options.get("temp"), self.clean_temp_files, "Temp Files"),
                (options.get("prefetch"), self.clean_prefetch, "Prefetch Data"),
                (options.get("recycle"), self.empty_recycle_bin, "Recycle Bin"),
                (options.get("sys_cache"), self.clean_system_cache, "System Cache"),
                (options.get("update"), self.clean_update_files, "Windows Update Files"),
                (options.get("electron"), self.clean_chromium_electron, "Chromium / Electron Caches"),
                (options.get("ram"), self.boost_ram, "RAM Working Set Boost"),
            ]
            for enabled, fn, title in pipeline:
                if enabled:
                    try:
                        f = fn()
                        if f:
                            total_freed += f
                    except Exception as e:
                        self.log(f"ERROR in {title}: {e}")
            elapsed = time.time() - t0
            self.log(f">>> [FINISHED] Completed in {elapsed:.2f}s. Space Freed: {total_freed / (1024*1024):.2f} MB <<<")
            self.is_running = False
            on_done()
        threading.Thread(target=worker, daemon=True).start()
# ==================================================================
# CUSTOM PIXEL-ART AVATAR CANVAS & DONUT CHART
# ==================================================================
class AppLogoCanvas(tk.Canvas):
    def __init__(self, parent, size=28, bg="#080808"):
        super().__init__(parent, width=size, height=size, bg=bg, highlightthickness=0, bd=0)
        self.size = size
        self.current_theme = "dark"
        self.draw_logo()
    def set_theme(self, theme):
        self.current_theme = theme
        self.config(bg="#080808" if theme == "dark" else "#F0F0F2")
        self.draw_logo()
    def draw_logo(self):
        self.delete("all")
        s = self.size
        bg_block = "#141414" if self.current_theme == "dark" else "#E2E4E8"
        border_col = "#222222" if self.current_theme == "dark" else "#CBD0D6"
        fg_pixels = "#00F0FF" if self.current_theme == "dark" else "#0078D4"
        self.create_rectangle(1, 1, s-1, s-1, fill=bg_block, outline=border_col, width=1)
        grid = [
            (1,1), (2,1), (5,1), (6,1),
            (1,2), (3,2), (4,2), (6,2),
            (1,3), (6,3),
            (3,4),
            (2,5), (3,5), (4,5),
            (1,6), (2,6), (3,6), (4,6), (5,6), (6,6)
        ]
        cell = s / 8.0
        for gx, gy in grid:
            x0 = gx * cell
            y0 = gy * cell
            self.create_rectangle(x0, y0, x0 + cell - 1, y0 + cell - 1, fill=fg_pixels, outline="")
def get_badge_color(badge_text, theme="dark"):
    b = badge_text.upper()
    if "NVME" in b:
        return "#00F0FF" if theme == "dark" else "#0080FF"
    elif "SATA SSD" in b or "SSD" in b:
        return "#00FF88" if theme == "dark" else "#00A859"
    elif "HDD" in b:
        return "#FFAA00" if theme == "dark" else "#D97706"
    elif "USB" in b:
        return "#D0BCFF" if theme == "dark" else "#7C3AED"
    return "#38B6FF" if theme == "dark" else "#2563EB"
class TerminalDonutChart(tk.Canvas):
    def __init__(self, parent, title="DRIVE C:", badge="NVMe SSD", color=None, theme="dark", **kwargs):
        self.theme = theme
        self.card_bg = "#0C0C0C" if theme == "dark" else "#FFFFFF"
        self.ring_bg = "#1A1A1A" if theme == "dark" else "#E5E7EB"
        self.text_col = "#FFFFFF" if theme == "dark" else "#111827"
        self.sub_col = "#888888" if theme == "dark" else "#4B5563"
        self.border_col = "#1F1F1F" if theme == "dark" else "#D1D5DB"
        super().__init__(parent, bg=self.card_bg, highlightthickness=1, highlightbackground=self.border_col, bd=0, **kwargs)
        self.title_text = title
        self.badge_text = badge
        self.arc_color = color or get_badge_color(badge, theme)
        self.percent = 0
        self.sub_text = "0 GB / 0 GB"
        self.bind("<Configure>", lambda e: self.draw())
    def update_data(self, pct, subtext, badge=None):
        self.percent = max(0, min(100, pct))
        self.sub_text = subtext
        if badge:
            self.badge_text = badge
            self.arc_color = get_badge_color(badge, self.theme)
        self.draw()
    def set_theme(self, theme):
        self.theme = theme
        self.card_bg = "#0C0C0C" if theme == "dark" else "#FFFFFF"
        self.ring_bg = "#1A1A1A" if theme == "dark" else "#E5E7EB"
        self.text_col = "#FFFFFF" if theme == "dark" else "#111827"
        self.sub_col = "#888888" if theme == "dark" else "#4B5563"
        self.border_col = "#1F1F1F" if theme == "dark" else "#D1D5DB"
        self.arc_color = get_badge_color(self.badge_text, theme)
        self.config(bg=self.card_bg, highlightbackground=self.border_col)
        self.draw()
    def draw(self):
        self.delete("all")
        w = self.winfo_width()
        h = self.winfo_height()
        if w < 10 or h < 10:
            return
        self.create_text(18, 22, text=self.title_text, fill=self.text_col, font=("Consolas", 10, "bold"), anchor="w")
        if self.badge_text:
            self.create_text(w - 18, 22, text=f"[{self.badge_text}]", fill=self.arc_color, font=("Consolas", 9, "bold"), anchor="e")
        size = min(w - 50, h - 80)
        if size < 20:
            return
        cx, cy = w / 2, (h / 2) + 6
        r_out = size / 2
        r_in = r_out - 10
        self.create_oval(cx - r_out, cy - r_out, cx + r_out, cy + r_out, outline="", fill=self.ring_bg)
        if self.percent > 0:
            extent = - (self.percent / 100.0) * 359.99
            self.create_arc(cx - r_out, cy - r_out, cx + r_out, cy + r_out, start=90, extent=extent, outline="", fill=self.arc_color)
        self.create_oval(cx - r_in, cy - r_in, cx + r_in, cy + r_in, outline="", fill=self.card_bg)
        self.create_text(cx, cy, text=f"{int(self.percent)}%", fill=self.text_col, font=("Consolas", 15, "bold"))
        self.create_text(cx, h - 14, text=self.sub_text, fill=self.sub_col, font=("Consolas", 8, "bold"))
# ==================================================================
# MAIN UI APPLICATION
# ==================================================================
class NeowCleanerApp(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("Neow Cleaner v3.1")
        self.geometry("1080x740")
        self.minsize(920, 620)
        self.theme_mode = "dark"
        # Apply custom window & taskbar icon
        self.apply_app_icon()
        self.cpu_name, self.gpu_name = detect_hardware_specs()
        self.drives = detect_all_drives()
        self.clean_engine = CleanEngine(self.append_log)
        self.is_elevated = is_admin()
        self.v_shader = tk.BooleanVar(value=True)
        self.v_temp = tk.BooleanVar(value=True)
        self.v_prefetch = tk.BooleanVar(value=True)
        self.v_recycle = tk.BooleanVar(value=True)
        self.v_sys = tk.BooleanVar(value=True)
        self.v_update = tk.BooleanVar(value=True)
        self.v_electron = tk.BooleanVar(value=True)
        self.v_ram = tk.BooleanVar(value=True)
        self.nav_buttons = {}
        self.drive_widgets = []
        self.all_cbs = []
        self.build_ui()
        self.show_page("dashboard")
        
        threading.Thread(target=update_partition_map_background, daemon=True).start()
        self.after(150, self.safe_apply_dwm)
        self.start_telemetry_loop()
    def apply_app_icon(self):
        """Loads app_icon.ico or app_icon.png to remove the default Tk feather logo."""
        try:
            for icon_name in ("app_icon.ico", "icon.ico", "app_icon.png", "icon.png"):
                if os.path.exists(icon_name):
                    if icon_name.endswith(".ico"):
                        self.iconbitmap(icon_name)
                        break
                    elif HAS_PIL and icon_name.endswith(".png"):
                        img = Image.open(icon_name)
                        self._icon_img = ImageTk.PhotoImage(img)
                        self.iconphoto(True, self._icon_img)
                        break
        except Exception:
            pass
    def safe_apply_dwm(self):
        try:
            hwnd = user32.GetParent(self.winfo_id()) or self.winfo_id()
            val = ctypes.c_int(1 if self.theme_mode == "dark" else 0)
            dwmapi.DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, ctypes.byref(val), ctypes.sizeof(val))
            round_val = ctypes.c_int(DWMWCP_ROUND)
            dwmapi.DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, ctypes.byref(round_val), ctypes.sizeof(round_val))
        except Exception:
            pass
    def build_ui(self):
        self.configure(bg="#000000")
        # ---------------- TOP HEADER ----------------
        self.top_bar = tk.Frame(self, bg="#080808", height=44, bd=0, highlightbackground="#161616", highlightthickness=1)
        self.top_bar.pack(side=tk.TOP, fill=tk.X)
        self.logo_canvas = AppLogoCanvas(self.top_bar, size=26, bg="#080808")
        self.logo_canvas.pack(side=tk.LEFT, padx=(12, 6), pady=8)
        self.t_logo = tk.Label(self.top_bar, text="NEOW CLEANER v3.1", font=("Consolas", 10, "bold"), bg="#080808", fg="#00F0FF")
        self.t_logo.pack(side=tk.LEFT, padx=(2, 10), pady=10)
        if self.is_elevated:
            admin_text = "[ ELEVATED / ADMIN ]"
            admin_fg = "#00FF88"
        else:
            admin_text = "[ USER MODE ]"
            admin_fg = "#888888"
        self.admin_lbl = tk.Label(self.top_bar, text=admin_text, font=("Consolas", 9, "bold"), bg="#080808", fg=admin_fg)
        self.admin_lbl.pack(side=tk.LEFT, padx=6)
        if not self.is_elevated:
            self.elevate_btn = tk.Button(
                self.top_bar,
                text="🛡️ ELEVATE TO ADMIN",
                command=elevate_to_admin,
                font=("Consolas", 8, "bold"),
                bg="#0055D4",
                fg="#FFFFFF",
                activebackground="#0070FF",
                activeforeground="#FFFFFF",
                bd=0,
                padx=8,
                pady=2,
                cursor="hand2"
            )
            self.elevate_btn.pack(side=tk.LEFT, padx=8)
        self.theme_btn = tk.Button(
            self.top_bar,
            text="☀️ LIGHT / 🌙 DARK",
            command=self.toggle_theme,
            font=("Consolas", 8, "bold"),
            bg="#161616",
            fg="#CCCCCC",
            activebackground="#252525",
            activeforeground="#FFFFFF",
            bd=0,
            padx=10,
            pady=3,
            cursor="hand2"
        )
        self.theme_btn.pack(side=tk.RIGHT, padx=14)
        # ---------------- MAIN CONTAINER ----------------
        self.wrapper = tk.Frame(self, bg="#000000")
        self.wrapper.pack(side=tk.TOP, fill=tk.BOTH, expand=True)
        # ---------------- SIDEBAR ----------------
        self.sidebar = tk.Frame(self.wrapper, bg="#050505", width=200, bd=0, highlightbackground="#141414", highlightthickness=1)
        self.sidebar.pack(side=tk.LEFT, fill=tk.Y)
        self.sidebar.pack_propagate(False)
        self.menu_hdr = tk.Label(self.sidebar, text=":: NAVIGATION ::", font=("Consolas", 8, "bold"), bg="#050505", fg="#555555")
        self.menu_hdr.pack(anchor="w", padx=16, pady=(16, 12))
        self.create_nav_button("dashboard", "01. DASHBOARD")
        self.create_nav_button("cleaner", "02. SYSTEM CLEANER")
        self.create_nav_button("about", "03. ABOUT SYSTEM")
        # ---------------- CONTENT AREA ----------------
        self.content_area = tk.Frame(self.wrapper, bg="#000000")
        self.content_area.pack(side=tk.LEFT, fill=tk.BOTH, expand=True, padx=16, pady=16)
        self.page_dashboard = tk.Frame(self.content_area, bg="#000000")
        self.page_cleaner = tk.Frame(self.content_area, bg="#000000")
        self.page_about = tk.Frame(self.content_area, bg="#000000")
        self.build_dashboard_page()
        self.build_cleaner_page()
        self.build_about_page()
    def create_nav_button(self, page_id, label):
        btn = tk.Button(
            self.sidebar,
            text=f"  {label}",
            command=lambda: self.show_page(page_id),
            font=("Consolas", 9, "bold"),
            bg="#050505",
            fg="#888888",
            activebackground="#101010",
            activeforeground="#00F0FF",
            anchor="w",
            bd=0,
            padx=14,
            pady=10,
            cursor="hand2"
        )
        btn.pack(fill=tk.X, pady=2)
        self.nav_buttons[page_id] = btn
    def show_page(self, page_id):
        self.current_page = page_id
        for p, b in self.nav_buttons.items():
            if p == page_id:
                b.config(
                    bg="#111111" if self.theme_mode == "dark" else "#E2E8F0",
                    fg="#00F0FF" if self.theme_mode == "dark" else "#0066CC"
                )
            else:
                b.config(
                    bg="#050505" if self.theme_mode == "dark" else "#F1F5F9",
                    fg="#888888" if self.theme_mode == "dark" else "#475569"
                )
        self.page_dashboard.pack_forget()
        self.page_cleaner.pack_forget()
        self.page_about.pack_forget()
        if page_id == "dashboard":
            self.page_dashboard.pack(fill=tk.BOTH, expand=True)
        elif page_id == "cleaner":
            self.page_cleaner.pack(fill=tk.BOTH, expand=True)
        elif page_id == "about":
            self.page_about.pack(fill=tk.BOTH, expand=True)
    # ---------------- DASHBOARD PAGE (FLAWLESS THEME COMPLIANT) ----------------
    def build_dashboard_page(self):
        self.dash_hdr = tk.Frame(self.page_dashboard, bg="#000000")
        self.dash_hdr.pack(side=tk.TOP, fill=tk.X, pady=(0, 10))
        self.dash_title_lbl = tk.Label(self.dash_hdr, text=":: HARDWARE & MULTI-DRIVE DASHBOARD ::", font=("Consolas", 11, "bold"), bg="#000000", fg="#00F0FF")
        self.dash_title_lbl.pack(anchor="w")
        # Scrollable Canvas
        self.dash_canvas = tk.Canvas(self.page_dashboard, bg="#000000", highlightthickness=0, bd=0)
        self.dash_scrollbar = tk.Scrollbar(self.page_dashboard, orient="vertical", command=self.dash_canvas.yview)
        self.scroll_frame = tk.Frame(self.dash_canvas, bg="#000000")
        self.scroll_frame.bind(
            "<Configure>",
            lambda e: self.dash_canvas.configure(scrollregion=self.dash_canvas.bbox("all"))
        )
        self.canvas_window = self.dash_canvas.create_window((0, 0), window=self.scroll_frame, anchor="nw")
        self.dash_canvas.bind("<Configure>", lambda e: self.dash_canvas.itemconfig(self.canvas_window, width=e.width))
        self.dash_canvas.configure(yscrollcommand=self.dash_scrollbar.set)
        self.dash_canvas.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)
        self.dash_scrollbar.pack(side=tk.RIGHT, fill=tk.Y)
        self.dash_canvas.bind_all("<MouseWheel>", lambda e: self.dash_canvas.yview_scroll(int(-1*(e.delta/120)), "units"))
        self.scroll_frame.columnconfigure(0, weight=1, uniform="d_col")
        self.scroll_frame.columnconfigure(1, weight=1, uniform="d_col")
        self.rebuild_drive_grid()
    def rebuild_drive_grid(self):
        for widget in self.scroll_frame.winfo_children():
            widget.destroy()
        self.drive_widgets.clear()
        # Slot 0: RAM Gauge
        self.ram_chart = TerminalDonutChart(
            self.scroll_frame,
            title="SYSTEM RAM",
            badge="DDR MEMORY",
            theme=self.theme_mode,
            height=165
        )
        self.ram_chart.grid(row=0, column=0, padx=6, pady=6, sticky="nsew")
        # Drive Slots
        slot = 1
        for d in self.drives:
            r = slot // 2
            c = slot % 2
            chart = TerminalDonutChart(
                self.scroll_frame,
                title=f"DRIVE {d['letter']}",
                badge=d['tech'],
                theme=self.theme_mode,
                height=165
            )
            chart.grid(row=r, column=c, padx=6, pady=6, sticky="nsew")
            self.drive_widgets.append((d['letter'], chart))
            slot += 1
        # Hardware Identity Card at bottom
        hw_bg = "#0C0C0C" if self.theme_mode == "dark" else "#FFFFFF"
        hw_border = "#1F1F1F" if self.theme_mode == "dark" else "#D1D5DB"
        hw_title_fg = "#00FF88" if self.theme_mode == "dark" else "#008855"
        hw_text_fg = "#DDDDDD" if self.theme_mode == "dark" else "#1F2937"
        hw_row = (slot + 1) // 2
        self.hw_card = tk.Frame(self.scroll_frame, bg=hw_bg, bd=0, highlightbackground=hw_border, highlightthickness=1)
        self.hw_card.grid(row=hw_row, column=0, columnspan=2, padx=6, pady=(10, 6), sticky="nsew")
        self.hw_title_lbl = tk.Label(self.hw_card, text="[ DETECTED HARDWARE & SYSTEM IDENTITY ]", font=("Consolas", 9, "bold"), bg=hw_bg, fg=hw_title_fg)
        self.hw_title_lbl.pack(anchor="w", padx=14, pady=(8, 4))
        self.info_box = tk.Frame(self.hw_card, bg=hw_bg)
        self.info_box.pack(fill=tk.BOTH, expand=True, padx=14, pady=4)
        self.l_col = tk.Frame(self.info_box, bg=hw_bg)
        self.l_col.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)
        self.lbl_cpu = tk.Label(self.l_col, text=f"• CPU ARCHITECTURE : {self.cpu_name}", font=("Consolas", 8), bg=hw_bg, fg=hw_text_fg, anchor="w")
        self.lbl_cpu.pack(fill=tk.X, pady=2)
        self.lbl_gpu = tk.Label(self.l_col, text=f"• GPU CONTROLLER   : {self.gpu_name}", font=("Consolas", 8), bg=hw_bg, fg=hw_text_fg, anchor="w")
        self.lbl_gpu.pack(fill=tk.X, pady=2)
        self.r_col = tk.Frame(self.info_box, bg=hw_bg)
        self.r_col.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)
        d_str = ", ".join([f"{d['letter']} ({d['tech']})" for d in self.drives])
        self.lbl_disks = tk.Label(self.r_col, text=f"• DETECTED VOLUMES : {d_str}", font=("Consolas", 8), bg=hw_bg, fg=hw_text_fg, anchor="w")
        self.lbl_disks.pack(fill=tk.X, pady=2)
        os_str = f"Windows {platform.release()} ({platform.machine()} - Build {platform.version()})"
        self.lbl_os = tk.Label(self.r_col, text=f"• OPERATING SYSTEM : {os_str}", font=("Consolas", 8), bg=hw_bg, fg=hw_text_fg, anchor="w")
        self.lbl_os.pack(fill=tk.X, pady=2)
    # ---------------- SYSTEM CLEANER PAGE ----------------
    def build_cleaner_page(self):
        c_bg = "#000000" if self.theme_mode == "dark" else "#F5F6F8"
        card_bg = "#0C0C0C" if self.theme_mode == "dark" else "#FFFFFF"
        border_col = "#1F1F1F" if self.theme_mode == "dark" else "#D1D5DB"
        self.clean_hdr = tk.Frame(self.page_cleaner, bg=c_bg)
        self.clean_hdr.pack(side=tk.TOP, fill=tk.X, pady=(0, 8))
        self.clean_title_lbl = tk.Label(self.clean_hdr, text=":: SYSTEM CLEANER & MEMORY OPTIMIZER ::", font=("Consolas", 11, "bold"), bg=c_bg, fg="#00F0FF" if self.theme_mode == "dark" else "#0066CC")
        self.clean_title_lbl.pack(anchor="w")
        self.clean_card = tk.Frame(self.page_cleaner, bg=card_bg, bd=0, highlightbackground=border_col, highlightthickness=1)
        self.clean_card.pack(side=tk.TOP, fill=tk.X, pady=(0, 10))
        self.cb_box = tk.Frame(self.clean_card, bg=card_bg)
        self.cb_box.pack(fill=tk.X, padx=16, pady=12)
        self.all_cbs.clear()
        self.make_cb(self.cb_box, "[X] Clean DX9/10/11/12 Shader Caches", self.v_shader, 0, 0)
        self.make_cb(self.cb_box, "[X] Wipe %TEMP% & Windows Temp Files", self.v_temp, 1, 0)
        self.make_cb(self.cb_box, "[X] Purge Windows Prefetch Data", self.v_prefetch, 2, 0)
        self.make_cb(self.cb_box, "[X] Empty Windows Recycle Bin", self.v_recycle, 3, 0)
        self.make_cb(self.cb_box, "[X] Clean System & Thumbnail Caches", self.v_sys, 0, 1)
        self.make_cb(self.cb_box, "[X] Remove Windows Update Staging Files", self.v_update, 1, 1)
        self.make_cb(self.cb_box, "[X] Clear Chromium & Electron Caches", self.v_electron, 2, 1)
        self.make_cb(self.cb_box, "[X] Boost RAM (Flush Working Sets)", self.v_ram, 3, 1)
        self.btn_bar = tk.Frame(self.clean_card, bg=card_bg)
        self.btn_bar.pack(fill=tk.X, padx=16, pady=(0, 12))
        self.clean_btn = tk.Button(
            self.btn_bar,
            text="⚡ CLEAN NOW",
            command=self.start_cleaning,
            font=("Consolas", 9, "bold"),
            bg="#0055D4" if self.theme_mode == "dark" else "#0066CC",
            fg="#FFFFFF",
            activebackground="#0070FF",
            activeforeground="#FFFFFF",
            bd=0,
            padx=18,
            pady=6,
            cursor="hand2"
        )
        self.clean_btn.pack(side=tk.RIGHT, padx=(8, 0))
        self.select_all_btn = tk.Button(
            self.btn_bar,
            text="TOGGLE ALL",
            command=self.toggle_all_options,
            font=("Consolas", 8, "bold"),
            bg="#181818" if self.theme_mode == "dark" else "#E2E8F0",
            fg="#AAAAAA" if self.theme_mode == "dark" else "#334155",
            activebackground="#252525",
            activeforeground="#FFFFFF",
            bd=0,
            padx=12,
            pady=6,
            cursor="hand2"
        )
        self.select_all_btn.pack(side=tk.RIGHT)
        self.log_hdr = tk.Label(self.page_cleaner, text=":: LIVE ENGINE LOG ::", font=("Consolas", 8, "bold"), bg=c_bg, fg="#555555" if self.theme_mode == "dark" else "#64748B")
        self.log_hdr.pack(anchor="w", pady=(4, 2))
        self.log_text = tk.Text(
            self.page_cleaner,
            bg="#050505" if self.theme_mode == "dark" else "#FFFFFF",
            fg="#00FF88" if self.theme_mode == "dark" else "#0F766E",
            insertbackground="#00FF88",
            font=("Consolas", 8),
            bd=0,
            highlightbackground=border_col,
            highlightthickness=1,
            padx=10,
            pady=8
        )
        self.log_text.pack(fill=tk.BOTH, expand=True)
    def make_cb(self, parent, text, var, r, c):
        card_bg = "#0C0C0C" if self.theme_mode == "dark" else "#FFFFFF"
        fg_col = "#DDDDDD" if self.theme_mode == "dark" else "#1F2937"
        sel_col = "#000000" if self.theme_mode == "dark" else "#F1F5F9"
        cb = tk.Checkbutton(
            parent,
            text=text,
            variable=var,
            font=("Consolas", 8),
            bg=card_bg,
            fg=fg_col,
            activebackground=card_bg,
            activeforeground="#00F0FF" if self.theme_mode == "dark" else "#0066CC",
            selectcolor=sel_col,
            bd=0,
            highlightthickness=0,
            cursor="hand2"
        )
        cb.grid(row=r, column=c, sticky="w", padx=10, pady=4)
        self.all_cbs.append(cb)
    def toggle_all_options(self):
        all_on = all([self.v_shader.get(), self.v_temp.get(), self.v_prefetch.get(),
                      self.v_recycle.get(), self.v_sys.get(), self.v_update.get(),
                      self.v_electron.get(), self.v_ram.get()])
        new_val = not all_on
        for v in [self.v_shader, self.v_temp, self.v_prefetch, self.v_recycle,
                  self.v_sys, self.v_update, self.v_electron, self.v_ram]:
            v.set(new_val)
    def append_log(self, text):
        def ui_update():
            t_stamp = time.strftime("%H:%M:%S")
            self.log_text.insert(tk.END, f"[{t_stamp}] {text}\n")
            self.log_text.see(tk.END)
        self.after(0, ui_update)
    def start_cleaning(self):
        opts = {
            "shader": self.v_shader.get(),
            "temp": self.v_temp.get(),
            "prefetch": self.v_prefetch.get(),
            "recycle": self.v_recycle.get(),
            "sys_cache": self.v_sys.get(),
            "update": self.v_update.get(),
            "electron": self.v_electron.get(),
            "ram": self.v_ram.get(),
        }
        self.clean_btn.config(state=tk.DISABLED, text="CLEANING...")
        self.clean_engine.run_cleaning(opts, self.on_clean_done)
    def on_clean_done(self):
        def reset():
            self.clean_btn.config(state=tk.NORMAL, text="⚡ CLEAN NOW")
            self.update_telemetry()
        self.after(0, reset)
    # ---------------- ABOUT PAGE ----------------
    def build_about_page(self):
        abt_bg = "#000000" if self.theme_mode == "dark" else "#F5F6F8"
        card_bg = "#0C0C0C" if self.theme_mode == "dark" else "#FFFFFF"
        border_col = "#1F1F1F" if self.theme_mode == "dark" else "#D1D5DB"
        text_fg = "#CCCCCC" if self.theme_mode == "dark" else "#334155"
        self.abt_hdr = tk.Label(self.page_about, text=":: ABOUT NEOW CLEANER v3.1 ::", font=("Consolas", 11, "bold"), bg=abt_bg, fg="#00F0FF" if self.theme_mode == "dark" else "#0066CC")
        self.abt_hdr.pack(anchor="w", pady=(0, 12))
        self.abt_card = tk.Frame(self.page_about, bg=card_bg, bd=0, highlightbackground=border_col, highlightthickness=1)
        self.abt_card.pack(fill=tk.BOTH, expand=True)
        txt = (
            "NEOW CLEANER - VERSION 3.1\n"
            "High-Performance Standalone Windows Maintenance & Multi-Storage Suite\n\n"
            "Hardware & Storage Architecture:\n"
            "  • Pure Win32 / Storage Bus partition mapping (NVMe SSD, SATA SSD, SATA HDD, USB)\n"
            "  • DirectX 9/10/11/12, AMD, Intel & NVIDIA shader cache engine\n"
            "  • Safe Process Working Set memory trimming via psapi.EmptyWorkingSet\n"
            "  • Dynamic Scrollable 2-Column Responsive Hardware Dashboard\n"
            "  • Real-time DWM Mica & Pure Black / Modern Light High-Contrast Aesthetics\n\n"
            "Crafted for maximum speed, system cleanliness, and zero bloat."
        )
        self.abt_lbl = tk.Label(self.abt_card, text=txt, font=("Consolas", 8), bg=card_bg, fg=text_fg, justify=tk.LEFT, padx=16, pady=16)
        self.abt_lbl.pack(anchor="nw")
    # ---------------- TELEMETRY & THEME SWITCHER ----------------
    def update_telemetry(self):
        r_used, r_avail, r_total, r_pct = get_ram_usage()
        self.ram_chart.update_data(r_pct, f"{r_used:.1f} GB / {r_total:.1f} GB")
        prev_letters = [d['letter'] for d in self.drives]
        self.drives = detect_all_drives()
        new_letters = [d['letter'] for d in self.drives]
        if prev_letters != new_letters:
            self.rebuild_drive_grid()
        drive_lookup = {d['letter']: d for d in self.drives}
        for ltr, chart in self.drive_widgets:
            if ltr in drive_lookup:
                d = drive_lookup[ltr]
                chart.update_data(d['percent'], f"USED: {int(d['used_gb'])}G / FREE: {int(d['free_gb'])}G", d['tech'])
    def start_telemetry_loop(self):
        self.update_telemetry()
        self.after(3000, self.start_telemetry_loop)
    def toggle_theme(self):
        self.theme_mode = "light" if self.theme_mode == "dark" else "dark"
        is_dark = (self.theme_mode == "dark")
        # Color Palette
        bg_main = "#000000" if is_dark else "#F5F6F8"
        bg_side = "#050505" if is_dark else "#F1F5F9"
        bg_top = "#080808" if is_dark else "#E2E8F0"
        card_bg = "#0C0C0C" if is_dark else "#FFFFFF"
        border_col = "#1F1F1F" if is_dark else "#CBD5E1"
        text_fg = "#FFFFFF" if is_dark else "#0F172A"
        sub_fg = "#888888" if is_dark else "#475569"
        accent_fg = "#00F0FF" if is_dark else "#0066CC"
        # 1. Base Windows & Containers
        self.configure(bg=bg_main)
        self.wrapper.configure(bg=bg_main)
        self.sidebar.configure(bg=bg_side, highlightbackground=border_col)
        self.content_area.configure(bg=bg_main)
        self.top_bar.configure(bg=bg_top, highlightbackground=border_col)
        # 2. Top Bar elements
        self.logo_canvas.set_theme(self.theme_mode)
        self.t_logo.configure(bg=bg_top, fg=accent_fg)
        self.admin_lbl.configure(bg=bg_top, fg="#00FF88" if is_dark else "#008855" if self.is_elevated else sub_fg)
        self.theme_btn.configure(
            bg="#161616" if is_dark else "#CBD5E1",
            fg="#CCCCCC" if is_dark else "#1E293B"
        )
        # 3. Sidebar Menu
        self.menu_hdr.configure(bg=bg_side, fg=sub_fg)
        for p, b in self.nav_buttons.items():
            is_active = (getattr(self, 'current_page', 'dashboard') == p)
            b.configure(
                bg=("#111111" if is_dark else "#E2E8F0") if is_active else bg_side,
                fg=accent_fg if is_active else sub_fg
            )
        # 4. Dashboard Canvas & Gauges
        self.page_dashboard.configure(bg=bg_main)
        self.dash_hdr.configure(bg=bg_main)
        self.dash_title_lbl.configure(bg=bg_main, fg=accent_fg)
        self.dash_canvas.configure(bg=bg_main)
        self.scroll_frame.configure(bg=bg_main)
        self.ram_chart.set_theme(self.theme_mode)
        for _, c in self.drive_widgets:
            c.set_theme(self.theme_mode)
        # Bottom Hardware Card
        if hasattr(self, 'hw_card'):
            self.hw_card.configure(bg=card_bg, highlightbackground=border_col)
            self.hw_title_lbl.configure(bg=card_bg, fg="#00FF88" if is_dark else "#008855")
            self.info_box.configure(bg=card_bg)
            self.l_col.configure(bg=card_bg)
            self.r_col.configure(bg=card_bg)
            hw_item_fg = "#DDDDDD" if is_dark else "#1E293B"
            self.lbl_cpu.configure(bg=card_bg, fg=hw_item_fg)
            self.lbl_gpu.configure(bg=card_bg, fg=hw_item_fg)
            self.lbl_disks.configure(bg=card_bg, fg=hw_item_fg)
            self.lbl_os.configure(bg=card_bg, fg=hw_item_fg)
        # 5. Cleaner Page
        self.page_cleaner.configure(bg=bg_main)
        self.clean_hdr.configure(bg=bg_main)
        self.clean_title_lbl.configure(bg=bg_main, fg=accent_fg)
        self.clean_card.configure(bg=card_bg, highlightbackground=border_col)
        self.cb_box.configure(bg=card_bg)
        self.btn_bar.configure(bg=card_bg)
        self.select_all_btn.configure(
            bg="#181818" if is_dark else "#E2E8F0",
            fg="#AAAAAA" if is_dark else "#334155"
        )
        self.log_hdr.configure(bg=bg_main, fg=sub_fg)
        self.log_text.configure(
            bg="#050505" if is_dark else "#FFFFFF",
            fg="#00FF88" if is_dark else "#0F766E",
            highlightbackground=border_col
        )
        for cb in self.all_cbs:
            cb.configure(
                bg=card_bg,
                fg="#DDDDDD" if is_dark else "#1F2937",
                selectcolor="#000000" if is_dark else "#F1F5F9"
            )
        # 6. About Page
        self.page_about.configure(bg=bg_main)
        self.abt_hdr.configure(bg=bg_main, fg=accent_fg)
        self.abt_card.configure(bg=card_bg, highlightbackground=border_col)
        self.abt_lbl.configure(bg=card_bg, fg="#CCCCCC" if is_dark else "#334155")
        self.safe_apply_dwm()
# ==================================================================
# SAFE ENTRY POINT
# ==================================================================
if __name__ == "__main__":
    try:
        app = NeowCleanerApp()
        app.mainloop()
    except Exception as e:
        with open("neow_debug.log", "w") as f:
            traceback.print_exc(file=f)
        ctypes.windll.user32.MessageBoxW(0, f"Error starting Neow Cleaner:\n{e}\n\nSee neow_debug.log for details.", "Neow Cleaner Error", 0x10)