param(
    [switch]$Build
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$UiSrc = Join-Path $RepoRoot "target\release\urnav-ui.exe"
$CfgSrc = Join-Path $RepoRoot "target\release\urnav-config.exe"

if ($Build -or !(Test-Path $UiSrc) -or !(Test-Path $CfgSrc)) {
    Push-Location $RepoRoot
    try {
        cargo build --release --package urnav-ui --package urnav-config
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

Write-Host "Installed Urnav Jarvis to $BinDir, added Start Menu + Desktop shortcuts, and enabled login autostart."
