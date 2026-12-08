!include "MUI2.nsh"

Name "AURA-MOUSE 1.0.0"
OutFile "../dist/AURA-MOUSE-1.0.0-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\AURA-MOUSE"
InstallDirRegKey HKCU "Software\AURA-MOUSE" "InstallDir"
RequestExecutionLevel user
Unicode True
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\AURA-MOUSE.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch AURA-MOUSE now"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "AURA-MOUSE" SecMain
  SetOutPath "$INSTDIR"
  File "../dist/win64-mouse/AURA-MOUSE.exe"

  WriteRegStr HKCU "Software\AURA-MOUSE" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\AURA-MOUSE"
  CreateShortcut "$SMPROGRAMS\AURA-MOUSE\AURA-MOUSE.lnk" "$INSTDIR\AURA-MOUSE.exe"
  CreateShortcut "$SMPROGRAMS\AURA-MOUSE\Uninstall AURA-MOUSE.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\AURA-MOUSE.lnk" "$INSTDIR\AURA-MOUSE.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "DisplayName" "AURA-MOUSE · Wireless Battery & Pointer Studio"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "DisplayVersion" "1.0.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "Publisher" "Aura Circle / LeanProIQ"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\AURA-MOUSE.lnk"
  Delete "$SMPROGRAMS\AURA-MOUSE\AURA-MOUSE.lnk"
  Delete "$SMPROGRAMS\AURA-MOUSE\Uninstall AURA-MOUSE.lnk"
  RMDir "$SMPROGRAMS\AURA-MOUSE"

  Delete "$INSTDIR\AURA-MOUSE.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AURA-MOUSE"
  DeleteRegKey HKCU "Software\AURA-MOUSE"
SectionEnd
