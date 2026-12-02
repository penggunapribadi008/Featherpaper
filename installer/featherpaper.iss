; Installer Featherpaper (Inno Setup 6). Dibuild oleh GitHub Actions:
;   ISCC.exe /DAppVersion=0.1.0 installer\featherpaper.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{ADB83374-ED44-4537-A04D-677BBD4CF05F}
AppName=Featherpaper
AppVersion={#AppVersion}
AppPublisher=Featherpaper
; Default: C:\Program Files (x86)\Featherpaper (pengguna masih bisa memilih folder lain)
DefaultDirName={commonpf32}\Featherpaper
DefaultGroupName=Featherpaper
DisableProgramGroupPage=yes
PrivilegesRequired=admin
SetupIconFile=..\assets\featherpaper.ico
UninstallDisplayIcon={app}\featherpaper-ui.exe
UninstallDisplayName=Featherpaper
OutputDir=..\output
OutputBaseFilename=Featherpaper-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Buat ikon di Desktop"; GroupDescription: "Pintasan:"; Flags: unchecked
Name: "autostart"; Description: "Jalankan wallpaper otomatis saat Windows start"; GroupDescription: "Opsi:"; Flags: unchecked

[Files]
; Folder stage dibuat oleh workflow: featherpaper.exe, featherpaper-ui.exe, mpv.exe + dll
Source: "..\stage\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Featherpaper"; Filename: "{app}\featherpaper-ui.exe"
Name: "{autodesktop}\Featherpaper"; Filename: "{app}\featherpaper-ui.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Featherpaper"; ValueData: """{app}\featherpaper-ui.exe"" --autostart"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\featherpaper-ui.exe"; Description: "Buka Featherpaper"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Hentikan engine (mpv ikut berhenti lewat Job Object) sebelum file dihapus.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM featherpaper.exe"; Flags: runhidden; RunOnceId: "StopEngine"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM featherpaper-ui.exe"; Flags: runhidden; RunOnceId: "StopUi"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM featherpaper-widget.exe"; Flags: runhidden; RunOnceId: "StopWidget"

[Code]
// Sebelum instal/upgrade: hentikan engine yang masih jalan supaya file bisa ditimpa.
function InitializeSetup(): Boolean;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM featherpaper.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM featherpaper-widget.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := True;
end;
