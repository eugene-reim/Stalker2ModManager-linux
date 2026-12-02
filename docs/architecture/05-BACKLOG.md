# S2MM — дорожная карта

Обновлено: 2026-12-02. Этот файл — единственный источник приоритетов.
`docs/STATE.md` описывает «где мы сейчас», здесь — «куда и в каком порядке».

Правило: не брать следующий пункт, пока предыдущий не проверен на реальной
игре и не закоммичен. Core раньше интерфейса: сначала архитектура и запуск,
потом UI.

## Решения, принятые 2026-11-30

1. **Lutris — только импорт, без фолбэка.** Профиль игры (корень, префикс,
   раннер, exe, env, DLL-оверрайды) импортируется один раз и живёт в
   `state.json`. Дальше S2MM не читает и не пишет конфиг Lutris. Причина:
   запуск через Lutris требует держать `system.dll overrides` в YAML, иначе
   моды с DLL не работают — это лишний код и риск. Свой запуск ставит
   `WINEDLLOVERRIDES` в окружение, YAML не нужен.
2. **Локализация: English (основная) + Русский.** Немецкий удаляется,
   остальные языки — опционально позже. Ключи в UI остаются везде.
3. **Неопознанные файлы в архивах** — вести себя как MO2 (корень данных +
   установка всего дерева, ничего не выбрасывать молча). Перед дизайном
   прочитать исходники MO2, не угадывать.
4. **Игровая папка чистится только с классификацией и карантином**, никогда
   автоматическим удалением.
5. **Overwrite** остаётся `<data>/overwrite`, вне game root.

## 0.4.0 — свой запуск

### 0.4.0-a Локализация: убрать немецкий — DONE (PR #39, PR #40)

- `tr!(de, en, ru)` → `tr!(en, ru)`; 281 место в `src-tauri/src`.
- Удалён `src/locales/de.json` (695 ключей), список языков → «Авто /
  English / Русский», `npm run i18n:check` на две локали.
- Политика языка в `AGENTS.md`; fallback `выбранный → en → ключ`.
- Доводка PR #40: сохранённый `language: "de"` при загрузке нормализуется
  в `en`, поэтому селектор языка не остаётся пустым.
- Критерий: сборка и `npm run i18n:check` зелёные; UI на русском и английском
  без пустых строк и с рабочим переключением языка.

### 0.4.0-b Профиль игры и собственный лаунчер

Решения 2026-11-30 (обсуждены с пользователем):

- **Импорт только кнопкой**, без автоимпорта при первом Run. Причина: контроль
  и несколько записей Stalker 2 в библиотеке Lutris — импорт показывает список
  найденных записей, пользователь выбирает нужную.
- **Старые ключи в YAML удаляются тихо** по `lutris-overrides.json` (бэкап
  конфига, только наши ключи). Реальных пользователей нет, обратная
  совместимость не нужна.
- **Steam-установки не трогаем**: `steam://rungameid` как есть, overlay для них
  недоступен с объяснением. Свой Steam-путь — 0.6.0.
- **Режим называется Proton только если запуск действительно через Proton**
  (есть исполняемый `<runner>/proton`). Обычный Wine-раннер импортируется, но
  режим не предлагается и Run отказывает до очисток.
- **Windows вне проекта**: `LaunchMethod` = `Auto | Steam | Proton`; `Lutris` и
  `Direct` удаляются, миграция `lutris → proton`, `direct → proton`.
- **`Auto` на Linux исправляется**: сейчас `platform == Steam || !cfg!(windows)`
  всегда истинно и GOG-профиль пытается открыть Steam. Правильно: Steam-
  платформа → URL, иначе протонный профиль, иначе понятная ошибка.

Состав:

