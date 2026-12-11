$ErrorActionPreference = 'Stop'
$native = Join-Path $PSScriptRoot '..\native'
foreach ($script in @('build.ps1','build-bar.ps1','build-controls.ps1','build-audio.ps1','build-displays.ps1','build-power.ps1','build-wifi.ps1','build-bluetooth.ps1','build-hotspot.ps1','build-media.ps1','build-updater.ps1')) {
    Write-Host "Compiling $script"
    & (Join-Path $native $script)
}
