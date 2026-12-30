; Compiled by installer.ps1, which defines AppVersion, SourceDir, OutputDir and
; IconFile.

[Setup]
; Identifies the application across versions. Never change it.
AppId={{8D5B2C7E-4F1A-4B0E-9C3D-6A2E7F90B154}
AppName=PortableShift
AppVersion={#AppVersion}
AppPublisher=PortableShift
DefaultDirName={autopf}\PortableShift
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=PortableShift-windows-x64-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\PortableShift.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[UninstallDelete]
; The settings the app saves.
Type: filesandordirs; Name: "{userappdata}\PortableShift"

[Icons]
Name: "{autoprograms}\PortableShift"; Filename: "{app}\PortableShift.exe"

[Run]
Filename: "{app}\PortableShift.exe"; Description: "Start PortableShift"; Flags: nowait postinstall skipifsilent
