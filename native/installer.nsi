Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "x64.nsh"
!define APP "Warraq Native Preview"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\WarraqNativePreview"
Name "${APP}"
OutFile "target\release\bundle\WarraqNative-${VERSION}-x64-setup.exe"
InstallDir "$LOCALAPPDATA\WarraqNative\bin"
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Warraq"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"
LangString MsiConflict ${LANG_ENGLISH} "Remove the MSI edition of Warraq Native Preview first."
LangString MsiConflict ${LANG_ARABIC} "أزل نسخة MSI من معاينة وَرَّاق الأصلية أولاً."

Function .onInit
  ${IfNot} ${RunningX64}
    Abort
  ${EndIf}
  SetRegView 64
  ReadRegStr $0 HKCU "Software\WarraqNativePreview" "MSI"
  ${If} $0 != ""
    MessageBox MB_OK|MB_ICONSTOP "$(MsiConflict)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "$LOCALAPPDATA\WarraqNative\bin"
  SetOutPath "$INSTDIR"
  AllowSkipFiles off
  ; Store the two small payloads verbatim for offline byte verification.
  SetCompress off
  File "target\release\warraq-native.exe"
  File "target\release\THIRD-PARTY.txt"
  SetCompress auto
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\warraq-native.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Warraq"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\warraq-native.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  Delete "$INSTDIR\warraq-native.exe"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
