; Установщик «Саныч Дроп» для Windows.
; Собирается командой:
;   "C:\Users\lutsa\AppData\Local\Programs\Inno Setup 6\ISCC.exe" installer\SanichDrop.iss
; Результат: release\SanichDrop-Setup-1.0.0.exe
;
; Установка идёт в профиль пользователя, без прав администратора и без UAC.

#define MyAppName "Sanich Drop"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "Diman Trans"
#define MyAppExeName "SanichDrop.exe"
#define MyAppId "{{1EF83F58-6EA0-4C81-8CB1-ED2A1701118B}"

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
VersionInfoVersion=1.0.0.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription=Установщик игр Sanich Drop
VersionInfoProductName={#MyAppName}
VersionInfoCopyright=© 2026 {#MyAppPublisher}
DefaultDirName={localappdata}\Programs\SanichDrop
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableDirPage=no
AllowNoIcons=yes
PrivilegesRequired=lowest
OutputDir=..\release
OutputBaseFilename=SanichDrop-Setup-{#MyAppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
CloseApplications=yes
RestartApplications=no
SetupLogging=yes
MinVersion=10.0

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Ярлыки:"

[InstallDelete]
; Полностью очищаем папку предыдущей установки перед копированием новых файлов.
Type: filesandordirs; Name: "{app}\*"
; Старое название ярлыка.
Type: files; Name: "{autodesktop}\Саныч Дроп.lnk"
Type: files; Name: "{autoprograms}\Саныч Дроп.lnk"

[Files]
Source: "..\release\stage\SanichDrop\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Запустить Sanich Drop"; Flags: nowait postinstall skipifsilent
