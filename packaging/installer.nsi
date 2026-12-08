!include "MUI2.nsh"

Name "AURA-APEX 1.3.0"
OutFile "../dist/AURA-APEX-1.3.0-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\AURA-APEX"
InstallDirRegKey HKCU "Software\AURA-APEX" "InstallDir"
RequestExecutionLevel user
Unicode True
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\AURA-APEX.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch AURA-APEX now"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "AURA-APEX" SecMain
  SetOutPath "$INSTDIR"
  File "../dist/win64-apex/AURA-APEX.exe"
  File "../dist/win64-apex/README.txt"

  WriteRegStr HKCU "Software\AURA-APEX" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\AURA-APEX"
  CreateShortcut "$SMPROGRAMS\AURA-APEX\AURA-APEX.lnk" "$INSTDIR\AURA-APEX.exe"
  CreateShortcut "$SMPROGRAMS\AURA-APEX\Uninstall AURA-APEX.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\AURA-APEX.lnk" "$INSTDIR\AURA-APEX.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "DisplayName" "AURA-APEX · Aura Circle Studio"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "DisplayVersion" "1.3.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "Publisher" "Aura Circle / LeanProIQ"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\AURA-APEX.lnk"
  Delete "$SMPROGRAMS\AURA-APEX\AURA-APEX.lnk"
  Delete "$SMPROGRAMS\AURA-APEX\Uninstall AURA-APEX.lnk"
  RMDir "$SMPROGRAMS\AURA-APEX"

  Delete "$INSTDIR\AURA-APEX.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-APEX"
  DeleteRegKey HKCU "Software\AURA-APEX"
SectionEnd
