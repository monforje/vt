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

Запусти `vt login app`, затем `vt snap /settings --auth app`. Состояние хранится в `.vt/auth/app.json`. Для явной перезаписи в конце успешного прогона укажи `--save-auth`. Проверка профиля до первого шага позволяет обновить протухший вход. Если страница отправила на логин в ходе сценария, уже выполненные шаги не повторяются.

У каждого участника своя вкладка, cookie, localStorage и sessionStorage. Пустой объект создаёт чистый контекст. Профили из `actors` используются вместо общего `--auth`.

```yaml
actors:
  staff: {auth: employee}
  client: {auth: customer}
  guest: {}
steps:
  - actor: staff
  - goto: /orders
  - actor: client
  - goto: /inbox
  - expect_text: Заказ
  - actor: guest
  - goto: /inbox
  - expect_text: Войти
  - actor: staff
  - expect_url: /orders
```
