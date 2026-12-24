; The Windows installer for Kickline (Inno Setup 6). Built by
; .github/workflows/windows.yml, which sets KICKLINE_VERSION.
#define AppVersion GetEnv("KICKLINE_VERSION")
#define FileVersion GetEnv("KICKLINE_FILE")

[Setup]
AppId={{B6B0F3B4-5E0B-4E55-9C2B-6F6E0A1D7A14}
AppName=Kickline
AppVersion={#AppVersion}
AppPublisher=Kickline
AppPublisherURL=https://github.com/powcomnsw/kickline
DefaultDirName={autopf}\Kickline
DefaultGroupName=Kickline
DisableProgramGroupPage=yes
OutputDir=..\..\dist
OutputBaseFilename=Kickline-{#FileVersion}-Setup
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\icon.ico
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Installs for the person running it, with no administrator password; they can pick "for everyone".
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\lumen-app.exe"; DestDir: "{app}"; DestName: "Kickline.exe"; Flags: ignoreversion
Source: "icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Kickline"; Filename: "{app}\Kickline.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Kickline"; Filename: "{app}\Kickline.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\Kickline.exe"; Description: "{cm:LaunchProgram,Kickline}"; Flags: nowait postinstall skipifsilent
