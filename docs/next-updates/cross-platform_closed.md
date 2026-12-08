# Кроссплатформенность `vt`: macOS, Windows и ARM64

CLI собирается для Linux x86_64 и ARM64 (`musl`), macOS Intel и Apple Silicon, Windows x64 (`MSVC`). Архивы собираются на нативных раннерах CI; `.deb` остаётся для Linux amd64. Для macOS, Windows и Linux ARM64 проверка браузерного рантайма на реальных хостах нужна отдельно.

Контейнер во всех случаях остаётся `linux/amd64`: Chrome for Testing не поставляет `chrome-headless-shell` для Linux ARM64. На Apple Silicon включите эмуляцию amd64 в Docker Desktop (Rosetta при наличии), на Linux ARM64 настройте QEMU/binfmt. Проверка: `docker run --rm --platform linux/amd64 alpine uname -m` должна вывести `x86_64`.

- На Linux `vt` использует `--network host`; на macOS/Windows — bridge-сеть Docker Desktop и её встроенное имя `host.docker.internal`. Прямые HTTP(S) URL съёмки, включая URL в `goto` и `wait_http`, и `BASE_URL` в `vt pw` / `vt k6` автоматически перенаправляются с loopback-адресов хоста. В MCP, в жёстко заданных адресах внутри тестовых скриптов, редиректах и запросах самого приложения указывайте `host.docker.internal` явно. Для виртуальных хостов и HTTPS смена имени может потребовать настройки приложения и сертификата.
- `vt serve` доступен для проектов в домашнем каталоге. Клиент выполняется через `docker exec`, поэтому публиковать порт не надо. Разрешите Docker Desktop доступ к каталогам проекта и кэша Chrome.
- На Windows `.vt/latest` — текстовый указатель. `vt diff-run A latest` работает как на Unix; для доступа к файлам используйте `run_dir` из вывода команды. `vt chrome use <dir>` сохраняет путь без создания симлинка, а `vt chrome install` возвращает стандартный каталог. В обоих случаях каталог должен содержать **Linux amd64**-версию Chrome, не браузер хоста.

## Где взять сборки

Тег `v*` запускает workflow **Release** и публикует все пять платформенных архивов, `.deb` и `SHA256SUMS` в **GitHub Releases**. Ручной запуск того же workflow для ветки не создаёт публичный релиз: полный набор можно скачать из **Artifacts → vt-release-bundle** на странице запуска. Отдельные артефакты по платформам тоже доступны.

## Smoke-тест Docker Desktop

1. Запустите Docker Desktop на нужной ОС в режиме **Linux containers**. Docker Desktop Host Networking включать не нужно.
2. Возьмите **бинарник той же ревизии, что и скрипты**. Если релиза ещё нет, после появления изменений на GitHub запустите **Actions → Release → Run workflow** для нужной ветки и скачайте `vt-release-bundle` или отдельный артефакт из завершившегося запуска. Для macOS выберите `aarch64-apple-darwin` (Apple Silicon) или `x86_64-apple-darwin` (Intel), для Windows — `x86_64-pc-windows-msvc`. Распакуйте вложенный `.tar.gz` или `.zip`.
3. Из корня клона запустите команду для своей ОС:

   **macOS (Terminal):**

   ```bash
   bash test/platform-smoke.sh /путь/к/vt
   ```

   **Windows (PowerShell):**

   ```powershell
   powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\test\platform-smoke.ps1 -VtPath C:\путь\к\vt.exe
   ```

Скрипт поднимает nginx на свободном порту `127.0.0.1`, проверяет установку Chrome, `doctor`, холодную и тёплую съёмку и `diff-run cold latest`. Windows-скрипт также проверяет `vt chrome use` без симлинка. При успехе он печатает `PASS`, при сбое выходит с ненулевым кодом. Стенд и `vt serve` останавливаются после проверки; артефакты и тестовый кэш остаются в выведенном каталоге `vt smoke.*` внутри домашней папки. При сбое сохраните вывод терминала и `.vt/runs/*/manifest.json` из каталога проекта.
