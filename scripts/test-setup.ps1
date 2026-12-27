param([string]$PackageDir)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$v = (Get-Content (Join-Path $root 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
if (!$PackageDir) { $PackageDir = Join-Path $root "release\rust-$v" }
$PackageDir = (Resolve-Path -LiteralPath $PackageDir).Path
$zip = Join-Path $PackageDir "LumaDock-$v-win-x64.zip"
$setup = Join-Path $PackageDir "LumaDock-$v-Setup-x64.exe"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6D235621-7F9E-4384-892D-B87857BC7927}_is1'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Read-StartupEntry {
    (Get-ItemProperty -LiteralPath $run -Name 'LumaDock.Desktop' -ErrorAction SilentlyContinue).'LumaDock.Desktop'
}
function Invoke-Checked([string]$File, [string[]]$Options) {
    $proc = Start-Process -FilePath $File -ArgumentList $Options -WindowStyle Hidden -PassThru
    if (!$proc.WaitForExit(60000) -or $proc.ExitCode -ne 0) { throw "Failed $File ($($proc.ExitCode))" }
}
if (Test-Path -LiteralPath $key) { throw 'Installer edition already registered. Use a clean test account.' }
foreach ($file in @($zip, $setup)) {
    $line = (Get-Content -LiteralPath "$file.sha256" -Raw).Trim()
    if ($line -ne ((Get-FileHash -LiteralPath $file).Hash + '  ' + (Split-Path $file -Leaf))) {
        throw "Invalid checksum for $file"
    }
}

$startup = Read-StartupEntry
$group = 'LumaSetupTest-' + [Guid]::NewGuid().ToString('N')
$work = Join-Path (Join-Path $root 'checks') $group
$target = Join-Path $work 'Luma Dock'
$source = Join-Path $work 'reference'
$programs = [Environment]::GetFolderPath('Programs')
$link = Join-Path $programs 'Luma Dock\Luma Dock.lnk'
if (Test-Path -LiteralPath $link) { throw 'Existing shortcut. Use a clean test account.' }
$exe = Join-Path $target 'LumaDock.exe'
$uninstall = Join-Path $target 'unins000.exe'
$options = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/DIR="' + $target + '"'),
    '/MERGETASKS=!desktopicon')
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::ExtractToDirectory($zip, $source)
function Test-Installed {
    $entry = Get-ItemProperty -LiteralPath $key
    if ($entry.InstallLocation.TrimEnd('\') -ne $target -or $entry.DisplayVersion -ne $v -or
        $entry.UninstallString.Trim('"') -ne $uninstall) { throw 'Wrong uninstall registration' }
    if (!(Test-Path -LiteralPath $link) -or
        (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -ne $exe) {
        throw 'Wrong Start Menu shortcut'
    }
    $files = Get-ChildItem -LiteralPath $source -Recurse -File
    foreach ($item in $files) {
        $installed = $target + $item.FullName.Substring($source.Length)
        if ((Get-FileHash -LiteralPath $installed).Hash -ne (Get-FileHash -LiteralPath $item.FullName).Hash) {
            throw "File mismatch $installed"
        }
    }
    Invoke-Checked $exe @('--check-install')
    Write-Host "Setup $v, $($files.Count) files identical, shortcut, registration and readiness OK"
}
try {
    Invoke-Checked $setup ($options + ('/LOG="' + $work + '\install.log"'))
    Test-Installed
    $icons = Join-Path $target 'resources\app\personal-icons'
    [void](New-Item -ItemType Directory -Path $icons)
    $custom = Join-Path $icons 'test.png'
    $image = Join-Path $root 'luma.png'
    Copy-Item -LiteralPath $image -Destination $custom
    [IO.File]::WriteAllText((Join-Path $target 'LICENSE'), 'repair fixture')
    Invoke-Checked $setup ($options + ('/LOG="' + $work + '\repair.log"'))
    Test-Installed
    if ((Get-FileHash $custom).Hash -ne (Get-FileHash $image).Hash) { throw 'Custom icon changed' }
} finally {
    if ((Test-Path -LiteralPath $uninstall) -and (Test-Path -LiteralPath $key) -and
        (Get-ItemProperty -LiteralPath $key).InstallLocation.TrimEnd('\') -eq $target) {
        Invoke-Checked $uninstall @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="' + $work + '\uninstall.log"'))
        # The temporary uninstaller removes its launcher only after that process exits.
        for ($i = 0; $i -lt 100 -and (Test-Path -LiteralPath $uninstall); $i++) {
            Start-Sleep -Milliseconds 100
        }
    }
}
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $link) -or
    (Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $uninstall) -or
    (Read-StartupEntry) -ne $startup -or (Get-FileHash $custom).Hash -ne (Get-FileHash $image).Hash) {
    throw 'Uninstall, custom files or startup state mismatch'
}
Write-Host "Repair, uninstall and user data checks passed. Logs in $work"
