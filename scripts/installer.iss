; Per-user installer: no administrator rights, nothing outside the user's profile.
; Built by release.ps1, which passes the version.
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{5F0EBA44-0B31-46EC-A4B6-4AAA7DFD85D4}
AppName=Banua Authenticator
AppVersion={#Version}
AppPublisher=Banua
DefaultDirName={localappdata}\Programs\Banua Authenticator
DefaultGroupName=Banua Authenticator
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\release
OutputBaseFilename=BanuaAuthenticator-{#Version}-setup
SetupIconFile=..\icons\icon.ico
LicenseFile=..\TERMS.txt
UninstallDisplayIcon={app}\banua-authenticator.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Closes a running copy so the exe can be replaced during an update.
CloseApplications=force
RestartApplications=no
#ifdef Sign
SignTool=signtool
SignedUninstaller=yes
#endif

[Files]
Source: "..\release\banua-authenticator.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Banua Authenticator"; Filename: "{app}\banua-authenticator.exe"
Name: "{autodesktop}\Banua Authenticator"; Filename: "{app}\banua-authenticator.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\banua-authenticator.exe"; Description: "Open Banua Authenticator"; Flags: nowait postinstall skipifsilent
; Auto updates install silently and reopen the app afterwards.
Filename: "{app}\banua-authenticator.exe"; Flags: nowait; Check: WizardSilent

[Registry]
; The app adds this itself when "Start in tray at sign-in" is on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Banua Authenticator"; Flags: uninsdeletevalue dontcreatekey

