; Mono for Windows: the installer (Mono-Windows-Setup.exe).
;
; Per user, no administrator rights: installs to %LOCALAPPDATA%\Programs\Mono, adds a Start
; menu shortcut and an entry in Settings -> Apps (with an uninstaller), and makes sure the
; Microsoft Edge WebView2 Runtime that Mono draws its window with is there (it comes with
; Windows 11 and current Windows 10; if not, its official bootstrapper is fetched).
;
; Built by .github/workflows/release.yml, by hand:
;   makensis /INPUTCHARSET UTF8 /DVERSION=0.1.0 /DSTAGE=C:\path\to\folder\with\Mono.exe ^
;            /DOUTFILE=C:\path\to\Mono-Windows-Setup.exe packaging\windows\installer.nsi
; STAGE holds Mono.exe, LICENSE.txt and NOTICE.txt.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
; Numbers only (no "-beta"), for the file's version resource.
!ifndef VERSION_NUM
  !define VERSION_NUM "${VERSION}"
!endif
!ifndef STAGE
  !error "Pass /DSTAGE=<folder with Mono.exe, LICENSE.txt and NOTICE.txt>"
!endif
!ifndef OUTFILE
  !define OUTFILE "Mono-Windows-Setup.exe"
!endif

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mono"
; Where the app registers its name and icon for notifications (src/win.rs).
!define APP_ID_KEY "Software\Classes\AppUserModelId\Mono.Calendar"
; Set by a running Mono (src/win.rs, hand_off_to_running_copy).
!define RUNNING_EVENT "Local\Mono.Calendar.ShowWindow"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
; Microsoft's Evergreen WebView2 bootstrapper and the page it comes from.
!define WEBVIEW2_URL "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
!define WEBVIEW2_PAGE "https://developer.microsoft.com/microsoft-edge/webview2/"

Name "Mono"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Mono"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
BrandingText "Mono ${VERSION}"
VIProductVersion "${VERSION_NUM}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Mono"
VIAddVersionKey /LANG=1033 "FileDescription" "Mono Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define MUI_ICON "..\..\assets\icon\Mono.ico"
!define MUI_UNICON "..\..\assets\icon\Mono.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\Mono.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; The first one is the fallback; otherwise Windows' display language picks.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Ukrainian"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "Dutch"

LangString MonoRunning ${LANG_ENGLISH} "Mono is running. Quit it first: click its icon in the system tray and choose “Quit Mono”. Then click Retry."
LangString MonoRunning ${LANG_RUSSIAN} "Mono запущен. Сначала завершите его: щёлкните его значок в трее и выберите «Завершить Mono». Затем нажмите «Повтор»."
LangString MonoRunning ${LANG_UKRAINIAN} "Mono запущено. Спершу завершіть його: клацніть його значок у треї та виберіть «Завершити Mono». Потім натисніть «Повторити»."
LangString MonoRunning ${LANG_GERMAN} "Mono läuft gerade. Beende es zuerst: Klicke auf sein Symbol im Infobereich und wähle „Mono beenden“. Klicke dann auf „Wiederholen“."
LangString MonoRunning ${LANG_FRENCH} "Mono est ouvert. Quittez-le d’abord : cliquez sur son icône dans la zone de notification et choisissez « Quitter Mono ». Cliquez ensuite sur Réessayer."
LangString MonoRunning ${LANG_SPANISH} "Mono está abierto. Ciérralo primero: haz clic en su icono de la bandeja del sistema y elige «Salir de Mono». Luego haz clic en Reintentar."
LangString MonoRunning ${LANG_DUTCH} "Mono is actief. Sluit het eerst af: klik op het pictogram in het systeemvak en kies ‘Stop Mono’. Klik daarna op Opnieuw."

LangString WebView2Installing ${LANG_ENGLISH} "Installing Microsoft Edge WebView2…"
LangString WebView2Installing ${LANG_RUSSIAN} "Установка Microsoft Edge WebView2…"
LangString WebView2Installing ${LANG_UKRAINIAN} "Встановлення Microsoft Edge WebView2…"
LangString WebView2Installing ${LANG_GERMAN} "Microsoft Edge WebView2 wird installiert …"
LangString WebView2Installing ${LANG_FRENCH} "Installation de Microsoft Edge WebView2…"
LangString WebView2Installing ${LANG_SPANISH} "Instalando Microsoft Edge WebView2…"
LangString WebView2Installing ${LANG_DUTCH} "Microsoft Edge WebView2 installeren…"

