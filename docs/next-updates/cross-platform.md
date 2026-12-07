# Кроссплатформенность `vt`: macOS (Darwin), Windows и ARM64

Сейчас `vt` поддерживает только **Linux `x86_64`** (статический `musl`-бинарник работает на Debian, NixOS, Ubuntu, Arch и других дистрибутивах). Ниже — конкретный список доработок, которые нужны для поддержки **macOS (Darwin)**, **Windows** и **ARM64 (`aarch64`)**.

---

## 1. Убрать жёсткие Linux-зависимости из Rust-CLI

### 1.1. `uid`/`gid` и `/proc/self` (`cli/src/docker.rs`)
Сейчас `Spec::docker_args()` (`cli/src/docker.rs:230,242`) и `serve_start()` (`cli/src/docker.rs:325,336`) читают `std::fs::metadata("/proc/self")` и используют `std::os::unix::fs::MetadataExt` (`meta.uid()`, `meta.gid()`), чтобы пробросить `--user <uid>:<gid>` в Docker.
- **Проблема на macOS**: `/proc` отсутствует, `metadata("/proc/self")` падает в рантайме. Кроме того, Docker Desktop / OrbStack / Colima на macOS сами мапят права при монтировании.
- **Проблема на Windows**: `std::os::unix::fs::MetadataExt` не компилируется.
- **Что сделать**:
  - На Linux: получать `uid`/`gid` через `libc::getuid()` / `libc::getgid()` (или оставить `metadata("/proc/self")` под `#[cfg(target_os = "linux")]`).
  - На macOS и Windows: не передавать `--user` в `docker run` (либо сделать это только под `#[cfg(target_os = "linux")]`), так как Docker Desktop сам корректно мапит владельца файлов в bind-mount'ах.

### 1.2. Проверка живых процессов и PID-namespace (`cli/src/docker.rs`, `cli/src/ops.rs`)
- `pidns()` (`cli/src/docker.rs:135`) читает `/proc/self/ns/pid`.
- `orphans()` (`cli/src/docker.rs:146`) проверяет `/proc/{p}`.
- `ops::ps()` (`cli/src/ops.rs:25`) проверяет `/proc/{pid}`.
- **Что сделать**:
  - Вынести проверку существования процесса и `pidns` в платформенный модуль:
    - На Linux — оставить `/proc`.
    - На macOS — проверять PID через `kill(pid, 0)` (или `ps -p <pid>`); `pidns` не нужен (вернуть константу, например `"darwin"`).
    - На Windows — проверять PID через WinAPI (`OpenProcess` / `tasklist`) или `sysinfo`, `pidns` вернуть `"windows"`.

### 1.3. Симлинки (`cli/src/main.rs`, `cli/src/run.rs`)
- `cli/src/main.rs:274` (`vt chrome use`): `std::os::unix::fs::symlink(&target, &home)?`
- `cli/src/run.rs:52` (`latest` ссылка на прогон): `std::os::unix::fs::symlink(format!("runs/{id}"), &tmp)`
- **Проблема на Windows**: `std::os::unix::fs::symlink` не компилируется; на Windows симлинки требуют Developer Mode или прав администратора.
- **Что сделать**:
  - Для `latest` в `run.rs`: под `#[cfg(windows)]` использовать `std::os::windows::fs::symlink_dir` с fallback на запись текстового указателя или копирование, либо убрать/упростить под Windows.
  - Для `vt chrome use`: на Windows сохранять путь в конфиг/файл-указатель вместо симлинка (или использовать `symlink_dir` с fallback).

