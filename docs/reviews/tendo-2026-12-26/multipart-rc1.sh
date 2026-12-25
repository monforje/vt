#!/usr/bin/env bash
# Проверка содержимого multipart-файла в трёх режимах vt, без внешнего сервиса.
set -euo pipefail
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
vt=$repo/bin/vt
base=${VT_REVIEW_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/codex/scratchpad/${CODEX_THREAD_ID:-vt-review}}
mkdir -p "$base"
work=$(mktemp -d "$base/multipart-XXXXXXXX")
cd "$work"
echo "Артефакты  $work"
cat >server.cjs <<'JS'
const fs = require('node:fs')
const payload = Buffer.from([80,75,3,4,0,255,1,2,3,4,128,129,131,140,239,191,189,70,75,82,43,13,10])
fs.writeFileSync('sample.bin', payload)
require('node:http').createServer(async (req, res) => {
  res.setHeader('Content-Type', 'text/html; charset=utf-8')
  if (req.method === 'POST') {
    let verdict = 'INVALID'
    let received = -1
    try {
      const data = await new Response(req, { headers: req.headers }).formData()
      const file = data.get('file')
      const bytes = Buffer.from(await file.arrayBuffer())
      received = bytes.length
      verdict = bytes.equals(payload) && file.name === 'sample.bin' ? 'MATCH' : 'MISMATCH'
    } catch { /* INVALID для некорректного multipart */ }
    console.log(req.url, verdict, received, payload.length)
    res.end('<output>' + verdict + '</output>')
    return
  }
  res.end('<form method="post" enctype="multipart/form-data"><input type="file" name="file"><button>Send</button></form>')
}).listen(8000, '0.0.0.0')
JS
cat >plain.yaml <<'YAML'
steps:
  - goto: /{{mode}}
  - upload: {selector: 'input', file: sample.bin}
  - click: button
  - expect_text: {selector: output, exact: true, text: MATCH, timeout: 2000}
YAML
sed '/click: button/a\    destructive: true' plain.yaml >marked.yaml
server=$(docker run -d --rm --user "$(id -u):$(id -g)" -p 127.0.0.1::8000 -v "$work:/probe" -w /probe node:24-slim node server.cjs)
started=0
session=upload-${work##*-}
# shellcheck disable=SC2317 # вызывается через trap EXIT
cleanup() {
  "$vt" session stop "$session" >/dev/null 2>&1 || true
  if ((started)); then "$vt" serve stop >/dev/null || true; fi
  docker stop -t 1 "$server" >/dev/null || true
}
trap cleanup EXIT
url="http://$(docker port "$server" 8000/tcp)"
curl --noproxy '*' -fsS --retry 5 --retry-connrefused "$url/" >/dev/null
if ! "$vt" serve status >/dev/null; then
  "$vt" serve start >/dev/null
  started=1
fi
"$vt" session start "$session" >session-start.json
failed=0
for mode in plain marked session; do
  args=(plain.yaml)
  case "$mode" in
  marked) args=(marked.yaml --allow-destructive) ;;
  session) args=(plain.yaml --session "$session") ;;
  esac
  code=0
  "$vt" flow "${args[@]}" --base-url "$url/" --var "mode=$mode" --strict --agent >"$mode.json" || code=$?
  if ((code != 0)) || ! jq -e '.ok and (.stopped == null) and (.operations | length == 1) and .operations[0].status == 200' "$mode.json" >/dev/null; then
    failed=1
  fi
  jq -c '{ok, progress, operations, error, message: .failed.message}' "$mode.json"
done
docker logs "$server" | tee received.txt
for mode in plain marked session; do
  [[ $(grep -c "^/$mode " received.txt) == 1 ]] && grep -qx "/$mode MATCH 23 23" received.txt || failed=1
done
exit "$failed"
