# Run in Windows x64 PowerShell only, after packing. All scenarios use a
# private desktop. No running installation, network or user profile is used.
param(
  [Parameter(Mandatory=$true)][string]$Package,
  [Parameter(Mandatory=$true)][string]$Driver,
  [ValidateSet('success','rollback','no-ack')][string[]]$Scenarios=@('success','rollback','no-ack')
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$bundle = (Resolve-Path -LiteralPath $Package).Path
$binary = (Resolve-Path -LiteralPath $Driver).Path
$checks = (Resolve-Path -LiteralPath (Join-Path $root 'checks')).Path
$dist = Join-Path $bundle 'LumaDock'
$zips = @(Get-ChildItem -LiteralPath $bundle -File -Filter 'LumaDock-*-win-x64.zip')
if ($zips.Count -ne 1) { throw 'Pass the directory which contains one portable ZIP and LumaDock/' }
$hash = (Get-FileHash -LiteralPath $zips[0].FullName -Algorithm SHA256).Hash
if ($hash -ne ((Get-Content -LiteralPath ($zips[0].FullName+'.sha256') -Raw) -split '\s+')[0]) {
  throw 'Package checksum mismatch'
}
$symbols = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($binary))
foreach ($token in 'LUMA_SWITCH_TEST','--rehearse-handoff','LUMA_BENCH_DIR') {
  if (!$symbols.Contains($token)) { throw 'Expected a validation executable built with --features verification' }
}
if ($Scenarios -contains 'no-ack' -and !$symbols.Contains('no-ack')) { throw 'Rebuild the verification driver to test a missing startup receipt' }
$symbols=$null
if (-not ('LumaTestDesktop' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'TestDesktop.cs') }
$oldProfile=$env:LUMA_BENCH_DIR
$oldMode=$env:LUMA_SWITCH_TEST
try {
  foreach ($mode in $Scenarios) {
    $sandbox = Join-Path $checks ('handoff-'+$mode+'-'+[guid]::NewGuid().ToString('N').Substring(0,10))
    $copy = Join-Path $sandbox 'copy'
    $app = Join-Path $copy 'resources\app'
    $profile = Join-Path $sandbox 'profile'
    $null = New-Item -Path $profile -ItemType Directory
    Copy-Item -LiteralPath $dist -Destination $copy -Recurse
    Copy-Item -LiteralPath $zips[0].FullName -Destination (Join-Path $sandbox 'fixture.zip')
    $exe = Join-Path $copy 'LumaDock.exe'
    Copy-Item -LiteralPath $binary -Destination $exe -Force
    $null = New-Item -Path (Join-Path $app 'before-test') -ItemType File
    $icons = Join-Path $app 'personal-icons'
    $null = New-Item -Path $icons -ItemType Directory
    Copy-Item -LiteralPath (Join-Path $root 'luma.png') -Destination (Join-Path $icons 'example.png')
    $env:LUMA_BENCH_DIR=$profile
    $env:LUMA_SWITCH_TEST=$mode
    Write-Output $sandbox
    [LumaTestDesktop]::Run($exe,'LumaDock.exe --rehearse-handoff',$copy,$profile,$false,60,$true)
    $name=Get-Content -LiteralPath (Join-Path $profile 'work.txt') -Raw
    if ($name -cnotmatch '^\.luma-update-[a-zA-Z0-9]{6}$') { throw 'Invalid handoff id' }
    $staging=Join-Path $copy $name
    $timing=Join-Path $profile 'timing.json'
    $watch=[Diagnostics.Stopwatch]::StartNew()
    do {
      if ($watch.Elapsed.TotalSeconds -gt 135) { throw "Timeout after $mode" }
      Start-Sleep -Milliseconds 250
    } until ((Test-Path -LiteralPath $timing) -and !(Get-Process -Name LumaDock -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }))
    $result=Get-Content -LiteralPath $timing -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($result.error) { throw $result.error }
    if ($result.passed -lt 200) { throw 'Relaunched app did not finish UI smoke checks' }
    $expectSuccess=($mode -eq 'success')
    foreach ($flag in 'commit','waiting') {
      if (!(Test-Path -LiteralPath (Join-Path $staging $flag))) { throw "Missing $flag in $mode" }
    }
    if ((Test-Path -LiteralPath (Join-Path $staging 'started')) -ne $expectSuccess -or
        (Test-Path -LiteralPath (Join-Path $staging 'failure.log')) -eq $expectSuccess -or
        (Test-Path -LiteralPath (Join-Path $app 'before-test')) -eq $expectSuccess) {
      throw "Unexpected files after $mode"
    }
    if (!$expectSuccess) {
      $failure = Get-Content -LiteralPath (Join-Path $staging 'failure.log') -Raw -Encoding UTF8
      $reason = if ($mode -eq 'no-ack') { 'New version failed to start' } else { 'Win32Exception' }
      if (!$failure.Contains($reason)) { throw "Unexpected rollback reason for $mode" }
    }
    if ((Get-FileHash -LiteralPath (Join-Path $icons 'example.png')).Hash -ne
        (Get-FileHash -LiteralPath (Join-Path $root 'luma.png')).Hash) { throw 'User icon lost' }
    if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath $binary).Hash) {
      throw 'Unexpected executable'
    }
    Write-Output ("PASS $mode with "+$result.passed+" UI steps after relaunch")
  }
} finally {
  $env:LUMA_BENCH_DIR=$oldProfile
  $env:LUMA_SWITCH_TEST=$oldMode
}
