; Windows x64 per-user installation. No startup tasks, PATH edits or web bootstrapper.
Unicode true
RequestExecutionLevel user
SetCompressor /SOLID zlib
SetDatablockOptimize on
ManifestDPIAware true
!include MUI2.nsh
!include LogicLib.nsh
!include x64.nsh
!include FileFunc.nsh
!define REG "Software\Microsoft\Windows\CurrentVersion\Uninstall\everythingcli"
!define MARKER "everythingcli-installer-v1$\r$\n"
!define MUI_ICON "${APPICON}"
!define MUI_UNICON "${APPICON}"
!define MUI_ABORTWARNING

!ifdef SANDBOX
    !define PRODUCT "everythingcli QA SANDBOX"
    !define DESCRIPTION "everythingcli QA SANDBOX"
    InstallDir "$TEMP\everythingcli-qa"
!else
    !define PRODUCT "everythingcli"
    !define DESCRIPTION "everythingcli · Windows 64-bit Setup"
    InstallDir "$LOCALAPPDATA\Programs\everythingcli"
    InstallDirRegKey HKCU "${REG}" "InstallLocation"
!endif

Name "${PRODUCT}"
OutFile "${OUTPUT}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "FileDescription" "${DESCRIPTION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright © 2026 everythingcli contributors"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!ifndef SANDBOX
    !define MUI_FINISHPAGE_RUN "$INSTDIR\everythingcli-desktop.exe"
!endif
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"
LangString NeedX64 ${LANG_SIMPCHINESE} "请选择 64 位 Windows 10 或 11 电脑。"
LangString NeedX64 ${LANG_ENGLISH} "Use this installer on a 64-bit Windows 10 or 11 PC."
LangString NotOurs ${LANG_SIMPCHINESE} "请选择空文件夹，或原来的 everythingcli 安装目录。请不要选择系统目录、链接或其他软件的目录。"
LangString NotOurs ${LANG_ENGLISH} "Choose an empty local folder or an existing everythingcli installation. Do not use redirects or other programs' folders."
LangString InUse ${LANG_SIMPCHINESE} "请先退出 everythingcli、LabelDesk 和使用命令行的客户端，再重试。"
LangString InUse ${LANG_ENGLISH} "Close everythingcli, LabelDesk and any connected command-line clients, then try again."
LangString Failed ${LANG_SIMPCHINESE} "未能写入所选文件夹。请检查访问权限和磁盘空间。"
LangString Failed ${LANG_ENGLISH} "Cannot write to the selected folder. Check disk space and folder permissions."

!macro StopWith message status
    IfSilent +2
    MessageBox MB_OK|MB_ICONSTOP "$(${message})"
    SetErrorLevel ${status}
    Quit
!macroend

Function .onInit
    ${IfNot} ${RunningX64}
        !insertmacro StopWith NeedX64 3
    ${EndIf}
FunctionEnd

; Keep one explicit list for install, validation and removal. There is no recursive delete.
!macro Files action
    !insertmacro ${action} "everythingcli-desktop.exe"
    !insertmacro ${action} "everythingcli.exe"
    !insertmacro ${action} "LICENSE"
    !insertmacro ${action} "Material-Symbols-LICENSE.txt"
    !insertmacro ${action} "THIRD_PARTY_NOTICES.txt"
    !insertmacro ${action} "Rust-COPYRIGHT.html"
    !insertmacro ${action} "使用说明.md"
    !insertmacro ${action} "SHA256SUMS.txt"
    !insertmacro ${action} "examples\LabelDesk.exe"
    !insertmacro ${action} "examples\read-nav.json"
!macroend

; Reject a redirected parent as well as a redirected destination. Only
; missing components (ERROR_FILE_NOT_FOUND or ERROR_PATH_NOT_FOUND) may be
; created. Access-denied and other inspection failures must stop the install.
!macro CheckDirectoryTree
    ; NSIS GetFullPathName requires the final component to exist. Win32
    ; GetFullPathNameW also normalizes an install path before it is created.
    System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r4, p 0) i.r5'
    StrCpy $7 $4 2 1
    StrLen $8 $4
    ${If} $7 != ":\"
    ${OrIf} $5 <> $8
    ${OrIf} $8 < 4
    ${OrIf} $8 > 210
        !insertmacro StopWith NotOurs 2
    ${EndIf}
    StrCpy $INSTDIR $4
    ${Do}
        System::Call 'kernel32::GetFileAttributesW(w r4) i.r6 ?e'
        Pop $7
        ${If} $6 = -1
            ${If} $7 <> 2
            ${AndIf} $7 <> 3
                !insertmacro StopWith NotOurs 2
            ${EndIf}
        ${Else}
            IntOp $6 $6 & 0x410
            ${If} $6 <> 0x10
                !insertmacro StopWith NotOurs 2
            ${EndIf}
        ${EndIf}
        ${GetParent} "$4" $4
        StrLen $8 $4
    ${LoopWhile} $8 > 3