### 1.4. Домашний каталог и пути (`cli/src/docker.rs`)
- `home()` (`cli/src/docker.rs:35-37`) читает только `HOME` (иначе `/tmp`). На Windows обычно задан `USERPROFILE`, а не `HOME`, и `/tmp` не существует.
- Пути монтирования в Docker на Windows (`C:\Users\...:/work`): Docker Desktop на Windows принимает либо Windows-пути, либо `/c/Users/...`, но конкатенация через `format!("{}:/work", ...)` может конфликтовать с двоеточием диска `C:`, если не экранировать или не тестировать с Docker Desktop.
- **Что сделать**:
  - Использовать крейт `directories` (или проверять `HOME`, затем `USERPROFILE`, затем `std::env::temp_dir()`).
  - Проверить передачу Windows-путей в `-v` для Docker Desktop (и формат `serve_root()` в `vt serve`).

---

## 2. Сеть Docker (`--network host` vs `host.docker.internal`)

- Сейчас в `Spec::docker_args()` (`cli/src/docker.rs:240`), `serve_start()` (`cli/src/docker.rs:332`) и `.mcp.json` зашит `--network host`.
- **Проблема на macOS и Windows**: Docker работает внутри Linux VM. `--network host` в Docker Desktop не даёт контейнеру доступ к `localhost` хоста (включая `BASE_URL=http://localhost:8787`), если явно не включён host networking в настройках Docker Desktop (и даже там есть ограничения).
- **Что сделать**:
  - На macOS/Windows: добавить `--add-host=host.docker.internal:host-gateway` (или не использовать `--network host`, а переписывать `localhost` / `127.0.0.1` в `BASE_URL` на `host.docker.internal` при передаче в контейнер, либо документировать включение Host Networking в Docker Desktop).
  - Для `vt serve`: сейчас клиент внутри того же контейнера или `docker exec` общается по `127.0.0.1:VT_PORT`, но если общаться с хоста — без `--network host` нужно пробрасывать порт `-p 127.0.0.1:<port>:<port>`.

---

## 3. Архитектура контейнера и `chrome-headless-shell` (`arm64` / Apple Silicon)

Сейчас образ и загрузка Chrome рассчитаны только на `linux/amd64`:
1. **`cli/src/main.rs:249` (`CHROME_INSTALL`)**: жёстко скачивает `linux64/chrome-headless-shell-linux64.zip`.
   - Google Chrome for Testing **не публикует** сборки `chrome-headless-shell` для `linux-arm64` — есть только `linux64` (и `mac-arm64`/`mac-x64`/`win64`, но внутри Linux-контейнера нужен именно Linux-бинарник!).
2. **`cli/docker/Dockerfile:39-40`**: симлинк создаётся в `chrome-headless-shell-linux64`.
3. **`cli/docker/Dockerfile:45-46`**: скачивается `k6-v${K6_VERSION}-linux-amd64.tar.gz`.

**Варианты решения для Apple Silicon (`darwin/arm64`) и Linux `aarch64`:**
- **Вариант А (простой)**: на `aarch64`-хостах запускать `docker build` и `docker run` с `--platform linux/amd64` (на macOS через Rosetta 2, на Linux через `qemu-user-static`). Тогда `chrome-headless-shell-linux64` и `k6-linux-amd64` работают без изменений, ценой небольшого замедления под эмуляцией.
- **Вариант Б (нативный `arm64`)**:
  - `k6` скачивать в зависимости от `TARGETARCH` (`amd64` / `arm64`).
  - Для браузера на `arm64` внутри Linux-контейнера использовать `playwright install chromium-headless-shell` (у Playwright есть `arm64`-сборки) или пакет Chromium из Debian/Ubuntu `arm64` вместо Chrome for Testing `linux64`.

---

## 4. Сборка и релизы под новые платформы (CI)

После выполнения пунктов 1–3 в `.github/workflows/release.yml` добавить таргеты:
- `aarch64-unknown-linux-musl` (Linux ARM64)
- `x86_64-apple-darwin` (macOS Intel)
- `aarch64-apple-darwin` (macOS Apple Silicon)
- `x86_64-pc-windows-msvc` (Windows x64)

И прогнать smoke-тесты с Docker Desktop на macOS и Windows (включая `vt doctor`, `vt chrome install`, `vt shot` на локальном сервере и `vt serve`).
