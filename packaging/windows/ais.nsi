; Windows installer (ADR-012): per user, no admin rights. Installs
; ais.exe, registers a Task Scheduler task that starts it at logon and
; restarts it if it fails (NFR-3), and adds a Start menu entry and an
; "Apps" entry. Built by packaging/windows/build.sh:
;   makensis -DVERSION=x.y.z -DEXE=... -DOUT=... ais.nsi

Unicode true
!include "MUI2.nsh"

Name "AIS"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\AIS"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define TASK "AIS"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AIS"
!define MUI_ICON "..\..\assets\icons\ais.ico"
!define MUI_UNICON "..\..\assets\icons\ais.ico"
!define MUI_FINISHPAGE_TEXT "AIS is running and will start at each logon. Find it in the notification area; put your schedule in %APPDATA%\ais\config.toml (tray menu: Edit config)."

!insertmacro MUI_PAGE_LICENSE "..\..\LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
    ; An update replaces a running copy.
    nsExec::Exec '"$SYSDIR\schtasks.exe" /End /TN "${TASK}"'
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ais.exe'

    SetOutPath "$INSTDIR"
    File "/oname=ais.exe" "${EXE}"
    File "..\..\assets\icons\ais.ico"
    File "..\..\LICENSE"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    ; The task, as UTF-16 XML (what schtasks expects). Logon of this user
    ; only, so creating it needs no admin rights. No time limit (the
    ; default kills it after 72 h), one instance, restart on failure.
    ExpandEnvStrings $1 "%USERDOMAIN%\%USERNAME%"
    InitPluginsDir
    FileOpen $0 "$PLUGINSDIR\task.xml" w
    FileWriteWord $0 0xFEFF
    FileWriteUTF16LE $0 '<?xml version="1.0" encoding="UTF-16"?>$\r$\n'
    FileWriteUTF16LE $0 '<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">$\r$\n'
    FileWriteUTF16LE $0 '<RegistrationInfo><Description>Attention Interrupt System</Description></RegistrationInfo>$\r$\n'
    FileWriteUTF16LE $0 '<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>$1</UserId></LogonTrigger></Triggers>$\r$\n'
    FileWriteUTF16LE $0 '<Principals><Principal id="Author"><UserId>$1</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>$\r$\n'
    FileWriteUTF16LE $0 '<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><AllowStartOnDemand>true</AllowStartOnDemand><RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure><Enabled>true</Enabled></Settings>$\r$\n'
    FileWriteUTF16LE $0 '<Actions Context="Author"><Exec><Command>"$INSTDIR\ais.exe"</Command></Exec></Actions>$\r$\n'
    FileWriteUTF16LE $0 '</Task>$\r$\n'
    FileClose $0
    nsExec::ExecToLog '"$SYSDIR\schtasks.exe" /Create /F /TN "${TASK}" /XML "$PLUGINSDIR\task.xml"'
    Pop $0
    StrCmp $0 0 +2
        MessageBox MB_ICONEXCLAMATION "Couldn't register the logon task (schtasks exit $0). AIS won't start by itself."

    ; Starts it through the task, so a second launch while it's running
    ; does nothing (IgnoreNew) instead of a second daemon.
    ; ponytail: schtasks is a console program, the shortcut flashes a
    ; minimized console; a tiny GUI launcher would hide it.
    CreateShortcut "$SMPROGRAMS\AIS.lnk" "$SYSDIR\schtasks.exe" '/Run /TN "${TASK}"' "$INSTDIR\ais.ico" 0 SW_SHOWMINIMIZED

    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "AIS"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Mauricio Cerón"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/MawCeron/ais"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\ais.ico"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

    nsExec::Exec '"$SYSDIR\schtasks.exe" /Run /TN "${TASK}"'
SectionEnd

; The config in %APPDATA%\ais is kept.
Section "Uninstall"
    nsExec::Exec '"$SYSDIR\schtasks.exe" /End /TN "${TASK}"'
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /F /TN "${TASK}"'
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ais.exe'
    Delete "$SMPROGRAMS\AIS.lnk"
    Delete "$INSTDIR\ais.exe"
    Delete "$INSTDIR\ais.ico"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
