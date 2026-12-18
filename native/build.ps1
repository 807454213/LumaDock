$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'WindowHost.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /reference:System.Web.Extensions.dll "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'AppBarWindow.cs') (Join-Path $PSScriptRoot 'WindowHost.cs')
if ($LASTEXITCODE -ne 0) { throw "WindowHost build failed ($LASTEXITCODE)" }
