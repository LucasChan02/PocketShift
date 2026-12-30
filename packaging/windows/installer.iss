; Compiled by installer.ps1, which defines AppVersion, SourceDir, OutputDir and
; IconFile.

[Setup]
; Identifies the application across versions. Never change it.
AppId={{8D5B2C7E-4F1A-4B0E-9C3D-6A2E7F90B154}
AppName=PocketShift
AppVersion={#AppVersion}
AppPublisher=PocketShift
DefaultDirName={autopf}\PocketShift
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=PocketShift-windows-x64-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\PocketShift.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[UninstallDelete]
; The settings the app saves.
Type: filesandordirs; Name: "{userappdata}\PocketShift"

[Icons]
Name: "{autoprograms}\PocketShift"; Filename: "{app}\PocketShift.exe"

[Run]
Filename: "{app}\PocketShift.exe"; Description: "Start PocketShift"; Flags: nowait postinstall skipifsilent
