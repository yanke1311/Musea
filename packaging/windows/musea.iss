#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef StageDir
  #error StageDir is required
#endif

[Setup]
AppId=app.musea.player
AppName=Musea
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\Musea
DefaultGroupName=Musea
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\..\desktop\icons\musea.ico
UninstallDisplayIcon={app}\bin\Musea.exe
CloseApplications=yes
RestartApplications=no
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputBaseFilename=Musea-{#AppVersion}-windows-x64-setup

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Icons]
Name: "{group}\Musea"; Filename: "{app}\bin\Musea.exe"; WorkingDir: "{app}\bin"
Name: "{userdesktop}\Musea"; Filename: "{app}\bin\Musea.exe"; WorkingDir: "{app}\bin"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\Musea.exe"; WorkingDir: "{app}\bin"; Description: "{cm:LaunchProgram,Musea}"; Flags: nowait postinstall skipifsilent
