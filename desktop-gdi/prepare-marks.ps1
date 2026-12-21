# Run with pwsh -STA -File desktop-gdi/prepare-marks.ps1 after changing
# src/icons/brands.jsx. The atlas contains only alpha. No third-party converter.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore
$source=Get-Content -LiteralPath (Join-Path $PSScriptRoot '../src/icons/brands.jsx') -Raw -Encoding UTF8
$marks=[regex]::Matches($source,"(?m)^  (\w+): '([^']+)'")
$size=128
$width=$marks.Count*$size
$indexes=[Collections.Generic.List[string]]::new()
$visual=[Windows.Media.DrawingVisual]::new()
$dc=$visual.RenderOpen()
for($i=0;$i -lt $marks.Count;$i++){
    $key=$marks[$i].Groups[1].Value
    $aliases=[regex]::Match($source, "(?m)^  "+$key+": \[([^\]]+)\]").Groups[1].Value
    if(!$aliases){throw "Unknown icon $key"}
    $names=@($key)+@([regex]::Matches($aliases,"'([^']+)'")|ForEach-Object {$_.Groups[1].Value})
    $indexes.Add((($names -join '|').ToLowerInvariant() -replace '[\s_-]',''))
    $path=[Windows.Media.Geometry]::Parse('F1'+$marks[$i].Groups[2].Value)
    $dc.PushTransform([Windows.Media.TranslateTransform]::new(($i*$size),0))
    $dc.PushTransform([Windows.Media.ScaleTransform]::new($size/24,$size/24))
    $dc.DrawGeometry([Windows.Media.Brushes]::White,$null,$path)
    $dc.Pop()
    $dc.Pop()
}
$dc.Close()
$rt=[Windows.Media.Imaging.RenderTargetBitmap]::new($width,$size,96,96,[Windows.Media.PixelFormats]::Pbgra32)
$rt.Render($visual)
$bgra=[byte[]]::new($width*$size*4)
$rt.CopyPixels($bgra,$width*4,0)
$alpha=[byte[]]::new($width*$size)
for ($i=0;$i -lt $alpha.Length;$i++){ $alpha[$i]=$bgra[4*$i+3] }
$mono=[Windows.Media.Imaging.BitmapSource]::Create($width,$size,96,96,[Windows.Media.PixelFormats]::Gray8,$null,$alpha,$width)
$encoder=[Windows.Media.Imaging.PngBitmapEncoder]::new()
$encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($mono))
$file=[IO.File]::Create((Join-Path $PSScriptRoot 'src/ui/marks.png'))
try{$encoder.Save($file)}finally{$file.Dispose()}
[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'src/ui/marks.txt'),($indexes -join [char]10)+[char]10,[Text.UTF8Encoding]::new($false))
