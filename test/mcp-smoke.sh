#!/usr/bin/env bash
# Проверка штатной команды .mcp.json через stdio; следующий запрос ждёт ответа, не sleep.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
url=${BASE_URL:-http://localhost:8787}
mapfile -t cmd < <(jq -r '.mcpServers["chrome-devtools"] | .command, .args[]' .mcp.json)
mkdir -p .vt
dir=$(mktemp -d "$PWD/.vt/mcp-smoke.XXXXXX")
pid="" wr="" rd="" reply="" id=0 container=""
cleanup() {
  local rc=$?
  trap - EXIT
  if (( rc != 0 )); then
    [[ ! -f $dir/stderr ]] || cat "$dir/stderr" >&2
    printf 'MCP smoke failed (request %s): %.800s\n' "$id" "$reply" >&2
  fi
  [[ -z $container ]] || docker kill "$container" >/dev/null 2>&1 || :
  if [[ -n $pid ]] && kill -0 "$pid" 2>/dev/null; then kill -TERM "$pid" 2>/dev/null || :; fi
  rm -f "$dir/stderr" "$dir/screenshot.png"
  rmdir "$dir"
  exit "$rc"
}
trap cleanup EXIT

rpc() {
  local method=$1 params=${2:-'{}'} line deadline=$((SECONDS + 15))
  id=$((id + 1))
  reply=
  jq -nc --argjson id "$id" --arg method "$method" --argjson params "$params" \
    '{jsonrpc:"2.0",$id,$method,$params}' >&"$wr"
  while (( SECONDS < deadline )) && IFS= read -r -t "$((deadline - SECONDS))" -u "$rd" line; do
    if jq -e --argjson id "$id" '.id == $id' <<<"$line" >/dev/null; then
      reply=$line
      jq -e '(.error | not) and (.result.isError != true)' <<<"$reply" >/dev/null
      return
    fi
  done
  printf 'No MCP response: %s (id=%s)\n' "$method" "$id" >&2
  return 1
}
call() {
  rpc tools/call "$(jq -nc --arg name "$1" --argjson arguments "$2" '{$name,$arguments}')"
}
start() {
  local idle=$1
  shift
  coproc VT_MCP { export VT_MCP_IDLE_SEC=$idle VT_MCP_PENDING_SEC=5; exec "${cmd[@]}" "$@" 2>"$dir/stderr"; }
  pid=$VT_MCP_PID wr=${VT_MCP[1]} rd=${VT_MCP[0]} container=
  rpc initialize '{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"vt-smoke","version":"1"}}'
  jq -e '.result.serverInfo.name' <<<"$reply" >/dev/null
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}' >&"$wr"
  container=$(docker ps -q --filter "label=vt.owner=$pid" --filter label=vt.role=mcp)
  [[ -n $container ]]
}
finish() {
  local expected=$1 status=0 deadline=$((SECONDS + 12))
  while kill -0 "$pid" 2>/dev/null && (( SECONDS < deadline )); do sleep 0.05; done
  if kill -0 "$pid" 2>/dev/null; then
    echo "MCP process $pid did not exit" >&2
    return 1
  fi
  wait "$pid" || status=$?
  pid=
  [[ $status == "$expected" ]]
  [[ -z $(docker ps -q --filter "id=$container") ]]
  container=
}

start 0
rpc tools/list
jq -e '[.result.tools[].name] | contains(["navigate_page", "click", "list_console_messages", "list_network_requests", "performance_start_trace", "performance_stop_trace"]) and (index("emulate") == null)' <<<"$reply" >/dev/null
debug_count=$(jq '.result.tools | length' <<<"$reply")
debug_bytes=${#reply}
config=$(docker inspect --format '{{json .Config}}' "$container")
jq -e '(.Cmd | index("--acceptInsecureCerts") == null) and (.Env | index("CHROME_DEVTOOLS_MCP_NO_UPDATE_CHECKS=1") != null)' <<<"$config" >/dev/null
call new_page "$(jq -nc --arg url "$url" '{$url}')"
page=$(jq -er '.result.content[].text | capture("(?m)^(?<id>[0-9]+): .*\\[selected\\]$").id | tonumber' <<<"$reply")
call take_snapshot "{\"pageId\":$page}"
jq -e 'any(.result.content[]; .type == "text" and (.text | contains("Vibe Harness Test Site")))' <<<"$reply" >/dev/null
call evaluate_script "$(jq -nc --argjson pageId "$page" --arg function '() => { document.body.style.minHeight = "2400px"; }' '{$pageId,$function}')"
call take_screenshot "{\"pageId\":$page,\"fullPage\":true}"
jq -er '.result.content[] | select(.type=="image" and .mimeType=="image/png") | .data' <<<"$reply" | base64 -d > "$dir/screenshot.png"
read -r w0 w1 w2 w3 h0 h1 h2 h3 < <(od -An -t u1 -j 16 -N 8 "$dir/screenshot.png")
width=$((w0 * 16777216 + w1 * 65536 + w2 * 256 + w3)); height=$((h0 * 16777216 + h1 * 65536 + h2 * 256 + h3))
(( width > 0 && width <= 1280 && height == 1600 ))
exec {wr}>&-
finish 0
echo "  ✓ debug: snapshot, inline PNG ${width}×${height}, strict TLS, EOF cleanup"

start 0 --profile full --accept-insecure-certs
rpc tools/list
full_count=$(jq '.result.tools | length' <<<"$reply")
full_bytes=${#reply}
(( full_count > debug_count && full_bytes > debug_bytes ))
docker inspect --format '{{json .Config.Cmd}}' "$container" | jq -e 'index("--acceptInsecureCerts") != null and index("--screenshotMaxWidth=1280") == null' >/dev/null
# Запускаем Chrome перед сигналом (SIGTERM получает только PID vt).
call list_pages '{}'
kill -TERM "$pid"
finish 130
printf '  ✓ full: %s tools / %s B → debug: %s tools / %s B; SIGTERM cleanup\n' "$full_count" "$full_bytes" "$debug_count" "$debug_bytes"

start 3 --full-size-screenshots
docker inspect --format '{{json .Config}}' "$container" | jq -e '(.Cmd | index("--screenshotMaxWidth=1280") == null) and (.Env | index("VT_MCP_PENDING_SEC=5") != null)' >/dev/null
call list_pages '{}'
# Оставляем stdin открытым: контейнер должен выйти по собственному таймеру.
finish 0
rg -q 'idle timeout; browser session closed' "$dir/stderr"
echo '  ✓ opt-in idle: session closed explicitly without replay'

start 0
call list_pages '{}'
jq -e '.result.content[0].text | contains("about:blank")' <<<"$reply" >/dev/null
(cd "$dir" && "${cmd[0]}" gc >/dev/null) # Не задеваем .vt/runs проекта.
[[ -n $(docker ps -q --filter "id=$container") ]]
kill -KILL "$pid"
wait "$pid" 2>/dev/null || :
pid=
(cd "$dir" && "${cmd[0]}" gc >/dev/null)
[[ -z $(docker ps -q --filter "id=$container") ]]
container=
echo '  ✓ vt gc skips live MCP and reaps the container after owner SIGKILL'
