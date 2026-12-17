; Installer for Lumen Viewer.
;
; It installs for the person running it, not for the machine: everything goes under their
; own folder and their own part of the registry, so Windows never asks for administrator
; rights. A photo viewer is not worth a UAC prompt, and it keeps one person's choice of
; viewer from being imposed on everyone who uses the computer.
;
; The file associations and the folder menu are not written here. The program registers
; itself, through `--register`, and un-registers through `--unregister`: one description
; of where things go, in the program, rather than a copy of it in this script that would
; drift the first time either changed.
;
; Build it with:  makensis installer\lumen-viewer.nsi
; It expects the release build and pdfium.dll to be in target\release already.

Unicode true
SetCompressor /SOLID lzma

!define APP_NAME     "Lumen Viewer"
!define APP_EXE      "lumen_viewer.exe"
!define APP_VERSION  "0.1.0"
!define APP_PUBLISHER "Lumen Viewer"
!define APP_URL      "https://github.com/foxen2005/lumen-viewer"
!define UNINST_KEY   "Software\Microsoft\Windows\CurrentVersion\Uninstall\LumenViewer"

Name "${APP_NAME}"
OutFile "..\target\LumenViewer-${APP_VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Lumen Viewer"
InstallDirRegKey HKCU "Software\LumenViewer" "InstallDir"
RequestExecutionLevel user
ShowInstDetails show
ShowUnInstDetails show

!include "MUI2.nsh"

!define MUI_ICON   "..\assets\icons\app.ico"
!define MUI_UNICON "..\assets\icons\app.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir ${APP_NAME}"

!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "English"

; ---------------------------------------------------------------------------

Section "Programa" SEC_APP
  SectionIn RO
  SetOutPath "$INSTDIR"

  File "..\target\release\${APP_EXE}"
  File "..\target\release\pdfium.dll"
  File "..\LICENSE"
  File "..\README.md"
  File "..\THIRD-PARTY.md"
  SetOutPath "$INSTDIR\licenses"
  File "..\licenses\*.txt"
  SetOutPath "$INSTDIR"

  ; Ask the program to put itself in the "Open with" list, in Windows' Default apps and
  ; on the right-click menu of a folder. It knows where those live; this script does not.
  nsExec::ExecToLog '"$INSTDIR\${APP_EXE}" --register'
  Pop $0
  ${If} $0 != 0
    DetailPrint "Aviso: no se pudieron registrar las asociaciones de archivo (codigo $0)."
    DetailPrint "El programa funciona igual; se pueden poner despues desde sus ajustes."
  ${EndIf}

  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  WriteRegStr HKCU "Software\LumenViewer" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName"     "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion"  "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher"       "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout"    "${APP_URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon"     "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section /o "Acceso directo en el escritorio" SEC_DESKTOP
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

LangString DESC_APP     ${LANG_SPANISH} "El visor, la biblioteca pdfium para los archivos .ai, y las asociaciones de archivo."
LangString DESC_DESKTOP ${LANG_SPANISH} "Dejar tambien un acceso directo en el escritorio."
LangString DESC_APP     ${LANG_ENGLISH} "The viewer, the pdfium library for .ai files, and the file associations."
LangString DESC_DESKTOP ${LANG_ENGLISH} "Also leave a shortcut on the desktop."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_APP}     $(DESC_APP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} $(DESC_DESKTOP)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---------------------------------------------------------------------------

Section "Uninstall"
  ; Undone by the program itself, so it matches exactly what it wrote. This runs while
  ; the file is still there — after `Delete` there would be nothing left to ask.
  nsExec::ExecToLog '"$INSTDIR\${APP_EXE}" --unregister'
  Pop $0

  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY.md"
  Delete "$INSTDIR\licenses\*.txt"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\LumenViewer"

  ; What the person chose is theirs: the settings and the list of folders stay unless
  ; they ask for them to go.
  MessageBox MB_YESNO|MB_ICONQUESTION \
    "¿Borrar tambien los ajustes y la lista de carpetas recientes?" \
    /SD IDNO IDNO keep_settings
    RMDir /r "$APPDATA\LumenViewer"
  keep_settings:
SectionEnd
