$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Hotspot.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /codepage:65001 /reference:System.Web.Extensions.dll /reference:System.Runtime.dll /reference:System.Runtime.WindowsRuntime.dll /reference:System.Runtime.InteropServices.WindowsRuntime.dll "/reference:$env:WINDIR\System32\WinMetadata\Windows.Networking.winmd" "/reference:$env:WINDIR\System32\WinMetadata\Windows.Foundation.winmd" "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'Hotspot.cs')
if ($LASTEXITCODE -ne 0) { throw "Hotspot build failed ($LASTEXITCODE)" }
