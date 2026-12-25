# Снимки, вёрстка и справочник команд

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

**Проверка области:** `vt lint URL --selector main` или шаг `lint: { selector: main, fail: true }` проверяют контейнер и потомков. Правило всего документа `page-h-scroll` при этом не применяется; перекрытие элемента внутри области внешним оверлеем по-прежнему обнаруживается. `lint.ignore` в `vt.yaml` действует и для шагов сценария, `rule` можно опустить для исключения по всем правилам.

**Внутренний скролл:** `vt snap --json` и снимки в `vt flow` возвращают `scrollable` с размерами и позицией прокрутки обнаруженных контейнеров; виртуализированный список может содержать в DOM только текущий срез.
