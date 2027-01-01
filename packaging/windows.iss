; Installer for Windows, called by build-windows.ps1. Installs for the current user, without administrator rights.
[Setup]
AppId={{4D34DEED-DB82-57BC-943E-3C26AA6029CC}
AppName=Asciimera
AppVersion={#Version}
AppPublisher=AxolotLP
AppPublisherURL=https://github.com/AxolotLP/Asciimera
AppSupportURL=https://github.com/AxolotLP/Asciimera/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Asciimera
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=..\LICENSE
SetupIconFile=..\assets\asciimera.ico
UninstallDisplayIcon={app}\asciimera.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..
OutputBaseFilename=Asciimera-Windows-x86_64-Setup
CloseApplications=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pt"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "hu"; MessagesFile: "compiler:Languages\Hungarian.isl"
Name: "sv"; MessagesFile: "compiler:Languages\Swedish.isl"
Name: "da"; MessagesFile: "compiler:Languages\Danish.isl"
Name: "nb"; MessagesFile: "compiler:Languages\Norwegian.isl"
Name: "fi"; MessagesFile: "compiler:Languages\Finnish.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "bg"; MessagesFile: "compiler:Languages\Bulgarian.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\build\windows\app\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Asciimera"; Filename: "{app}\asciimera.exe"
Name: "{autodesktop}\Asciimera"; Filename: "{app}\asciimera.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\asciimera.exe"; Description: "{cm:LaunchProgram,Asciimera}"; Flags: nowait postinstall skipifsilent
