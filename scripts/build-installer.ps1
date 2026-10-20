<#
.SYNOPSIS
    Builds the Neow Cleaner installer.

.DESCRIPTION
    Produces a single self-sufficient installer executable:

        dist\Neow Cleaner Setup\Neow Cleaner Setup.exe

    The installer carries the portable application inside itself — the build
    script embeds the folder `dist\Neow Cleaner` into the binary — so the
    installer is the only file that has to be distributed.

    The very same executable is the uninstaller: the installer copies itself
    next to the application under the name `Uninstall Neow Cleaner.exe`, and
    the role is derived from the file name.

.PARAMETER SkipFrontend
    Reuse the existing installer\dist build instead of rebuilding it.

.PARAMETER SkipBackend
    Reuse the existing Rust release build instead of rebuilding it.

.PARAMETER TargetDir
    The Cargo target directory. Point it at a drive with free space when the
    system drive is tight.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
#>
[CmdletBinding()]
param(
    [switch] $SkipFrontend,
    [switch] $SkipBackend,
    [string] $TargetDir = ""
)

$ErrorActionPreference = "Stop"

# Block: Resolve every path from the script location, so the script works
# from any working directory.
$root = Split-Path -Parent $PSScriptRoot
$installer = Join-Path $root "installer"
$tauri = Join-Path $installer "src-tauri"
$out = Join-Path $root "dist\Neow Cleaner Setup"
$exeName = "Neow Cleaner Setup.exe"

function Write-Step($message) {
    Write-Host ""
    Write-Host "==> $message" -ForegroundColor Cyan
}

function Write-Size($label, $bytes) {
    $mb = [math]::Round($bytes / 1MB, 2)
    Write-Host ("    {0,-28} {1,8:N2} MB" -f $label, $mb) -ForegroundColor DarkGray
}

# Block: The portable application is the payload of the installer. Without it
# the installer would be empty, so the build stops right here.
$payload = Join-Path $root "dist\Neow Cleaner\Neow Cleaner.exe"
if (-not (Test-Path $payload)) {
    throw "the portable application was not found at $payload - run scripts\build-portable.ps1 first"
}

if (-not $TargetDir) {
    $TargetDir = Join-Path $tauri "target"
}
New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null
$env:CARGO_TARGET_DIR = $TargetDir

# Block: The Cargo target directory is the largest thing this build
# produces. When the drive is tight the build dies with a confusing
# "not enough space on the disk" error, so it is checked up front.
$drive = (Get-Item -LiteralPath $TargetDir).PSDrive
$free = [math]::Round($drive.Free / 1GB, 2)
if ($free -lt 4) {
    Write-Host "    warning: only $free GB free on $($drive.Name): - the build may run out of space." -ForegroundColor Yellow
    Write-Host "    Use -TargetDir to point the build at a drive with more room." -ForegroundColor Yellow
}

Write-Step "Cleaning the previous installer"
if (Test-Path $out) { Remove-Item -LiteralPath $out -Recurse -Force }
New-Item -ItemType Directory -Path $out -Force | Out-Null

if (-not $SkipFrontend) {
    Write-Step "Building the installer interface"
    Push-Location $installer
    try {
        npm run typecheck
        if ($LASTEXITCODE -ne 0) { throw "the installer interface did not type-check" }
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "the installer interface failed to build" }
    } finally {
        Pop-Location
    }
} else {
    Write-Step "Skipping the installer interface build"
}

if (-not $SkipBackend) {
    Write-Step "Building the installer (release)"
    Push-Location $tauri
    try {
        cargo build --release --offline
        if ($LASTEXITCODE -ne 0) {
            Write-Host "    the offline build could not be satisfied - retrying with network access" -ForegroundColor Yellow
            cargo build --release
        }
        if ($LASTEXITCODE -ne 0) { throw "the installer build failed" }
    } finally {
        Pop-Location
    }
} else {
    Write-Step "Skipping the installer build"
}

Write-Step "Assembling the installer"
$built = Join-Path $TargetDir "release\neow-cleaner-setup.exe"
if (-not (Test-Path $built)) { throw "the installer binary was not found at $built" }
Copy-Item -LiteralPath $built -Destination (Join-Path $out $exeName) -Force

# Block: The uninstaller is the very same binary under another name, so both
# halves always match.
Copy-Item -LiteralPath (Join-Path $out $exeName) -Destination (Join-Path $out "Uninstall Neow Cleaner.exe") -Force

$hash = (Get-FileHash -LiteralPath (Join-Path $out $exeName) -Algorithm SHA256).Hash
Set-Content -LiteralPath (Join-Path $out "$exeName.sha256") -Value "$hash  $exeName" -Encoding ascii

Write-Step "Installer summary"
Write-Size "installer" (Get-Item (Join-Path $out $exeName)).Length
Write-Size "payload" (Get-Item $payload).Length
Write-Host ""
Write-Host "    $out" -ForegroundColor Green
Write-Host "    SHA-256 $hash" -ForegroundColor DarkGray
Write-Host ""
Write-Host "    The installer is a single file: the application travels inside" -ForegroundColor DarkGray
Write-Host "    it. Run it, choose a folder, and the application is installed." -ForegroundColor DarkGray
