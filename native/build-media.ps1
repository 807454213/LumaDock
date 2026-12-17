$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}
$output = Join-Path $PSScriptRoot 'Media.exe'
& $compiler /nologo /target:winexe /optimize+ /platform:anycpu /warnaserror+ /codepage:65001 /reference:Accessibility.dll /reference:System.Drawing.dll "/reference:$env:WINDIR\System32\WinMetadata\Windows.Storage.winmd" /reference:System.Web.Extensions.dll /reference:System.Runtime.dll /reference:System.Runtime.WindowsRuntime.dll /reference:System.Runtime.InteropServices.WindowsRuntime.dll "/reference:$env:WINDIR\System32\WinMetadata\Windows.Media.winmd" "/reference:$env:WINDIR\System32\WinMetadata\Windows.Foundation.winmd" "/out:$output" (Join-Path $PSScriptRoot 'PipeConsole.cs') (Join-Path $PSScriptRoot 'Media.cs') (Join-Path $PSScriptRoot 'CloudMusicProgress.cs')
if ($LASTEXITCODE -ne 0) { throw "Media build failed ($LASTEXITCODE)" }
