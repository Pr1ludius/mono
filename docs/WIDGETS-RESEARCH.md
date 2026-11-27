# Настоящие виджеты для Mono: исследование

*Ноябрь 2026. Здесь только исследование, без реализации. Что есть сейчас (окно «Today», `?widget`, PWA), описано в [WIDGETS.md](WIDGETS.md).*

Вопрос: как Mono может показывать «сегодня» в системных местах ОС, а не только в своём окне: на рабочем столе и в Notification Center на macOS, в Control Center и строке меню, в Widgets Board, трее и меню «Пуск» на Windows, в панелях GNOME и KDE на Linux. И как сделать это, не нарушая принципов Mono: данные остаются на устройстве, нет серверов, нет телеметрии, весь код открыт.

Оценка трудоёмкости в документе: **S** ≈ 1–3 дня, **M** ≈ 1–2 недели, **L** ≈ 3–6 недель работы одного разработчика (с учётом первого знакомства с SDK).

---

## Коротко

1. **Сначала общий фундамент:** Rust-ядро Mono пишет маленький файл-снимок `widget.json` с уже рассчитанными событиями на ближайшие дни. Все виджеты на всех ОС только читают его. Тогда никому не нужно заново реализовывать повторяющиеся события, i18n и скрытые календари на Swift, C# или JS.
2. **Быстрее всего и без Apple-аккаунта:** иконка с текстом в **строке меню macOS** («14:00 Стендап») через `tray-icon`, который уже входит в Dioxus 0.7. Это чистый Rust, без Xcode и подписи. Тот же код потом даст трей на Windows и KDE.
3. **Главный «настоящий» виджет:** **WidgetKit на macOS** (рабочий стол + Notification Center). Нужен небольшой companion на Swift (widget extension `.appex`), полный Xcode и Apple Developer Program ($99/год) ради Team ID, App Group, Developer ID и нотаризации. Rust-приложение остаётся хостом, а `.appex` просто кладётся внутрь `Mono.app`.
4. **Linux:** CLI-вывод для Waybar/Polybar (S), затем расширение GNOME Shell на GJS (M) и plasmoid для KDE на QML (M). Подписи и платных аккаунтов не нужно.
5. **Windows — самое дорогое:** Widgets Board работает только для **упакованных (MSIX)** приложений с COM-провайдером на C# или C++/WinRT плюс Adaptive Cards. Это L, и сначала нужна сама Windows-сборка Mono. Окно-гаджет и трей на Windows — S, чистый Rust.

---

## 0. Фундамент для всех платформ: «снимок для виджетов»

### Почему не читать `data.json` напрямую

