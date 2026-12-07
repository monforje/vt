#!/usr/bin/env bash
# package-deb.sh BIN VERSION OUT_DEB — упаковать статический бинарник vt в .deb (amd64)
set -euo pipefail

BIN="${1:?usage: package-deb.sh BIN VERSION OUT_DEB}"
VERSION="${2:?usage: package-deb.sh BIN VERSION OUT_DEB}"
OUT="${3:?usage: package-deb.sh BIN VERSION OUT_DEB}"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$(dirname "$OUT")"
chmod 755 "$STAGE" "$STAGE/DEBIAN" "$STAGE/usr" "$STAGE/usr/bin"
install -m 755 "$BIN" "$STAGE/usr/bin/vt"

SIZE_KB="$(du -sk "$STAGE/usr/bin/vt" | cut -f1)"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: vt
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: amd64
Installed-Size: ${SIZE_KB}
Recommends: docker.io | docker-ce | docker-ce-cli
Maintainer: dan
Description: Visual testing CLI for AI agents
 Capture, grid, snapshot, diff, Lighthouse, k6, and chrome-devtools-mcp
 orchestration via Docker.
EOF
chmod 644 "$STAGE/DEBIAN/control"

dpkg-deb --build --root-owner-group "$STAGE" "$OUT"
