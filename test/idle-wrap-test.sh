#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
docker run --rm --network none --user "$(id -u):$(id -g)" \
  -e PATH=/work/test/fake-mcp:/usr/local/bin:/usr/bin:/bin \
  -v "$PWD:/work:ro" -w /work node:24-slim node test/idle-wrap-test.cjs
