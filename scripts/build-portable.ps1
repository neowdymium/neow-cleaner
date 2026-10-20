<#
.SYNOPSIS
    Builds the portable Neow Cleaner release.

.DESCRIPTION
    Produces a self-sufficient portable folder:

        dist\Neow Cleaner\
            Neow Cleaner.exe        the complete application
            resources\              icons and other optional assets
            modules\                encrypted, pluggable module packs

    The executable embeds the whole web interface, so the folder needs
    nothing else: no runtime, no interpreter, no helper scripts. The
    machine only needs Windows itself and the Microsoft Edge WebView2
    Runtime (the Chromium engine), which ships with Windows 10/11.

    A ZIP archive of the same folder is written next to it, together with
    its SHA-256 checksum, so the release can be dropped into an installer
    or uploaded as a single download.

.PARAMETER SkipFrontend
    Reuse the existing frontend\dist build instead of rebuilding it.

.PARAMETER SkipBackend
    Reuse the existing Rust release build instead of rebuilding it.

.PARAMETER SkipArchive
    Do not write the ZIP archive and the checksum file.

.PARAMETER ModulePack
    Path to a JSON module pack that is encrypted into the release.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build-portable.ps1
#>
[CmdletBinding()]
param(
    [switch] $SkipFrontend,
    [switch] $SkipBackend,
    [switch] $SkipArchive,
    [string] $ModulePack = ""
)

$ErrorActionPreference = "Stop"

# Block: Resolve every path from the script location, so the script works
# from any working directory.
$root = Split-Path -Parent $PSScriptRoot
$frontend = Join-Path $root "frontend"
$tauri = Join-Path $root "src-tauri"
$dist = Join-Path $root "dist\Neow Cleaner"
$exeName = "Neow Cleaner.exe"

function Write-Step($message) {
    Write-Host ""
    Write-Host "==> $message" -ForegroundColor Cyan
}

function Write-Size($label, $bytes) {
    $mb = [math]::Round($bytes / 1MB, 2)
    Write-Host ("    {0,-28} {1,8:N2} MB" -f $label, $mb) -ForegroundColor DarkGray
}

