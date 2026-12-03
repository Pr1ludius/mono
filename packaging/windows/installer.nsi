; Mono for Windows: the installer (Mono-Windows-Setup.exe).
;
; Per user, no administrator rights: installs to %LOCALAPPDATA%\Programs\Mono, adds a Start
; menu shortcut and an entry in Settings -> Apps (with an uninstaller), and makes sure the
; Microsoft Edge WebView2 Runtime that Mono draws its window with is there (it comes with
; Windows 11 and current Windows 10; if not, its official bootstrapper is fetched).
;
; What the user sees: one dark Mono screen with an Install button, a progress bar for a
; second or two, and then Mono itself; Setup closes. Two clicks from the download: the file,
; then Install. An "Options" link on that screen leads to a page with the folder, a desktop
; shortcut (off) and "open Mono when it's installed" (on); nobody has to go there.
;
; Only what NSIS 3 ships: Modern UI 2, nsDialogs, System, nsExec. No other plug-ins.
;
; Built by .github/workflows/release.yml, by hand:
;   makensis /INPUTCHARSET UTF8 /DVERSION=0.1.0 /DSTAGE=C:\path\to\folder\with\Mono.exe ^
;            /DOUTFILE=C:\path\to\Mono-Windows-Setup.exe packaging\windows\installer.nsi
; STAGE holds Mono.exe, LICENSE.txt, NOTICE.txt and ambient\*.m4a.
; .github/workflows/installer-check.yml builds it too, installs and uninstalls it on a real
; Windows and keeps pictures of each page (docs/RELEASING.md, "The Windows installer").
;
; On the command line: /S installs without a window (and doesn't start Mono), /D=C:\folder
; (last, no quotes) picks the folder. The uninstaller takes /S too.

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

; The icon of Mono-Windows-Setup.exe and of "Uninstall Mono.exe": the app's own icon file,
; the one build.rs puts into Mono.exe (one look for light and dark since Round 44; the name
; stays). The shortcuts and Settings -> Apps show Mono.exe's own icon, so they always match.
!define APP_ICON "..\..\assets\icon\MonoDark.ico"

; The look: the website's dark colours. The two pictures in art\ end in ART_BG at the edge
; where they meet the rest of the window, so change the colour there too (art\render.py).
!define ART_BG "060914"
!define ART_TEXT "F4F6FB"
!define ART_TEXT_SOFT "C3C9D9"
!define ART_LINK "8CCBFF"
; The same two as Windows colour values (0x00BBGGRR), for the title bar and the pictures.
!define ART_BG_COLORREF 0x00140906
!define ART_TEXT_COLORREF 0x00FBF6F4

Name "Mono"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Mono"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
BrandingText "Mono ${VERSION}"
; Windows' own interface font instead of NSIS's small "MS Shell Dlg" 8. The window grows
; with it; the pictures are fitted to their places when it opens (SmoothImage).
SetFont "Segoe UI" 9
; No list of copied files: the progress bar and one line of text are enough.
ShowInstDetails nevershow
ShowUninstDetails nevershow
VIProductVersion "${VERSION_NUM}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Mono"
VIAddVersionKey /LANG=1033 "FileDescription" "Mono Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "nsDialogs.nsh"
!include "WinMessages.nsh"

!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
; The Welcome page and the header of the other pages, dark with light text.
!define MUI_BGCOLOR "${ART_BG}"
!define MUI_TEXTCOLOR "${ART_TEXT}"
; The pictures, drawn three times as large as NSIS's classic 164 x 314 and 150 x 57 so they
; stay sharp on any display. Modern UI stretches them into place roughly; GuiInit and
; WelcomeShow then put a smoothly scaled copy there (SmoothImage).
!define MUI_WELCOMEFINISHPAGE_BITMAP "art\side.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "art\header.bmp"
!define MUI_CUSTOMFUNCTION_GUIINIT GuiInit
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.GuiInit

; Is the Options page wanted? (Set by the link on the Welcome page.)
Var ShowOptions
; The choices on the Options page, 1 or 0, and its controls.
Var WantDesktop
Var WantOpen
Var OptDir
Var OptDesktop
Var OptOpen

; Installer: Welcome (with the Install button), Options (only on request), progress.
!define MUI_WELCOMEPAGE_TITLE "$(WelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeText)"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE WelcomeLeave
!insertmacro MUI_PAGE_WELCOME
Page custom OptionsPage OptionsLeave
!insertmacro MUI_PAGE_INSTFILES
; Uninstaller: a question (which also says what stays), progress.
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(UninstallNote)"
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

; Every text of Setup's own, in the seven languages. (The buttons, "Installing" and the
; like are NSIS's, which has them in all seven.)
LangString WelcomeTitle ${LANG_ENGLISH} "Install Mono"
LangString WelcomeTitle ${LANG_RUSSIAN} "Установка Mono"
LangString WelcomeTitle ${LANG_UKRAINIAN} "Встановлення Mono"
LangString WelcomeTitle ${LANG_GERMAN} "Mono installieren"
LangString WelcomeTitle ${LANG_FRENCH} "Installer Mono"
LangString WelcomeTitle ${LANG_SPANISH} "Instalar Mono"
LangString WelcomeTitle ${LANG_DUTCH} "Mono installeren"

LangString WelcomeText ${LANG_ENGLISH} "A calendar and to-do list in one quiet window. No account, no ads, no tracking: your plans stay on this computer.$\r$\n$\r$\nSetup takes a few seconds. Mono ${VERSION} is installed for you only and needs no administrator rights."
LangString WelcomeText ${LANG_RUSSIAN} "Календарь и список дел в одном спокойном окне. Без аккаунта, рекламы и слежки: ваши планы остаются на этом компьютере.$\r$\n$\r$\nУстановка займёт несколько секунд. Mono ${VERSION} устанавливается только для вас, права администратора не нужны."
LangString WelcomeText ${LANG_UKRAINIAN} "Календар і список справ в одному спокійному вікні. Без облікового запису, реклами та стеження: ваші плани залишаються на цьому комп’ютері.$\r$\n$\r$\nВстановлення триватиме кілька секунд. Mono ${VERSION} встановлюється лише для вас, права адміністратора не потрібні."
LangString WelcomeText ${LANG_GERMAN} "Kalender und To-do-Liste in einem ruhigen Fenster. Kein Konto, keine Werbung, kein Tracking: Deine Pläne bleiben auf diesem Computer.$\r$\n$\r$\nDie Installation dauert ein paar Sekunden. Mono ${VERSION} wird nur für dich installiert und braucht keine Administratorrechte."
LangString WelcomeText ${LANG_FRENCH} "Un calendrier et une liste de tâches dans une seule fenêtre, au calme. Sans compte, sans publicité, sans pistage : vos projets restent sur cet ordinateur.$\r$\n$\r$\nL’installation prend quelques secondes. Mono ${VERSION} est installé pour vous seulement, sans droits d’administrateur."
LangString WelcomeText ${LANG_SPANISH} "Un calendario y una lista de tareas en una sola ventana tranquila. Sin cuenta, sin anuncios, sin rastreo: tus planes se quedan en este ordenador.$\r$\n$\r$\nLa instalación tarda unos segundos. Mono ${VERSION} se instala solo para ti y no necesita permisos de administrador."
LangString WelcomeText ${LANG_DUTCH} "Een agenda en takenlijst in één rustig venster. Geen account, geen advertenties, geen tracking: je plannen blijven op deze computer.$\r$\n$\r$\nDe installatie duurt een paar seconden. Mono ${VERSION} wordt alleen voor jou geïnstalleerd en heeft geen beheerdersrechten nodig."

LangString OptionsLink ${LANG_ENGLISH} "Options…"
LangString OptionsLink ${LANG_RUSSIAN} "Параметры…"
LangString OptionsLink ${LANG_UKRAINIAN} "Параметри…"
LangString OptionsLink ${LANG_GERMAN} "Optionen …"
LangString OptionsLink ${LANG_FRENCH} "Options…"
LangString OptionsLink ${LANG_SPANISH} "Opciones…"
LangString OptionsLink ${LANG_DUTCH} "Opties…"

LangString OptionsTitle ${LANG_ENGLISH} "Options"
LangString OptionsTitle ${LANG_RUSSIAN} "Параметры"
LangString OptionsTitle ${LANG_UKRAINIAN} "Параметри"
LangString OptionsTitle ${LANG_GERMAN} "Optionen"
LangString OptionsTitle ${LANG_FRENCH} "Options"
LangString OptionsTitle ${LANG_SPANISH} "Opciones"
LangString OptionsTitle ${LANG_DUTCH} "Opties"

LangString OptionsSubtitle ${LANG_ENGLISH} "Where Mono is installed, and what happens afterwards."
LangString OptionsSubtitle ${LANG_RUSSIAN} "Куда установить Mono и что сделать после установки."
LangString OptionsSubtitle ${LANG_UKRAINIAN} "Куди встановити Mono і що зробити після встановлення."
LangString OptionsSubtitle ${LANG_GERMAN} "Wohin Mono installiert wird und was danach passiert."
LangString OptionsSubtitle ${LANG_FRENCH} "Où installer Mono, et que faire ensuite."
LangString OptionsSubtitle ${LANG_SPANISH} "Dónde se instala Mono y qué pasa después."
LangString OptionsSubtitle ${LANG_DUTCH} "Waar Mono wordt geïnstalleerd en wat er daarna gebeurt."

LangString OptionsFolder ${LANG_ENGLISH} "Install Mono in this folder:"
LangString OptionsFolder ${LANG_RUSSIAN} "Установить Mono в эту папку:"
LangString OptionsFolder ${LANG_UKRAINIAN} "Встановити Mono в цю папку:"
LangString OptionsFolder ${LANG_GERMAN} "Mono in diesen Ordner installieren:"
LangString OptionsFolder ${LANG_FRENCH} "Installer Mono dans ce dossier :"
LangString OptionsFolder ${LANG_SPANISH} "Instalar Mono en esta carpeta:"
LangString OptionsFolder ${LANG_DUTCH} "Mono in deze map installeren:"

LangString OptionsDesktop ${LANG_ENGLISH} "Add a shortcut to the desktop"
LangString OptionsDesktop ${LANG_RUSSIAN} "Добавить ярлык на рабочий стол"
LangString OptionsDesktop ${LANG_UKRAINIAN} "Додати ярлик на робочий стіл"
LangString OptionsDesktop ${LANG_GERMAN} "Verknüpfung auf dem Desktop anlegen"
LangString OptionsDesktop ${LANG_FRENCH} "Ajouter un raccourci sur le bureau"
LangString OptionsDesktop ${LANG_SPANISH} "Añadir un acceso directo al escritorio"
LangString OptionsDesktop ${LANG_DUTCH} "Snelkoppeling op het bureaublad zetten"

LangString OptionsOpen ${LANG_ENGLISH} "Open Mono when it’s installed"
LangString OptionsOpen ${LANG_RUSSIAN} "Открыть Mono после установки"
LangString OptionsOpen ${LANG_UKRAINIAN} "Відкрити Mono після встановлення"
LangString OptionsOpen ${LANG_GERMAN} "Mono nach der Installation öffnen"
LangString OptionsOpen ${LANG_FRENCH} "Ouvrir Mono une fois installé"
LangString OptionsOpen ${LANG_SPANISH} "Abrir Mono al terminar la instalación"
LangString OptionsOpen ${LANG_DUTCH} "Mono openen na de installatie"

LangString FolderNotUsable ${LANG_ENGLISH} "Mono can’t be installed in this folder: Setup can’t write there. Choose another folder."
LangString FolderNotUsable ${LANG_RUSSIAN} "В эту папку Mono установить нельзя: программа установки не может в неё записывать. Выберите другую папку."
LangString FolderNotUsable ${LANG_UKRAINIAN} "У цю папку Mono встановити не можна: програма встановлення не може в неї записувати. Виберіть іншу папку."
LangString FolderNotUsable ${LANG_GERMAN} "In diesen Ordner lässt sich Mono nicht installieren: Setup kann dort nicht schreiben. Wähle einen anderen Ordner."
LangString FolderNotUsable ${LANG_FRENCH} "Impossible d’installer Mono dans ce dossier : le programme d’installation ne peut pas y écrire. Choisissez un autre dossier."
LangString FolderNotUsable ${LANG_SPANISH} "No se puede instalar Mono en esta carpeta: el instalador no puede escribir en ella. Elige otra carpeta."
LangString FolderNotUsable ${LANG_DUTCH} "Mono kan niet in deze map worden geïnstalleerd: Setup kan daar niet schrijven. Kies een andere map."

LangString OpeningMono ${LANG_ENGLISH} "Opening Mono…"
LangString OpeningMono ${LANG_RUSSIAN} "Запуск Mono…"
LangString OpeningMono ${LANG_UKRAINIAN} "Запуск Mono…"
LangString OpeningMono ${LANG_GERMAN} "Mono wird geöffnet …"
LangString OpeningMono ${LANG_FRENCH} "Ouverture de Mono…"
LangString OpeningMono ${LANG_SPANISH} "Abriendo Mono…"
LangString OpeningMono ${LANG_DUTCH} "Mono openen…"

LangString UninstallNote ${LANG_ENGLISH} "Mono will be removed from this computer. Your calendar and settings stay in $APPDATA\Mono; delete that folder too if you want them gone."
LangString UninstallNote ${LANG_RUSSIAN} "Mono будет удалён с этого компьютера. Календарь и настройки останутся в папке $APPDATA\Mono; удалите и её, если они больше не нужны."
LangString UninstallNote ${LANG_UKRAINIAN} "Mono буде видалено з цього комп’ютера. Календар і налаштування залишаться в папці $APPDATA\Mono; видаліть і її, якщо вони більше не потрібні."
LangString UninstallNote ${LANG_GERMAN} "Mono wird von diesem Computer entfernt. Dein Kalender und deine Einstellungen bleiben in $APPDATA\Mono; lösche auch diesen Ordner, wenn du sie nicht mehr brauchst."
LangString UninstallNote ${LANG_FRENCH} "Mono va être supprimé de cet ordinateur. Votre calendrier et vos réglages restent dans $APPDATA\Mono ; supprimez aussi ce dossier si vous n’en voulez plus."
LangString UninstallNote ${LANG_SPANISH} "Mono se eliminará de este ordenador. Tu calendario y tus ajustes se quedan en $APPDATA\Mono; borra también esa carpeta si ya no los quieres."
LangString UninstallNote ${LANG_DUTCH} "Mono wordt van deze computer verwijderd. Je agenda en instellingen blijven in $APPDATA\Mono; verwijder ook die map als je ze niet meer wilt."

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
; user, and Cancel is "Abort": back to the page when a page's button asked, out of Setup
; when it had only just started. A silent run waits up to a minute and then gives up with
; exit code 2.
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
      Abort
    ${EndIf}
  ${Loop}
!macroend

Function .onInit
  ; With a window, the question comes when Install is clicked (WelcomeLeave, OptionsLeave).
  ${If} ${Silent}
    !insertmacro WAIT_FOR_MONO_TO_QUIT
  ${EndIf}
  StrCpy $ShowOptions 0
  StrCpy $WantOpen 1
  ; A desktop shortcut only for who asks, or had one from an earlier Setup and kept it.
  StrCpy $WantDesktop 0
  ReadRegDWORD $0 HKCU "${UNINST_KEY}" "DesktopShortcut"
  ${If} $0 == 1
  ${AndIf} ${FileExists} "$DESKTOP\Mono.lnk"
    StrCpy $WantDesktop 1
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro WAIT_FOR_MONO_TO_QUIT
FunctionEnd

; Put the picture in the file into a picture control at exactly the control's size:
; scaled to the control's height with its proportions kept, averaged (GDI's HALFTONE), on
; ART_BG. "center" crops both sides alike or pads them; "right" keeps the right edge and
; crops or pads the left. Push the control, the .bmp and "center" or "right"; pops the new
; picture's handle, or 0 if anything failed, and then the control keeps what it showed.
!macro SMOOTH_IMAGE UN
Function ${UN}SmoothImage
  System::Store "S"
  Pop $9
  Pop $1
  Pop $0
  StrCpy $R0 0
  ; From the file, as a DIB section: LR_LOADFROMFILE | LR_CREATEDIBSECTION.
  System::Call 'user32::LoadImageW(p 0, w r1, i 0, i 0, i 0, i 0x2010) p .r2'
  ${If} $2 <> 0
    ; Room for a BITMAP (its width and height are the second and third number), then
    ; used for the control's RECT (width and height: the third and fourth).
    System::Call '*(i, i, i, i, i, i, i, i) p .r5'
    System::Call 'gdi32::GetObjectW(p r2, i 24, p r5)'
    System::Call '*$5(i, i .r3, i .r4)'
    System::Call 'user32::GetClientRect(p r0, p r5)'
    System::Call '*$5(i, i, i .r6, i .r7)'
    ${If} $3 > 0
    ${AndIf} $4 > 0
    ${AndIf} $6 > 0
    ${AndIf} $7 > 0
      ; $R1: the picture's width at the control's height; $R2: where its left edge goes.
      IntOp $R1 $3 * $7
      IntOp $R1 $R1 / $4
      IntOp $R2 $6 - $R1
      ${If} $9 == "center"
        IntOp $R2 $R2 / 2
      ${EndIf}
      System::Call 'user32::GetDC(p 0) p .r8'
      System::Call 'gdi32::CreateCompatibleDC(p r8) p .R3'
      System::Call 'gdi32::CreateCompatibleDC(p r8) p .R4'
      System::Call 'gdi32::CreateCompatibleBitmap(p r8, i r6, i r7) p .R0'
      System::Call 'user32::ReleaseDC(p 0, p r8)'
      ${If} $R0 <> 0
        System::Call 'gdi32::SelectObject(p R3, p r2) p .R5'
        System::Call 'gdi32::SelectObject(p R4, p R0) p .R6'
        System::Call 'gdi32::CreateSolidBrush(i ${ART_BG_COLORREF}) p .R7'
        System::Call 'user32::FillRect(p R4, p r5, p R7)'
        System::Call 'gdi32::DeleteObject(p R7)'
        ; 4 = HALFTONE; 0x00CC0020 = SRCCOPY.
        System::Call 'gdi32::SetStretchBltMode(p R4, i 4)'
        System::Call 'gdi32::SetBrushOrgEx(p R4, i 0, i 0, p 0)'
        System::Call 'gdi32::StretchBlt(p R4, i R2, i 0, i R1, i r7, p R3, i 0, i 0, i r3, i r4, i 0x00CC0020)'
        System::Call 'gdi32::SelectObject(p R3, p R5)'
        System::Call 'gdi32::SelectObject(p R4, p R6)'
      ${EndIf}
      System::Call 'gdi32::DeleteDC(p R3)'
      System::Call 'gdi32::DeleteDC(p R4)'
    ${EndIf}
    System::Free $5
    System::Call 'gdi32::DeleteObject(p r2)'
  ${EndIf}
  ${If} $R0 <> 0
    ; The control hands back the picture it showed until now.
    SendMessage $0 ${STM_SETIMAGE} ${IMAGE_BITMAP} $R0 $R8
    ${If} $R8 <> 0
      System::Call 'gdi32::DeleteObject(p R8)'
    ${EndIf}
  ${EndIf}
  Push $R0
  System::Store "L"