- `GameProfile` в `Settings.game_profile` (сделано в PR #41), импорт только по
  кнопке, с выбором записи.
- Единый `launch_spec`: `<runner>/proton run <exe>`, `WINEDLLOVERRIDES` из плана
  плюс импортированные оверрайды; overlay добавляет `LD_PRELOAD` и `S2MM_VFS_*`.
- Удалить `sync_lutris_overrides`, `manage_lutris_overrides`, запись YAML из
  потока применения и вызовы при выключении настройки.
- Состояние «профиль не настроен»: Run неактивен, объяснение и переход в
  настройки; строка профиля с раннером, префиксом и exe.
- Критерий: реальная игра — «DLC КУПЛЕНО», сейв, UE4SS, мод с DLL; mtime
  конфига Lutris не меняется; без профиля Run не стартует и объясняет; после
  смены раннера «Импортировать заново» чинит запуск; `--dry-run` печатает
  точную команду и env.

Разбивка: PR1 — модель и импорт (сделано), PR2 — лаунчер, миграция, уборка,
UI, PR3 — полировка.

Поздние находки ревью PR #41 (пришли после merge, входят в PR2):

- `winehq-*` резолвить через `WINE_PATHS` (`/opt/...`), а не молча в PATH.
- Читать `wine.custom_wine_path` для раннера `custom`.
- `ge-proton` — umu-managed: отклонять явным сообщением, а не подставлять
  PATH Wine.
- Proton, установленный только в Steam `compatibilitytools.d`, не считать
  «не установленным».

## 0.5.0 — корректность установки

### 0.5.1 Неопознанные файлы как в MO2

- Сначала исследование: `installer_manual.cpp`, `installationmanager.cpp`,
  game plugin Stalker 2 в исходниках MO2.
- Диалог выбора корня данных; установка всего дерева; `forced_files`
  остаётся ручным инструментом, а не единственным выходом.
- Критерий: архив с незнакомой структурой ставится предсказуемо; ни один
  файл не исчезает молча; поведение сверено с MO2.

### 0.5.2 Инвентаризация и карантин игровой папки

- Классификация: файл из библиотеки модов (размер+хэш), ванильный файл
  (манифест GOG), сгенерирован рантаймом, неизвестно.
- `s2mm doctor --inventory`; перенос в датированный карантин только по
  подтверждению.
- Критерий: отчёт по реальной установке; ни одного удаления без согласия.

## 0.6.0 — паритет staging

- Инструменты через VFS: починить или убрать `s2mm overlay run` (сейчас не
  применяет ни mounts, ни env), ISL/xEdit должны видеть ферму.
- Overwrite: частичный перенос выбранных файлов/папок в мод (сейчас только
  «всё сразу»); UX по образцу MO2.
- Steam-путь: appid + Proton из библиотеки.
- VFS: 32-битный стаб шима, очистка whiteouts в UI, path/readdir-кэш.
- UI-мелочи: убрать автосортировку и «Добавить папку» со страницы модов;
  собственный модал Stop вместо системного `confirm`.

## 1.0.0 — паритет с MO2

- Root union, tool folders, saves.
- Test runs и bisect.
- Обнаружение изменённых модов (`tree.json`), Merge/Replace/Backup.
- Полный Data/Conflicts UI с origin и alternatives.

## Текущие дефекты (вне версий, брать по готовности)

1. `s2mm overlay run` передаёт `mounts: []` и `env: []` — не применяет моды.
2. `overlay_ready` не отдаёт runtime дальше; запуск перечитывает конфиг
   Lutris после purge, ошибки `direct_spec` могут всплыть после очистки.
3. AppImage падает с `SIGBUS` через ~56 минут; ядра есть, смотреть
   `coredumpctl list` / `coredumpctl info` для процесса S2MM.
4. `rebuild-restart-appimage.sh` не запускает приложение, если инстанс не
   работает, и не обновляет копию в `release/`.
5. Мод `UE4SS` на странице показывает предупреждение о версии сборки —
   проверить, наше ли это.
6. `scripts/ui-regression.mjs` не запускается без Chrome/Chromium; нужен
   либо найденный браузер, либо headless-зависимость в проекте.

## Порядок работ

1. 0.4.0-b PR2: лаунчер, миграция, уборка YAML, UI и подписи раннеров.
2. 0.4.0-b PR3: полировка.
3. Дефекты по мере того, как мешают.
4. 0.5.x, затем 0.6.0.

---

# Архив

Разделы ниже — история решений 2026-11-29…30. Не руководство к действию.

## P0 — стабилизация текущего состояния

### P0.1 Git baseline — DONE

- `git init`, `.gitignore`, первый commit, tag `baseline-2026-11-29`.
- Критерий: `git status` чистый; `target`/`node_modules` не в индексе.
- Документ: `04-GIT-WORKFLOW.md`.

### P0.2 Перенести эти документы в repo — DONE

- `docs/architecture/` + ссылка из `AGENTS.md`.
- Критерий: документы в git, доступны после сброса контекста.
- Историческая ремарка (2026-12-02): позже в git остались только `README.md` и
  `05-BACKLOG.md`, остальные документы — локальные. Это уточняет, а не отменяет
  запись: на момент P0.2 документы действительно были перенесены.

### P0.3 Убрать эвристику ISL из UI

Сейчас: unmanaged pak в корне `~mods` показывается как «добавить мод».
Нужно:

- отдельный баннер «Найден сгенерированный файл»;
- действие **Attach/Sync** с явным target path;
- не создавать обычный мод из такого файла.

Критерий: ISL pak в корне не предлагается как обычный мод; можно привязать
к базовому паку без второй записи.

## P1 — headless CLI и быстрый цикл

### P1.1 Вынести core из Tauri

- `Core`, `plan`, `deploy`, `overwrite` без `AppHandle`.
- Tauri-команды — тонкие обёртки.
- Критерий: `cargo check` и unit tests без Tauri runtime.

### P1.2 `s2mm-cli` — MVP DONE

Команды из `03-DEBUG-VERIFICATION.md`:

- `state`, `plan`, `apply --dry-run`, `apply --yes`, `verify`, `doctor`.
- Критерий: можно проверить план/деплой за секунды без AppImage.
- Обёртка: `scripts/s2mm-cli.sh`.

### P1.3 Fixtures

- `fixtures/game-mini`, `fixtures/mods`.
- Тесты: preserve/flat, conflicts, obsolete, overwrite, generated.
- Критерий: `cargo test` покрывает новые сценарии.

## P2 — транзакционный staging (режим C) — DONE (исторический путь)

### P2.1 Baseline + manifest

- Снимок игры до deploy.
- `verify` (missing/extra/changed).
- Lock и crash recovery.
- Критерий: после kill -9 игра восстанавливается.

### P2.2 Launch

- `Launch` = deploy → запуск Steam/Lutris → wait → diff → cleanup.
- Критерий: вне запуска каталог игры чистый; Overwrite содержит изменения.

### P2.3 Overwrite

- First-class слой; priority max+1.
- UI: Create mod, Sync to mod, Clear, Open.
- Критерий: файл из Overwrite можно превратить в мод; конфликты считаются.

### P2.4 Tool run + receipts

- Запуск инструментов через менеджер.
- Snapshot/diff; output → Overwrite.
- Receipt: tool/profile/order/exe.
- `capture_mod`/`target_path` (явно).
- Критерий: ISL output можно один раз направить в целевой pak; без имён.

## P3 — overlay: per-process LD_PRELOAD VFS — DONE

Spike 2026-11-29: FUSE отвергнут. Kernel overlayfs дал ложное «DLC не куплено»
(подмена `Binaries/Win64` ломает проверку владения). Итог 2026-11-30:
`LD_PRELOAD`-шим, без `mount(2)` и без user namespace.

### P3.1 Farm + VFS — DONE

- `s2mm overlay farm` строит один merged hardlink-слой из уже разрешённого
  плана. Один каталог, а не per-mod слои: план уже содержит только
  победителей, а per-mod lowerdir не влезает в лимит `mount(2)` в одну
  страницу.
- `s2mm overlay launch` запускает GE-Proton через `proton run` из Lutris-
  ранера (не `umu-run`, иначе pressure-vessel теряет `LD_PRELOAD`) с
  `LD_PRELOAD=<data>/vfs/s2mm-vfs.so`.
- Шим резолвит пути ниже game root как Overwrite > merged > реальная папка.
  Запись копируется в Overwrite, удаление — whiteout в
  `overwrite/.s2mm-whiteout`, `*.log`/`*.dmp` пишутся в реальную папку.
- Wine видит `C:` через `<prefix>/dosdevices/c:` и
  `<prefix>/pfx/dosdevices/c:`; оба алиаса идут в `S2MM_VFS_ALIAS`.
- Проверено в реальной игре 2026-11-30: меню «DLC КУПЛЕНО», DLC-сейв
  загружается, UE4SS/S2AE/нативные DLL и `~mods` активны; в реальной папке
  изменились только логи. Тесты: union-чтение, copy-up, whiteout,
  passthrough, chmod.

### P3.2 Запуск и Stop — DONE (GUI)

- Кнопка Run выполняет весь staging lifecycle: recover → apply → launch →
  watch → finish. Проверено 2026-11-30 на собранном AppImage.
- Stop подтверждается диалогом, завершает дерево процессов; затем сессия
  очищается, `work` пуст, `deployment.json` пуст, кнопка снова Run.
- Stop — это kill: незафлашенные правки конфигов игрой не попадут в
  Overwrite. Диалог об этом предупреждает.
- Старый `system.prefix_command`-wrapper удаляется при запуске, обычный
  Lutris-запуск остаётся ванильным.
- Для UI-тестов: S2MM под Wayland запускать с `GDK_BACKEND=x11`, иначе окно
  не видно X11-инструментам; полноэкранную игру поднимать через
  `_NET_ACTIVE_WINDOW`, `XRaiseWindow` KWin игнорирует.

### P4 — полная идентичность MO2 (перенесено в 1.0.0)

- Root union, tool folders, saves.
- Test runs, bisect.
- Session records.
- Modified mod detection (`tree.json`), Merge/Replace/Backup UI.
- Полный Data/Conflicts UI с origin/alternatives.

### P5 — полировка (перенесено в 0.6.0/1.0.0)

- Производительность VFS.
- Crash recovery.
- Логи/диагностика.
- Документация для пользователя.
- Релизные AppImage только на milestones.

## Решённые вопросы

1. FUSE на Rust или helper на C++? — Отменено: `LD_PRELOAD`-шим на C.
2. Запуск через Steam `%command%` vs manager watch? — Manager watch уже
   работает; Steam-путь отдельно в 0.6.0.
3. Lutris: wrapper или pre/post scripts? — Отменено: свой запуск по профилю.
4. Хранить ли `tree.json` с хэшами? — Да, опционально; hash только при
   изменении size/mtime (1.0.0).
5. Куда писать Overwrite? — `<data>/overwrite`, вне game root. Решено.

## Update 2026-11-29 — CI/branches DONE

- CI и release только Linux (deb + AppImage).
- main защищён, работа через PR + squash + удаление ветки.
- Авторство коммитов исправлено.

## Update 2026-11-29 — P6 DONE, P2 merged

- P6 i18n: 724 explicit keys, 0 legacy, 0 unused; `t()`/`tp()` key-typed.
- P2 mode C вошёл тремя PR: manifest/snapshot/diff/recovery, persistent run
  state + crash recovery, apply/launch integration.
- Осталось на тот момент: реальный прогон apply → launch → exit →
  Overwrite/restore; tool-run capture; Steam detach.

## Update 2026-11-29 — scope cut: no Live Map / UE4SS management

Убрано из направления:

- Live Map page, map server, joric proxy, bundled Lua mod, map cache.
- UE4SS install/update, enable/disable, signature checks и log viewer.

Оставлено:

- UE4SS как цель деплоя для Lua-модов (`ue4ss/Mods`, `enabled.txt`),
  классификация/автосортировка UE4SS-модов, разбор кейбиндов, vanilla cleanup.
  (Автосортировку планируется убрать из UI в 0.6.0.)
- MCM и внешние инструменты.

## Update 2026-11-30 — свои струны и свой лаунчер

- PR #37: подсказка про VFS вместо user namespaces.
- PR #38: `proton` проверяется до очистки deploy; единый источник правды для
  условий запуска.
- Следующее по дорожной карте — 0.4.0-b PR2.
