#!/usr/bin/env bash
# Запускает chrome-devtools MCP ровно той командой, что записана в .mcp.json, и проходит по stdio:
# initialize → list_pages → navigate_page → take_snapshot → take_screenshot (картинка инлайн).
set -euo pipefail
cd "$(dirname "$0")/.."
U="${BASE_URL:-http://localhost:8787}"
cmd=$(jq -r '.mcpServers["chrome-devtools"] | [.command] + .args | map(@sh) | join(" ")' .mcp.json | sed "s#\${HOME}#$HOME#g; s#\${CLAUDE_PLUGIN_ROOT}#$PWD#g")
call() { jq -nc --argjson id "$1" --arg n "$2" --argjson a "$3" '{jsonrpc:"2.0",id:$id,method:"tools/call",params:{name:$n,arguments:$a}}'; }
out=$( {
  jq -nc '{jsonrpc:"2.0",id:1,method:"initialize",params:{protocolVersion:"2024-11-05",capabilities:{},clientInfo:{name:"smoke",version:"1"}}}'
  sleep 2; jq -nc '{jsonrpc:"2.0",method:"notifications/initialized"}'
  sleep 1; call 2 list_pages '{}'
  sleep 2; call 3 navigate_page "{\"pageId\":1,\"type\":\"url\",\"url\":\"$U\"}"
  sleep 4; call 4 take_snapshot '{"pageId":1}'
  sleep 3; call 5 take_screenshot '{"pageId":1}'
  sleep 5
} | timeout 90 bash -c "$cmd" 2>/dev/null || true )
grep -q 'Vibe Harness Test Site' <<<"$out" && echo "  ✓ devtools-mcp: snapshot содержит заголовок" || { echo "  ✗ нет snapshot"; echo "$out" | head -c 600; exit 1; }
echo "$out" | jq -e 'select(.id==5) | .result.content[] | select(.type=="image") | .data | length > 1000' >/dev/null && echo "  ✓ devtools-mcp: скриншот пришёл инлайн" || { echo "  ✗ нет картинки"; exit 1; }
