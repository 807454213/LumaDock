; ISCC 7.1, invoked by pack-setup.cjs with a clean, verified public payload.
[Setup]
AppId={{6D235621-7F9E-4384-892D-B87857BC7927}
AppName=Luma Dock
AppVersion={#AppVer}
AppPublisher=Luma Dock contributors
AppPublisherURL=https://github.com/807454213/LumaDock
AppUpdatesURL=https://github.com/807454213/LumaDock/releases/latest
VersionInfoVersion={#AppVer}.0
VersionInfoDescription=Luma Dock Setup
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Luma Dock
DefaultGroupName=Luma Dock
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
AllowNoIcons=yes
SetupIconFile={#Stage}\luma.ico
UninstallDisplayIcon={app}\LumaDock.exe
OutputBaseFilename=LumaDock-{#AppVer}-Setup-x64
#ifdef SignBuild
SignTool=Luma
SignedUninstaller=yes
#endif
Compression=lzma2
SolidCompression=yes
RestartApplications=no
WizardStyle=modern
ShowLanguageDialog=no

[Languages]
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
zhcn.WizardSelectTasks=安装 Luma Dock
zhcn.SelectTasksDesc=仅为当前用户安装，并在开始菜单中添加快捷方式。
zhcn.SelectTasksLabel2=可在 Windows「设置 → 应用」中卸载。卸载时保留偏好设置和自定义图标。
english.WizardSelectTasks=Install Luma Dock
english.SelectTasksDesc=Install for the current user and add a shortcut to the Start menu.
english.SelectTasksLabel2=Uninstall from Windows Settings. Preferences and custom icons are kept.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Stage}\payload\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\Luma Dock"; Filename: "{app}\LumaDock.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Luma Dock"; Filename: "{app}\LumaDock.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\LumaDock.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,Luma Dock}"; Flags: postinstall nowait skipifsilent

[CustomMessages]
zhcn.NewerVersion=已安装更高版本的 Luma Dock。请从开始菜单打开，或从发行页下载最新版本。
english.NewerVersion=A newer version of Luma Dock is installed. Open it from Start or download the latest release.

[Code]
procedure CurPageChanged(PageID: Integer);
begin
  if PageID = wpSelectTasks then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Installed, Incoming: Int64;
begin
  Result := '';
  if GetPackedVersion(ExpandConstant('{app}\LumaDock.exe'), Installed) and
     StrToVersion('{#AppVer}.0', Incoming) and (Installed > Incoming) then
    Result := CustomMessage('NewerVersion');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command, Target, RunKey: String;
begin
  if Step <> usPostUninstall then Exit;
  Target := ExpandConstant('{app}\LumaDock.exe');
  RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
  { A portable copy might now own the startup entry. Never remove that entry. }
  if not FileExists(Target) and RegQueryStringValue(HKCU, RunKey, 'LumaDock.Desktop', Command)
     and (CompareText(RemoveQuotes(Trim(Command)), Target) = 0) then
    RegDeleteValue(HKCU, RunKey, 'LumaDock.Desktop');
end;
