---
name: vt
description: Визуальная проверка и тестирование веб-UI через CLI `vt` в Docker — скриншоты (страница, элемент, матрица вьюпортов × тем, сетка), текстовые снимки, вход по профилю проекта, сценарии (vt flow / vt guide), проверки вёрстки (vt lint) и доступности (vt a11y), визуальная регрессия (check, diff-run), журналы сети и консоли, Lighthouse, k6, Playwright. Используй, когда нужно увидеть, как выглядит страница (в том числе за логином), снять скриншоты для инструкции («инструкция со скриншотами», «pdf-гайд», «покажи, как это выглядит после входа»), проверить адаптив и тёмную тему, поймать визуальный регресс или ошибки вёрстки, понять, почему страница пустая (401, ошибки консоли), измерить производительность или доступность. Браузерные проверки на этой машине — только через vt. Для живой отладки (по шагам, трейсы производительности) — MCP chrome-devtools.
---

# vt — визуальная проверка для агента

Всё запускается в Docker, `vt` видит всё, что открывается с хоста (localhost, `*.localhost`, tailscale, VPN, docker-сети).
Артефакты — в `.vt/` текущего каталога (свой `.gitignore` внутри). Каждый прогон — **свой каталог** `.vt/runs/<id>/` (`.vt/latest` → последний): кадры `shots/`, `manifest.json`, `network.jsonl`, `console.jsonl`, `steps.jsonl`, при сбое `error.png` и `error.dom.txt`. Там же `spec.json` — задание, как его увидел движок (для разбора странностей). Хранятся последние 200 прогонов (`VT_KEEP_RUNS`, 0 — не чистить), остальное — `vt gc`. Вывод печатает **абсолютные пути** — открывай их через `Read`.
Первый раз: `vt doctor` (Chrome уже в образе, сам образ соберётся при первом запуске).

## Что поменялось (vt 0.2, ноябрь 2026)

- **Пути:** `.vt/flow/NN.png`, `.vt/shots/`, `.vt/grids/`, `.vt/current/`, `.vt/tmp/` больше **не пишутся**. Всё в `.vt/runs/<id>/` (кадры — `shots/`). Не ищи снимки в `.vt/flow` — бери пути из вывода (`file`, `artifacts[].file`, `shots[].file`, `run_dir`). `shot: {out: ../x.png}` и любой путь вне проекта — понятная ошибка до записи.
- **`--auth`** есть у всех команд съёмки (`shot grid snap check lint a11y flow guide`). Файл сессии **не перезаписывается** без `--save-auth` (раньше `flow --auth` перезаписывал после любого успешного прогона). Профили входа и авто-повторный вход — в `vt.yaml`.
- **Коды выхода** одинаковы у всех команд (см. ниже); `shot/grid/snap` теперь дают `3` при 401/500 документа и протухшем входе, а не `0`. Результат всегда в stdout, даже при сбое.
- **Диагностика:** `failed_requests` больше не включает отменённые запросы (они в `aborted_requests`); адреса — в `http_error_list`/`failed_list` и `diagnostics`.
- **Готовность:** по умолчанию vt ждёт, пока исчезнут видимые `[aria-busy="true"]`, `document.fonts.ready` и два кадра; анимации на снимке отключены (`--motion` — вернуть).
- **Ресурсы:** не больше `VT_SLOTS` (2) браузеров на всю машину, лишние вызовы ждут; лимиты памяти/CPU, тайм-аут задания 180 с.
- Неизвестный ключ сценария — предупреждение (`warnings: unknown_key…`), `--strict` — ошибка. Неизвестный **шаг** — ошибка до запуска с подсказкой.

## Выбор инструмента

- «Снять, как выглядит» / «инструкция со скринами» / «пройти сценарий» → `vt shot` (одна страница), `vt flow` / `vt guide` (несколько шагов). Не пиши свой Playwright-скрипт и не запускай Playwright мимо vt.
- «Что не так с вёрсткой» → `vt lint URL --selector main` для области изменений или `vt lint URL` для всей страницы (переполнение, обрезка, перекрытия, контраст, одинаковые имена); «доступность» → `vt a11y URL`.
- «Почему пусто/не грузится» → смотри `warnings`, `diagnostics.http_errors`, `network.jsonl`.
- MCP chrome-devtools — только для живой отладки по шагам и трейсов производительности. Включай MCP в клиенте по необходимости; для CLI он не нужен. `vt mcp` сохраняет вкладки и трейс до закрытия сессии, возвращает скриншоты до 1280×1600. Для точных пикселей — `vt mcp --full-size-screenshots`, для эмуляции и полного набора инструментов — `vt mcp --profile full`. Не включай `VT_MCP_IDLE_SEC` для ручного трейса с длительными паузами: таймер закрывает соединение и браузер. TLS проверяется по умолчанию; `--accept-insecure-certs` — только для доверенного тестового стенда.

