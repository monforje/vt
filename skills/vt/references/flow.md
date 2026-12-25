## Сценарии: `vt flow` / `vt guide`

YAML/JSON, открытый набор шагов. Ключи шага неизвестны vt → предупреждение; `--strict` → ошибка. Список шагов с аргументами: `vt schema steps`.

```yaml
title: Заказ
vars: { pages: [orders, settings] }
steps:
  - include: { file: .vt/login-steps.yaml, with: { role: admin } }   # общий фрагмент
  - wait_http: /api/health
  - goto: /orders
  - expect_text: Заказы                       # видимый текст или значение видимого поля
  - eval: { script: "document.querySelectorAll('tr').length", as: rows }
  - each: { in: '{{pages}}', as: p, steps: [{ goto: '/{{p}}' }, { shot: { out: '{{p}}.png' } }] }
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
**Переменные:** `{{name}}` — из `vars`, `--var`, `each`/`repeat`, `eval as`; `${ENV}` — секреты из окружения (не заданная переменная вызывает ошибку до запуска).
**Плагины шагов:** `.vt/plugins/<шаг>.js` → `module.exports = async ({page, ctx, args, vars, warn}) => значение` — становится шагом `<шаг>:`.
Выбор роли описан в [профилях входа](auth.md). Для сценария с изменением данных заранее подготовь [живую сессию](troubleshooting.md). Проверяй `stopped`, `warnings` и `soft_failures` даже при нулевом коде.
