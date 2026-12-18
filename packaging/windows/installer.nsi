; Nepocord Windows Installer Script (NSIS Modern UI 2)
; Installs per-user to $LOCALAPPDATA\Programs\Nepocord without elevation
; No automatic updates. Keep account data separate from program files.

Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"

!define PRODUCT_NAME "Nepocord Rust Edition"
!define PRODUCT_PUBLISHER "Nepocord contributors"
!define PRODUCT_WEB_SITE "https://github.com/setmeia76/nepocord"
!define APP_EXE "nepocord.exe"
!define APP_ID "app.nepocord.rust"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif

!ifndef DIST_DIR
  !if /FileExists "dist"
    !define DIST_DIR "dist"
  !else
    !define DIST_DIR "..\..\dist"
  !endif
!endif

!ifndef OUTPUT_DIR
  !if /FileExists "dist"
    !define OUTPUT_DIR "dist-installer"
  !else
    !define OUTPUT_DIR "..\..\dist-installer"
  !endif
!endif

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1046 "ProductName" "${PRODUCT_NAME}"
VIAddVersionKey /LANG=1046 "CompanyName" "${PRODUCT_PUBLISHER}"
VIAddVersionKey /LANG=1046 "FileDescription" "Instalador do ${PRODUCT_NAME}"
VIAddVersionKey /LANG=1046 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "LegalCopyright" "Serein contributors e Nepocord contributors"
Name "${PRODUCT_NAME} ${VERSION}"
OutFile "${OUTPUT_DIR}\Nepocord-Rust-${VERSION}-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Nepocord Rust Edition"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "InstallLocation"

!if /FileExists "packaging\windows\Nepocord.ico"
  !define MUI_ICON "packaging\windows\Nepocord.ico"
  !define MUI_UNICON "packaging\windows\Nepocord.ico"
!else if /FileExists "${__FILEDIR__}\Nepocord.ico"
  !define MUI_ICON "${__FILEDIR__}\Nepocord.ico"
  !define MUI_UNICON "${__FILEDIR__}\Nepocord.ico"
!else if /FileExists "Nepocord.ico"
  !define MUI_ICON "Nepocord.ico"
  !define MUI_UNICON "Nepocord.ico"
!else
  !define MUI_ICON "${__FILEDIR__}\Nepocord.ico"
  !define MUI_UNICON "${__FILEDIR__}\Nepocord.ico"
!endif

!define MUI_ABORTWARNING

; UI Pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${DIST_DIR}\LICENSE-MIT"
; Fixed per-user target keeps upgrades and uninstalls isolated.
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir ${PRODUCT_NAME}"
!insertmacro MUI_PAGE_FINISH

; Uninstaller UI Pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "PortugueseBR"

; The installer uses the x86 NSIS stub, including on x64 and ARM64 Windows.
!if ${NSIS_PTR_SIZE} != 4
  !error "The process-entry layout requires the x86 NSIS installer stub."
!endif

; Returns 0 when absent, 1 when running, 2 when the snapshot cannot be checked.
!macro NepocordProcessCheck PREFIX
Function ${PREFIX}CheckNepocordRunning
  System::Store "s"
  StrCpy $R0 2
  System::Call 'kernel32::CreateToolhelp32Snapshot(i 2, i 0) p .r0'
  ${If} $0 != -1
    System::Alloc 556
    Pop $1
    ${If} $1 != 0
      ; PROCESSENTRY32W: dwSize followed by 32 bytes of fields and WCHAR[260].
      System::Call '*$1(i 556)'
      System::Call 'kernel32::Process32FirstW(p r0, p r1) i .r2 ?e'
      Pop $3
      ${DoWhile} $2 != 0
        System::Call '*$1(&v36, &w260 .r4)'
        ${If} $4 == "${APP_EXE}"
          StrCpy $R0 1
          ${Break}
        ${EndIf}
        System::Call 'kernel32::Process32NextW(p r0, p r1) i .r2 ?e'
        Pop $3
      ${Loop}
      ${If} $2 == 0
      ${AndIf} $3 == 18 ; ERROR_NO_MORE_FILES, not an enumeration failure.
        StrCpy $R0 0
      ${EndIf}
      System::Free $1
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
  Push $R0
  System::Store "l"
