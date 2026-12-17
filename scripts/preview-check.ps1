$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$testDir=Join-Path $env:TEMP ('luma-qa-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory "$testDir/native","$testDir/scripts" |Out-Null
Copy-Item host.cjs "$testDir/host.cjs"
Copy-Item devices.cjs "$testDir/devices.cjs"
Copy-Item scripts/preview-check.cjs "$testDir/scripts/"
Copy-Item native/build.ps1,native/PipeConsole.cs "$testDir/native/"
$probe=@'
if(line.StartsWith("qa-pixels ")){
 var p=line.Split(' ');
 IntPtr test=new IntPtr(long.Parse(p[1]));
 var pos=new Point(0,0);
 ClientToScreen(test,ref pos);
 using(var image=new Bitmap(1,1))
 using(var g=Graphics.FromImage(image)){
  g.CopyFromScreen(pos.X+int.Parse(p[2]),pos.Y+int.Parse(p[3]),0,0,new Size(1,1));
  string left=(image.GetPixel(0,0).ToArgb() & 0xffffff).ToString("X6");
  g.CopyFromScreen(pos.X+int.Parse(p[4]),pos.Y+int.Parse(p[5]),0,0,new Size(1,1));
  string right=(image.GetPixel(0,0).ToArgb() & 0xffffff).ToString("X6");
  Console.WriteLine(json.Serialize(new {left,right,alive=thumbnail!=IntPtr.Zero}));
 }
} else if (line == "list")
'@
$src=[IO.File]::ReadAllText("$pwd/native/WindowHost.cs").Replace('if (line == "list")',$probe)
[IO.File]::WriteAllText("$testDir/native/WindowHost.cs",$src)
& "$testDir/native/build.ps1"
& ./node_modules/electron/dist/electron.exe "$testDir/scripts/preview-check.cjs" |Out-Null
gc checks/preview-result.json