Write-Step "Cleaning the previous release"
if (Test-Path $dist) {
    # Block: The folder cannot always be removed — a running copy of the
    # application, a file watcher or a shell that still has it as its
    # working directory keeps a handle on it. Its *contents* are cleared
    # instead, so no stale file survives in the release.
    try {
        Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction Stop
    } catch {
        Write-Host "    the folder is in use - its contents are cleared instead" -ForegroundColor Yellow
        Get-ChildItem -LiteralPath $dist -Force -ErrorAction SilentlyContinue | ForEach-Object {
            Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
New-Item -ItemType Directory -Path $dist -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $dist "resources") -Force | Out-Null

if (-not $SkipFrontend) {
    Write-Step "Building the frontend"
    Push-Location $frontend
    try {
        npm run check
        if ($LASTEXITCODE -ne 0) { throw "the frontend build failed" }
    } finally {
        Pop-Location
    }
} else {
    Write-Step "Skipping the frontend build"
}

if (-not $SkipBackend) {
    Write-Step "Building the Rust backend (release)"
    Push-Location $tauri
    try {
        # Block: The offline build is the fast path - every crate is already
        # in the local registry. If something is missing from the cache, the
        # build falls back to the network instead of failing outright.
        cargo build --release --offline
        if ($LASTEXITCODE -ne 0) {
            Write-Host "    the offline build could not be satisfied - retrying with network access" -ForegroundColor Yellow
            cargo build --release
        }
        if ($LASTEXITCODE -ne 0) { throw "the Rust build failed" }
    } finally {
        Pop-Location
    }
} else {
    Write-Step "Skipping the Rust build"
}

Write-Step "Assembling the portable release"
$built = Join-Path $tauri "target\release\neow-cleaner.exe"
if (-not (Test-Path $built)) { throw "the release binary was not found at $built" }

Copy-Item -LiteralPath $built -Destination (Join-Path $dist $exeName) -Force

# The application icon and the menu glyphs travel with the release.
$iconDir = Join-Path $root "icon"
if (Test-Path (Join-Path $iconDir "app_icon.ico")) {
    Copy-Item -LiteralPath (Join-Path $iconDir "app_icon.ico") -Destination (Join-Path $dist "resources\app_icon.ico") -Force
}
if (Test-Path (Join-Path $iconDir "app_icon.png")) {
    Copy-Item -LiteralPath (Join-Path $iconDir "app_icon.png") -Destination (Join-Path $dist "resources\app_icon.png") -Force
}

# Block: Encrypt the module pack (optional).
$packPath = $ModulePack
if (-not $packPath) {
    $default = Join-Path $root "modules\module-pack.json"
    if (Test-Path $default) { $packPath = $default }
}
if ($packPath) {
    Write-Step "Encrypting the module pack"
    # Block: The application is a GUI-subsystem binary, so the call operator
    # neither waits for it nor sets `$LASTEXITCODE`. `Start-Process -Wait`
    # does both and reports the real exit code. The arguments are quoted
    # explicitly - `Start-Process` does not do that on its own, and the paths
    # contain spaces.
    $seal = Start-Process -FilePath (Join-Path $dist $exeName) `
        -ArgumentList @("--seal-module", "`"$packPath`"", "`"$dist`"") `
        -NoNewWindow -Wait -PassThru
    if ($seal.ExitCode -ne 0) {
        throw "the module pack could not be encrypted (exit code $($seal.ExitCode))"
    }
    $sealed = Join-Path $dist "modules\modules.dat"
    if (-not (Test-Path $sealed)) {
        throw "the module pack was not written to $sealed"
    }
}

Write-Step "Release summary"
$total = 0
Get-ChildItem -LiteralPath $dist -Recurse -File | ForEach-Object {
    $total += $_.Length
}
Write-Size "executable" (Get-Item (Join-Path $dist $exeName)).Length
Write-Size "total on disk" $total

# Block: Package the folder into a single archive so the release can be
# uploaded as one download or embedded in an installer.
if (-not $SkipArchive) {
    Write-Step "Writing the release archive"
    # Block: The product version is the one in the PE version string
    # (4.1.0.1) - the Tauri manifest only carries the semver (4.1.0).
    $version = "0.0.0.0"
    $rcFile = Join-Path $root "resources\neow-cleaner.rc"
    if (Test-Path $rcFile) {
        $match = Select-String -LiteralPath $rcFile -Pattern '^\s*FILEVERSION\s+([\d,]+)' |
            Select-Object -First 1
        if ($match) {
            $version = ($match.Matches[0].Groups[1].Value -split ",") -join "."
        }
    }
    $archive = Join-Path $root ("dist\Neow Cleaner v{0}.zip" -f $version)
    if (Test-Path $archive) { Remove-Item -LiteralPath $archive -Force }
    Compress-Archive -Path (Join-Path $dist "*") -DestinationPath $archive -CompressionLevel Optimal
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    $hashFile = "$archive.sha256"
    Set-Content -LiteralPath $hashFile -Value "$hash  $(Split-Path -Leaf $archive)" -Encoding ascii
    Write-Size "archive" (Get-Item $archive).Length
    Write-Host ""
    Write-Host "    $archive" -ForegroundColor Green
    Write-Host "    SHA-256 $hash" -ForegroundColor DarkGray
}

Write-Host ""
Write-Host "    $dist" -ForegroundColor Green
Write-Host ""
Write-Host "    The folder is self-sufficient: it contains no interpreter, no" -ForegroundColor DarkGray
Write-Host "    helper script and no runtime. Copy it anywhere and run it." -ForegroundColor DarkGray
