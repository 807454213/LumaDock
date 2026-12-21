# Recreate the Electron reference from the exact tree, with the same
# node_modules as this worktree. Use a verification build for the new app.
param(
  [ValidateRange(1,10)][int]$Rounds=3,
  [string]$ExePath,
  [switch]$SkipReferenceBuild,
  [string]$ElectronRoot
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$ref='104824dc616305a43512517a8a59b64fd97e1243'
if (!$ExePath) { $ExePath = Join-Path $root 'desktop-gdi\target\release\LumaDock.exe' }
$exe=(Resolve-Path -LiteralPath $ExePath).Path
if (![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains('LUMA_BENCH_DIR')) {
  throw 'Expected a driver built with npm run smoke -- --public'
}
if (!(Test-Path -LiteralPath (Join-Path $root 'node_modules\electron\dist\electron.exe'))) {
  throw 'Install the Electron development dependency for the reference run.'
}
$report = Join-Path $root ('checks\comparison-'+[guid]::NewGuid().ToString('N').Substring(0,8))
$null = New-Item -ItemType Directory -Path $report
Write-Output $report
if ($SkipReferenceBuild) {
  if (!$ElectronRoot) { throw 'Specify the prepared Electron reference directory' }
  $baseline = (Resolve-Path -LiteralPath $ElectronRoot).Path
} else {
  $baseline = Join-Path $report 'reference'
  $archive = Join-Path $report 'v0175.zip'
  git -C $root archive --format=zip -o $archive $ref
  if ($LASTEXITCODE) { throw 'Missing v0.17.5 commit. Use a full Git checkout.' }
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  [IO.Compression.ZipFile]::ExtractToDirectory($archive,$baseline)
  Copy-Item -LiteralPath (Join-Path $root 'scripts\bench-electron.cjs') -Destination (Join-Path $baseline 'scripts')
  Push-Location -LiteralPath $baseline
  try {
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\build-native.ps1
    if ($LASTEXITCODE) { throw 'Cannot build the original native helpers' }
    node (Join-Path $root 'node_modules\vite\bin\vite.js') build
    if ($LASTEXITCODE) { throw 'Cannot build the original frontend' }
  } finally { Pop-Location }
}
if ((Get-FileHash -LiteralPath (Join-Path $baseline 'scripts\bench-electron.cjs')).Hash -ne
    (Get-FileHash -LiteralPath (Join-Path $root 'scripts\bench-electron.cjs')).Hash) {
  throw 'Outdated reference driver'
}
$dirs = @()
foreach ($index in 1..$Rounds) {
  # Alternate the ordering, so the same build does not always run first.
  $order = if ($index % 2) {
    @('electron','desktop','desktop-flat','electron-flat')
  } else { @('electron-flat','desktop-flat','desktop','electron') }
  foreach ($item in $order) {
    $flat=$item.EndsWith('-flat')
    $argsForRun=@{ Mode=$item.Split('-')[0]; Flat=$flat; Music=$flat }
    if ($argsForRun.Mode -eq 'desktop') { $argsForRun.ExePath=$exe }
    else { $argsForRun.ElectronRoot=$baseline }
    $result=& (Join-Path $root 'scripts\measure-desktop.ps1') @argsForRun
    $dir=$result[0]
    $dirs+=$dir
    Add-Content -LiteralPath (Join-Path $report 'runs.txt') -Value $dir -Encoding UTF8
    Write-Output $dir
    $result | Where-Object { $_.phase } | ForEach-Object { "$($_.phase) $($_.pwsMiB) / $($_.privateMiB) MiB" }
  }
}
$json = node (Join-Path $root 'scripts\desktop-report.mjs') @dirs
if ($LASTEXITCODE) { throw 'Invalid process or timing sample' }
[IO.File]::WriteAllText((Join-Path $report 'summary.json'),($json -join [Environment]::NewLine),[Text.UTF8Encoding]::new($false))
Write-Output (Join-Path $report 'summary.json')