FunctionEnd
!macroend
!insertmacro SMOOTH_IMAGE ""
!insertmacro SMOOTH_IMAGE "un."

; When the window exists but isn't shown yet: a dark title bar and the header picture.
!macro GUI_INIT UN
Function ${UN}GuiInit
  ; The title bar in the window's own dark colour. Windows 11 takes the exact colours
  ; (35: caption, 36: its text); Windows 10 only knows "dark" (20, or 19 before its 2004
  ; version); anything older ignores all of it and keeps its usual title bar.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4) i .r0'
  ${If} $0 != 0
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 19, *i 1, i 4)'
  ${EndIf}
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i ${ART_BG_COLORREF}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i ${ART_TEXT_COLORREF}, i 4)'
  ; The header's picture (control 1046), from the file Modern UI has just unpacked.
  GetDlgItem $0 $HWNDPARENT 1046
  Push $0
  Push "$PLUGINSDIR\modern-header.bmp"
  Push "right"
  Call ${UN}SmoothImage
  Pop $0
FunctionEnd
!macroend
!insertmacro GUI_INIT ""
!insertmacro GUI_INIT "un."

; The Welcome page, just before it shows: Modern UI has made the picture, the title and
; the text; this adds the look and the "Options" link.
Function WelcomeShow
  StrCpy $ShowOptions 0
  Push $mui.WelcomePage.Image
  Push "$PLUGINSDIR\modern-wizard.bmp"
  Push "center"
  Call SmoothImage
  Pop $0
  ${If} $0 <> 0
    ; Modern UI frees the page's picture when the page closes: that is this one now.
    StrCpy $mui.WelcomePage.Image.Bitmap $0
  ${EndIf}
  ; A larger title and a body text that reads well on the dark background.
  CreateFont $0 "Segoe UI Semibold" 17 600
  SendMessage $mui.WelcomePage.Title ${WM_SETFONT} $0 0
  CreateFont $0 "$(^Font)" 10 400
  SendMessage $mui.WelcomePage.Text ${WM_SETFONT} $0 0
  SetCtlColors $mui.WelcomePage.Text "${ART_TEXT_SOFT}" "${ART_BG}"
  ; The link, in the place Modern UI's Finish page keeps for one.
  ${NSD_CreateLink} 120u 175u 120u 12u "$(OptionsLink)"
  Pop $0
  SetCtlColors $0 "${ART_LINK}" "${ART_BG}"
  CreateFont $1 "$(^Font)" 10 400 /UNDERLINE
  SendMessage $0 ${WM_SETFONT} $1 0
  ${NSD_OnClick} $0 WelcomeOptions
  ; The next page in the list is Options, so NSIS calls the button "Next"; it installs.
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(^InstallBtn)"
  ; No greyed-out "Back" on the first page: Install and Cancel only. NSIS shows the button
  ; again by itself on the pages that have a way back.
  GetDlgItem $0 $HWNDPARENT 3
  ShowWindow $0 ${SW_HIDE}
