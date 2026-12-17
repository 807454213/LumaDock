$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (!(Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Wifi.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /reference:System.Web.Extensions.dll "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'Wifi.cs')
if ($LASTEXITCODE) { throw "Wifi build failed ($LASTEXITCODE)" }
