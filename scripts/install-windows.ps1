param(
    [switch]$Build
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$UiSrc = Join-Path $RepoRoot "target\release\urnav-ui.exe"
$CfgSrc = Join-Path $RepoRoot "target\release\urnav-config.exe"

# Stop any running urnav-ui instance so overwriting the binary never hits os error 5
Stop-Process -Name "urnav-ui" -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

if ($Build -or !(Test-Path $UiSrc) -or !(Test-Path $CfgSrc)) {
    Push-Location $RepoRoot
    try {
        cargo build --release --package urnav-ui --package urnav-config
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$BinDir = Join-Path $env:LOCALAPPDATA "UrnavJarvis\bin"
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Urnav Jarvis"
$DesktopDir = [Environment]::GetFolderPath("Desktop")

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null

$UiDst = Join-Path $BinDir "urnav-ui.exe"
$CfgDst = Join-Path $BinDir "urnav-config.exe"
Copy-Item -Force $UiSrc $UiDst
Copy-Item -Force $CfgSrc $CfgDst

$Wsh = New-Object -ComObject WScript.Shell

function New-Shortcut($LinkPath, $TargetPath, $Arguments, $Description) {
    $sc = $Wsh.CreateShortcut($LinkPath)
    $sc.TargetPath = $TargetPath
    if ($Arguments) { $sc.Arguments = $Arguments }
    $sc.WorkingDirectory = $BinDir
    $sc.Description = $Description
    $sc.Save()
}

New-Shortcut (Join-Path $StartMenuDir "Urnav Jarvis.lnk") $UiDst "" "Launch Urnav Jarvis Dynamic Island"
New-Shortcut (Join-Path $StartMenuDir "Urnav Jarvis Settings.lnk") $CfgDst "" "Configure Urnav Jarvis"
New-Shortcut (Join-Path $DesktopDir "Urnav Jarvis.lnk") $UiDst "" "Launch Urnav Jarvis Dynamic Island"

# Register autostart cleanly via HKCU Run (no Admin required)
Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "UrnavJarvis" -Value "`"$UiDst`""

# Launch silently so everything works immediately with no extra steps
Start-Process $UiDst -WorkingDirectory $BinDir

Write-Host "Installed Urnav Jarvis to $BinDir, added Start Menu + Desktop shortcuts, enabled login autostart, and launched urnav-ui.exe."
