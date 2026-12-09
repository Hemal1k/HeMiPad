; HeMiPad installer (Inno Setup 6), built by release.ps1:  ISCC /DAppVersion=1.1.0 /DAppExe=<HeMiPad.exe> /DOutputDir=<folder>
; For the current user (no administrator, into %AppData%\HeMi\HeMiPad next to the settings) or for all users (Program Files) – the
; installer asks. Uninstalling removes the File Explorer item, "Open with" and the Notepad replacement as well; the settings stay
; unless the user chooses to delete them.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppExe
  #define AppExe "..\build\release\HeMiPad.exe"
#endif
#ifndef AppExeArm
  #define AppExeArm ""
#endif
#ifndef OutputDir
  #define OutputDir "..\build\dist"
#endif

[Setup]
AppId=HeMiPad
AppName=HeMiPad
AppVersion={#AppVersion}
AppVerName=HeMiPad {#AppVersion}
AppPublisher=Richard Hemala
AppPublisherURL=https://github.com/Hemal1k/HeMiPad
AppSupportURL=https://github.com/Hemal1k/HeMiPad/issues
AppUpdatesURL=https://github.com/Hemal1k/HeMiPad/releases
DefaultDirName={code:DefaultDir}
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
; the first page asks: for me only (default, no administrator) or for all users (Program Files, asks for administrator)
PrivilegesRequiredOverridesAllowed=commandline
UsePreviousPrivileges=no
ArchitecturesAllowed=x64compatible or arm64
ArchitecturesInstallIn64BitMode=x64compatible or arm64
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=HeMiPad-Setup
SetupIconFile=..\assets\HeMiPad.ico
UninstallDisplayIcon={app}\HeMiPad.exe
UninstallDisplayName=HeMiPad
Compression=lzma2/max
SolidCompression=yes
; the look of Windows 11, light or dark as Windows, and as big as the first question of the installer (it was
; smaller and old-looking next to it, 2026-11-19)
WizardStyle=modern dynamic windows11
WizardSizePercent=120
CloseApplications=force
LicenseFile=..\LICENSE
; the language of Windows without asking (English when Windows is neither in English nor in Czech)
ShowLanguageDialog=auto

[Languages]
; English, and Czech when Windows is in Czech
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"

[CustomMessages]
en.Notepad=Windows Notepad:
cs.Notepad=Poznámkový blok Windows:
en.ReplaceNotepad=Open HeMiPad instead of Notepad (everywhere Windows starts Notepad)
cs.ReplaceNotepad=Otevírat HeMiPad místo Poznámkového bloku (všude, kde ho Windows spouští)
en.DefaultApps=Make HeMiPad the default app for text files (opens Settings)
cs.DefaultApps=Nastavit HeMiPad jako výchozí aplikaci pro textové soubory (otevře Nastavení)
en.TextFile=Text file
cs.TextFile=Textový soubor
en.AppDescription=A fast, simple text editor in the look of Windows 11.
cs.AppDescription=Rychlý a jednoduchý textový editor ve vzhledu Windows 11.

[Files]
; x64, and the ARM64 program on Windows on ARM when the installer has it
#if AppExeArm != ""
Source: "{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsArm64
Source: "{#AppExeArm}"; DestDir: "{app}"; DestName: "HeMiPad.exe"; Flags: ignoreversion; Check: IsArm64
#else
Source: "{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
#endif

[Tasks]
; offered on its own page, off by default
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
; Image File Execution Options of notepad.exe (HKLM): only for all users, so it points to Program Files, which a user cannot change
Name: "replacenotepad"; Description: "{cm:ReplaceNotepad}"; GroupDescription: "{cm:Notepad}"; Flags: unchecked; Check: IsAdminInstallMode

[Icons]
Name: "{autoprograms}\HeMiPad"; Filename: "{app}\HeMiPad.exe"
Name: "{autodesktop}\HeMiPad"; Filename: "{app}\HeMiPad.exe"; Tasks: desktopicon

[Run]
; the File Explorer item points to this installation (also after a move from the old folder)
Filename: "{app}\HeMiPad.exe"; Parameters: "--repair"; Flags: runasoriginaluser waituntilterminated runhidden
Filename: "{app}\HeMiPad.exe"; Description: "{cm:LaunchProgram,HeMiPad}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; Windows lets only the user choose the default app: its page in Settings, with HeMiPad among the apps
Filename: "ms-settings:defaultapps?registeredAppUser=HeMiPad"; Description: "{cm:DefaultApps}"; Flags: shellexec nowait postinstall skipifsilent unchecked runasoriginaluser; Check: not IsAdminInstallMode
Filename: "ms-settings:defaultapps?registeredAppMachine=HeMiPad"; Description: "{cm:DefaultApps}"; Flags: shellexec nowait postinstall skipifsilent unchecked runasoriginaluser; Check: IsAdminInstallMode

[Registry]
; the File Explorer item the app writes when it is switched on: removed with the app
Root: HKCU; Subkey: "Software\Classes\*\shell\HeMiPad"; Flags: uninsdeletekey dontcreatekey
; what Windows itself keeps about the app (its name in menus, "Open with")
Root: HKCU; Subkey: "Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"; ValueType: none; ValueName: "{app}\HeMiPad.exe.FriendlyAppName"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"; ValueType: none; ValueName: "{app}\HeMiPad.exe.ApplicationCompany"; Flags: uninsdeletevalue dontcreatekey
; "Open with": HeMiPad as an app for text files (for this user, or for all users), and in Default apps of Settings
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "HeMiPad"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\DefaultIcon"; ValueType: string; ValueData: """{app}\HeMiPad.exe"",0"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\shell\open\command"; ValueType: string; ValueData: """{app}\HeMiPad.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\HeMiPad.Text"; ValueType: string; ValueData: "{cm:TextFile}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\HeMiPad.Text\DefaultIcon"; ValueType: string; ValueData: """{app}\HeMiPad.exe"",0"
Root: HKA; Subkey: "Software\Classes\HeMiPad.Text\shell\open\command"; ValueType: string; ValueData: """{app}\HeMiPad.exe"" ""%1"""
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "HeMiPad"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:AppDescription}"
Root: HKA; Subkey: "Software\HeMi\HeMiPad"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "HeMiPad"; ValueData: "Software\HeMi\HeMiPad\Capabilities"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".txt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".txt"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".log"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.log\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".log"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".ini"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.ini\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ini"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".cfg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.cfg\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cfg"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".conf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.conf\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".conf"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".json"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.json\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".json"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".md"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".md"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".markdown"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.markdown\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".markdown"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".xml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.xml\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xml"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".yaml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.yaml\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".yaml"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".yml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.yml\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".yml"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".toml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.toml\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".toml"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".csv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.csv\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".csv"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".nfo"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.nfo\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nfo"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".srt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.srt\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".srt"; ValueData: "HeMiPad.Text"
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: string; ValueName: ".ps1"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.ps1\OpenWithProgids"; ValueType: string; ValueName: "HeMiPad.Text"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ps1"; ValueData: "HeMiPad.Text"
; .bat, .cmd and .reg are programs, not text: with HeMiPad among their apps Windows asked which app opens them and
; they did not run any more (1.5.4); what older versions wrote goes
Root: HKA; Subkey: "Software\Classes\.bat\OpenWithProgids"; ValueType: none; ValueName: "HeMiPad.Text"; Flags: deletevalue
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: none; ValueName: ".bat"; Flags: deletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: none; ValueName: ".bat"; Flags: deletevalue
Root: HKA; Subkey: "Software\Classes\.cmd\OpenWithProgids"; ValueType: none; ValueName: "HeMiPad.Text"; Flags: deletevalue
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: none; ValueName: ".cmd"; Flags: deletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: none; ValueName: ".cmd"; Flags: deletevalue
Root: HKA; Subkey: "Software\Classes\.reg\OpenWithProgids"; ValueType: none; ValueName: "HeMiPad.Text"; Flags: deletevalue
Root: HKA; Subkey: "Software\Classes\Applications\HeMiPad.exe\SupportedTypes"; ValueType: none; ValueName: ".reg"; Flags: deletevalue
Root: HKA; Subkey: "Software\HeMi\HeMiPad\Capabilities\FileAssociations"; ValueType: none; ValueName: ".reg"; Flags: deletevalue
; instead of Notepad: Windows starts "HeMiPad.exe --notepad <the command line of Notepad>" (also the 32-bit view, for 32-bit
; programs that start Notepad); removed when the option is unticked later (CurStepChanged) and with the app
Root: HKLM64; Subkey: "SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe"; ValueType: string; ValueName: "Debugger"; ValueData: """{app}\HeMiPad.exe"" --notepad"; Flags: uninsdeletevalue; Tasks: replacenotepad; Check: IsWin64
Root: HKLM32; Subkey: "SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe"; ValueType: string; ValueName: "Debugger"; ValueData: """{app}\HeMiPad.exe"" --notepad"; Flags: uninsdeletevalue; Tasks: replacenotepad
Root: HKCU; Subkey: "Software\HeMi"; Flags: uninsdeletekeyifempty dontcreatekey

; one window for the whole setup and uninstall, as in all HeMi installers (OneWindow.iss)
#define SettingsDir "{userappdata}\HeMi\HeMiPad"
#include "OneWindow.iss"

[Code]
// Since 2026-11 the HeMi apps go into one folder HeMi, as their settings do (%AppData%\HeMi\<app>): {autopf}\HeMi\HeMiPad.
// An installation in the old folder {autopf}\HeMiPad moves: the app running from there ends, the new version goes into the
// new folder ("--repair" points the File Explorer item to it) and the old folder is deleted.
var
  OldFolder: String;

// For this user: next to the settings in %AppData%\HeMi\HeMiPad (2026-12); for all users: Program Files\HeMi\HeMiPad.
function DefaultDir(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{commonpf}\HeMi\HeMiPad')
  else
    Result := ExpandConstant('{userappdata}\HeMi\HeMiPad');
end;

function FindOldFolder: String;
begin
  if RegQueryStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\HeMiPad_is1', 'InstallLocation', Result) then
  begin
    Result := RemoveBackslashUnlessRoot(Result);
    if (CompareText(Result, ExpandConstant('{app}')) = 0) or (CompareText(ExtractFileName(Result), 'HeMiPad') <> 0)
      or not FileExists(Result + '\HeMiPad.exe') then
      Result := '';
  end
  else
    Result := '';
end;

procedure StopOld;
var
  Code: Integer;
  Quoted: String;
begin
  OldFolder := FindOldFolder;
  if OldFolder = '' then Exit;
  // the folder as a PowerShell string in single quotes: an apostrophe in it (O'Neil) doubled; compared as text by
  // StartsWith, not by -like, where [ ] and * in a folder name would be wildcards
  Quoted := OldFolder;
  StringChangeEx(Quoted, '''', '''''', True);
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "$d = ''' + Quoted + '\''; Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($d, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure DeleteOld;
begin
  if OldFolder <> '' then DelTree(OldFolder, True, True, True);
end;

// The option "instead of Notepad" unticked at a later installation: the replacement of an earlier one goes (only ours).
procedure RemoveNotepadReplacement;
var
  Key, Value: String;
begin
  Key := 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe';
  if IsWin64 and RegQueryStringValue(HKLM64, Key, 'Debugger', Value) and (Pos('hemipad.exe', Lowercase(Value)) > 0) then
    RegDeleteValue(HKLM64, Key, 'Debugger');
  if RegQueryStringValue(HKLM32, Key, 'Debugger', Value) and (Pos('hemipad.exe', Lowercase(Value)) > 0) then
    RegDeleteValue(HKLM32, Key, 'Debugger');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  StopOld;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    DeleteOld;
    if IsAdminInstallMode and not WizardIsTaskSelected('replacenotepad') then RemoveNotepadReplacement;
  end;
end;

// Uninstalling: the settings of the app (%AppData%\HeMi\HeMiPad) are deleted or kept, as the user chooses (a quiet
// uninstall keeps them). %AppData%\HeMi goes too when no other HeMi app has anything there.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Dir: String;
begin
  if CurUninstallStep <> usPostUninstall then Exit;
  Dir := ExpandConstant('{userappdata}\HeMi\HeMiPad');
  if not DirExists(Dir) then Exit;
  // the check box on the first page of the uninstall window (a quiet uninstall keeps them)
  if DeleteWanted then
  begin
    DelTree(Dir, True, True, True);
    RemoveDir(ExpandConstant('{userappdata}\HeMi'));
  end;
end;
