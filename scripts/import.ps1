param(
    [Parameter(Mandatory=$true)][string] $Source,
    [string] $Output = (Join-Path $PSScriptRoot '..\personal.json')
)

$ErrorActionPreference = 'Stop'
$Output = [IO.Path]::GetFullPath($Output)
$iconDir = Join-Path (Split-Path -Parent $Output) 'personal-icons'
$config = Get-Content -LiteralPath (Join-Path $Source 'ico.ini') -Raw

Add-Type -AssemblyName System.Drawing
if (-not ('LumaDock.IconReader' -as [type])) {
    Add-Type -Namespace LumaDock -Name IconReader -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        public static extern uint PrivateExtractIcons(string file, int index, int width, int height,
            out System.IntPtr icon, out uint iconId, uint count, uint flags);
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern bool DestroyIcon(System.IntPtr icon);
'@
}

function Save-PinIcon([string] $Target, [string] $Destination) {
    $handle = [IntPtr]::Zero
    $iconId = [uint32]0
    $icon = $bitmap = $null
    try {
        $count = [LumaDock.IconReader]::PrivateExtractIcons($Target, 0, 128, 128, [ref]$handle, [ref]$iconId, 1, 0)
        if ($count -ne 1 -or $handle -eq [IntPtr]::Zero) { return '' }
        $icon = [Drawing.Icon]::FromHandle($handle)
        $bitmap = $icon.ToBitmap()
        $bitmap.Save($Destination, [Drawing.Imaging.ImageFormat]::Png)
        return $Destination
    } catch {
        Write-Warning "Could not extract icon from $Target. $_"
        return ''
    } finally {
        if ($bitmap) { $bitmap.Dispose() }
        if ($icon) { $icon.Dispose() }
        if ($handle -ne [IntPtr]::Zero) { [void][LumaDock.IconReader]::DestroyIcon($handle) }
    }
}

[void][IO.Directory]::CreateDirectory($iconDir)
$pins = @(
    foreach ($section in ($config -split '(?m)^\[ico\d+\]\s*')) {
        if (-not $section.Trim()) { continue }
        $item = @{}
        foreach ($line in ($section -split '\r?\n')) {
            if ($line -match '^([a-z]+)=(.*)$') { $item[$Matches[1]] = $Matches[2].Trim() }
        }

        # MyDock's built-in actions and separators have no executable.
        # Read the real local target even if the original desktop link has disappeared.
        $target = $item.realpath
        if (-not $target) { $target = $item.filepath }
        if ($target -notmatch '^[a-z]:\\.+\.exe$' -or !(Test-Path -LiteralPath $target -PathType Leaf)) { continue }
        $file = Get-Item -LiteralPath $target
        $name = $item.tag
        if (-not $name) { $name = $file.BaseName }
        if ($name -eq 'douyin') { $name = [string][char]0x6296 + [char]0x97f3 }
        $png = Join-Path $iconDir ($file.BaseName + '.png')
        $custom = Join-Path $Source ('png\' + $file.BaseName + '.png')
        if (Test-Path -LiteralPath $custom -PathType Leaf) {
            Copy-Item -LiteralPath $custom -Destination $png -Force
        } else {
            $png = Save-PinIcon $file.FullName $png
        }
        [pscustomobject]@{ name = $name; path = $file.FullName; args = @(); icon = $png }
    }
)
if (!$pins.Count) { throw 'No local executable pins found in ico.ini.' }
$json = ConvertTo-Json -InputObject $pins -Depth 4
[IO.File]::WriteAllText($Output, $json, [Text.UTF8Encoding]::new($false))
Write-Host "Imported $($pins.Count) pins into $Output"