## Правило экономии: сначала дешёвое

Картинка ~300–1500 токенов, текст ~100–500. Останавливайся, как только ответ получен:
1. **`vt snap URL`** — a11y-дерево текстом (`--interactive`, `--selector`, `--dom` для селекторов).
2. **`vt lint URL`** — список нарушений вёрстки с селекторами (и кадр с рамками, если нужен).
3. **`vt shot URL --selector '#el'`** — картинка одного элемента.
4. **`vt grid URL…`** / **`vt shot URL --matrix`** — адаптив и темы; сетка — одна картинка, матрица — отдельные кадры.
5. **`vt shot URL --full --max-width 800`** — вся страница, сжатая.
6. **`vt check`** / **`vt diff-run A B`** — «что изменилось», а не «как выглядит». Не сравнивай две картинки глазами.

## Конфиг проекта `vt.yaml`

Ищется вверх от cwd (`vt.yaml` или `.vt/config.yaml`). Ядро vt ничего не знает о проекте — всё проектное здесь. Проверка: `vt validate vt.yaml`, схема: `vt schema config`.

```yaml
base_url: https://app.example.localhost      # vt shot /settings → base_url + /settings
auth:
  app:                                       # --auth app
    login: .vt/login.yaml                    # сценарий входа (путь от vt.yaml)
    env: [APP_EMAIL, APP_PASSWORD]           # без них авто-вход не пытается
    check: { url: /api/v1/auth/me, expect: 200 }   # жива ли сессия (проверка до работы, <1 с)
defaults:
  viewports: [320x700, 768x1024, 1440x900, 1920x1080]
  themes: [light, dark]
  theme: { storage: { key: 'app:theme' } }   # как приложение хранит тему: storage / attr {name} / class; values для маппинга
  ready: { not: '[aria-busy="true"]' }       # когда страница готова (или selector)
  fail_on: http,console                      # что считать ошибкой по умолчанию
lint:
  ignore:
    - { selector: '[data-decorative-dash]', rule: contrast }
    - { selector: '.sidebar.is-collapsed' }  # все правила для контейнера и потомков
naming: '{name}/{viewport}-{theme}.png'      # имена кадров матрицы
limits: { slots: 2, memory: 3g, job_timeout: 180s }
plugins: [.vt/plugins]                       # шаги-плагины
```

**Вход:** `vt login app` — войти по профилю и сохранить `.vt/auth/app.json`. Дальше `--auth app` у любой команды. Если сессия протухла (по `check`, по редиректу на `/login`), vt **сам входит заново** по профилю и повторяет задание (`warnings: auth_relogin…`); если профиля или переменных нет — `exit 3` и `auth_stale` за ~1 с. Демо-учётки ищи в проекте (AGENTS.md, CLAUDE.md, README, seed, `.env.example`), пароль — в переменную окружения.

**UI-gate перед коммитом:** если в проекте есть веб-интерфейс, добавь в его корневой `vt.yaml` адрес стенда и нужный профиль входа. Зафиксируй в `AGENTS.md` конкретные команды проекта: после unit-тестов запустить `vt flow .vt/ui-smoke.yaml --strict` (ключевое взаимодействие, например закрытие диалога через `Escape`) и `vt lint /изменённый-маршрут --selector main --no-shot` (при необходимости с `--auth app`). Устраняй нарушения в изменённой области; добавляй точечные исключения только для известного шума.

## Команды