LangString WebView2Failed ${LANG_ENGLISH} "Mono needs Microsoft Edge WebView2, which couldn’t be installed automatically. Open its download page?"
LangString WebView2Failed ${LANG_RUSSIAN} "Для Mono нужен Microsoft Edge WebView2, но установить его автоматически не удалось. Открыть страницу загрузки?"
LangString WebView2Failed ${LANG_UKRAINIAN} "Для Mono потрібен Microsoft Edge WebView2, але встановити його автоматично не вдалося. Відкрити сторінку завантаження?"
LangString WebView2Failed ${LANG_GERMAN} "Mono braucht Microsoft Edge WebView2, das sich nicht automatisch installieren ließ. Downloadseite öffnen?"
LangString WebView2Failed ${LANG_FRENCH} "Mono a besoin de Microsoft Edge WebView2, qui n’a pas pu être installé automatiquement. Ouvrir la page de téléchargement ?"
LangString WebView2Failed ${LANG_SPANISH} "Mono necesita Microsoft Edge WebView2 y no se ha podido instalar automáticamente. ¿Abrir la página de descarga?"
LangString WebView2Failed ${LANG_DUTCH} "Mono heeft Microsoft Edge WebView2 nodig, maar dat kon niet automatisch worden geïnstalleerd. Downloadpagina openen?"

; Wait until no Mono is running (an open Mono.exe can't be replaced or removed). Asks the
; user; a silent run waits up to a minute and then gives up with exit code 2.
!macro WAIT_FOR_MONO_TO_QUIT
  StrCpy $R9 0
  ${Do}
    System::Call 'kernel32::OpenEventW(i 0x00100000, i 0, w "${RUNNING_EVENT}") p .r0'
    ${If} $0 = 0
      ${Break}
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
    ${If} ${Silent}
      IntOp $R9 $R9 + 1
      ${If} $R9 > 60
        SetErrorLevel 2
        Quit
      ${EndIf}
      Sleep 1000
    ${Else}
      MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "$(MonoRunning)" IDRETRY +2
      Quit
    ${EndIf}
  ${Loop}
!macroend

Function .onInit
  !insertmacro WAIT_FOR_MONO_TO_QUIT
FunctionEnd

Function un.onInit
  !insertmacro WAIT_FOR_MONO_TO_QUIT
FunctionEnd

; Is the WebView2 Runtime installed (per machine, 32- or 64-bit view, or per user)?
Function HasWebView2
  ReadRegStr $1 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  ${If} $1 == ""
  ${OrIf} $1 == "0.0.0.0"
    ReadRegStr $1 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  ${EndIf}
  ${If} $1 == ""
  ${OrIf} $1 == "0.0.0.0"
    ReadRegStr $1 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  ${EndIf}
  ${If} $1 == "0.0.0.0"
    StrCpy $1 ""
  ${EndIf}
FunctionEnd

Function EnsureWebView2
  Call HasWebView2
  ${If} $1 != ""
    Return
  ${EndIf}
  DetailPrint "$(WebView2Installing)"
  StrCpy $2 "$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe"
  ; curl.exe ships with Windows 10 (1803+) and 11; PowerShell as a fallback.
  nsExec::ExecToLog '"$WINDIR\System32\curl.exe" -fsSL --retry 2 -o "$2" "${WEBVIEW2_URL}"'
  Pop $0
  ${IfNot} ${FileExists} "$2"
    nsExec::ExecToLog `powershell -NoProfile -ExecutionPolicy Bypass -Command "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -UseBasicParsing -Uri '${WEBVIEW2_URL}' -OutFile '$2'"`
    Pop $0
  ${EndIf}
  ${If} ${FileExists} "$2"
    ExecWait '"$2" /silent /install' $0
  ${EndIf}
  Call HasWebView2
  ${If} $1 == ""
  ${AndIfNot} ${Silent}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(WebView2Failed)" IDNO +2
    ExecShell "open" "${WEBVIEW2_PAGE}"
  ${EndIf}
FunctionEnd

Section "Mono"
  InitPluginsDir
  Call EnsureWebView2

  SetOutPath "$INSTDIR"
  File "${STAGE}\Mono.exe"
  File "${STAGE}\LICENSE.txt"
  File "${STAGE}\NOTICE.txt"
  ; The focus sounds' recordings.
  SetOutPath "$INSTDIR\ambient"
  File "${STAGE}\ambient\*.m4a"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall Mono.exe"
  CreateShortCut "$SMPROGRAMS\Mono.lnk" "$INSTDIR\Mono.exe"

  ; Settings -> Apps
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Mono"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Mono"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\Mono.exe,0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall Mono.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall Mono.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Mono.lnk"
  Delete "$INSTDIR\Mono.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\ambient\*.m4a"
  ; What updates leave behind (src/update/service.rs): a replaced file Mono couldn't remove
  ; yet ("Mono.exe.old", still in use) and the folder updates are downloaded into.
  Delete "$INSTDIR\*.old"
  Delete "$INSTDIR\ambient\*.old"
  RMDir /r "$LOCALAPPDATA\Mono\updates"
  RMDir "$INSTDIR\ambient"
  Delete "$INSTDIR\Uninstall Mono.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${APP_ID_KEY}"
  ; The web view's cache. Your calendar stays in %APPDATA%\Mono (delete that folder to remove it too).
  RMDir /r "$LOCALAPPDATA\Mono\EBWebView"
  RMDir "$LOCALAPPDATA\Mono"
SectionEnd