!macroend

!macro CheckLink relative
    System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR${relative}") i.r6'
    ${If} $6 <> -1
        IntOp $6 $6 & 0x400
        ${If} $6 <> 0
            !insertmacro StopWith NotOurs 2
        ${EndIf}
    ${EndIf}
!macroend

!macro CheckFile relative
    !insertmacro CheckLink "\${relative}"
    ${If} ${FileExists} "$INSTDIR\${relative}"
        ; A zero-sharing write handle fails if a program still has its image mapped.
        System::Call 'kernel32::CreateFileW(w "$INSTDIR\${relative}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r6'
        ${If} $6 = -1
            !insertmacro StopWith InUse 4
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r6)'
    ${EndIf}
!macroend

!macro RequireMarker
    !insertmacro CheckLink "\installed.flag"
    ClearErrors
    FileOpen $0 "$INSTDIR\installed.flag" r
    IfErrors badMarker
    StrCpy $2 ""
    FileRead $0 $1
    FileRead $0 $2
    FileClose $0
    StrCmpS $1 "${MARKER}" 0 badMarker
    StrCmp $2 "" validMarker
    badMarker:
        !insertmacro StopWith NotOurs 2
    validMarker:
    !insertmacro CheckLink "\examples"
    !insertmacro Files CheckFile
    !insertmacro CheckFile "Uninstall.exe"
!macroend

!macro CopyFile relative
    SetOutPath "$INSTDIR"
    File "/oname=${relative}" "${PAYLOAD}\${relative}"
!macroend
!macro RemoveFile relative
    Delete "$INSTDIR\${relative}"
!macroend

Section "everythingcli"
    SetShellVarContext current
    !insertmacro CheckDirectoryTree
    ClearErrors
    CreateDirectory "$INSTDIR"
    IfErrors writeFailed
    ; Require positive confirmation of emptiness, never treat an enumeration
    ; error or an unrelated non-empty folder as a new installation.
    System::Call 'shlwapi::PathIsDirectoryEmptyW(w "$INSTDIR") i.r6'
    ${If} $6 <> 1
        !insertmacro RequireMarker
    ${EndIf}
    ClearErrors
    CreateDirectory "$INSTDIR\examples"
    SetOutPath "$INSTDIR"
    FileOpen $0 "$INSTDIR\installed.flag" w
    IfErrors writeFailed
    FileWrite $0 "${MARKER}"
    FileClose $0
    SetOverwrite on
    !insertmacro Files CopyFile
    SetOutPath "$INSTDIR"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfErrors writeFailed
    !ifndef SANDBOX
        CreateShortcut "$SMPROGRAMS\everythingcli.lnk" "$INSTDIR\everythingcli-desktop.exe"
        CreateShortcut "$DESKTOP\everythingcli.lnk" "$INSTDIR\everythingcli-desktop.exe"
        WriteRegStr HKCU "${REG}" "DisplayName" "everythingcli"
        WriteRegStr HKCU "${REG}" "DisplayVersion" "${VERSION}"
        WriteRegStr HKCU "${REG}" "Publisher" "everythingcli contributors"
        WriteRegStr HKCU "${REG}" "InstallLocation" "$INSTDIR"
        WriteRegStr HKCU "${REG}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
        WriteRegStr HKCU "${REG}" "DisplayIcon" "$INSTDIR\everythingcli-desktop.exe"
        WriteRegStr HKCU "${REG}" "URLInfoAbout" "https://github.com/Znfooe/everythingcli"
        WriteRegDWORD HKCU "${REG}" "NoModify" 1
        WriteRegDWORD HKCU "${REG}" "NoRepair" 1
        IfErrors writeFailed
    !endif
    Goto complete
    writeFailed:
        !insertmacro StopWith Failed 5
    complete:
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    !insertmacro CheckDirectoryTree
    !insertmacro RequireMarker
    !ifndef SANDBOX
        ReadRegStr $0 HKCU "${REG}" "InstallLocation"
        ${If} $0 == $INSTDIR
            Delete "$DESKTOP\everythingcli.lnk"
            Delete "$SMPROGRAMS\everythingcli.lnk"
            DeleteRegKey HKCU "${REG}"
        ${EndIf}
    !endif
    !insertmacro Files RemoveFile
    Delete "$INSTDIR\installed.flag"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR\examples"
    RMDir "$INSTDIR"
SectionEnd
