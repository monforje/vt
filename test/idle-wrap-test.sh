#!/usr/bin/env bash
# R7: idle-wrap учитывает ожидающие запросы по id. Потерянный ответ не держит chrome вечно (истекает по
# VT_MCP_PENDING_SEC), notifications/cancelled снимает запрос сразу. Без браузера: поддельный сервер test/fake-mcp.
set -uo pipefail
cd "$(dirname "$0")/.."
run() { # $1 — сценарий сообщений клиента (bash), вывод — stderr обёртки
  { eval "$1"; } | docker run --rm -i -e VT_MCP_IDLE_SEC=1 -e VT_MCP_PENDING_SEC="${2:-4}" -e PATH=/fake:/usr/local/bin:/usr/bin:/bin \
    -v "$PWD/test/fake-mcp:/fake:ro" -v "$PWD/mcp/idle-wrap.cjs:/w.cjs:ro" node:24-slim node /w.cjs 2>&1 >/dev/null
}
msg() { echo "{\"jsonrpc\":\"2.0\",\"id\":$1,\"method\":\"$2\"$3}"; }
fail=0
# 1) зависший запрос: пока он «жив», простой не наступает; после PENDING_SEC запись истекает и сервер гасится
out=$(run 'msg 1 initialize ""; msg 2 hang ""; sleep 13' 4)
if grep -q 'child-stop' <<<"$out"; then echo "  ✓ зависший запрос истёк — сервер остановлен по простою"; else echo "  ✗ сервер не остановлен: $out"; fail=1; fi
# 2) отменённый запрос снимается сразу (PENDING_SEC большой)
out=$(run 'msg 1 initialize ""; msg 2 hang ""; echo "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{\"requestId\":2}}"; sleep 9' 300)
grep -q 'child-stop' <<<"$out" && echo "  ✓ notifications/cancelled снимает ожидание" || { echo "  ✗ отмена не сработала: $out"; fail=1; }
# 3) без отмены и с большим PENDING_SEC зависший запрос держит сервер (не убиваем посреди работы)
out=$(run 'msg 1 initialize ""; msg 2 hang ""; sleep 9' 300)
grep -q 'child-stop' <<<"$out" && { echo "  ✗ сервер убит при ожидающем запросе"; fail=1; } || echo "  ✓ ожидающий запрос не даёт убить сервер"
exit $fail
