//! Settings search: one table of every setting (a stable row id, its tab and section, its label
//! and words people may type for it), the matching, and the results that take the place of the
//! content pane while something is typed.
//!
//! Each row in Settings carries its id as `data-sid` (`SRow { sid }` or `"data-sid"` on the
//! element); a test below keeps the table and the rows in step.

use dioxus::prelude::*;

use crate::i18n::Tr;
use crate::model::Lang;
use crate::state::use_app;
use crate::ui::icons::{Icon, I};
use crate::ui::settings::Tab;

type Txt = fn(&'static Tr) -> &'static str;

pub struct Entry {
    /// The row's `data-sid`.
    pub id: &'static str,
    pub tab: Tab,
    pub icon: I,
    pub tint: &'static str,
    pub label: Txt,
    pub section: Option<Txt>,
    pub hint: Option<Txt>,
    /// More words, in every language. Stems are fine: "темн" also finds «тёмная».
    pub syn: &'static str,
    /// An always-shown row to land on when this one is hidden (e.g. the photo sliders while
    /// there is no photo).
    pub near: Option<&'static str>,
    /// Only in the desktop apps.
    pub desktop: bool,
    /// Round 17 — only in the Mac app (Hide in Mission Control).
    pub mac: bool,
    /// Round 37 — about the keyboard: not offered on a touch screen alone (no keys to name).
    pub keys: bool,
}

const fn e(id: &'static str, tab: Tab, icon: I, tint: &'static str, label: Txt, syn: &'static str) -> Entry {
    Entry { id, tab, icon, tint, label, section: None, hint: None, syn, near: None, desktop: false, mac: false, keys: false }
}

impl Entry {
    const fn sec(mut self, f: Txt) -> Self {
        self.section = Some(f);
        self
    }
    const fn hint(mut self, f: Txt) -> Self {
        self.hint = Some(f);
        self
    }
    const fn near(mut self, id: &'static str) -> Self {
        self.near = Some(id);
        self
    }
    const fn desktop(mut self) -> Self {
        self.desktop = true;
        self
    }
    const fn keys(mut self) -> Self {
        self.keys = true;
        self
    }
    const fn mac(mut self) -> Self {
        self.desktop = true;
        self.mac = true;
        self
    }
}

use Tab::*;

/// The menu bar item on a Mac, the system tray icon on Windows.
fn tray_label(t: &'static Tr) -> &'static str {
    if cfg!(windows) {
        t.tray_item
    } else {
        t.menu_bar_item
    }
}
fn tray_hint(t: &'static Tr) -> &'static str {
    if cfg!(windows) {
        t.tray_item_desc
    } else {
        t.menu_bar_item_desc
    }
}
/// Round 18 — the next event beside the menu bar's date (the tray icon's tip on Windows).
fn next_label(t: &'static Tr) -> &'static str {
    if cfg!(windows) {
        t.tray_next
    } else {
        t.mb_next
    }
}

pub static INDEX: &[Entry] = &[
    // ---- General ----
    e("name", General, I::People, "t-blue", |t| t.your_name, "name greeting hello имя приветствие ім'я привітання begrüßung nom accueil nombre saludo naam begroeting").hint(|t| t.your_name_ph),
    e("language", General, I::Globe, "t-indigo", |t| t.language, "language locale translation english язык перевод русский мова переклад українськ sprache übersetzung deutsch langue traduction français idioma traducción español taal vertaling nederlands"),
    e("time_zone", General, I::Globe, "t-indigo", |t| t.time_zone, "timezone zone utc gmt city часовой пояс зона город часовий пояс місто zeitzone stadt fuseau horaire ville zona horaria ciudad tijdzone stad").sec(|t| t.region),
    e("week_start", General, I::Calendar, "t-red", |t| t.week_starts, "first day week monday sunday первый день недели неделя понедельник воскресенье перший день тиждень понеділок неділя wochenbeginn montag sonntag premier jour semaine lundi dimanche primer día semana lunes domingo eerste dag week maandag zondag").sec(|t| t.region),
    e("time_format", General, I::Clock, "t-blue", |t| t.time_format, "24h 12h am pm 24 12 clock hours format формат времени часы формат часу годинник uhrzeit stunden format heure horloge formato hora reloj tijdnotatie klok uur").sec(|t| t.region),
    e("second_tz", General, I::Clock, "t-blue", |t| t.secondary_tz, "second another timezone zone второй другой часовой пояс другий часовий пояс zweite zeitzone deuxième fuseau segunda zona tweede tijdzone").sec(|t| t.region).hint(|t| t.secondary_tz_desc),
    e("world_clock", General, I::Globe, "t-green", |t| t.world_clock, "world clock cities мировое время часы города світовий час годинник міста weltzeit uhr städte horloge mondiale villes reloj mundial ciudades wereldklok steden").sec(|t| t.region).hint(|t| t.world_clock_desc),
    e("tasks", General, I::Note, "t-orange", |t| t.tasks_feature, "tasks todo to-do list задач дела список завдан справи список aufgaben todo tâches liste tareas lista taken lijst").sec(|t| t.sec_features).hint(|t| t.tasks_feature_desc),
    e("shortcuts", General, I::Keyboard, "t-grey", |t| t.shortcuts_on, "keys keyboard hotkeys клавиш горячие сочетания клавіш гарячі tastenkürzel tastatur raccourcis clavier atajos teclado sneltoets toetsenbord").sec(|t| t.sec_features).hint(|t| t.shortcuts_on_desc),
    e("open_at_login", General, I::Sun, "t-orange", |t| t.login_title, "open at login startup start up launch boot autostart auto start login items background computer laptop turn on запуск при входе автозапуск автозагрузка запускать при включении компьютера ноутбука объекты входа фон запуск під час входу автозапуск автозавантаження вмикання комп'ютера ноутбука об'єкти входу фон beim anmelden öffnen autostart anmeldeobjekte hintergrund rechner ouvrir à l'ouverture de session démarrage automatique éléments ouverture arrière-plan ordinateur abrir al iniciar sesión arranque automático inicio ítems segundo plano ordenador openen bij inloggen automatisch starten opstarten inlogonderdelen achtergrond computer").sec(|t| t.sec_features).hint(|t| t.login_desc).desktop(),
    e("menu_bar", General, I::Calendar, "t-blue", tray_label, "menu bar tray taskbar icon date меню строка трей значок панель задач рядок меню трей значок menüleiste taskleiste symbol barre des menus zone de notification barra de menús bandeja menubalk systeemvak").sec(|t| t.sec_features).hint(tray_hint).desktop(),
    // Round 18 — the next event beside the date; quick add from anywhere.
    e("menu_bar_next", General, I::Clock, "t-orange", next_label, "next event countdown upcoming soon minutes beside date menu bar tray tooltip ближайшее следующее событие обратный отсчёт отсчет скоро через минут рядом с датой строка меню подсказка найближча наступна подія зворотний відлік незабаром хвилин поруч з датою рядок меню підказка nächster termin countdown bald minuten neben datum menüleiste tooltip prochain événement compte à rebours bientôt minutes date barre des menus info-bulle próximo evento cuenta atrás pronto minutos fecha barra de menús volgende afspraak aftellen binnenkort minuten datum menubalk").sec(|t| t.sec_features).hint(|t| t.mb_next_desc).near("menu_bar").desktop(),
    e("quick_add", General, I::Bolt, "t-purple", |t| t.qa_title, "quick add anywhere global shortcut hotkey spotlight new event other apps option space быстрое добавление отовсюду откуда угодно глобальн сочетание горячая клавиша новое событие пробел швидке додавання звідусіль глобальн сполучення гаряча клавіша нова подія пробіл schnell hinzufügen überall globales kürzel tastenkürzel neuer termin leertaste ajout rapide partout raccourci global nouvel événement espace añadir rápido cualquier atajo global nuevo evento espacio snel toevoegen overal sneltoets nieuwe afspraak spatie").sec(|t| t.sec_features).hint(|t| t.qa_desc).desktop(),
    // Round 17 — macOS only.
    e("hide_mc", General, I::EyeOff, "t-indigo", |t| t.hide_mc, "mission control expose exposé spaces desktops hide windows overview скрыть скрывать мишн контрол экспозе рабочие столы окна обзор сховати ховати робочі столи вікна огляд ausblenden schreibtische fenster übersicht masquer bureaux fenêtres ocultar escritorios ventanas verbergen bureaubladen vensters overzicht").sec(|t| t.sec_features).hint(|t| t.hide_mc_desc).mac(),
    // Round 18 — macOS only: the trackpad ticks on a slider's magnets.
    e("haptics", General, I::Ripple, "t-teal", |t| t.haptics, "haptic haptics feedback vibration vibrate tick tap trackpad force touch slider snap magnet тактильный отклик вибрация вибро трекпад ползунок магнит тактильний відгук вібрація трекпад повзунок магніт haptisch feedback vibration trackpad regler haptique retour vibration trackpad curseur háptica respuesta vibración trackpad control deslizante haptisch trilling trackpad schuifknop").sec(|t| t.sec_features).hint(|t| t.haptics_desc).mac(),
    // ---- Appearance ----
    e("theme", Appearance, I::Sun, "t-blue", |t| t.theme, "dark light auto night mode appearance system тёмн темн светл ночн режим авто системн темн світл нічн режим dunkel hell nacht modus automatisch sombre clair nuit mode auto oscuro claro noche modo automático donker licht nacht modus automatisch").hint(|t| t.theme_auto_hint),
    // Round 45.
    e("app_icon", Appearance, I::Sparkle, "t-purple", |t| t.app_icon, "app icon dock taskbar tab favicon black light colour color new year christmas night stars иконка значок приложения док панель задач вкладка чёрная черная светлая цветная новогодняя ночная іконка значок застосунку панель завдань вкладка чорна світла кольорова новорічна нічна app-symbol symbol icon dock taskleiste schwarz hell farbe neujahr weihnachten nacht icône app dock barre des tâches onglet noire claire couleur nouvel an noël nuit icono app dock barra de tareas pestaña negro claro color año nuevo navidad noche app-icoon pictogram dock taakbalk tabblad zwart licht kleur nieuwjaar kerst nacht"),
    e("text_size", Appearance, I::Pencil, "t-indigo", |t| t.text_size, "font size text bigger smaller larger zoom scale шрифт размер текст крупн мельч масштаб шрифт розмір текст більш менш масштаб schrift schriftgröße text größer kleiner zoom police taille texte plus grand zoom fuente tamaño texto grande zoom lettergrootte tekst groter kleiner zoom"),
    e("palette", Appearance, I::Palette, "t-pink", |t| t.palette, "palette colours colors scheme wood paper glass contrast палитр цвет цветов схем дерев бумаг стекл контраст палітр кольор дерев папір скл контраст palette farben holz papier glas kontrast palette couleurs bois papier verre contraste paleta colores madera papel cristal contraste palet kleuren hout papier glas contrast"),
    e("own_palette", Appearance, I::Plus, "t-green", |t| t.palette_create, "custom own create new palette своя собственн создать новая палитр власн створити нова палітр eigene erstellen neue palette personnalisée créer nouvelle palette propia crear nueva paleta eigen maken nieuw palet").sec(|t| t.palette).near("palette"),
    e("launch_anim", Appearance, I::Sparkle, "t-purple", |t| t.launch_anim, "launch start opening intro animation fade blur запуск открыт старт анимац проявл размыт запуск відкритт анімац проявл розмит start öffnen animation einblenden unschärfe lancement ouverture animation fondu flou inicio apertura animación fundido desenfoque opstarten openen animatie vervaging").sec(|t| t.sec_motion).hint(|t| t.launch_anim_desc),
    e("battery", Appearance, I::Bolt, "t-green", |t| t.battery_saver, "battery energy power saver low performance батаре энерг экономи заряд производительн батаре енерг економі заряд akku batterie energie strom sparen batterie énergie économie batería energía ahorro batterij energie besparen").sec(|t| t.sec_motion).hint(|t| t.battery_saver_desc),
    // ---- Customization ----
    e("looks", Customize, I::Sparkle, "t-pink", |t| t.looks, "looks presets themes styles образ пресет стил образ стил looks stil ambiance style estilo stijl").hint(|t| t.tap(t.looks_desc, t.looks_desc_tap)),
    e("backdrop", Customize, I::Sun, "t-indigo", |t| t.backdrop, "background wallpaper photo video gif image glow colour gradient фон обои фото видео гиф картинк свечени градиент фон шпалер фото відео гіф світінн hintergrund foto video bild leuchten verlauf fond photo vidéo image lueur dégradé fondo foto vídeo imagen brillo degradado achtergrond foto video afbeelding gloed verloop"),
    e("glow", Customize, I::Sparkle, "t-orange", |t| t.glow_strength, "glow intensity strength свечени интенсивн сияни світінн інтенсивн leuchten intensität lueur intensité brillo intensidad gloed intensiteit").sec(|t| t.backdrop).near("backdrop"),
    e("bg_motion", Customize, I::Repeat, "t-teal", |t| t.motion, "motion movement moving animation движени анимац рух анімац bewegung animation mouvement animation movimiento animación beweging animatie").sec(|t| t.backdrop).near("backdrop"),
    e("bg_colour", Customize, I::Palette, "t-pink", |t| t.color, "colour color gradient цвет градиент колір градієнт farbe verlauf couleur dégradé color degradado kleur verloop").sec(|t| t.backdrop).near("backdrop"),
    e("drift", Customize, I::Repeat, "t-teal", |t| t.drift, "drift slow moving colours дрейф медленн движени дрейф повільн drift langsam dérive lent deriva lento drift langzaam").sec(|t| t.backdrop).hint(|t| t.drift_desc).near("backdrop"),
    e("photo", Customize, I::Download, "t-blue", |t| t.bd_photo, "photo video gif image picture upload фото видео гиф картинк изображени загрузить фото відео зображенн завантаж foto video bild hochladen photo vidéo image importer foto vídeo imagen subir foto video afbeelding uploaden").sec(|t| t.backdrop).near("backdrop"),
    e("video_sound", Customize, I::Speaker, "t-pink", |t| t.video_sound, "video sound audio mute unmute music звук видео аудио музык без звука звук відео аудіо музик videoton ton audio musik son vidéo audio musique sonido vídeo audio música videogeluid geluid audio muziek").sec(|t| t.backdrop).hint(|t| t.video_sound_desc).near("backdrop"),
    e("video_volume", Customize, I::Speaker, "t-blue", |t| t.snd_volume, "video volume loud quiet громкость видео громче тише гучність відео lautstärke video leise laut volume vidéo volumen vídeo volume video").sec(|t| t.backdrop).near("backdrop"),
    e("brightness", Customize, I::Sun, "t-yellow", |t| t.brightness, "brightness light dark яркость светл яскравість helligkeit luminosité brillo helderheid").sec(|t| t.backdrop).near("backdrop"),
    e("saturation", Customize, I::Palette, "t-pink", |t| t.saturation, "saturation colour vivid насыщенн насиченість sättigung saturation saturación verzadiging").sec(|t| t.backdrop).near("backdrop"),
    e("blur", Customize, I::Eye, "t-blue", |t| t.blur, "blur soft focus размыти размыт розмитт unschärfe weichzeichnen flou desenfoque vervaging").sec(|t| t.backdrop).near("backdrop"),
    e("position", Customize, I::Target, "t-grey", |t| t.position, "position top center bottom crop положени сверху центр снизу положенн вгорі центр position oben mitte unten position haut centre bas posición arriba centro abajo positie boven midden onder").sec(|t| t.backdrop).near("backdrop"),
    e("glass", Customize, I::Sidebar, "t-green", |t| t.glass_strength, "glass transparency opacity frosted liquid стекл прозрачн матов жидк скл прозор glas transparenz verre transparence cristal transparencia glas transparantie").sec(|t| t.backdrop).near("backdrop"),
    e("font", Customize, I::Pencil, "t-indigo", |t| t.font, "font typeface serif mono rounded шрифт гарнитур засечк моноширин шрифт schrift serif police caractère fuente tipografía lettertype").sec(|t| t.style_section),
    e("texture", Customize, I::Note, "t-brown", |t| t.texture, "texture grain paper wood stone noise текстур зерн бумаг дерев камен текстур папір дерев камін textur körnung papier holz stein texture grain papier bois pierre textura grano papel madera piedra textuur korrel papier hout steen").sec(|t| t.style_section),
    e("tex_strength", Customize, I::Sparkle, "t-brown", |t| t.tex_strength, "texture strength intensity сила текстур интенсивн сила текстур textur stärke intensité texture intensidad textura textuur sterkte").sec(|t| t.style_section).near("texture"),
    e("accent", Customize, I::Palette, "t-pink", |t| t.accent, "accent colour color tint highlight акцент цвет акцентн колір akzent farbe accent couleur acento color accent kleur").sec(|t| t.style_section).hint(|t| t.accent_desc),
    e("depth", Customize, I::Widget, "t-grey", |t| t.depth, "depth shadow shadows flat тень тени глубин плоск тінь глибин tiefe schatten flach profondeur ombre plat profundidad sombra plano diepte schaduw plat").sec(|t| t.style_section),
    e("density", Customize, I::Calendar, "t-orange", |t| t.density, "density compact roomy spacing плотност компакт простор щільніст компакт dichte kompakt densité compact densidad compacto dichtheid compact").sec(|t| t.calendar_look),
    e("corners", Customize, I::Widget, "t-blue", |t| t.corners, "corners radius rounded square угл скруглен кут скругленн ecken rundung coins arrondi esquinas redondeo hoeken afronding").sec(|t| t.calendar_look),
    e("event_style", Customize, I::Palette, "t-red", |t| t.event_style, "events blocks tinted solid outline событи блок поді блок termine blöcke événements blocs eventos bloques activiteiten blokken").sec(|t| t.calendar_look),
    e("grid_lines", Customize, I::Calendar, "t-grey", |t| t.grid_lines, "grid lines сетк лини сітк лінії raster linien grille lignes cuadrícula líneas raster lijnen").sec(|t| t.calendar_look),
    e("today_mark", Customize, I::Target, "t-indigo", |t| t.today_mark, "today marker circle square underline сегодня отметк кружок сьогодні позначк heute markierung aujourd'hui marqueur hoy marcador vandaag markering").sec(|t| t.calendar_look),
    e("now_line", Customize, I::Clock, "t-red", |t| t.now_line, "now line current time сейчас текущ время лини зараз поточн час лінія jetzt linie uhrzeit maintenant ligne heure ahora línea hora nu lijn tijd").sec(|t| t.calendar_look),
    e("now_accent", Customize, I::Palette, "t-pink", |t| t.now_accent, "now line accent colour текущ время акцент поточн час акцент jetzt linie akzent ligne accent línea acento nu lijn accent").sec(|t| t.calendar_look),
    // ---- Sidebar (round 17: its own tab) ----
    e("sidebar", Sidebar, I::Sidebar, "t-yellow", |t| t.sidebar_blocks, "sidebar widgets blocks order size clock timer pomodoro focus countdown note moon progress week free time templates holiday holidays свободное время шаблон праздник вільний час шаблон свято freie zeit vorlage feiertag temps libre modèle férié tiempo libre plantilla festivo vrije tijd sjabloon feestdag боков панел сайдбар виджет блок размер часы таймер помодоро фокус отсчёт отсчет заметк луна прогресс бічн панел віджет годинник таймер нотатк місяць seitenleiste widget uhr timer countdown notiz mond fortschritt barre latérale widget horloge minuteur compte note lune barra lateral widget reloj temporizador cuenta nota luna zijbalk widget klok timer aftellen notitie maan next event следующее событие наступна подія nächster termin prochain événement próximo evento volgende afspraak focus sound ambient rain thunder storm waves sea stream forest birds crickets fireplace fire cafe coffee brown noise фонов звук дожд гроз волн мор ручей ручь лес птиц сверчк камин огон кафе шум коричнев фонов звук дощ гроз хвил мор струмок ліс птах цвіркун камін вогон кав'ярн шум коричнев fokus klang klänge geräusch regen gewitter wellen meer bach wald vögel grillen kamin feuer café rauschen braun son ambiance pluie orage vagues mer ruisseau forêt oiseaux grillons cheminée feu café bruit brun sonido ambiente lluvia tormenta olas mar arroyo bosque pájaros grillos chimenea fuego cafetería ruido marrón focusgeluid geluid regen onweer golven zee beek bos vogels krekels haardvuur vuur café ruis bruin").hint(|t| t.sidebar_blocks_desc),
    // Round 18 — back to the sidebar a new look starts with.
    e("sb_reset", Sidebar, I::Repeat, "t-yellow", |t| t.sb_reset, "restore reset default sidebar original standard blocks order сброс сбросить вернуть восстановить по умолчанию исходн стандарт панел скинути повернути відновити типов панел zurücksetzen standard wiederherstellen seitenleiste réinitialiser rétablir par défaut barre latérale restablecer predeterminado barra lateral terugzetten standaard zijbalk"),
    // ---- Effects ----
    e("fx", Effects, I::Wand, "t-purple", |t| t.fx_tab, "effects animation water magic storm smoke lightning splash ripple эффект анимац вода магия чёрн черн буря шторм дым молни брызг ефект анімац вода магія буря дим блискавк effekt animation wasser magie sturm rauch blitz effet animation eau magie tempête fumée éclair efecto animación agua magia tormenta humo rayo effect animatie water magie storm rook bliksem").hint(|t| t.tap(t.fx_desc, t.fx_desc_tap)),
    e("fx_edges", Effects, I::Sidebar, "t-blue", |t| t.fx_edges, "edges border rim glass края кромк стекл краї скл ränder rand glas bords verre bordes cristal randen glas").sec(|t| t.fx_where).hint(|t| t.fx_edges_desc).near("fx"),
    e("fx_back", Effects, I::Sun, "t-indigo", |t| t.fx_back, "background behind фон позади фон hintergrund fond fondo achtergrond").sec(|t| t.fx_where).hint(|t| t.fx_back_desc).near("fx"),
    e("fx_clicks", Effects, I::Target, "t-pink", |t| t.tap(t.fx_clicks, t.fx_clicks_tap), "clicks splash tap press нажати клик брызг натисканн клік бризк klick spritzer clic éclaboussure clic salpicadura klik spetter").sec(|t| t.fx_where).hint(|t| t.fx_clicks_desc).near("fx"),
    e("fx_flash", Effects, I::Bolt, "t-purple", |t| t.fx_flash, "lightning flash storm молни вспышк блискавк спалах blitz éclair rayo relámpago bliksem").sec(|t| t.fx_lightning).hint(|t| t.fx_flash_desc).near("fx"),
    e("fx_strength", Effects, I::Sparkle, "t-orange", |t| t.fx_strength, "effect intensity strength интенсивн сила эффект інтенсивн сила ефект intensität stärke intensité intensidad intensiteit").sec(|t| t.fx_tune).near("fx"),
    e("fx_speed", Effects, I::Bolt, "t-red", |t| t.speed, "effect speed fast slow скорост быстр медлен швидкіст geschwindigkeit tempo vitesse velocidad snelheid").sec(|t| t.fx_tune).near("fx"),
    e("fx_size", Effects, I::Widget, "t-teal", |t| t.fx_size, "effect size scale размер масштаб розмір größe taille tamaño grootte").sec(|t| t.fx_tune).near("fx"),
    e("fx_density", Effects, I::Star, "t-yellow", |t| t.fx_density, "particles drops sparks density частиц капл искр частин крапл іскр partikel tropfen funken particules gouttes étincelles partículas gotas chispas deeltjes druppels vonken").sec(|t| t.fx_tune).near("fx"),
    e("fx_colour", Effects, I::Palette, "t-pink", |t| t.color, "effect colour color цвет эффекта колір ефекту farbe effekt couleur effet color efecto kleur effect").sec(|t| t.fx_tune).near("fx"),
    // Round 15 — more effect options and quality.
    e("fx_click_size", Effects, I::Ripple, "t-pink", |t| t.tap(t.fx_click_size, t.fx_click_size_tap), "click size radius burst splash ripple big small размер радиус всплеск клик нажати брызг круг розмір радіус сплеск клік натискання größe radius klick spritzer taille rayon clic tamaño radio clic grootte straal klik").sec(|t| t.fx_where).hint(|t| t.fx_click_size_desc).near("fx"),
    e("fx_click_where", Effects, I::Cursor, "t-pink", |t| t.fx_click_where, "click anywhere buttons only везде кнопк любое нажати будь-де кнопк überall schaltflächen partout boutons cualquier botones overal knoppen").sec(|t| t.fx_where).near("fx"),
    e("fx_flash_rate", Effects, I::Bolt, "t-purple", |t| t.fx_flash_rate, "lightning frequency often flash частота молни вспышк частота блискавк häufigkeit blitz fréquence éclair frecuencia rayo frequentie bliksem").sec(|t| t.fx_lightning).hint(|t| t.fx_flash_rate_desc).near("fx"),
    e("fx_back_str", Effects, I::Sun, "t-indigo", |t| t.fx_back_str, "background strength intensity layer фон интенсивн сила слой фону інтенсивн шар hintergrund stärke fond intensité fondo intensidad achtergrond sterkte").sec(|t| t.fx_tune).hint(|t| t.fx_back_str_desc).near("fx"),
    e("fx_edge_w", Effects, I::Sidebar, "t-blue", |t| t.fx_edge_w, "edge width thickness border ширин толщин кра ширин товщин кра randbreite dicke largeur bord ancho borde randbreedte dikte").sec(|t| t.fx_tune).hint(|t| t.fx_edge_w_desc).near("fx"),
    e("fx_rain", Effects, I::Drop, "t-teal", |t| t.fx_rain, "rain drops water дожд капл вода дощ крапл regen tropfen pluie gouttes lluvia gotas regen druppels").sec(|t| t.fx_tune).hint(|t| t.fx_rain_desc).near("fx"),
    e("fx_smoke", Effects, I::Moon, "t-grey", |t| t.fx_smoke, "smoke density thick ink дым густот плотн дим густот rauch dichte fumée densité humo densidad rook dichtheid").sec(|t| t.fx_tune).hint(|t| t.fx_smoke_desc).near("fx"),
    e("fx_tendrils", Effects, I::Wand, "t-purple", |t| t.fx_tendrils, "tendrils curls length ink завит длин чернил завит довжин чорнил ranken länge tinte volutes longueur encre rizos largo tinta slierten lengte inkt").sec(|t| t.fx_tune).hint(|t| t.fx_tendrils_desc).near("fx"),
    // Round 44 — snow (its rows show while it's the effect; else the search lands on the cards).
    e("fx_wind", Effects, I::Wind, "t-teal", |t| t.fx_wind, "snow wind gust sideways снег ветер порыв сніг вітер порив schnee wind böe neige vent rafale nieve viento ráfaga sneeuw wind windvlaag").sec(|t| t.fx_snowfall).hint(|t| t.fx_wind_desc).near("fx"),
    e("fx_garland", Effects, I::Tree, "t-green", |t| t.fx_garland, "garland lights christmas new year festive гирлянд огоньк новый год рождеств гірлянд вогник новий рік різдв lichterkette lichter weihnachten guirlande lumières noël guirnalda luces navidad lichtslinger lichtjes kerst").sec(|t| t.fx_where).hint(|t| t.fx_garland_desc).near("fx"),
    e("fx_drift", Effects, I::Stack, "t-blue", |t| t.fx_drift_h, "snow drifts depth height deep сугроб высот глубин снег замет висот сніг schneewehe höhe tiefe congère épaisseur neige montón altura nieve sneeuwhoop hoogte").sec(|t| t.fx_drifts).hint(|t| t.fx_drift_h_desc).near("fx"),
    e("fx_drift_rate", Effects, I::Clock, "t-teal", |t| t.fx_drift_rate, "snow builds up gathers fast наметает быстро копит намітає швидко wächst schnell accumulation vite acumulación rápido groeit snel").sec(|t| t.fx_drifts).hint(|t| t.fx_drift_rate_desc).near("fx"),
    e("fx_lumps", Effects, I::Waves, "t-indigo", |t| t.fx_lumps, "snow lumps heaps smooth even бугр холмик ровн горб рівн hügel glatt relief lisse relieve liso bulten glad").sec(|t| t.fx_drifts).hint(|t| t.fx_lumps_desc).near("fx"),
    e("fx_frost", Effects, I::Leaf, "t-teal", |t| t.fx_frost, "frost corners patterns иней изморозь узор іній візерун raureif frost givre escarcha rijp ijsbloemen").sec(|t| t.fx_drifts).hint(|t| t.fx_frost_desc).near("fx"),
    e("fx_icicles", Effects, I::Drop, "t-blue", |t| t.fx_icicles, "icicles ice drip сосульк лёд лед капел бурульк крига eiszapfen eis stalactites glace carámbanos hielo ijspegels ijs").sec(|t| t.fx_drifts).hint(|t| t.fx_icicles_desc).near("fx"),
    e("fx_spill", Effects, I::Ripple, "t-grey", |t| t.fx_spill, "snow falls off shakes spill move осыпа падает снег обсипа падає сніг fällt ab schnee tombe neige se cae nieve valt eraf sneeuw").sec(|t| t.fx_drifts).hint(|t| t.fx_spill_desc).near("fx"),
    e("fx_blink", Effects, I::Star, "t-yellow", |t| t.fx_lights, "garland blink steady twinkle flash мига гирлянд гор мерца блима гірлянд світ blinken leuchten lichterkette clignotent fixes guirlande parpadean fijas guirnalda knipperen branden lichtslinger").sec(|t| t.fx_garland).near("fx"),
    e("fx_warm", Effects, I::Palette, "t-pink", |t| t.fx_bulbs, "garland colours multicolour warm white цвет разноцветн тёпл тепл бел кольор різнокольор тепл біл farben bunt warmweiß couleurs multicolores blanc chaud colores blanco cálido kleuren bont warm wit").sec(|t| t.fx_garland).near("fx"),
    e("fx_sound", Effects, I::Speaker, "t-green", |t| t.fx_snow_sound, "snow sound hush wind audio звук снег шорох ветер звук сніг шелест вітер klang schnee rieseln wind son neige bruissement vent sonido nieve susurro viento geluid sneeuw geruis wind").sec(|t| t.fx_sound_sec).hint(|t| t.fx_snow_sound_desc).near("fx"),
    e("fx_volume", Effects, I::Headphones, "t-green", |t| t.fx_volume, "snow sound volume loud quiet громкост тихо громко гучніст lautstärke leise laut volume fort doux volumen alto bajo volume luid zacht").sec(|t| t.fx_sound_sec).near("fx"),
    // Round 45 — the storm's own rows.
    e("fx_flash_power", Effects, I::Sun, "t-yellow", |t| t.fx_flash_power, "lightning brightness bright flash яркость молни вспышк яскравість блискавк спалах helligkeit blitz luminosité éclair brillo relámpago helderheid bliksem").sec(|t| t.fx_lightning).hint(|t| t.fx_flash_power_desc).near("fx_flash"),
    e("fx_far_flash", Effects, I::Sparkle, "t-indigo", |t| t.fx_far_flash, "far distant flashes heat lightning flicker зарниц дальн отсвет зарниц далек відсвіт wetterleuchten fern éclairs lointains lueurs destellos lejanos verre flitsen weerlicht").sec(|t| t.fx_lightning).hint(|t| t.fx_far_flash_desc).near("fx_flash"),
    e("fx_storm_rain", Effects, I::Rain, "t-blue", |t| t.fx_storm_rain, "rain amount heavy storm downpour дождь ливень сила дощ злива сила regen menge regenmenge pluie quantité averse lluvia cantidad aguacero regen hoeveelheid stortbui").sec(|t| t.fx_rain_sec).hint(|t| t.fx_storm_rain_desc).near("fx"),
    e("fx_splashes", Effects, I::Ripple, "t-blue", |t| t.fx_splashes, "splashes rain bounce drops брызг дожд капл бризк дощ крапл spritzer regen tropfen éclaboussures pluie gouttes salpicaduras lluvia gotas spatten regen druppels").sec(|t| t.fx_rain_sec).hint(|t| t.fx_splashes_desc).near("fx"),
    e("fx_clouds_thick", Effects, I::Stack, "t-grey", |t| t.fx_clouds_thick, "clouds thickness density cover sky туч облак плотност небо хмар щільніст небо wolken dichte himmel nuages densité ciel nubes densidad cielo wolken dichtheid hemel").sec(|t| t.fx_clouds).hint(|t| t.fx_clouds_thick_desc).near("fx"),
    e("fx_cloud_size", Effects, I::Widget, "t-teal", |t| t.fx_cloud_size, "cloud size big small туч облак размер хмар розмір wolken größe nuages taille nubes tamaño wolken grootte").sec(|t| t.fx_clouds).near("fx"),
    e("fx_storm_sound", Effects, I::Speaker, "t-green", |t| t.fx_storm_sound, "storm sound rain thunder audio звук дождь гром гроза звук дощ грім гроза klang regen donner gewitter son pluie tonnerre orage sonido lluvia trueno tormenta geluid regen donder onweer").sec(|t| t.fx_sound_sec).hint(|t| t.fx_storm_sound_desc).near("fx"),
    // Round 45 — the starry sky's and noir's own rows.
    e("fx_twinkle", Effects, I::Sparkle, "t-purple", |t| t.fx_twinkle, "stars twinkle shimmer flicker звёзды звезды мерцание мерцают зорі мерехтіння sterne funkeln flimmern étoiles scintillement estrellas titileo sterren fonkelen").sec(|t| t.fx_stars_sec).hint(|t| t.fx_twinkle_desc).near("fx"),
    e("fx_front_stars", Effects, I::Star, "t-blue", |t| t.fx_front_stars, "stars in front over glass звёзды впереди поверх стекла зорі попереду sterne davor étoiles devant estrellas delante sterren ervoor").sec(|t| t.fx_stars_sec).hint(|t| t.fx_front_stars_desc).near("fx"),
    e("fx_milky", Effects, I::Waves, "t-purple", |t| t.fx_milky, "milky way galaxy band млечный путь галактика чумацький шлях галактика milchstraße galaxie voie lactée vía láctea galaxia melkweg").sec(|t| t.fx_sky_sec).hint(|t| t.fx_milky_desc).near("fx"),
    e("fx_aurora", Effects, I::Wind, "t-green", |t| t.fx_aurora, "aurora northern lights polar сияние северное полярное сяйво полярне polarlicht nordlicht aurore boréale aurora boreal noorderlicht").sec(|t| t.fx_sky_sec).hint(|t| t.fx_aurora_desc).near("fx"),
    e("fx_meteors", Effects, I::Bolt, "t-yellow", |t| t.fx_meteors, "shooting stars meteor falling star падающие звёзды метеор падаючі зорі метеор sternschnuppe meteor étoile filante météore estrella fugaz meteoro vallende ster meteoor").sec(|t| t.fx_sky_sec).hint(|t| t.fx_meteors_desc).near("fx"),
    e("fx_shower", Effects, I::Sparkle, "t-orange", |t| t.fx_shower, "meteor shower many звездопад метеорный поток зорепад метеорний meteorschauer pluie d’étoiles filantes lluvia de meteoros meteorenregen").sec(|t| t.fx_sky_sec).hint(|t| t.fx_shower_desc).near("fx"),
    e("fx_blinds", Effects, I::Sun, "t-yellow", |t| t.fx_blinds, "blinds light bars noir жалюзи свет полосы нуар жалюзі світло смуги jalousien licht streifen stores lumière bandes persianas luz franjas jaloezieën licht banen").sec(|t| t.fx_light_sec).hint(|t| t.fx_blinds_desc).near("fx"),
    e("fx_angle", Effects, I::Wind, "t-teal", |t| t.fx_angle, "light angle slant steep угол наклон света кут нахил winkel neigung angle inclinaison ángulo inclinación hoek helling").sec(|t| t.fx_light_sec).hint(|t| t.fx_angle_desc).near("fx"),
    e("fx_headlights", Effects, I::Bolt, "t-yellow", |t| t.fx_headlights, "cars headlights passing машины фары проезжающие машини фари autos scheinwerfer voitures phares coches faros auto’s koplampen").sec(|t| t.fx_light_sec).hint(|t| t.fx_headlights_desc).near("fx"),
    e("fx_grain", Effects, I::Noise, "t-grey", |t| t.fx_grain, "film grain noise noir зерно плёнка шум зерно плівка шум korn filmkorn rauschen grain bruit grano ruido korrel ruis").sec(|t| t.fx_film_sec).hint(|t| t.fx_grain_desc).near("fx"),
    e("fx_vignette", Effects, I::Circle, "t-indigo", |t| t.fx_vignette, "vignette dark edges corners виньетка тёмные края віньєтка темні краї vignette dunkle ränder vignette bords sombres viñeta bordes oscuros vignet donkere randen").sec(|t| t.fx_film_sec).hint(|t| t.fx_vignette_desc).near("fx"),
    e("fx_film", Effects, I::Sparkle, "t-orange", |t| t.fx_film, "old film scratches dust flicker vintage старая плёнка царапины пылинки мерцание стара плівка подряпини alter film kratzer vieux film rayures película antigua arañazos oude film krassen").sec(|t| t.fx_film_sec).hint(|t| t.fx_film_desc).near("fx"),
    e("fx_wet", Effects, I::Rain, "t-blue", |t| t.fx_wet, "rain on the window wet glass дождь на окне мокрое стекло дощ на вікні regen am fenster pluie sur la vitre lluvia en la ventana regen op het raam").sec(|t| t.fx_film_sec).hint(|t| t.fx_wet_desc).near("fx"),
    e("fx_quality", Effects, I::Gauge, "t-green", |t| t.fx_quality, "effects quality performance battery fps smooth качество производительн батаре кадр плавн якість продуктивн батаре qualität leistung akku qualité performances batterie calidad rendimiento batería kwaliteit prestaties accu").sec(|t| t.fx_quality_sec).hint(|t| t.fx_q_auto_desc).near("fx"),
    // ---- Calendar ----
    e("weekends", Calendar, I::Calendar, "t-orange", |t| t.show_weekends, "weekend saturday sunday выходн суббот воскресен вихідн субот неділ wochenende samstag sonntag week-end samedi dimanche fin de semana sábado domingo weekend zaterdag zondag").sec(|t| t.view_options).hint(|t| t.show_weekends_desc),
    e("week_numbers", Calendar, I::Note, "t-grey", |t| t.week_numbers, "week numbers kw номер недел номер тижн kalenderwoche numéro semaine número semana weeknummer").sec(|t| t.view_options),
    e("dim_past", Calendar, I::Moon, "t-grey", |t| t.dim_past, "past faded old прошедш прошл блекл тускл минул vergangen verblasst passé pasado verleden").sec(|t| t.view_options),
    e("multi_day", Calendar, I::Sidebar, "t-indigo", |t| t.multi_day, "days multi-day view several несколько дней дни кілька днів дні mehrere tage plusieurs jours varios días meerdere dagen").sec(|t| t.view_options),
    e("work_hours", Calendar, I::Briefcase, "t-green", |t| t.working_hours, "work hours office day рабоч час рабоч день робоч годин arbeitszeit heures de travail horario laboral werktijden").sec(|t| t.view_options).hint(|t| t.working_hours_desc),
    e("holidays", Calendar, I::Flag, "t-red", |t| t.holidays, "holidays public bank day off country праздник выходн страна свят країна feiertag land jours fériés pays festivo país feestdag land").sec(|t| t.sec_on_calendar).hint(|t| t.holidays_desc),
    e("moon", Calendar, I::Moon, "t-indigo", |t| t.moon_phases, "moon lunar full new phase лун полнолун новолун фаз місяц повн фаз mond vollmond phase lune pleine phase luna llena fase maan volle fase").sec(|t| t.sec_on_calendar).hint(|t| t.moon_phases_desc),
    e("default_len", Calendar, I::Plus, "t-green", |t| t.default_len, "duration length default event minutes длительност продолжительн событи минут тривалість поді хвилин dauer länge termin minuten durée événement minutes duración evento minutos duur activiteit minuten").sec(|t| t.sec_new_events),
    // Round 15 — event templates (src/ui/templates_ui.rs).
    e("templates", Calendar, I::Stack, "t-purple", |t| t.tpl_section, "templates template preset reuse lecture workout шаблон шаблоны заготовк лекци тренировк шаблон шаблони заготовк vorlage vorlagen modèle modèles plantilla plantillas sjabloon sjablonen").hint(|t| t.tap(t.tpl_desc, t.tpl_desc_tap)),
    // ---- Reminders & sounds ----
    e("notifications", Notify, I::Bell, "t-red", |t| t.notifications, "notifications alerts reminders notify уведомлени оповещени напоминани сповіщенн нагадуванн mitteilung benachrichtigung erinnerung notification alerte rappel notificación aviso recordatorio melding notificatie herinnering").hint(|t| t.notifications_desc),
    e("notif_test", Notify, I::Send, "t-blue", |t| t.notif_test, "test notification try check banner push пробное тестовое уведомление проверить баннер пуш пробне тестове сповіщення перевірити банер testmitteilung test probe banner notification d’essai test bannière notificación de prueba probar aviso testmelding proberen banner").hint(|t| t.notif_test_desc).near("notifications"),
    e("default_reminder", Notify, I::Clock, "t-grey", |t| t.default_reminder, "reminder before alert minutes напоминани заранее минут нагадуванн заздалегідь хвилин erinnerung vorher minuten rappel avant minutes recordatorio antes minutos herinnering vooraf minuten").sec(|t| t.notifications),
    e("summary", Notify, I::Sun, "t-orange", |t| t.morning_summary, "morning summary digest daily day agenda утр сводк дайджест день ранок зведенн morgen übersicht tag matin résumé journée mañana resumen día ochtend overzicht dag").sec(|t| t.notifications).hint(|t| t.morning_summary_desc),
    e("sound", Notify, I::Speaker, "t-pink", |t| t.sounds, "sound sounds audio mute quiet silent звук тихо беззвуч звук тиша беззвуч ton töne stumm son sons muet sonido silencio geluid stil").sec(|t| t.sounds).hint(|t| t.sounds_desc),
    e("sound_pack", Notify, I::Music, "t-purple", |t| t.snd_pack, "pack soft crystal wood marimba bells набор мягк кристал дерев колокольч набір кристал дерев paket kristall holz glocken jeu cristal bois cloches paquete cristal madera campanas pakket kristal hout belletjes").sec(|t| t.sounds).hint(|t| t.snd_desc),
    e("volume", Notify, I::Speaker, "t-blue", |t| t.snd_volume, "volume loud quiet громкост громче тише гучніст lautstärke leise laut volume volumen volume").sec(|t| t.sounds),
    e("each_sound", Notify, I::Music, "t-pink", |t| t.snd_each, "each sound custom own file mp3 каждый звук отдельн свой файл кожен звук окрем файл jeder ton eigene datei chaque son fichier cada sonido archivo elk geluid bestand").sec(|t| t.sounds),
    // ---- Calendars ----
    e("calendars", Categories, I::Tag, "t-orange", |t| t.my_calendars, "calendars categories colour icon rename new add календар категори цвет иконк переименова календар категорі колір іконк kalender kategorie farbe symbol calendrier catégorie couleur icône calendario categoría color icono agenda categorie kleur pictogram").hint(|t| t.categories_desc),
    // ---- Data ----
    e("sync", Data, I::Devices, "t-blue", |t| t.sync_title, "sync devices phone pair qr cloud синхрониз устройств телефон облак синхроніз пристро телефон synchronis gerät handy cloud synchronis appareil téléphone sincroniz dispositivo teléfono synchronis apparaat telefoon").hint(|t| t.sync_off_title),
    e("import_cal", Data, I::Calendar, "t-red", |t| t.import_cal, "import ics ical google outlook csv file импорт файл імпорт файл importier datei importer fichier importar archivo importeren bestand").sec(|t| t.import_title).hint(|t| t.import_cal_hint),
    e("import_tasks", Data, I::Note, "t-orange", |t| t.import_tasks, "import tasks todoist txt md импорт задач імпорт завдань aufgaben importier importer tâches importar tareas taken importeren").sec(|t| t.import_title).hint(|t| t.import_tasks_hint),
    e("subscribe", Data, I::Link, "t-blue", |t| t.subscribe_link, "subscribe link url webcal feed подписк ссылк підписк посиланн abonnier link abonner lien suscrib enlace abonneren link").sec(|t| t.import_title).hint(|t| t.sub_tile_hint),
    e("trash", Data, I::Trash, "t-grey", |t| t.trash, "trash deleted bin restore undo корзин удалённ удален восстанов кошик видален відновит papierkorb gelöscht wiederherstellen corbeille supprimé restaurer papelera eliminado restaurar prullenbak verwijderd herstellen").hint(|t| t.trash_desc),
    e("export_ics", Data, I::Download, "t-blue", |t| t.export_ics, "export ics экспорт експорт exportier exporter exportar exporteren").sec(|t| t.export).hint(|t| t.export_ics_desc),
    e("backup", Data, I::Copy, "t-indigo", |t| t.backup, "backup json save copy резервн копи бэкап сохран резервн копі sicherung backup sauvegarde copie copia de seguridad reservekopie").sec(|t| t.export).hint(|t| t.backup_desc),
    e("restore", Data, I::Repeat, "t-grey", |t| t.restore, "restore backup восстанов відновит wiederherstell restaurer restaurar herstellen").sec(|t| t.export).hint(|t| t.restore_desc),
    // Round 17 — AI assistants (MCP), desktop apps.
    e("mcp", Data, I::Sparkle, "t-purple", |t| t.mcp_allow, "ai assistant assistants claude cursor chatgpt copilot mcp llm agent model context protocol ии ассистент нейросет искусствен интеллект ші асистент нейромереж штучн інтелект ki assistent künstliche intelligenz ia assistant intelligence artificielle asistente inteligencia artificial assistent kunstmatige intelligentie").sec(|t| t.mcp_section).hint(|t| t.mcp_allow_desc).desktop(),
    e("mcp_claude", Data, I::Copy, "t-orange", |t| t.mcp_claude, "claude desktop setup config json copy connect настройк подключ скопир налаштуван під'єдн скопіюв einrichtung verbinden kopieren configuration connecter copier configuración conectar copiar instellen koppelen kopiëren").sec(|t| t.mcp_section).hint(|t| t.mcp_claude_desc).near("mcp").desktop(),
    e("mcp_code", Data, I::Code, "t-grey", |t| t.mcp_code, "claude code terminal command cli mcp add команд терминал команд термінал befehl terminal commande terminal comando terminal opdracht terminal").sec(|t| t.mcp_section).hint(|t| t.mcp_code_desc).near("mcp").desktop(),
    e("mcp_conn", Data, I::Globe, "t-blue", |t| t.conn_title, "claude connector browser phone web claude.ai link code pair коннектор браузер телефон ссылка код подключить конектор браузер телефон код підключити konnektor browser handy telefon verbinden code connecteur navigateur téléphone relier code conector navegador móvil teléfono conectar código connector browser telefoon koppelen code").sec(|t| t.mcp_section).hint(|t| t.conn_desc).near("mcp").desktop(),
    e("reset", Data, I::Trash, "t-red", |t| t.reset, "erase delete all reset wipe clear удалить всё все стереть сброс очист видалит все стерти alles löschen zurücksetzen tout effacer réinitialiser borrar todo restablecer alles wissen").sec(|t| t.danger_zone).hint(|t| t.reset_desc),
    // ---- About ----
    e("version", About, I::Info, "t-indigo", |t| t.about, "about version app info mono о приложении верси про програму версі über version info à propos version acerca versión over versie").hint(|t| t.about_text),
    // Round 18 — the author, on Telegram.
    e("author", About, I::Send, "t-blue", |t| t.about_author, "author contact telegram developer creator write message feedback support автор связь контакт телеграм телеграмм разработчик создател написать сообщени отзыв поддержк автор зв'язок контакт телеграм розробник написати повідомлен відгук autor kontakt entwickler schreiben nachricht feedback auteur contact développeur écrire message avis autor contacto desarrollador escribir mensaje comentarios maker contact ontwikkelaar schrijven bericht feedback").hint(|t| t.about_write),
    e("source", About, I::Code, "t-indigo", |t| t.source_code, "source code open github repository исходн код открыт вихідн код quellcode code source código fuente broncode").hint(|t| t.trust_code),
    e("legal", About, I::Check, "t-green", |t| t.privacy, "privacy terms license legal конфиденциальн услови лицензи приватн умов ліценз datenschutz bedingungen lizenz confidentialité conditions licence privacidad términos licencia privacy voorwaarden licentie"),
    e("updates", About, I::Refresh, "t-green", |t| t.upd_section, "updates update upgrade new version latest install restart обновлени обновить новая верси последн установ перезапуст оновленн оновити нова верси останн встанов перезапуст aktualisierung aktualisieren update neue version installieren mise à jour nouvelle version installer actualización actualizar nueva versión instalar bijwerken update nieuwe versie installeren").desktop(),
    // Round 19 — this version's release notes (only when it has some).
    e("whats_new", About, I::Star, "t-indigo", |t| t.upd_notes, "whats new what's new release notes changelog changes что нового изменения список изменений новое в версии що нового зміни список змін was ist neu änderungen neuerungen nouveautés quoi de neuf changements novedades qué hay de nuevo cambios wat is er nieuw wijzigingen").near("version"),
    e("auto_update", About, I::Download, "t-blue", |t| t.upd_auto, "automatic updates background download daily автоматическ обновлени фон загрузк ежедневн автоматичн оновленн фон завантаж щодня automatisch updates hintergrund automatique mises à jour arrière-plan automático actualizaciones segundo plano automatisch updates achtergrond").sec(|t| t.upd_section).hint(|t| t.upd_auto_desc).desktop(),
    e("tour", About, I::Sparkle, "t-purple", |t| t.show_tour, "tour onboarding intro help guide тур обучени знакомств помощ тур навчанн допомог rundgang hilfe einführung visite aide guide recorrido ayuda guía rondleiding hulp uitleg"),
    e("key_list", About, I::Keyboard, "t-grey", |t| t.shortcuts, "keyboard shortcuts list hotkeys help клавиш список горяч клавіш список гаряч tastenkürzel liste raccourcis liste atajos lista sneltoetsen lijst").keys(),
];

/// Lower case without accents, one char for one char (so positions stay valid for the label).
fn fold_char(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'ё' => 'е',
        'ї' => 'і',
        'ґ' => 'г',
        '’' | 'ʼ' | '`' => '\'',
        c => c,
    }
}

fn fold(s: &str) -> Vec<char> {
    s.chars().map(fold_char).collect()
}

fn find(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// How well `tok` fits a text: 3 = a word starts with it, 2 = a word (stem of 4+ letters) is the
/// start of it ("темн" for «темная»), 1 = it is inside a word.
fn fit(text: &[char], tok: &[char]) -> u32 {
    let mut best = 0;
    for w in text.split(|c| !c.is_alphanumeric() && *c != '\'') {
        if w.is_empty() {
            continue;
        }
        if w.starts_with(tok) {
            return 3;
        }
        if w.len() >= 4 && tok.starts_with(w) {
            best = best.max(2);
        } else if find(w, tok).is_some() {
            best = best.max(1);
        }
    }
    best
}

pub struct Hit {
    /// Index into [`INDEX`].
    pub i: usize,
    pub score: u32,
    /// The typed part inside the localized label (char positions), to highlight.
    pub mark: Option<(usize, usize)>,
}

/// Every setting that fits `q`, best first, grouped by tab (a group is as high as its best row).
pub fn search(q: &str, t: &'static Tr, desktop: bool) -> Vec<Hit> {
    let q = q.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let en = crate::i18n::tr(Lang::En);
    let whole = fold(q);
    let toks: Vec<Vec<char>> = whole.split(|c| !c.is_alphanumeric() && *c != '\'').filter(|w| !w.is_empty()).map(|w| w.to_vec()).collect();
    if toks.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = INDEX
        .iter()
        .enumerate()
        .filter(|(_, e)| desktop || !e.desktop)
        .filter(|(_, e)| !e.mac || cfg!(target_os = "macos"))
        .filter(|(_, e)| !e.keys || !crate::platform::touch_only())
        .filter_map(|(i, e)| {
            let label = fold((e.label)(t));
            let en_label = fold((e.label)(en));
            let syn = fold(e.syn);
            let sec = e.section.map(|f| fold(f(t))).unwrap_or_default();
            let hint = e.hint.map(|f| fold(f(t))).unwrap_or_default();
            let mut score = 0;
            for tok in &toks {
                let s = [
                    [0, 35, 45, 60][fit(&label, tok) as usize],
                    [0, 28, 36, 50][fit(&en_label, tok) as usize],
                    [0, 20, 32, 40][fit(&syn, tok) as usize],
                    [0, 0, 10, 18][fit(&sec, tok) as usize],
                    if tok.len() >= 3 { [0, 0, 6, 12][fit(&hint, tok) as usize] } else { 0 },
                ]
                .into_iter()
                .max()
                .unwrap_or(0);
                if s == 0 {
                    return None;
                }
                score += s;
            }
            // The label starts with what was typed: the obvious answer.
            if label.starts_with(&whole) {
                score += 30;
            }
            let mark = find(&label, &whole).map(|p| (p, p + whole.len())).or_else(|| {
                toks.iter().filter(|t| t.len() >= 2).find_map(|tok| find(&label, tok).map(|p| (p, p + tok.len())))
            });
            Some(Hit { i, score, mark })
        })
        .collect();
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.i.cmp(&b.i)));
    hits.truncate(40);
    // Grouped by tab, groups in the order of their best row.
    let mut order: Vec<Tab> = Vec::new();
    for h in &hits {
        let tab = INDEX[h.i].tab;
        if !order.contains(&tab) {
            order.push(tab);
        }
    }
    let mut out = Vec::with_capacity(hits.len());
    for tab in order {
        let (mine, rest): (Vec<Hit>, Vec<Hit>) = hits.into_iter().partition(|h| INDEX[h.i].tab == tab);
        out.extend(mine);
        hits = rest;
    }
    out
}

/// Bring a row into view inside the content pane and light it up for a moment. Waits for it
/// (the tab may only just have opened); a hidden row falls back to `near`.
pub fn reveal(sid: &str, near: Option<&str>) {
    // Round 18 — a row inside the folded AI assistants card opens it first.
    crate::ui::assistants::unfold_for(sid);
    // Round 19 — and so does the folded "Recently deleted" card.
    crate::ui::settings::unfold_trash_for(sid);
    let js = format!(
        "(() => {{ let n = 0; const go = () => {{ \
           const c = document.querySelector('.settings .set-content'); \
           let e = c && c.querySelector('[data-sid=\"{sid}\"]'); \
           if (!e && c && n > 3 && {near:?}) e = c.querySelector('[data-sid=\"' + {near:?} + '\"]'); \
           if (!e) {{ if (n++ < 40) setTimeout(go, 40); return; }} \
           const calm = matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power'); \
           const r = e.getBoundingClientRect(), b = c.getBoundingClientRect(); \
           const top = c.scrollTop + r.top - b.top - Math.max(16, (c.clientHeight - r.height) / 2); \
           c.scrollTo({{ top: Math.max(0, top), behavior: calm ? 'auto' : 'smooth' }}); \
           e.classList.remove('sid-flash'); void e.offsetWidth; e.classList.add('sid-flash'); \
           setTimeout(() => e.classList.remove('sid-flash'), 2000); \
         }}; setTimeout(go, 30); }})();",
        near = near.unwrap_or(""),
    );
    document::eval(&js);
}

/// ⌘F / Ctrl F focuses the search field while Settings is open, a letter typed with nothing
/// focused starts a search, Escape in the field clears it first (a second one closes Settings).
pub const KEYS_JS: &str = r#"
if (!window.__monoSetSearch) {
  window.__monoSetSearch = true;
  const put = (box, v) => { box.value = v; box.dispatchEvent(new Event('input', { bubbles: true })); };
  window.addEventListener('keydown', (e) => {
    // (Round 39: not in Settings fading out as it closes.)
    const box = document.querySelector('.modal-wrap.open > .settings .set-search input');
    if (!box) return;
    const a = document.activeElement;
    const typing = !!a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.tagName === 'SELECT' || a.isContentEditable);
    const altGr = !e.metaKey && ((e.ctrlKey && e.altKey) || !!(e.getModifierState && e.getModifierState('AltGraph')));
    const meta = (e.metaKey || e.ctrlKey) && !altGr;
    if (meta && !e.shiftKey && !e.altKey && (e.code === 'KeyF' || (e.key || '').toLowerCase() === 'f')) {
      e.preventDefault(); e.stopPropagation(); box.focus(); box.select(); return;
    }
    if (a === box && e.key === 'Escape' && box.value) {
      e.preventDefault(); e.stopPropagation(); put(box, ''); return;
    }
    if (typing || meta || e.isComposing) return;
    const k = e.key || '';
    if (k.length !== 1 || k === ' ') return;
    // Only with nothing focused (or a control of Settings), and nothing open over Settings.
    if (a && a !== document.body && !(a.closest && a.closest('.settings'))) return;
    if (document.querySelectorAll('.modal-wrap.open').length > 1) return;
    e.preventDefault(); e.stopPropagation();
    box.focus(); put(box, box.value + k);
  }, true);
}
"#;

/// The field at the top of the tabs.
#[component]
pub fn SearchField(query: Signal<String>, sel: Signal<usize>, count: usize, onpick: EventHandler<()>) -> Element {
    let app = use_app();
    let t = app.t();
    let mut query = query;
    let mut sel = sel;
    let q = query();
    rsx! {
        div { class: if q.is_empty() { "set-search" } else { "set-search on" },
            Icon { i: I::Search, size: 14.0 }
            input {
                r#type: "search",
                placeholder: "{t.set_search_ph}",
                aria_label: "{t.set_search_ph}",
                spellcheck: "false",
                autocomplete: "off",
                value: "{q}",
                oninput: move |e| {
                    query.set(e.value());
                    sel.set(0);
                },
                onkeydown: move |e: KeyboardEvent| {
                    match e.key() {
                        Key::ArrowDown if count > 0 => {
                            e.prevent_default();
                            sel.set((sel() + 1) % count);
                        }
                        Key::ArrowUp if count > 0 => {
                            e.prevent_default();
                            sel.set((sel() + count - 1) % count);
                        }
                        Key::Enter if count > 0 => {
                            e.prevent_default();
                            onpick.call(());
                        }
                        _ => {}
                    }
                },
            }
            if !q.is_empty() {
                button {
                    class: "set-search-x",
                    aria_label: "{t.clear}",
                    onclick: move |_| { query.set(String::new()); sel.set(0); },
                    Icon { i: I::Close, size: 10.0 }
                }
            }
        }
    }
}

/// The results, in place of the tab's page.
#[component]
pub fn SearchResults(query: String, sel: Signal<usize>, onpick: EventHandler<usize>) -> Element {
    let app = use_app();
    let t = app.t();
    let mut sel = sel;
    let hits = search(&query, t, cfg!(feature = "desktop"));
    let cur = sel();
    // The row chosen with the arrows stays in sight.
    use_effect(move || {
        let _ = sel();
        document::eval("requestAnimationFrame(() => { const r = document.querySelector('.sr-row.on'); if (r) r.scrollIntoView({ block: 'nearest' }); });");
    });
    if hits.is_empty() {
        return rsx! {
            div { class: "sr-empty",
                div { class: "sr-empty-ic", Icon { i: I::Search, size: 26.0 } }
                div { class: "sr-empty-title", "{t.nothing_found}" }
                div { class: "sr-empty-hint", "{t.set_nothing_hint}" }
            }
        };
    }
    // (tab, [(position in the list, hit)])
    let mut groups: Vec<(Tab, Vec<(usize, Hit)>)> = Vec::new();
    for (n, h) in hits.into_iter().enumerate() {
        let tab = INDEX[h.i].tab;
        match groups.last_mut() {
            Some((g, v)) if *g == tab => v.push((n, h)),
            _ => groups.push((tab, vec![(n, h)])),
        }
    }
    rsx! {
        div { class: "sr-list",
            for (tab, rows) in groups {
                div { key: "{tab.label(t)}", class: "sr-group",
                    div { class: "sr-group-head",
                        span { class: "set-tab-ic {tab.tint()}", Icon { i: tab.icon(), size: 11.0 } }
                        "{tab.label(t)}"
                    }
                    div { class: "set-card sr-card",
                        for (n, h) in rows {
                            {
                                let e = &INDEX[h.i];
                                let label: Vec<char> = (e.label)(t).chars().collect();
                                let (a, b) = h.mark.unwrap_or((0, 0));
                                let (a, b) = (a.min(label.len()), b.min(label.len()));
                                let before: String = label[..a].iter().collect();
                                let marked: String = label[a..b].iter().collect();
                                let after: String = label[b..].iter().collect();
                                let sub: Vec<&str> = [e.section.map(|f| f(t)), e.hint.map(|f| f(t))].into_iter().flatten().filter(|s| !s.is_empty()).collect();
                                let sub = sub.join(" · ");
                                rsx! {
                                    button {
                                        key: "{e.id}",
                                        class: if n == cur { "sr-row on" } else { "sr-row" },
                                        onmouseenter: move |_| sel.set(n),
                                        onclick: move |_| onpick.call(n),
                                        span { class: "srow-ic {e.tint}", Icon { i: e.icon, size: 14.0 } }
                                        span { class: "sr-text",
                                            span { class: "sr-title",
                                                "{before}"
                                                if !marked.is_empty() { mark { "{marked}" } }
                                                "{after}"
                                            }
                                            if !sub.is_empty() { span { class: "sr-sub", "{sub}" } }
                                        }
                                        span { class: "sr-go", Icon { i: I::ChevronRight, size: 13.0 } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "sr-keys", "{t.set_search_keys}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every `data-sid` used by a settings row, from the sources themselves.
    fn row_ids() -> BTreeSet<&'static str> {
        // A slice, so each round adds its file without counting (Round 17).
        let srcs: &[&'static str] = &[
            include_str!("settings.rs"),
            include_str!("customize.rs"),
            include_str!("effects.rs"),
            include_str!("palette_editor.rs"),
            include_str!("sync_sheet.rs"),
            include_str!("templates_ui.rs"),
            include_str!("updates.rs"),
            include_str!("assistants.rs"),
            include_str!("login_row.rs"),
            include_str!("app_icon.rs"),
        ];
        let mut ids = BTreeSet::new();
        for &src in srcs {
            for pat in ["sid: \"", "\"data-sid\": \""] {
                let mut rest = src;
                while let Some(p) = rest.find(pat) {
                    rest = &rest[p + pat.len()..];
                    let end = rest.find('"').expect("a closing quote");
                    ids.insert(&rest[..end]);
                }
            }
        }
        ids
    }

    #[test]
    fn index_and_rows_match() {
        let rows = row_ids();
        let ids: BTreeSet<&str> = INDEX.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), INDEX.len(), "an id is used twice in the index");
        let missing: Vec<_> = rows.difference(&ids).collect();
        assert!(missing.is_empty(), "rows that search can't find: {missing:?}");
        let orphans: Vec<_> = ids.difference(&rows).collect();
        assert!(orphans.is_empty(), "index entries with no row: {orphans:?}");
        for e in INDEX {
            if let Some(n) = e.near {
                assert!(ids.contains(n) && n != e.id, "{}: bad fallback {n}", e.id);
            }
        }
    }

    #[test]
    fn every_entry_reads_in_every_language_and_finds_itself() {
        for l in Lang::ALL {
            let t = crate::i18n::tr(l);
            for (i, e) in INDEX.iter().enumerate() {
                let label = (e.label)(t);
                assert!(!label.trim().is_empty(), "{:?} {}", l, e.id);
                if e.mac && !cfg!(target_os = "macos") {
                    continue;
                }
                // Its own label is a best match (a shared label like "Colour" may tie).
                let hits = search(label, t, true);
                let best = hits.iter().map(|h| h.score).max().unwrap_or(0);
                assert!(hits.iter().any(|h| h.i == i && h.score == best), "{:?}: “{label}” doesn't find {}", l, e.id);
            }
        }
    }

    fn top(q: &str, l: Lang) -> Vec<&'static str> {
        search(q, crate::i18n::tr(l), true).iter().map(|h| INDEX[h.i].id).collect()
    }

    #[test]
    fn words_people_type() {
        assert_eq!(top("dark", Lang::En)[0], "theme");
        assert_eq!(top("тёмн", Lang::Ru)[0], "theme");
        assert_eq!(top("тёмная", Lang::Ru)[0], "theme");
        assert_eq!(top("темна", Lang::Uk)[0], "theme");
        assert_eq!(top("battery", Lang::En)[0], "battery");
        assert_eq!(top("батарея", Lang::Ru)[0], "battery");
        let font = top("font", Lang::En);
        assert!(font.contains(&"font") && font.contains(&"text_size"), "{font:?}");
        let shrift = top("шрифт", Lang::Ru);
        assert!(shrift.contains(&"font") && shrift.contains(&"text_size"), "{shrift:?}");
        assert!(top("sound", Lang::En).contains(&"sound"));
        assert!(top("звук", Lang::Ru).contains(&"sound"));
        // The focus sounds live in the Focus timer block (and Now mode).
        assert_eq!(top("фоновый звук", Lang::Ru)[0], "sidebar");
        assert_eq!(top("focus sound", Lang::En)[0], "sidebar");
        assert!(top("звук", Lang::Ru).contains(&"sidebar") && top("дождь", Lang::Ru).contains(&"sidebar"));
        assert!(top("Kamin", Lang::De).contains(&"sidebar") && top("bruit brun", Lang::Fr).contains(&"sidebar"));
        assert_eq!(top("sync", Lang::Nl)[0], "sync");
        assert_eq!(top("синхронизация", Lang::Ru)[0], "sync");
        assert_eq!(top("updates", Lang::En)[0], "updates");
        assert_eq!(top("обновления", Lang::Ru)[0], "updates");
        assert_eq!(top("оновлення", Lang::Uk)[0], "updates");
        // Round 17 — Hide in Mission Control (the Mac app).
        if cfg!(target_os = "macos") {
            assert_eq!(top("mission control", Lang::En)[0], "hide_mc");
            assert_eq!(top("скрыть окна", Lang::Ru)[0], "hide_mc");
            // Round 18 — Haptic feedback.
            assert_eq!(top("haptic", Lang::En)[0], "haptics");
            assert_eq!(top("тактильный отклик", Lang::Ru)[0], "haptics");
            assert_eq!(top("вібрація", Lang::Uk)[0], "haptics");
        }
        // The English label works in any language.
        assert!(top("Battery saver", Lang::De).contains(&"battery"));
        // Accents don't matter.
        assert!(top("theme", Lang::Fr).contains(&"theme"));
        assert!(top("zzqx", Lang::En).is_empty());
    }

    #[test]
    fn grouped_by_tab() {
        let hits = search("e", crate::i18n::tr(Lang::En), true);
        let tabs: Vec<Tab> = hits.iter().map(|h| INDEX[h.i].tab).collect();
        let mut seen: Vec<Tab> = Vec::new();
        for (i, tab) in tabs.iter().enumerate() {
            if i == 0 || tabs[i - 1] != *tab {
                assert!(!seen.contains(tab), "tab {} split in two groups", tab.label(crate::i18n::tr(Lang::En)));
                seen.push(*tab);
            }
        }
    }
}
