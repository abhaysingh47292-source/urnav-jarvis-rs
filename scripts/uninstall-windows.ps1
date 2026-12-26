param(
    [switch]$Purge
)

$ErrorActionPreference = "Stop"

Get-Process -Name "urnav-ui" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "UrnavJarvis" -ErrorAction SilentlyContinue

$InstallDir = Join-Path $env:LOCALAPPDATA "UrnavJarvis"
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Urnav Jarvis"
$DesktopLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "Urnav Jarvis.lnk"

Remove-Item -Force $DesktopLink -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $StartMenuDir -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $InstallDir -ErrorAction SilentlyContinue

if ($Purge) {
    $CfgDir = Join-Path $env:APPDATA "urnav-jarvis"
    Remove-Item -Recurse -Force $CfgDir -ErrorAction SilentlyContinue
    Write-Host "Uninstalled Urnav Jarvis and purged %APPDATA%\urnav-jarvis."
} else {
    Write-Host "Uninstalled Urnav Jarvis (preserved %APPDATA%\urnav-jarvis)."
}
