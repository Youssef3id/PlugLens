; The Windows installer. packaging/windows.sh collects the files and runs this.
; It installs for one person only, so it needs no administrator.
Unicode true
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PlugLens"

Name "PlugLens"
OutFile "..\dist\PlugLens-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\PlugLens"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\pluglens.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\bin\pluglens.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Windows does not let anyone replace a program that is running.
!macro CloseFirst
  retry:
  ClearErrors
  IfFileExists "$INSTDIR\bin\pluglens.exe" 0 free
  FileOpen $0 "$INSTDIR\bin\pluglens.exe" a
  IfErrors 0 close
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Close PlugLens first, then click Retry." /SD IDCANCEL IDRETRY retry
  Abort
  close:
  FileClose $0
  free:
!macroend

Section
  !insertmacro CloseFirst
  ; Libraries of an older version must not mix with the new ones.
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\lib"
  SetOutPath "$INSTDIR"
  File /r "..\dist\windows\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\PlugLens.lnk" "$INSTDIR\bin\pluglens.exe" "" "$INSTDIR\pluglens.ico"
  WriteRegStr HKCU "${KEY}" "DisplayName" "PlugLens"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\pluglens.ico"
  WriteRegStr HKCU "${KEY}" "Publisher" "PlugLens"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro CloseFirst
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\lib"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\pluglens.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\PlugLens.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
