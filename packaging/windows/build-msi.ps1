# Builds UrnavJarvis-v2.0.0-x64.msi on Windows 11 using WiX v4+ (`wix build`).
param(
    [switch]$SkipBuild
)
$ErrorActionPreference = "Stop"
$Root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$OutDir = Join-Path $Root "dist\windows"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

if (-not $SkipBuild) {
    Write-Host "[1/2] Building release Windows binaries (LTO + strip)..."
    cargo build --release --manifest-path (Join-Path $Root "Cargo.toml") -p urnav-ui -p urnav-config
}

$UiExe = Join-Path $Root "target\release\urnav-ui.exe"
$CfgExe = Join-Path $Root "target\release\urnav-config.exe"
$Wxs = Join-Path $PSScriptRoot "urnav-jarvis.wxs"
$Msi = Join-Path $OutDir "UrnavJarvis-v2.0.0-x64.msi"

if (Get-Command wix -ErrorAction SilentlyContinue) {
    Write-Host "[2/2] Packaging MSI with WiX..."
    wix build $Wxs -d UiExe="$UiExe" -d CfgExe="$CfgExe" -o $Msi
    Write-Host "Created $Msi"
} else {
    Write-Host "Built binaries cleanly. Install WiX v4 (`dotnet tool install -g wix`) to emit $Msi"
}