| Задача | Команда |
|---|---|
| Скриншот | `vt shot URL [--full] [--selector S] [--max-width N] [--viewport 375x667] [--theme dark] [-o f.png\|f.jpg]` |
| Матрица за один вход | `vt shot URL --auth app --matrix` (из vt.yaml) или `--viewports 375x667,1440x900 --themes light,dark` → кадры в `runs/<id>/shots/` по `naming` |
| Сетка одной картинкой | `vt grid URL [URL…] [--viewports …] [--themes light,dark]` |
| Текстовый снимок | `vt snap URL [--interactive] [--selector S] [--dom]` |
| Вёрстка | `vt lint URL [--selector CSS] [--rules contrast,overlap] [--no-shot]` — exit 1 при нарушениях |
| Доступность | `vt a11y URL [--impact serious\|critical] [--tags wcag2aa]` (axe-core) |
| Эталон + сравнение | `vt check URL --name home [--baseline-dir test/baselines] [--update]` |
| Два прогона | `vt diff-run <id\|путь\|latest> <id>` — кадры по имени, новые запросы/ошибки консоли |
| Две картинки | `vt diff a.png b.png` |
| Сценарий | `vt flow steps.yaml [--auth app] [--var k=v] [--strict] [--allow-destructive]` |
| Руководство PDF/HTML | `vt guide steps.yaml -o ~/Downloads/guide.pdf` |
| Вход по профилю | `vt login app` |
| Проверка до запуска | `vt validate steps.yaml [--strict]`, `vt validate vt.yaml`, `vt validate .vt/latest/manifest.json` |
| Схемы | `vt schema manifest\|flow\|config\|steps`, `vt schema flow --ts` (TS-типы) |
| Тёплый браузер | `vt serve start\|stop\|status` (быстрее в 1.5–3 раза, проекты внутри `$HOME`; сам выходит после 30 мин простоя) |
| Обслуживание | `vt ps` (контейнеры, слоты, сироты), `vt gc [--keep 20] [--older 7d] [--images] [--dry-run]` |
| Lighthouse / k6 / Playwright CLI | `vt lh URL --min 90`, `vt k6 run x.js`, `vt pw test` |
| Готовые картинки | `vt img grid a.png b.png --cols 2`, `vt img crop f.png X Y W H`, `vt img resize f.png --max-width 800` |

**Общие флаги контекста** (у всех команд съёмки, умолчания — из `vt.yaml defaults`): `--auth P`, `--save-auth`, `--theme light|dark` (`--dark`), `--local-storage k=v`, `--init-script f.js`, `--header 'X: y'`, `--ready SEL`, `--ready-not SEL`, `--no-ready`, `--settle`, `--wait MS`, `--mock routes.yaml`, `--offline`, `--motion`, `--trace`, `--video [always]`, `--fail-on http,console,blank,overlay,lint,a11y`, `--run-name N`, `--json`. URL может быть относительным (`/settings`) при `base_url` в vt.yaml.

**Предупреждения** (`warnings`) читай всегда: `auth_stale`, `auth_relogin…`, `not_ready…` (лоадер не исчез), `blank_frame`/`blank_dom` (пустой кадр), `dev_error_overlay…` (Vite/webpack/Next показал ошибку — чини код, а не вёрстку), `inner_scroll_container` (прокручивается `main`; `--full` это учёл), `crop_target_missing`, `unknown_key…`, `soft_failures…`, `stopped_before_destructive…` (прогон остановлен перед destructive-шагом — проверки после него не выполнялись).

## Сценарии: `vt flow` / `vt guide`

YAML/JSON, открытый набор шагов. Ключи шага неизвестны vt → предупреждение; `--strict` → ошибка. Список шагов с аргументами: `vt schema steps`.

```yaml
title: Заказ
vars: { pages: [/orders, /settings] }
steps:
  - include: { file: .vt/login-steps.yaml, with: { role: admin } }   # общий фрагмент
  - wait_http: /api/health
  - goto: /orders
  - expect_text: Заказы                       # видимый текст ИЛИ значение поля
  - eval: { script: "document.querySelectorAll('tr').length", as: rows }
  - each: { in: '{{pages}}', as: p, steps: [{ goto: '{{p}}' }, { shot: { out: '{{p}}.png' } }] }
  - route: { url: '**/api/orders', status: 500, json: { error: x } }   # мок: состояние ошибки
  - goto: /orders
  - shot: { out: orders-error.png, full: true }
  - matrix: { viewports: [375x667, 1440x900], themes: [light, dark], steps: [{ goto: /orders }, { shot: { out: orders.png } }] }
  - upload: { selector: 'input[type=file]', files: [fixtures/a.pdf] }
  - expect_request: { method: POST, path: /api/upload, status: 200 }
  - click: { selector: 'text=Удалить' }
    destructive: true                         # без --allow-destructive прогон остановится перед шагом
  - expect_no_console_errors: {}
    soft: true                                # сбой → soft_failures, сценарий идёт дальше
```

