# A separate window station desktop, a private profile and read-only devices.
# All output is confined to a new subdirectory of checks/.
param([ValidateSet("electron","desktop","smoke","drag","dock","edges","stress","electron-stress")][string]$Mode="desktop", [switch]$Flat,[switch]$Dev,[string]$ExePath,[string]$ElectronRoot,[switch]$Music,[switch]$Compat,[switch]$LongIdle,[switch]$Warp)
$ErrorActionPreference='Stop'
$electron=$Mode -in @('electron','electron-stress')
$stress=$Mode -in @('stress','electron-stress')
if ($LongIdle -and !$stress) { throw '-LongIdle requires stress or electron-stress' }
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cwd=$root
$caseName=if ($Flat) {"transparent"} else {"glass"}
if($Music) {
  if ($Mode -eq 'smoke') {throw 'Use -Music only for read-only benchmarks'}
  $caseName+='Music'
}
if($Compat) {
  if($electron){throw 'The Electron reference always uses the original helpers'}
  $caseName+='Compat'
}
$dir=Join-Path $root ("checks\"+$Mode+"-"+$caseName+"-"+[guid]::NewGuid().ToString("N").Substring(0,8))
$null=New-Item -ItemType Directory -Path $dir
if ($electron) {
  if ($ElectronRoot) {
    $cwd=(Resolve-Path -LiteralPath $ElectronRoot).Path
    if (-not (Test-Path -LiteralPath (Join-Path $cwd 'scripts/bench-electron.cjs'))) {throw 'Missing Electron benchmark driver'}
  }
  $exe=(Resolve-Path -LiteralPath (Join-Path $root 'node_modules\electron\dist\electron.exe')).Path
  $line='electron.exe scripts/bench-electron.cjs --smoke-test'
} else {
  $build=if($Dev){'debug'}else{'release'}
  if(-not $ExePath){$ExePath=Join-Path $root "desktop-gdi\target\$build\LumaDock.exe"}
  $exe=(Resolve-Path -LiteralPath $ExePath).Path
  $line=if($Mode -eq 'smoke') {'LumaDock.exe --smoke-test'} else {'LumaDock.exe --benchmark'}
  if ($Mode -eq 'edges') {$line='LumaDock.exe --smoke-test --edge-check'}
  if ($Mode -eq 'drag') {$line+=' --drag-benchmark'}
  if ($Mode -eq 'dock') {$line+=' --dock-benchmark'}
  if ($Compat) {$line+=' --compat-helpers'}
}
if ($stress) {$line+=' --stress-panels'}
if ($LongIdle) {$line+=' --long-idle'}
if (-not ('LumaTestDesktop' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'TestDesktop.cs') }
$oldDir=$env:LUMA_BENCH_DIR
$oldFlat=$env:LUMA_FLAT
$oldMusic=$env:LUMA_MUSIC
$oldWarp=$env:LUMA_WARP
Write-Output $dir
try {
  $env:LUMA_BENCH_DIR=$dir
  if ($Warp) {$env:LUMA_WARP='1'}
  $env:LUMA_FLAT=if($Flat){'1'}else{'0'}
  $env:LUMA_MUSIC=if($Music){'1'}else{'0'}
  $limit=if ($LongIdle) {480} else {240}
  [LumaTestDesktop]::Run($exe,$line,$cwd,$dir,($Mode -ne 'smoke'),$limit)
} finally {
  $env:LUMA_BENCH_DIR=$oldDir
  $env:LUMA_FLAT=$oldFlat
  $env:LUMA_MUSIC=$oldMusic
  $env:LUMA_WARP=$oldWarp
}
$timing=Get-Content -LiteralPath (Join-Path $dir 'timing.json') -Raw -Encoding UTF8|ConvertFrom-Json
if ($timing.error){throw $timing.error}
$timing|ConvertTo-Json -Depth 6
if ($Mode -eq 'smoke'){return}
function Get-DesktopMedian($Values) {
  $sorted=@($Values|Sort-Object)
  $len=$sorted.Count
  if ($len -lt 1){throw 'No memory samples'}
  return ($sorted[[int][math]::Floor($len/2)]+$sorted[[int][math]::Floor(($len-1)/2)])/2
}
if ($Mode -in @('dock','drag')) {
  $trace=@($timing.observed.dragTrace.frames)
  if ($trace.Count -lt 2){throw 'No completed frame intervals'}
  $deltas=@(for ($i=1; $i -lt $trace.Count; $i++) {
    [double]$trace[$i]-[double]$trace[$i-1]
  })
  $sorted=@($deltas | Sort-Object)
  $totalMs=[double]$trace[-1]-[double]$trace[0]
  if ($sorted[0] -lt 0 -or $totalMs -le 0) {throw 'Invalid frame timestamps'}
  # Completion times are recorded after UpdateLayeredWindow. They do not measure scanout.
  [pscustomobject]@{
    surface=$timing.observed.surface
    driver=$timing.observed.graphics
    intervals=$deltas.Count
    submissionsPerSecond=[Math]::Round(1000.0*$deltas.Count/$totalMs,3)
    p50Ms=[Math]::Round((Get-DesktopMedian $sorted),3)
    p95Ms=[Math]::Round($sorted[[int][Math]::Ceiling(0.95*$deltas.Count)-1],3)
    longestMs=[Math]::Round($sorted[-1],3)
    over25ms=@($deltas|Where-Object { $_ -gt 25 }).Count
  } | Format-List
  return
}
$all=Import-Csv -LiteralPath (Join-Path $dir 'samples.csv')
$phases=if ($stress) { @('idle','switch1','after12','switch2','after24') } else { @('idle','calendar','closed30') }
if ($LongIdle) {$phases+=@('switch3','after36','switch4','after48','idle120')}
if ($Mode -eq 'edges') {
  $phases=@('idle')
  $cases=Get-Content -LiteralPath (Join-Path $dir 'edges.json') -Raw -Encoding UTF8|ConvertFrom-Json
  $cases|Group-Object case|ForEach-Object{
    $group=$_.Group
    [pscustomobject]@{scenario=$_.Name; total=$_.Count; passed=@($group|Where-Object ok).Count
      barChanges=($group|ForEach-Object{$_.transitions[0]}) -join ','
      dockChanges=($group|ForEach-Object{$_.transitions[1]}) -join ','
      barMs=($group|ForEach-Object{$_.ms[0]}) -join ','
      dockMs=($group|ForEach-Object{$_.ms[1]}) -join ','}
  }|Format-Table -AutoSize
  $idle=@($all|Where-Object phase -eq 'idle')
  if($idle.Count -lt 2){throw 'No idle interval'}
  $cpu=0.0
  foreach($proc in ($idle|Group-Object id)){
    $cpu+=[long]$proc.Group[-1].cpu-[long]$proc.Group[0].cpu
  }
  [pscustomobject]@{idleCpuPercentOfOneCore=[Math]::Round(100*$cpu/([long]$idle[-1].ts-[long]$idle[0].ts),3)}|Format-List
}
foreach ($phase in $phases){
  $sums=@($all|Where-Object phase -eq $phase|Group-Object sample|ForEach-Object{
     [pscustomobject]@{ pws=($_.Group|Measure-Object -Property pws -Sum).Sum/1MB; bytes=($_.Group|Measure-Object -Property bytes -Sum).Sum/1MB }
  })
  [pscustomobject]@{phase=$phase; samples=$sums.Count; pwsMiB=[Math]::Round((Get-DesktopMedian $sums.pws),2); privateMiB=[Math]::Round((Get-DesktopMedian $sums.bytes),2)}
}
