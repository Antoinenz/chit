; Chit installer for Windows (Inno Setup 6).
; Installs for the current user only, so neither installing nor the built-in
; updater (which runs this silently) needs an administrator prompt.
; Build: iscc /DAppVersion=0.1.0 packaging\windows\chit.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define Root "..\.."

[Setup]
AppId={{7ABF0373-C122-47C8-9BE4-BD19E06C53AA}
AppName=Chit
AppVersion={#AppVersion}
AppVerName=Chit {#AppVersion}
AppPublisher=Antoine Rossi
AppPublisherURL=https://github.com/Antoinenz/chit
AppUpdatesURL=https://github.com/Antoinenz/chit/releases
DefaultDirName={localappdata}\Programs\Chit
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#Root}\dist
OutputBaseFilename=chit-setup-windows-x86_64
SetupIconFile={#Root}\assets\icon.ico
UninstallDisplayIcon={app}\chit.exe
UninstallDisplayName=Chit
LicenseFile={#Root}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Root}\target\release\chit.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Chit"; Filename: "{app}\chit.exe"
Name: "{autodesktop}\Chit"; Filename: "{app}\chit.exe"; Tasks: desktopicon

[Run]
; Also runs after a silent install, which is how the updater restarts the app.
Filename: "{app}\chit.exe"; Description: "{cm:LaunchProgram,Chit}"; Flags: nowait postinstall
