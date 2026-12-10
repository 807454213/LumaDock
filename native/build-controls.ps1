$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Controls.exe'
& $compiler /nologo /target:exe /optimize+ /platform:anycpu /warnaserror+ /codepage:65001 /reference:System.Management.dll /reference:System.Web.Extensions.dll "/out:$output" (Join-Path $PSScriptRoot 'Controls.cs')
if ($LASTEXITCODE -ne 0) { throw "Controls build failed ($LASTEXITCODE)" }