FunctionEnd

; The "Options" link: on to the next page, which shows itself this once. (Posted, so the
; click is done with before the page goes away; 0x408 is NSIS's "go on by wParam pages".)
Function WelcomeOptions
  Pop $0
  StrCpy $ShowOptions 1
  System::Call 'user32::PostMessageW(p $HWNDPARENT, i 0x408, p 1, p 0)'
FunctionEnd

; Install was clicked (or the link, which leads to a page with an Install button of its own).
Function WelcomeLeave
  ${If} $ShowOptions != 1
    !insertmacro WAIT_FOR_MONO_TO_QUIT
  ${EndIf}
FunctionEnd

; The Options page: the folder, a desktop shortcut, opening Mono afterwards.
Function OptionsPage
  ${If} $ShowOptions != 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(OptionsTitle)" "$(OptionsSubtitle)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 10u "$(OptionsFolder)"
  Pop $0
  ${NSD_CreateDirRequest} 0 13u 232u 13u "$INSTDIR"
  Pop $OptDir
  ${NSD_CreateBrowseButton} 238u 12u 62u 15u "$(^BrowseBtn)"
  Pop $0
  ${NSD_OnClick} $0 OptionsBrowse
  ${NSD_CreateCheckBox} 0 44u 100% 12u "$(OptionsDesktop)"
  Pop $OptDesktop
  ${NSD_SetState} $OptDesktop $WantDesktop
  ${NSD_CreateCheckBox} 0 60u 100% 12u "$(OptionsOpen)"
  Pop $OptOpen
  ${NSD_SetState} $OptOpen $WantOpen
  ${NSD_OnBack} OptionsBack
  nsDialogs::Show
FunctionEnd

; "Browse": like NSIS's own folder page, Mono gets a folder of its own in the chosen one.
Function OptionsBrowse
  Pop $0
  ${NSD_GetText} $OptDir $0
  nsDialogs::SelectFolderDialog "$(OptionsFolder)" "$0"
  Pop $0
  ${If} $0 != error
    StrCpy $1 $0 "" -5
    ${If} $1 != "\Mono"
      StrCpy $1 $0 1 -1
      ${If} $1 == "\"
        StrCpy $0 $0 -1
      ${EndIf}
      StrCpy $0 "$0\Mono"
    ${EndIf}
    ${NSD_SetText} $OptDir "$0"
  ${EndIf}
FunctionEnd

; The folder as typed, in $0, and whether it is a full path ("C:\..." or "\\server\..."), in $1.
Function OptionsFolderTyped
  ${NSD_GetText} $OptDir $0
  StrLen $1 $0
  StrCpy $2 $0 1 -1
  ${If} $2 == "\"
  ${AndIf} $1 > 3
    StrCpy $0 $0 -1
  ${EndIf}
  StrCpy $1 0
  StrCpy $2 $0 2 1
  StrCpy $3 $0 2
  ${If} $2 == ":\"
  ${OrIf} $3 == "\\"
    StrCpy $1 1
  ${EndIf}
FunctionEnd

; Back to the Welcome page: keep what was chosen (a folder only if it can be one).
Function OptionsBack
  Call OptionsFolderTyped
  ${If} $1 == 1
    StrCpy $INSTDIR $0
  ${EndIf}
  ${NSD_GetState} $OptDesktop $WantDesktop
  ${NSD_GetState} $OptOpen $WantOpen
FunctionEnd

; Install was clicked on the Options page.
Function OptionsLeave
  Call OptionsFolderTyped
  ; Can Mono's files be written there? Setup has no administrator rights, so not in
  ; C:\Program Files, for one.
  ${If} $1 == 1
    ClearErrors
    CreateDirectory "$0"
    FileOpen $2 "$0\mono-setup.tmp" w
    ${If} ${Errors}
      RMDir "$0"
      StrCpy $1 0
    ${Else}
      FileClose $2
      Delete "$0\mono-setup.tmp"
    ${EndIf}
  ${EndIf}
  ${If} $1 != 1
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(FolderNotUsable)"
    Abort
  ${EndIf}
  StrCpy $INSTDIR $0
  ${NSD_GetState} $OptDesktop $WantDesktop
  ${NSD_GetState} $OptOpen $WantOpen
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
  ; The desktop shortcut, remembered so that the uninstaller (and a later Setup, when the
  ; box is cleared) removes only one that Setup made.
  ${If} $WantDesktop == 1
    CreateShortCut "$DESKTOP\Mono.lnk" "$INSTDIR\Mono.exe"
    WriteRegDWORD HKCU "${UNINST_KEY}" "DesktopShortcut" 1
  ${Else}
    ReadRegDWORD $0 HKCU "${UNINST_KEY}" "DesktopShortcut"
    ${If} $0 == 1
      Delete "$DESKTOP\Mono.lnk"
    ${EndIf}
    DeleteRegValue HKCU "${UNINST_KEY}" "DesktopShortcut"
  ${EndIf}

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

  ; Done: Mono opens and Setup closes by itself. Not after a silent install, not when the
  ; Options page said no, and not without WebView2 (Mono couldn't show its window): then
  ; Setup stays on "Installation Complete" until it is closed.
  ${IfNot} ${Silent}
  ${AndIf} $WantOpen == 1
    Call HasWebView2
    ${If} $1 != ""
      DetailPrint "$(OpeningMono)"
      Exec '"$INSTDIR\Mono.exe"'
      ; A moment for Mono's window to come up before Setup's goes away.
      Sleep 700
      SetAutoClose true
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Mono.lnk"
  ; The desktop shortcut, if Setup made one.
  ReadRegDWORD $0 HKCU "${UNINST_KEY}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\Mono.lnk"
  ${EndIf}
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
