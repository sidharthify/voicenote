; built by the release workflow with iscc /DVersion=x.y.z, paths are from
; this folder

[Setup]
AppId=io.github.sidharthify.voicenote
AppName=voicenote
AppVersion={#Version}
AppPublisher=sidharthify
AppPublisherURL=https://github.com/sidharthify/voicenote
DefaultDirName={autopf}\voicenote
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE
InfoBeforeFile=before.txt
SetupIconFile=voicenote.ico
UninstallDisplayIcon={app}\voicenote.exe
OutputDir=..\..
OutputBaseFilename=voicenote-setup-x86_64
WizardStyle=modern

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\voicenote.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\voicenote"; Filename: "{app}\voicenote.exe"
Name: "{autodesktop}\voicenote"; Filename: "{app}\voicenote.exe"; Tasks: desktopicon

; asks for admin rights only if the mic was ever set up
[UninstallRun]
Filename: "{app}\voicenote.exe"; Parameters: "mic-remove"; RunOnceId: "mic"

[Run]
Filename: "{app}\voicenote.exe"; Description: "{cm:LaunchProgram,voicenote}"; Flags: nowait postinstall skipifsilent
