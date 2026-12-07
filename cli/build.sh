#!/usr/bin/env bash
# build.sh [OUT]   — собрать статический musl-бинарник в Docker (rust:alpine) и положить в OUT
# build.sh --test  — прогнать cargo test в Docker
# Язык на хосте не нужен. Кэш cargo: ~/.cache/vibe-harness/cargo
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/vibe-harness/cargo"
mkdir -p "$CACHE/home" "$CACHE/target"

cargo() {
  docker run --rm --user "$(id -u):$(id -g)" \
    -e CARGO_HOME=/cache/home -e CARGO_TARGET_DIR=/cache/target -e HOME=/tmp \
    -v "$CACHE":/cache -v "$HERE/..":/repo -w /repo/cli \
    rust:alpine cargo "$@"
}

if [ "${1:-}" = "--test" ]; then
  cargo test --release
else
  out="${1:?usage: build.sh OUT | --test}"
  cargo build --release >&2
  mkdir -p "$(dirname "$out")"
  install -m 755 "$CACHE/target/release/vt" "$out"
fi
