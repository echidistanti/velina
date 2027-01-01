; The installer for Windows: ISCC /DAppVersion=x.y.z packaging\windows\velina.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{DD16645D-E732-447C-9E1D-B05424B7025E}
AppName=Velina
AppVersion={#AppVersion}
AppPublisher=Emiliano Chirchiano
DefaultDirName={autopf}\Velina
DefaultGroupName=Velina
OutputDir=..\..\dist
OutputBaseFilename=Velina-{#AppVersion}-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\icon.ico
LicenseFile=..\..\LICENSE-MIT
ChangesAssociations=yes
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog
WizardStyle=modern

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\velina.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

; Velina is offered in "Open with" for these files, and in the settings of the system, without taking the place of what
; opens them now.
[Registry]
Root: HKA; Subkey: "Software\Classes\Velina.pdf"; ValueType: string; ValueData: "PDF document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Velina.pdf\DefaultIcon"; ValueType: string; ValueData: "{app}\icon.ico"
Root: HKA; Subkey: "Software\Classes\Velina.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\velina.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Velina.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Velina\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Velina.pdf"
Root: HKA; Subkey: "Software\Classes\Velina.cbz"; ValueType: string; ValueData: "Comic"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Velina.cbz\DefaultIcon"; ValueType: string; ValueData: "{app}\icon.ico"
Root: HKA; Subkey: "Software\Classes\Velina.cbz\shell\open\command"; ValueType: string; ValueData: """{app}\velina.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.cbz\OpenWithProgids"; ValueType: string; ValueName: "Velina.cbz"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Velina\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cbz"; ValueData: "Velina.cbz"
Root: HKA; Subkey: "Software\Classes\Velina.cbr"; ValueType: string; ValueData: "Comic"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Velina.cbr\DefaultIcon"; ValueType: string; ValueData: "{app}\icon.ico"
Root: HKA; Subkey: "Software\Classes\Velina.cbr\shell\open\command"; ValueType: string; ValueData: """{app}\velina.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.cbr\OpenWithProgids"; ValueType: string; ValueName: "Velina.cbr"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Velina\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cbr"; ValueData: "Velina.cbr"
Root: HKA; Subkey: "Software\Classes\Velina.epub"; ValueType: string; ValueData: "Book"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Velina.epub\DefaultIcon"; ValueType: string; ValueData: "{app}\icon.ico"
Root: HKA; Subkey: "Software\Classes\Velina.epub\shell\open\command"; ValueType: string; ValueData: """{app}\velina.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.epub\OpenWithProgids"; ValueType: string; ValueName: "Velina.epub"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Velina\Capabilities\FileAssociations"; ValueType: string; ValueName: ".epub"; ValueData: "Velina.epub"
Root: HKA; Subkey: "Software\Velina\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Velina"
Root: HKA; Subkey: "Software\Velina\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A reader of PDFs, books and comics"
Root: HKA; Subkey: "Software\Velina"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Velina"; ValueData: "Software\Velina\Capabilities"; Flags: uninsdeletevalue

[Icons]
Name: "{group}\Velina"; Filename: "{app}\velina.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Velina"; Filename: "{app}\velina.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\velina.exe"; Description: "{cm:LaunchProgram,Velina}"; Flags: nowait postinstall skipifsilent
