$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (!(Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Displays.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /codepage:65001 /reference:System.Management.dll /reference:System.Web.Extensions.dll "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'Displays.cs')
if ($LASTEXITCODE) { throw "Displays build failed ($LASTEXITCODE)" }