Шаги: навигация и ввод — `goto fill type press select check uncheck hover click dblclick upload scroll_into_view`; ожидания — `wait wait_for wait_http wait_for_stable`; проверки — `expect_text expect_visible expect_hidden expect_value expect_focused expect_url expect_request expect_no_console_errors expect_no_http_errors`; контекст — `set_storage set_viewport set_theme route unroute offline save_auth`; съёмка — `shot snap lint a11y`; структура — `include each repeat matrix`; аварийный выход — `eval` (JS в странице, `as:` → `{{имя}}`) и `script` (JS с `page`, `ctx`). Мета-ключи шага: `soft`, `on_error: continue`, `timeout`, `name`, `note`, `destructive`. На верхнем уровне: `base_url vars viewport timeout job_timeout on_error allow_stale routes`.
**Переменные:** `{{name}}` — из `vars`, `--var`, `each`/`repeat`, `eval as`; `${ENV}` — секреты из окружения (не попадают в YAML, argv, вывод; не заданная — ошибка до запуска).
**Плагины шагов:** `.vt/plugins/<шаг>.js` → `module.exports = async ({page, ctx, args, vars, warn}) => значение` — становится шагом `<шаг>:`.
**Локаторы:** `click` и `wait_for` по селектору требуют одного совпадения. Если одинаковые элементы ожидаемы, используй `{ selector: 'text=С НДС 22 %', nth: 0 }` — индекс с нуля. Обычный `text=…` ищет подстроку без учёта регистра и нормализует пробелы, включая NBSP и узкий NBSP. Регулярные выражения `text=/…/` сохраняют свои правила — при необходимости используй `\s+`.

**Проверка области:** `vt lint URL --selector main` или шаг `lint: { selector: main, fail: true }` проверяют контейнер и потомков. Правило всего документа `page-h-scroll` при этом не применяется; перекрытие элемента внутри области внешним оверлеем по-прежнему обнаруживается. `lint.ignore` в `vt.yaml` действует и для шагов сценария, `rule` можно опустить для исключения по всем правилам.

**Внутренний скролл:** `vt snap --json` и снимки в `vt flow` возвращают `scrollable` с размерами и позицией прокрутки обнаруженных контейнеров; виртуализированный список может содержать в DOM только текущий срез.

**При сбое:** `failed.step/kind/message`, `failed.screenshot` (`error.png`), `failed.dom` (`error.dom.txt`), `failed.visible_on_page` (сначала открытый диалог и `main`, затем остальная страница). `click` и `wait_for` сообщают о неоднозначности (`matched N elements`), а при блокировке сохраняют последнюю причину из журнала Playwright. `click` без элемента в DOM отказывает за 5 с или раньше, если у шага короче таймаут. `steps[]` — время, URL после шага, новые HTTP-ошибки и ошибки консоли каждого шага. `--trace` → `trace.zip` (открыть на trace.playwright.dev), `--video` → видео только при сбое.

## Коды выхода и вывод

`0` ок · `1` проверка не прошла (`check`, шаг сценария, `lint`, `a11y`, `--fail-on`, `diff-run` нашёл отличия) · `2` ошибка использования (аргументы, сценарий, переменные, `--strict`) · `3` страница/сеть (документ ≥400, сбой goto после повторов, протухший вход) · `4` инфраструктура (docker, chrome, тайм-аут задания, память) · `5` не дождался слота.
`--json` — одна строка манифеста `"schema":"vt/1"` (`ok`, `exit`, `warnings`, `artifacts`, `page.http_status`, `diagnostics`, `steps`, `failed`, `run_dir`); та же структура — в `runs/<id>/manifest.json`. Схема: `vt schema manifest`.

## Ресурсы и параллельность

Не больше `VT_SLOTS` (по умолчанию 2) браузерных контейнеров на всю машину — лишний вызов ждёт слот (`exit 5` после `VT_SLOT_TIMEOUT`). Контейнер: `--memory 3g --cpus 4` (`VT_MEMORY`, `VT_CPUS`, `limits` в vt.yaml), тайм-аут задания 180 с (`VT_JOB_TIMEOUT`, `job_timeout:`). Ctrl-C, SIGTERM, SIGKILL клиента контейнеров не оставляют. **Не запускай `vt` пачкой фоновых процессов** — для серии кадров бери матрицу (`--matrix`, шаг `matrix`) или `vt serve start` и вызывай по одному.

## Подводные камни

- Только `chrome-headless-shell`: рендер может чуть отличаться от обычного Chrome. Шрифты в образе: DejaVu, Liberation, WenQuanYi Zen Hei (CJK), Noto Color Emoji.
- После обновления vt старый `vt serve` останавливается сам — запусти `vt serve start` заново.
- Playwright-конфиг: расширяй `require('/usr/local/lib/vt/playwright.default.cjs')`.
- Уборка: `vt gc`; сироты и слоты: `vt ps`; ошибки запуска: `vt doctor`.
