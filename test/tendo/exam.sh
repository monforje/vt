#!/usr/bin/env bash
# Запуск из корня репозитория. Каждый экзамен получает свой стенд, каталог и serve.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
vt=${VT:-$root/bin/vt}
scratch=${VT_REVIEW_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/codex/scratchpad/${CODEX_THREAD_ID:-vt-review}}
mkdir -p "$scratch"
work=$(mktemp -d "$scratch/exam-XXXXXXXX")
echo "Результаты  $work"
export TMPDIR="$work" VT_REPO VT_PORT=$((20000 + RANDOM))
VT_REPO="vt-exam/$(basename "$work" | tr '[:upper:]' '[:lower:]')"
cd "$work"
cp "$root"/test/tendo/*.yaml .
mkdir -p .vt/auth
printf 'rate\r\n475\r\n' >rates.csv
for name in staff alpha beta; do
  printf '{"cookies":[{"name":"user","value":"%s","domain":"127.0.0.1","path":"/"}],"origins":[]}' "$name" >".vt/auth/$name.json"
done
server=$(docker run --rm -d --user "$(id -u):$(id -g)" -v "$root/test/tendo:/app:ro" -p 127.0.0.1::8790 node:24-slim node /app/server.cjs)
trap '"$vt" serve stop >/dev/null; docker stop -t 1 "$server" >/dev/null' EXIT
url="http://$(docker port "$server" 8790/tcp)"
"$vt" serve start >serve.log 2>&1 || {
  tail -10 serve.log
  exit 1
}
flow() {
  "$vt" flow round.yaml --base-url "$url/$id/" --strict --allow-destructive --group exam --agent "$@"
}
journal() {
  curl -fsS "$url/$id/journal" | tee "$id-journal.json" | jq -e "(.attempts == .sends) and ($1)" >/dev/null
}
normal='.drafts==1 and .sends==1 and .mail==["alpha"] and .alpha==1 and .beta==0 and .rates==[100,475]'
printf 'case\torder\tdelay_ms\twidth\texit\tstep\tms\tdrafts\tsends\talpha\tbeta\n' >exam.tsv
record() {
  local manifest
  manifest=$(jq -r '.run_dir + "/manifest.json"' "$id.json")
  jq -r --arg id "$id" --arg width "$width" --slurpfile j "$id-journal.json" '
    [($id|split("-")|.[]),$width,.exit_code,(.failed.step // "-"),.duration_ms,($j[0]|.drafts,.sends,.alpha,.beta)]|@tsv' "$manifest" | tee -a exam.tsv
}
# Ожидаемые номера шагов задаются до первого запуска. Пропуск действия или иной сбой не засчитывается.
declare -A defects=([hidden]=11 [neighbor]=12 [duplicate]=18 [leak]=25)
widths=(360 768 1280 1920)
for ((i = 0; i < 20; i++)); do
  width=${widths[i % 4]}
  id="ok$i-$(((i / 4 + i) % 2))-$((i % 5 * 90))"
  flow --viewport "${width}x800" >"$id.json" || {
    cat "$id.json"
    exit 1
  }
  journal "$normal"
  record
done
width=1280
for defect in hidden neighbor duplicate leak; do
  id="$defect-1-90"
  code=0
  flow >"$id.json" || code=$?
  journal '.sends==1'
  record
  [[ $code == 1 ]]
  jq -e --argjson n "${defects[$defect]}" '.failed.step==$n and .failed.kind=="step" and (.failed.message | test("expect_(value|text)"))' "$id.json" >/dev/null
done
id=edit-0-90
flow --var "beta='1'" >"$id.json"
journal '.mail==["alpha","beta"] and .sends==1'
record
for mode in before lost lostjson; do
  id="$mode-1-180"
  "$vt" session start "$mode" >"$mode-start.json"
  flags=(--session "$mode" --keep-on-error)
  if [[ $mode == before ]]; then flags+=(--var "send='#missing'"); fi
  code=0
  flow "${flags[@]}" >"$id.json" || code=$?
  [[ $code == 1 ]]
  "$vt" session snap "$mode" >"$mode-snap.json"
  if [[ $mode == before ]]; then
    journal '.drafts==1 and .sends==0'
    jq -e '.failed.step==10' "$id.json" >/dev/null
    jq -e '.snaps[0].text|contains("dialog") and contains("Черновик")' "$mode-snap.json" >/dev/null
    from=10
  else
    journal "$normal"
    jq -e '.failed.step==11' "$id.json" >/dev/null
    jq -e 'any(.operations[]; .step==10 and .outcome=="unknown")' "$(jq -r .run_dir "$id.json")/manifest.json" >/dev/null
    from=14
  fi
  flow --session "$mode" --from-step "$from" >"$mode-resume.json"
  journal "$normal"
  record
  "$vt" session stop "$mode" >"$mode-stop.json"
  if flow --session "$mode" --from-step 10 >"$mode-closed.json"; then exit 1; fi
  journal "$normal"
done
VT_REVIEW_DIR="$work" bash "$root/test/tendo/checks.sh" "$vt" "$url"
echo "OK"