FunctionEnd
!macroend
!insertmacro NepocordProcessCheck ""
!insertmacro NepocordProcessCheck "un."

Function RegisterNotificationShortcut
  System::Store "s"
  StrCpy $R0 2
  StrCpy $1 0
  ; CreateShortcut initializes COM. Update the saved shortcut's native property store.
  System::Call 'shell32::SHGetPropertyStoreFromParsingName(w "$SMPROGRAMS\${PRODUCT_NAME}.lnk", p 0, i 2, g "${IID_IPropertyStore}", *p .r1) i .r0'
  ${If} $0 >= 0
    StrCpy $4 0
    System::Call 'shlwapi::SHStrDupW(w "${APP_ID}", *p .r4) i .r0'
    ${If} $0 >= 0
      System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID}) p .r2'
      System::Alloc ${SYSSIZEOF_PROPVARIANT}
      Pop $3
      ${If} $2 != 0
      ${AndIf} $3 != 0
        System::Call '*$3(&i2 ${VT_LPWSTR}, &i6 0, p r4)'
        ${IPropertyStore::SetValue} $1 '($2, $3) .r0'
        ${If} $0 >= 0
          ${IPropertyStore::Commit} $1 '() .r0'
          ${If} $0 >= 0
            StrCpy $R0 0
          ${EndIf}
        ${EndIf}
      ${EndIf}
      System::Free $3
      System::Free $2
    ${EndIf}
    System::Call 'ole32::CoTaskMemFree(p r4)'
    ${IUnknown::Release} $1 ''
  ${EndIf}
  Push $R0
  System::Store "l"
FunctionEnd

Function .onInit
  SetShellVarContext current
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "O Nepocord requer o Windows de 64 bits." /SD IDOK
    SetErrorLevel 2
    Abort
  ${Else}
    SetRegView 64
  ${EndIf}

  ${Do}
    Call CheckNepocordRunning
    Pop $0
    ${If} $0 == 2
      MessageBox MB_OK|MB_ICONSTOP "Não foi possível verificar se o Nepocord está aberto. Feche o aplicativo e tente novamente." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Feche o Nepocord antes de continuar." /SD IDCANCEL IDRETRY retry_init IDCANCEL cancel_init
      retry_init:
        ${Continue}
      cancel_init:
        SetErrorLevel 1
        Abort
    ${Else}
      ${Break}
    ${EndIf}
  ${Loop}
FunctionEnd

Section "MainSection" SEC01
  SetOutPath "$INSTDIR"
  SetOverwrite on

  !include "${DIST_DIR}\payload.nsh"
  SetOutPath "$INSTDIR"

  ; Create uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Write Add/Remove Programs uninstall registry keys
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "URLInfoAbout" "${PRODUCT_WEB_SITE}"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "EstimatedSize" "$0"

  ; Keep uninstall registration available even if shortcut creation fails.
  ClearErrors
  CreateDirectory "$SMPROGRAMS"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  StrCpy $0 2
  ${IfNot} ${Errors}
    Call RegisterNotificationShortcut
    Pop $0
  ${EndIf}
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Falha ao registrar o atalho para notificações. Remova a instalação incompleta em Aplicativos instalados." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
SectionEnd

Function un.onInit
  SetShellVarContext current
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}

  ${Do}
    Call un.CheckNepocordRunning
    Pop $0
    ${If} $0 == 2
      MessageBox MB_OK|MB_ICONSTOP "Não foi possível verificar se o Nepocord está aberto." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Feche o Nepocord antes de desinstalar." /SD IDCANCEL IDRETRY retry_uninit IDCANCEL cancel_uninit
      retry_uninit:
        ${Continue}
      cancel_uninit:
        SetErrorLevel 1
        Abort
    ${Else}
      ${Break}
    ${EndIf}
  ${Loop}
FunctionEnd

Section "Uninstall"
  SetOutPath "$TEMP"
  ; Remove Start Menu shortcut
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"

  ; Remove Run registry key if startup was configured
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Nepocord"

  ; Remove Uninstall registry keys
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

  ; Remove only the packaged files. Never delete a user's directory recursively.
  !include "${DIST_DIR}\remove.nsh"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
