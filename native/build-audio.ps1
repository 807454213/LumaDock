$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Audio.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /codepage:65001 /reference:System.Web.Extensions.dll "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'EndpointVolume.cs') (Join-Path $PSScriptRoot 'Audio.cs') (Join-Path $PSScriptRoot 'AudioMixer.cs')
if ($LASTEXITCODE -ne 0) { throw "Audio build failed ($LASTEXITCODE)" }