В `data.json` лежат сырые данные: правила повторения (RRULE), скрытые календари, настройки языка. Логика «что идёт сейчас, что дальше, какие задачи на сегодня» уже написана на Rust в `src/widget.rs` (`build()`) и `cal::occurrences`. Если каждый companion (Swift, C#, GJS, QML) будет повторять её сам, появятся четыре копии логики повторений с разными ошибками.

### Решение

Mono после каждого сохранения (с задержкой ~1–2 с) пишет **`widget.json`**: готовый, «плоский» снимок на 7–14 дней вперёд. Запись атомарная, через временный файл и `rename`, как уже делает `save_raw` в `src/platform.rs`. Расчёт на 14 дней нужен WidgetKit: виджет должен показывать правильные данные, даже когда Mono долго не запускали.

```json
{
  "v": 1,
  "generated": "2026-11-16T14:05:00+01:00",
  "lang": "ru", "h24": true, "theme": "dark", "palette": "graphite",
  "privacy": false,
  "strings": { "now": "Сейчас", "upNext": "Далее", "noEvents": "Свободный день", "tasks": "Задачи" },
  "calendars": { "work": { "name": "Работа", "color": "#8E8E93", "icon": "briefcase" } },
  "days": [
    {
      "date": "2026-11-16",
      "allDay": [ { "id": "e1-2026-11-16", "title": "День рождения Ани", "cal": "home" } ],
      "events": [
        { "id": "e7-2026-11-16", "title": "Стендап", "start": "2026-11-16T14:00:00+01:00",
          "end": "2026-11-16T14:15:00+01:00", "cal": "work", "priority": 2, "location": "" }
      ],
      "tasks": [ { "id": "t3", "title": "Отправить отчёт", "due": "2026-11-16", "overdue": false, "priority": 1 } ]
    }
  ]
}
```

Правила снимка:

- Скрытые календари уже отфильтрованы. Строки уже переведены, поэтому companion не нужен свой i18n.
- Время с явным смещением часового пояса, чтобы Swift/C#/JS не гадали.
- Поле `"v"` для версии схемы: companion, увидевший незнакомую версию, показывает «Откройте Mono».
- **Приватность:** в файле те же данные, что в `data.json`, поэтому права только у пользователя (`0600`), и он никогда не уходит в сеть. Полезна настройка «Скрывать названия в виджетах» (`"privacy": true` → вместо названия «Занято»). Это важно для экрана блокировки Windows и общих экранов.

Обратный канал для интерактивных виджетов («отметить задачу выполненной»): companion **не пишет** в `data.json`, а дописывает строку в `widget-inbox.jsonl` (`{"op":"task_done","id":"t3","at":"…"}`) и сразу правит свой снимок, чтобы виджет обновился мгновенно. Mono при запуске и при изменении файла применяет inbox и очищает его. Так у основного файла данных остаётся один писатель, и ни одна гонка его не испортит.

### Где лежит снимок

| ОС | Путь | Кто читает |
|---|---|---|
| macOS | `~/Library/Group Containers/<TEAMID>.app.mono.calendar/widget.json` (App Group) | Swift widget extension (sandbox) |
| Windows | `%LOCALAPPDATA%\Mono\widget.json` | C#-провайдер в том же MSIX-пакете, PWA-воркер (см. 2.2) |
| Linux | `$XDG_DATA_HOME/mono/widget.json` (обычно `~/.local/share/mono/`) | GNOME extension, plasmoid, Waybar |
| Все | `mono --today-json` (CLI печатает снимок в stdout) | скрипты, отладка, KDE через `executable` |

**Предусловие (наблюдение по коду, без правок):** сейчас `data_path()` в `src/platform.rs` для всех не-web сборок строит путь `$HOME/Library/Application Support/Mono`. Это путь macOS. Для Windows и Linux нужны свои каталоги (`%APPDATA%\Mono`, `$XDG_DATA_HOME/mono`), например через крейт `dirs`. Без этого Windows- и Linux-сборки будут писать данные в странные места. Если Mono когда-нибудь будет во Flatpak, его данные окажутся в `~/.var/app/<app-id>/data/`, и это надо учесть в companion-ах.

```
           ┌──────────── Mono (Rust, Dioxus) ────────────┐
 data.json │  state → cal::occurrences → widget::build   │ → widget.json  (атомарно, 0600)
           └───────────────▲─────────────────────────────┘        │
                           │ применяет                             ├─→ macOS: Swift .appex (WidgetKit, Controls)
                  widget-inbox.jsonl  ←── «задача выполнена» ──────├─→ Windows: C# Widget Provider (MSIX)
                                                                   ├─→ GNOME: extension (GJS)
                                                                   ├─→ KDE: plasmoid (QML)
                                                                   └─→ Waybar / Polybar (CLI)
 В том же процессе Rust: строка меню / трей, окно-гаджет (без файла, сразу из состояния)
```

Трудоёмкость фундамента: **S**.

---

## 1. macOS

### 1.1 Виджеты WidgetKit: рабочий стол и Notification Center

**Что это.** Системные виджеты на SwiftUI. Система сама их рендерит и хранит «архивированные» представления. Код виджета не выполняется, пока виджет на экране. В Notification Center они есть с macOS 11. С **macOS 14 Sonoma** их можно ставить на рабочий стол, и там они **интерактивны** (кнопки и переключатели). Размеры: small, medium, large, extraLarge (macOS 14+), в **macOS 27** добавился `systemExtraLargePortrait`. В **macOS 26 Tahoe** у виджетов на рабочем столе появились режимы «tinted» и «clear» (стекло): система перекрашивает содержимое в белый и кладёт под него glass. Для монохромного liquid-glass стиля Mono это почти идеальное совпадение. Цветные точки календарей при этом станут белыми, а иконки, которым нужен цвет, помечаются `.widgetAccentedRenderingMode(.fullColor)`.

**Что нужно технически.**

- **Полный Xcode** (на этом Mac сейчас только Command Line Tools: `xcode-select -p` → `/Library/Developer/CommandLineTools`, подписей в связке ключей нет). Swift + SwiftUI + WidgetKit.
- Таргет **Widget Extension** → `MonoWidgets.appex`, который кладётся в `Mono.app/Contents/PlugIns/`. Bundle ID вложенный: `app.mono.calendar.widgets`.
- **App Sandbox у extension обязателен.** Без него виджет не появится в галерее (подтверждено на форумах Apple, `tauri-plugin-widgets` пишет то же самое).
- **App Group** в entitlements и у приложения, и у extension. На macOS лучше использовать формат с Team ID: `<TEAMID>.app.mono.calendar`. Тогда система проверяет, что все процессы подписаны одной командой. С macOS 15 контейнеры групп защищены (у «чужих» или неправильно подписанных процессов появлялся запрос «хочет получить доступ к данным других приложений»), а в **macOS 27** доступ к контейнерам другой команды по умолчанию **просто запрещается** без запроса. Вывод: и Mono, и extension подписываются **одним Team ID**.
- **Apple Developer Program, $99/год.** Он даёт Team ID, сертификат **Developer ID** и **нотаризацию** (`notarytool`) для распространения вне Mac App Store. Бесплатный аккаунт (Personal Team) даёт только development-подпись с профилями на 7 дней. Для экспериментов на своём Mac этого хватит, для раздачи пользователям нет.
- Подпись «изнутри наружу»: сначала `.appex` с его entitlements, потом `Mono.app`, везде `--options runtime --timestamp`.

**Rust напрямую или companion?** Только companion. WidgetKit доступен только из Swift/SwiftUI, и `.appex` собирает Xcode или `xcodebuild`. **Хост при этом остаётся Rust:** в репозитории появляется маленький «sidecar» Xcode-проект (например, `macos/MonoWidgets/` с `project.yml` для `xcodegen`). `build-desktop.sh` собирает `.appex` через `xcodebuild`, копирует его в `Contents/PlugIns/` и подписывает весь бандл. Именно так это сделано в `tauri-plugin-widgets` для Tauri, так что путь проверенный. Swift-кода немного: `Codable`-структуры под `widget.json`, `TimelineProvider` и три SwiftUI-вида, повторяющие `src/widget.rs`.

**Обмен данными.** Mono не в песочнице, поэтому может писать в контейнер группы. Путь надо получать системным вызовом `FileManager.containerURL(forSecurityApplicationGroupIdentifier:)` (так советует Apple DTS, иначе возможен запрос доступа). Из Rust это вызывается через `objc2-foundation` (`NSFileManager`) или тот же крошечный Swift-шим. Extension читает `widget.json` из того же контейнера.

> Вариант без платного аккаунта (только для локальной разработки): хост без песочницы пишет файл прямо в контейнер самого extension, `~/Library/Containers/<appex-id>/Data/`, с ad-hoc подписью. Так делает режим `widgetContainer` в `tauri-plugin-widgets`. Но с macOS 14 доступ к чужим контейнерам привязан к подписи, а в macOS 27 межкомандный доступ запрещён по умолчанию. Поэтому для релиза на это полагаться нельзя.

**Как Mono просит обновить виджет.** `WidgetCenter.shared.reloadAllTimelines()` есть только в Swift. Решение: маленький Swift-файл с `@_cdecl("mono_reload_widgets")`, который линкуется в Rust через крейт `swift-rs` (или собирается `swiftc` в статическую библиотеку). Вызывать после сохранения (с задержкой) и последний раз, когда Mono уходит в фон: на WWDC26 Apple предупредила, что частые reload-ы из активного приложения могут дросселироваться.

**Лимиты обновления.**

- Бюджет примерно **40–70 обновлений в день** для часто просматриваемого виджета, то есть примерно раз в 15–60 минут. Записи таймлайна должны отстоять друг от друга минимум на ~5 минут.
- Не считаются в бюджет: reload, пока приложение-хост на переднем плане, выполнение App Intent (нажатие кнопки), смена локали или темы.
- Календарю бюджет почти не нужен, потому что расписание известно заранее. Провайдер кладёт в таймлайн записи на **начало и конец каждого события** сегодня плюс полночь, с политикой `.atEnd` или `.after(полночь)`.
- Прогресс-бар карточки «Сейчас» делается через `ProgressView(timerInterval: start...end)`, а «через 12 мин» через `Text(date, style: .relative)`. Оба система обновляет **сама, без reload-ов**.
- Для тестов есть WidgetKit developer mode, который снимает бюджет.

**Интерактивность (macOS 14+).** В виджете работают только `Button` и `Toggle`, и только с `AppIntent`. Пример для Mono: чекбокс у задачи. `perform()` выполняется в процессе extension (в песочнице), дописывает `widget-inbox.jsonl` в контейнер группы и правит снимок, а Mono потом применяет изменение. Глубокие ссылки: `.widgetURL(URL("mono://day/2026-11-16"))`. Для этого Mono должен зарегистрировать URL-схему (`CFBundleURLTypes` в `Info.plist` из `build-desktop.sh`) и обрабатывать событие открытия URL в tao/Dioxus.

**Плюс к доверию.** Extension в песочнице **без** entitlement `com.apple.security.network.client` физически не может выйти в сеть. Это можно прямо написать в README: «виджет не имеет доступа к сети, это гарантирует macOS».

**Усилия:** read-only виджет **M** (из них заметная часть — первый раз настроить подпись и нотаризацию). Интерактивные задачи ещё **S–M**.

### 1.2 Controls (ControlWidget) в Control Center и строке меню, macOS 26+

**Что это.** Маленькие кнопки и переключатели (`ControlWidgetButton`, `ControlWidgetToggle`) из того же widget extension. `ControlWidget` доступен на **macOS 26.0+**. Пользователь ставит их в Control Center или прямо в строку меню. Контрол обновляется при нажатии, по `ControlCenter.shared.reloadControls(...)` или через push (push Mono не нужен).

**Для Mono:** «Быстро добавить» (открывает Mono с Quick Add), «Сегодня», переключатель «Без звука напоминаний».

**Тонкость:** чтобы контрол открыл приложение, Apple рекомендует `OpenIntent`, который должен входить и в таргет приложения, и в extension. У Mono приложение на Rust, а не на Swift. Вероятный обход, который надо проверить на прототипе: intent в extension возвращает `.result(opensIntent: OpenURLIntent(URL("mono://quick-add")))`, то есть открывает глубокую ссылку.

**Усилия:** **S** поверх 1.1.

### 1.3 Иконка в строке меню (menu bar extra, NSStatusItem)

**Что это.** Иконка, а при желании и текст справа вверху. Клик открывает меню или всплывающее окно. В macOS 26 пользователь может перенести любой пункт строки меню в Control Center.

**Rust напрямую: да.** Dioxus 0.7.10 уже тянет `tray-icon` 0.21 и реэкспортирует его как `dioxus::desktop::trayicon` (`init_tray_icon`, хуки `use_tray_icon_event_handler` и `use_tray_menu_event_handler`). Проверено по исходникам в `~/.cargo/registry`. Что даёт `tray-icon` на macOS:

- `set_title(...)`: текст рядом с иконкой, например «14:00 Стендап» или «Стендап · 12 мин». Обновлять раз в минуту из уже работающего процесса.
- `with_icon_as_template(true)`: монохромная иконка, которая сама подстраивается под светлую и тёмную строку меню.
- Событие клика приходит с `Rect` иконки. По нему можно показать **существующее окно «Today»** как поповер прямо под иконкой. Почти весь UI уже есть в `src/widget.rs`.

Нет Xcode, нет подписи, нет бюджета обновлений: данные берутся прямо из состояния процесса. Можно добавить режим «только строка меню» (без иконки в Dock, `NSApplicationActivationPolicyAccessory`) и автозапуск через `SMAppService` (ServiceManagement, macOS 13+) вместо LaunchAgent из WIDGETS.md. SwiftUI `MenuBarExtra` — аналог на Swift, но здесь он не нужен.

**Усилия:** **S**. Это лучший первый шаг.

### 1.4 Окно «Today» (уже есть)

Остаётся запасным вариантом для macOS < 14 и для тех, кто не хочет системные виджеты. Без изменений.

---

## 2. Windows

**Предусловие:** у Mono пока нет Windows-сборки. Dioxus desktop работает на Windows через WebView2, но нужно поправить пути к данным (см. раздел 0), уведомления и установщик.

### 2.1 Windows 11 Widgets Board: нативный Widget Provider

**Что это.** Панель по Win+W. Виджеты описываются шаблоном **Adaptive Cards** (JSON, версии 1.5/1.6) и отдельным JSON с данными. Размеры small, medium, large. Хост сам рендерит карточку в стиле Windows 11. С 2025 года Windows постепенно показывает часть виджетов и на **экране блокировки**, но каталог там ограничен, и как сторонний виджет туда попадает, на 2026 год неясно.

**Что нужно технически.**

- **Только упакованное приложение.** Microsoft прямо пишет: для Win32 сейчас поддерживаются только packaged apps. То есть нужен **MSIX** с `Package.appxmanifest`, где объявлены:
  - `uap3:AppExtension Name="com.microsoft.windows.widgets"` с описанием виджетов (иконки, обязательные скриншоты для галереи, размеры, `IsCustomizable`);
  - `com:ComServer`, внепроцессный COM-сервер с CLSID, который реализует `IWidgetProvider`.
- **Windows App SDK.** API виджетов появились в 1.2, кастомизация в 1.4, текущие примеры Microsoft на 2.5.1. Visual Studio 2022+ (workload WinUI), Developer Mode для локальной установки.
- Методы провайдера: `CreateWidget`, `DeleteWidget`, `OnActionInvoked`, `OnWidgetContextChanged`, `Activate`, `Deactivate`. Обновление: `WidgetManager.UpdateWidget(template + data)`.
- **«Web widgets»** (HTML по `webUrl`, Windows App SDK 1.6.3+) доступны **только в EEA**, поэтому как основной путь не годятся. Шаблон Adaptive Cards всё равно нужен как запасной.

**Rust напрямую или companion?** Официально поддерживаются только C# и C++/WinRT. Теоретически можно на Rust через `windows-rs` и сгенерированные `windows-bindgen` привязки из `Microsoft.Windows.Widgets.winmd` (COM-сервер на Rust), но ни примеров, ни документации я не нашёл. Риск высокий. **Рекомендация:** маленький `MonoWidgetProvider.exe` на C# (.NET, можно NativeAOT) в **одном MSIX** с `mono.exe`.

**Обмен данными.** Провайдер читает `%LOCALAPPDATA%\Mono\widget.json` через `FileSystemWatcher` и вызывает `UpdateWidget`. Важная деталь MSIX: новые файлы, которые упакованное приложение создаёт в `AppData`, физически пишутся в приватный каталог пакета, но процессам **того же пакета** видны по обычному пути. Поэтому `mono.exe` и провайдер должны жить в одном пакете. Внешние скрипты такой файл могут не увидеть. Действия (`Action.Execute` с `verb`, например `task_done`) приходят в `OnActionInvoked`, провайдер пишет их в `widget-inbox.jsonl`.

**Лимиты обновления.** Жёсткого дневного бюджета, как у Apple, нет. Хост вызывает `Activate`, когда виджет реально видят, и `Deactivate`, когда перестают. Провайдер может слать обновления когда угодно, но Microsoft просит беречь батарею. Хост может запускать и выгружать провайдер, поэтому состояние надо восстанавливать при старте.

**Упаковка и подпись.**

| Путь | Цена | Замечания |
|---|---|---|
| Microsoft Store (MSIX) | бесплатно | Регистрация индивидуального разработчика бесплатна с сентября 2025. Store сам переподписывает MSIX, SmartScreen не ругается, есть автообновления |
| SignPath Foundation | бесплатно для OSS | Подходит GPL-проекту вроде Mono, нужно подать заявку |
| Azure Artifact Signing (бывш. Trusted Signing) | ~$9.99/мес | Индивидуальным разработчикам только из США и Канады |
| OV-сертификат | $150–300/год | Ключ на токене или в HSM, репутация SmartScreen накапливается постепенно |
| Самоподписанный | бесплатно | Только для разработки: MSIX без доверенной подписи не установится у обычного пользователя |

**Усилия:** **L**: новый язык, MSIX, COM, плюс сама Windows-сборка Mono.

### 2.2 Widgets Board через PWA (Microsoft Edge)

Mono уже PWA, и у Edge есть путь «PWA-driven widgets»:

- В манифест добавляется член `widgets` (`name`, `tag`, `ms_ac_template` — URL шаблона Adaptive Card, `data`, `screenshots`, `update`).
- В service worker обрабатываются события `widgetinstall`, `widgetuninstall`, `widgetresume`, `widgetclick`, обновление через `self.widgets.updateByTag(tag, {template, data})`, периодически через Periodic Background Sync.
- Ни строчки C# или C++.

**Ограничения:**

- Функция с Edge 108 помечена как **экспериментальная**. Для локальных тестов нужны WinAppSDK 1.2 и Developer Mode. Для пользователей рекомендован пакет через **PWABuilder → Microsoft Store**, а PWABuilder требует публичный HTTPS-адрес (не `localhost`). Статический хостинг (GitHub Pages и т.п.) с принципом «без серверов» совместим: там лежит только код, данных пользователя там нет.
- **Service worker не видит `localStorage`.** Mono должен при каждом сохранении дублировать снимок в IndexedDB или Cache Storage, откуда его прочтёт воркер. Данные при этом остаются на устройстве.
- Только Windows + Edge, аудитория небольшая.

**Усилия:** **M**, всё в web-части (`manifest.webmanifest`, `sw.js`, JSON-шаблон, зеркалирование снимка). Хороший **эксперимент**, но не фундамент.

### 2.3 Окно-«гаджет» на рабочем столе

Гаджеты Vista/7 давно убраны (из-за безопасности). Современный аналог — собственное безрамочное окно, то есть текущее окно «Today», перенесённое на Windows. **Чистый Rust:** в tao/Dioxus есть `with_decorations(false)`, прозрачность, `with_always_on_bottom(true)` (на Windows документировано как «постарается быть самым нижним, без гарантии») и скрытие из панели задач. Mica или Acrylic можно добавить крейтом `window-vibrancy`. Автозапуск через `HKCU\…\Run`, папку «Автозагрузка» или `StartupTask` в MSIX.

**Усилия:** **S**.

### 2.4 Трей (область уведомлений)

**Чистый Rust**, тот же `tray-icon` (Shell_NotifyIcon). Отличия от macOS: `set_title` на Windows **не поддерживается**, есть только иконка и tooltip («Далее: 14:00 Стендап»). Клик даёт координаты, по ним показывается окно «Today» как флайаут. Windows 11 по умолчанию прячет новые иконки в overflow, пользователю придётся закрепить иконку самому (Settings → Personalization → Taskbar).

**Усилия:** **S** (общий код с 1.3).

### 2.5 Меню «Пуск»

- **Live Tiles в Windows 11 удалены.** Microsoft прямо отправляет за «живым» контентом в Widgets.
- Что реально доступно: **Jump List** (правый клик по закреплённой иконке) с задачами «Новое событие», «Сегодня», «Быстро добавить». Делается из Rust через `windows`-крейт (`ICustomDestinationList`), нужен постоянный AppUserModelID. **S**.
- «Start menu companions» (карточки Adaptive Cards сбоку от «Пуска») тестировались в Insider-сборках в 2024 году, публичного API для сторонних разработчиков я не нашёл. Пока только следить.

Попутно: системные уведомления (toast) для напоминаний на Windows требуют AppUserModelID, а с package identity (MSIX) работают надёжнее.

---

## 3. Linux

**Предусловие:** XDG-пути (раздел 0) и CLI `mono --today-json`. Подписи и платных аккаунтов нет ни для одного пути ниже.

### 3.1 Расширение GNOME Shell

**Что это.** JavaScript (GJS, ES-модули с GNOME 45), который выполняется внутри самого `gnome-shell`. Для Mono это индикатор в верхней панели (`PanelMenu.Button`) с текстом «14:00 Стендап» и выпадающим списком дня и задач. Файл читается через `Gio.File.load_contents_async`, а `Gio.FileMonitor` на `widget.json` даёт **мгновенное** обновление. Бюджета нет, плюс таймер раз в минуту для «через N мин».

**Требования ревью extensions.gnome.org:**

- никаких бинарников и библиотек в пакете;
- всё создаётся в `enable()` и уничтожается в `disable()`;
- в `shell-version` только вышедшие версии GNOME;
- никакой телеметрии;
- лицензия, совместимая с GPL (у Mono GPL-3.0-or-later, всё хорошо).

GNOME выходит дважды в год и часто ломает API расширений, поэтому придётся постоянно сопровождать. Имя расширения должно отличаться от бренда («Mono Today»), а UUID — по шаблону `имя@домен-автора`.

**Rust напрямую?** Нет, только JS. **Усилия:** **M** плюс регулярное сопровождение.

**Виджет прямо на рабочем столе GNOME** практически недоступен. Протокол `wlr-layer-shell` GNOME на Wayland **не поддерживает**, а `always_on_bottom` в tao на Wayland не работает. Остаётся только рисовать виджет внутри того же расширения (L, хрупко). Не рекомендую.

Бонус: **GNOME Search Provider** (D-Bus). События Mono ищутся прямо из Activities. Можно сделать на чистом Rust через `zbus`. **M**, по желанию.

### 3.2 Виджет KDE Plasma (plasmoid)

**Что это.** Пакет на QML (+JS): `metadata.json` (для Plasma 6 нужно `X-Plasma-API-Minimum-Version: 6.0`) и `contents/ui/main.qml`. Ставится в `~/.local/share/plasma/plasmoids/` или через `kpackagetool6`, распространяется через KDE Store («Get New Widgets»), тестируется через `plasmawindowed` или `plasmoidviewer`. Можно поставить и на рабочий стол, и в панель.

**Чтение данных:**

- **Plasma5Support `DataSource` с движком `executable`.** Запускает `mono --today-json` (или `cat`) и получает stdout. Движок считается устаревшим, но в Plasma 6 он всё ещё есть.
- **`XMLHttpRequest` к `file://`.** В Qt 6 по умолчанию запрещён, нужна переменная `QML_XHR_ALLOW_FILE_READ`. Ненадёжно.
- **Свой C++ QML-плагин.** Чисто, но требует компиляции и пакетов дистрибутива.

Обновление по `Timer` раз в 30–60 с, бюджета нет. **Усилия:** **M**.

### 3.3 Трей

- **KDE:** StatusNotifierItem поддерживается нативно, `tray-icon` работает, `set_title` показывается.
- **GNOME:** трея по умолчанию нет. Нужно расширение «AppIndicator and KStatusNotifierItem Support» (в Ubuntu оно включено из коробки).
- **Ограничения `tray-icon` на Linux:** нужна `libappindicator` или `libayatana-appindicator` в системе, и **события клика не приходят**, работает только меню. Поэтому на Linux трей — это меню «сегодня» (несколько строк) плюс «Открыть Mono». Альтернатива на чистом Rust без GTK — крейт `ksni` (SNI по D-Bus).

**Усилия:** **S**.

### 3.4 Тайловые WM и панели (Waybar, Polybar, i3blocks, Eww, Conky)

Самый дешёвый путь. Например, `mono --waybar` печатает `{"text":"14:00 Стендап","tooltip":"…весь день…","class":"busy"}`, это формат custom-модуля Waybar (`return-type: json`, `interval` или `signal`, `on-click: mono`). Polybar и i3blocks понимают просто текст. **S.**

Окно-гаджет через layer-shell (`gtk-layer-shell`) в принципе возможно на KDE Plasma и wlroots-композиторах (Sway, Hyprland), но с tao/wry это не проверено. Нужен прототип, **M**.

---

## 4. Сравнительная таблица

| Поверхность | Rust напрямую? | Что нужно | Подпись / упаковка | Как обновляется | Усилия |
|---|---|---|---|---|---|
| **macOS:** строка меню (NSStatusItem) | **Да** (`tray-icon` в Dioxus) | ничего нового | как у Mono сейчас | мгновенно, в процессе | **S** |
| **macOS:** окно «Today» | Да (уже есть) | — | — | ~1 с / 20 с | готово |
| **macOS:** WidgetKit (стол + NC) | Нет: Swift `.appex` | Xcode, SwiftUI, App Group, Sandbox у extension | $99/год, Developer ID + нотаризация | таймлайн + `reloadAllTimelines`, ~40–70/день, таймеры без reload | **M** |
| **macOS:** интерактивный виджет | Нет: AppIntent в Swift | macOS 14+, inbox-файл | как выше | нажатие не тратит бюджет | **S–M** (+к WidgetKit) |
| **macOS:** Controls (Control Center / строка меню) | Нет: тот же `.appex` | macOS 26+, App Intents | как выше | при нажатии / `reloadControls` | **S** (+к WidgetKit) |
| **Windows:** трей | **Да** (`tray-icon`) | Windows-сборка Mono | Authenticode желательно | мгновенно | **S** |
| **Windows:** окно-гаджет | **Да** (tao) | Windows-сборка Mono | Authenticode желательно | мгновенно | **S** |
| **Windows:** Jump List в «Пуске» | **Да** (`windows`-крейт) | AppUserModelID | — | статично | **S** |
| **Windows:** Widgets Board (нативно) | Практически нет: C# / C++/WinRT | MSIX, Windows App SDK, COM, Adaptive Cards | Store бесплатно / SignPath / Artifact Signing | `Activate`/`Deactivate`, push от провайдера | **L** |
| **Windows:** Widgets Board (PWA, Edge) | Web (JS в `sw.js`) | манифест `widgets`, Adaptive Cards, зеркало в IndexedDB | PWABuilder → Store, публичный HTTPS | Periodic Sync / события воркера | **M** (экспериментально) |
| **GNOME:** расширение панели | Нет: GJS | extensions.gnome.org, ревью | не нужна | `FileMonitor`, мгновенно | **M** + сопровождение |
| **GNOME:** search provider | **Да** (`zbus`) | D-Bus `.ini` | не нужна | по запросу | **M** (по желанию) |
| **KDE:** plasmoid | Нет: QML | KDE Store | не нужна | `Timer` / `executable` | **M** |
| **Linux:** трей | **Да** (`tray-icon` / `ksni`) | libappindicator; в GNOME — расширение | не нужна | мгновенно (только меню) | **S** |
| **Linux:** Waybar / Polybar | **Да** (CLI) | — | — | `interval` / `signal` | **S** |

---

## 5. Рекомендуемый порядок

**Этап 0 — фундамент (S).** `widget.json` (схема v1, атомарная запись, `0600`), переключатель «Скрывать названия в виджетах», `mono --today-json`, отдельные каталоги данных для Windows и Linux, inbox для действий. Всё остальное опирается на это.

**Этап 1 — строка меню macOS (S).** `dioxus::desktop::trayicon`: монохромная template-иконка, `set_title("14:00 Стендап")`, клик открывает окно «Today» под иконкой, меню с пунктами «Быстро добавить» и «Открыть Mono». Сразу видно пользователю, не требует аккаунта Apple, и этот же код потом станет треем Windows и KDE.

**Этап 2 — WidgetKit на macOS (M), затем интерактив и Controls (S + S).**
1. Установить Xcode, оформить Apple Developer Program, получить Team ID.
2. Перевести `build-desktop.sh` на подпись Developer ID + hardened runtime + нотаризацию. Это нужно и без виджетов: без нотаризации пользователю приходится вручную разрешать запуск в «Конфиденциальность и безопасность», а это плохо для доверия.
3. Sidecar-проект `macos/MonoWidgets` (xcodegen): small/medium/large, таймлайн по границам событий, `ProgressView(timerInterval:)`.
4. Swift-шим `mono_reload_widgets` через `swift-rs`.
5. Чекбоксы задач (AppIntent + inbox), deep link `mono://`.
6. Controls «Быстро добавить» и «Сегодня» для macOS 26+.

**Этап 3 — Linux (S → M).** Сначала `mono --waybar` и трей (S). Потом расширение GNOME «Mono Today» и plasmoid KDE (M каждое). Оба небольшие и читают один снимок, такие задачи хорошо подходят для внешних контрибьюторов.

**Этап 4 — Windows (S → L).** Сначала сама Windows-сборка Mono + трей + окно-гаджет + Jump List (S–M). Потом, если будет спрос, MSIX + C#-провайдер Widgets Board и публикация в Microsoft Store (L; регистрация и подпись там бесплатны). PWA-виджет Edge — по желанию, как эксперимент.

**Не рекомендую сейчас / только следить:** web widgets Windows (только EEA), COM-провайдер Windows на чистом Rust, Start menu companions (нет публичного API), виджеты на рабочем столе GNOME, обходной путь с ad-hoc подписью и записью в чужой контейнер на macOS.

### Как это поддерживает доверие к Mono

- Каждый companion лежит в том же репозитории под GPL-3.0-or-later, он маленький, его легко прочитать, и он только **читает локальный файл**.
- macOS-extension в песочнице без сетевого entitlement: выход в сеть запрещает сама ОС.
- Никаких push-серверов: WidgetKit push, Windows push и Periodic Sync с сетью Mono не нужны, расписание известно заранее.
- Подпись (Developer ID / Store / SignPath) — это и есть понятный обычному пользователю ответ на вопрос «нет ли там вируса».

---

## Источники

**Apple**
- WidgetKit, Keeping a widget up to date (бюджет 40–70, исключения, политики): https://developer.apple.com/documentation/widgetkit/keeping-a-widget-up-to-date
- Displaying dynamic dates in widgets (`Text(style:)`, `ProgressView(timerInterval:)`): https://developer.apple.com/documentation/widgetkit/displaying-dynamic-dates
- Adding interactivity to widgets and Live Activities: https://developer.apple.com/documentation/widgetkit/adding-interactivity-to-widgets-and-live-activities
- Creating controls to perform actions across the system: https://developer.apple.com/documentation/widgetkit/creating-controls-to-perform-actions-across-the-system
- ControlWidget (доступность, macOS 26.0+): https://developer.apple.com/documentation/swiftui/controlwidget
- WidgetFamily.systemExtraLarge (macOS 14+): https://developer.apple.com/documentation/widgetkit/widgetfamily/systemextralarge
- WWDC25 «What's new in widgets» (Controls на macOS, glass/accented): https://developer.apple.com/videos/play/wwdc2025/278/
- WWDC26 «WidgetKit foundations» (extraLargePortrait на macOS 27, троттлинг reload-ов): https://developer.apple.com/videos/play/wwdc2026/277
- Configuring app groups (формат `<TeamID>.<name>` на macOS): https://developer.apple.com/documentation/xcode/configuring-app-groups
- Форум: виджет не появляется без sandbox: https://developer.apple.com/forums/thread/751422
- Форум: App Groups на macOS 15 (запрос доступа, Team ID): https://developer.apple.com/forums/thread/762639
- Форум: App Groups: macOS vs iOS: https://developer.apple.com/forums/thread/721701
- macOS 27, запрет межкомандного доступа к контейнерам (сторонний разбор release notes): https://blakecrosley.com/blog/macos-27-cross-team-container-access
- Сравнение членства (бесплатный vs платный аккаунт): https://developer.apple.com/support/compare-memberships
- MenuBarExtra (SwiftUI): https://developer.apple.com/documentation/swiftui/menubarextra
- iPhone-виджеты на Mac (Sonoma): https://9to5mac.com/2023/11/07/macos-sonoma-widgets-desktop-iphone/

**Rust-экосистема**
- tauri-plugin-widgets, сборка `.appex` для Rust-хоста на macOS: https://docs.rs/crate/tauri-plugin-widgets/0.4.3/source/docs/guide/setup/macos.md
- swift-rs (вызов Swift из Rust): https://github.com/Brendonovich/swift-rs
- dioxus-desktop (модуль `trayicon`, хуки): https://docs.rs/dioxus-desktop
- tray-icon: https://docs.rs/tray-icon

**Microsoft**
- Widget providers (обзор, версии Windows App SDK): https://learn.microsoft.com/en-us/windows/apps/develop/widgets/widget-providers
- Widget provider package manifest («only packaged apps»): https://learn.microsoft.com/en-us/windows/apps/develop/widgets/widget-provider-manifest
- Implement a widget provider (C++/WinRT, Activate/Deactivate, MSIX): https://learn.microsoft.com/en-us/windows/apps/develop/widgets/implement-widget-provider-win32
- Implement a widget provider (C#): https://learn.microsoft.com/en-us/windows/apps/develop/widgets/implement-widget-provider-cs
- Web widget providers (только EEA): https://learn.microsoft.com/en-us/windows/apps/develop/widgets/web-widget-providers
- PWA-driven widgets в Edge: https://learn.microsoft.com/en-us/microsoft-edge/progressive-web-apps/how-to/widgets
- Как работают упакованные приложения (виртуализация AppData): https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes
- Code signing options (Store, Artifact Signing, OV, SignPath): https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- Бесплатная регистрация в Microsoft Store: https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/
- Package identity для неупакованных приложений (packaging with external location): https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps
- Виджеты на экране блокировки (обзор): https://www.windowslatest.com/2025/02/05/hands-on-windows-11s-new-lock-screen-widget-customization-with-3rd-party-apps/
- Start menu companions (Insider, 2024): https://www.windowscentral.com/software-apps/windows-11/windows-11-might-soon-display-widgets-next-to-the-start-menu

**Linux**
- Руководство по расширениям GNOME Shell: https://gjs.guide/extensions/
- Правила ревью extensions.gnome.org: https://gjs.guide/extensions/review-guidelines/review-guidelines.html
- AppIndicator/KStatusNotifierItem Support для GNOME: https://github.com/ubuntu/gnome-shell-extension-appindicator
- GNOME search providers: https://developer.gnome.org/documentation/tutorials/search-provider.html
- Виджеты KDE Plasma: https://develop.kde.org/docs/plasma/widget/
- Запуск команд из plasmoid в Plasma 6 (`Plasma5Support`, `executable`): https://discuss.kde.org/t/official-way-to-excecute-cli-commands-in-plasma-6-plasmoids/6772
- gtk4-layer-shell (GNOME не поддерживает layer-shell): https://github.com/wmww/gtk4-layer-shell
- Waybar custom module: https://github.com/Alexays/Waybar/wiki/Module:-Custom
