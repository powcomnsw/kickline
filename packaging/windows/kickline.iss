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
; (Which line is where, for crash reports. Windows looks for it under this very name.)
Source: "..\..\target\release\lumen_app.pdb"; DestDir: "{app}"; Flags: ignoreversion
Source: "icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Kickline"; Filename: "{app}\Kickline.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Kickline"; Filename: "{app}\Kickline.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\Kickline.exe"; Description: "{cm:LaunchProgram,Kickline}"; Flags: nowait postinstall skipifsilent
; ("Update now" in Kickline itself: it opens again when the new one is in.)
Filename: "{app}\Kickline.exe"; Flags: nowait runasoriginaluser; Check: OpensAfter

[Code]
// A running Kickline is closed by the installer, not by the DJ. It is asked
// first, as with its own close button: it then saves the show and finishes a
// set being recorded. Only if it hasn't gone after 15 seconds is it ended.
function KicklineIsOpen: Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'), '/C tasklist /FI "IMAGENAME eq Kickline.exe" /NH | find /I "Kickline.exe"', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function KicklineCloses(Arguments: String; Seconds: Integer): Boolean;
var
  Code, I: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), Arguments + '/IM Kickline.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to Seconds * 2 do
    if KicklineIsOpen then
      Sleep(500)
    else
      break;
  Result := not KicklineIsOpen;
end;

// Started by Kickline as it closes, to put a new version in (updates.rs).
function ByItself: Boolean;
begin
  Result := ExpandConstant('{param:itself|0}') = '1';
end;

function OpensAfter: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:openafter|0}') = '1');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  I: Integer;
begin
  Result := '';
  // It waits for Kickline to be gone, and never closes it: one that is still
  // there after a while was opened again, and the lights come first. The new
  // version goes in another time.
  if ByItself then begin
    for I := 1 to 40 do
      if KicklineIsOpen then
        Sleep(500)
      else
        break;
    if KicklineIsOpen then
      Result := 'Kickline was opened again.';
    exit;
  end;
  if KicklineIsOpen then begin
    Log('Kickline is open: asking it to close');
    if KicklineCloses('', 15) then
      Log('Kickline closed by itself')
    else begin
      Log('Kickline did not close: ending it');
      if not KicklineCloses('/F ', 5) then
        Result := 'Kickline is still open. Close it, then run this installer again.';
    end;
  end;
end;
