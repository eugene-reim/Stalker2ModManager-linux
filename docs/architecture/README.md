# S2MM plan / architecture docs

Это внешняя память проекта. Важно различать два вида документов.

## Отслеживаемые (в git) — каноническая память проекта

- `README.md` — этот файл: карта документов и порядок чтения.
- `05-BACKLOG.md` — единственный список будущих работ и приоритетов.

Только эти два документа являются канонической архитектурной памятью проекта
в публичном репозитории. Отслеживаемый workflow-базис (`AGENTS.md`,
`.opencode/commands/`, `.opencode/skills/`, `opencode.json`) тоже канонический,
но это правила работы, а не архитектурная память.

The AI workflow standard is `docs/ai-workflow/README.md`: it maps every
AI-facing artifact, the tracked/local split, lifecycle, naming and language
policy.

## Локальные (не в git) — состояние и исследование

- `docs/STATE.md` — текущий снимок: ветка, HEAD, активная работа, следующий шаг.
- `docs/WORKLOG.md` — хронология завершённых работ.
- `00-CONTEXT.md`, `01-MO2-ARCHITECTURE.md`, `02-TARGET-ARCHITECTURE.md`,
  `03-DEBUG-VERIFICATION.md`, `04-GIT-WORKFLOW.md`, `06-HANDOFF.md`,
  `07-FORK-I18N-RELEASES.md`, `08-OTA-UPDATES.md` — историческое исследование
  и снимки прошлых решений.

Эти файлы существуют только на машине разработчика. Они не являются
руководством к действию, пока их отдельно не вычистят и не перенесут в git.

## Порядок чтения при возобновлении работы

В локальном клоне:

1. `docs/STATE.md` — где мы сейчас.
2. Две последние записи `docs/WORKLOG.md` — что только что произошло.
3. `docs/architecture/05-BACKLOG.md` — что делать дальше.

В свежем публичном клоне `STATE.md` и `WORKLOG.md` отсутствуют: начните с
этого `README.md`, затем читайте `05-BACKLOG.md`.

`STATE` — это «сейчас», `BACKLOG` — «дальше», `WORKLOG` — «история».
