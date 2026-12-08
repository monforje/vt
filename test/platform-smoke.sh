#!/usr/bin/env bash
# Локальная проверка нативного CLI на macOS (также работает на Linux).
set -euo pipefail

vt=$(command -v "${1:-vt}") || { echo 'Укажите путь к нативному бинарнику vt.' >&2; exit 1; }
vt="$(cd "$(dirname "$vt")" && pwd -P)/$(basename "$vt")"
docker info --format '{{.OSType}}' | grep -x linux >/dev/null

root=$(mktemp -d "$HOME/vt smoke.XXXXXXXX")
project="$root/project with spaces"
mkdir "$project"
id=$(basename "$root" | tr '[:upper:]' '[:lower:]' | cut -d. -f2)
site="vt-platform-smoke-$id"
export DOCKER_CONFIG="${DOCKER_CONFIG:-$HOME/.docker}"
export HOME="$root" VT_REPO="vt-platform-smoke/$id" VT_NO_CONFIG=1 VT_PORT=19333
unset VT_CHROME_DIR VT_NO_SERVE
started=0
cleanup() {
  "$vt" serve stop >/dev/null 2>&1 || true
  if [[ $started == 1 ]]; then docker rm -f "$site" >/dev/null 2>&1 || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
cd "$project"
printf 'Артефакты: %s\n' "$project"

docker run -d --name "$site" -p '127.0.0.1::80' nginx:alpine >/dev/null
started=1
addr=$(docker port "$site" 80/tcp)
url="http://localhost:${addr##*:}/"
curl --noproxy '*' -fsS --retry 15 --retry-connrefused --max-time 2 "$url" >/dev/null

"$vt" chrome install
"$vt" doctor --json | tee doctor.json
grep -q '"ok":true' doctor.json
VT_NO_SERVE=1 "$vt" shot "$url" --run-name cold --json | tee cold.json
grep -q '"mode":"cold"' cold.json
test -s .vt/runs/cold/shots/01-shot.png
"$vt" serve start
"$vt" serve status
"$vt" shot "$url" --run-name warm --json | tee warm.json
grep -q '"mode":"serve"' warm.json
test -s .vt/runs/warm/shots/01-shot.png
"$vt" diff-run cold latest --json | tee diff.json
grep -q '"frames_compared":1[,}]' diff.json
printf 'PASS: %s\n' "$project"
