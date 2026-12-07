#!/usr/bin/env bash
# E2E команд vt против тестового сайта. Запуск: mise run test:vt
set -euo pipefail
cd "$(dirname "$0")/.."
VT=${VT:-bin/vt}; U="${BASE_URL:-http://localhost:8787}"
ok() { echo "  ✓ $*"; }
fail() { echo "  ✗ $*" >&2; exit 1; }

echo "shot"
r=$($VT shot "$U" --max-width 600 --json)
f=$(jq -r .file <<<"$r"); [ -s "$f" ] && ok "файл $f" || fail "нет файла"
jq -e '.tokens > 0 and .status == 200 and (.console_errors|length)==0' <<<"$r" >/dev/null && ok "диагностика страницы чистая"
r=$($VT shot "$U" --selector '#form' --json); jq -e '(.size|startswith("640x"))' <<<"$r" >/dev/null && ok "скриншот элемента"
r=$($VT shot "$U" --max-width 400 -o .vt/e2e.jpg --json); [ -s .vt/e2e.jpg ] && ok "jpeg"

echo "grid"
r=$($VT grid "$U" "$U/about.html" --viewports 375x667,1280x800 --json)
jq -e '.cells == 4 and .tokens > 0 and (.problems|length)==0' <<<"$r" >/dev/null && ok "4 ячейки"

echo "snap"
$VT snap "$U" --interactive | grep -q 'button "Greet"' && ok "a11y: интерактивные элементы"
$VT snap "$U" --dom --selector main | grep -q '<h1 id="title">' && ok "компактный DOM"

echo "check/diff"
rm -rf .vt/e2e-base
$VT check "$U" --name e2e --baseline-dir .vt/e2e-base --json | jq -e '.status=="baseline-created"' >/dev/null && ok "baseline создан"
$VT check "$U" --name e2e --baseline-dir .vt/e2e-base --json | jq -e '.status=="pass"' >/dev/null && ok "повторный снимок = pass"
$VT shot "$U" --dark -o .vt/e2e-dark.png --json >/dev/null
$VT shot "$U" -o .vt/e2e-light.png --json >/dev/null
set +e; r=$($VT diff .vt/e2e-light.png .vt/e2e-dark.png --json); code=$?; set -e
[ "$code" = 1 ] && jq -e '.status=="fail" and .changed_pct > 10' <<<"$r" >/dev/null && ok "тёмная тема ≠ светлая (exit 1)" || fail "diff не поймал тему"

echo "img"
$VT img grid .vt/e2e-light.png .vt/e2e-dark.png --cols 2 --json | jq -e '.tokens > 0' >/dev/null && ok "img grid"
$VT img crop .vt/e2e-light.png 0 0 200 100 --json | jq -e '.size=="200x100"' >/dev/null && ok "img crop"

echo "flow/guide/highlight"
r=$($VT shot "$U" --highlight '#inc' --json); jq -e '.highlights[0].label=="1" and .highlights[0].w > 0' <<<"$r" >/dev/null && ok "shot --highlight: рамка по реальным координатам"
r=$($VT guide test/flow.yaml -o .vt/e2e-guide.pdf --json); jq -e '.ok and (.shots|length)==2 and (.snaps[0].text|contains("Hello, Dan"))' <<<"$r" >/dev/null && [ -s .vt/e2e-guide.pdf ] && ok "guide: сценарий + PDF"
set +e; r=$($VT flow <(echo '{"base_url":"'"$U"'","steps":[{"goto":"/"},{"click":"#nope"}],"timeout":1500}') --json); code=$?; set -e
[ "$code" = 1 ] && jq -e '.ok==false and .failed.step==2' <<<"$r" >/dev/null && ok "flow: ошибка шага → exit 1 + error.png" || fail "flow не сообщил об ошибке"

export VT_TEST_NAME=Secret42
r=$($VT flow test/flow-safe.yaml --json); jq -e '.ok and (.shots|length)==1 and .stopped.step==7' <<<"$r" >/dev/null && ok "env \${VAR}, expect_*, destructive: остановка до шага"
grep -q Secret42 <<<"$r" && fail "значение переменной утекло в вывод" || ok "значение секрета не в выводе"
jq -e '.shots[0].w < 700' <<<"$r" >/dev/null && ok "crop_around: кроп вокруг элемента"
r=$($VT flow test/flow-safe.yaml --allow-destructive --json); jq -e '.ok and (.shots|length)==2 and .stopped==null' <<<"$r" >/dev/null && ok "--allow-destructive выполняет шаг"
set +e; unset VT_TEST_NAME; $VT flow test/flow-safe.yaml >/dev/null 2>&1; code=$?; set -e
[ "$code" = 2 ] && ok "не заданная переменная → ошибка до запуска" || fail "нет проверки переменных"
set +e; r=$($VT flow <(echo '{"base_url":"'"$U"'","steps":[{"goto":"/"},{"expect_text":"нет такого"}],"timeout":1500}') --json); set -e
jq -e '.failed.step==2 and (.failed.visible_on_page|map(select(contains("Greet")))|length)>0' <<<"$r" >/dev/null && ok "подсказка: видимые элементы при сбое"
d=$(mktemp -d); $VT guide test/flow.yaml -o "$d/sub/g.pdf" --json >/dev/null; [ -s "$d/sub/g.pdf" ] && ok "guide -o вне cwd" ; rm -rf "$d"
d=$(mktemp -d); $VT shot "$U" --no-fit -o "$d/s.png" --json >/dev/null; [ -s "$d/s.png" ] && ok "shot -o вне cwd"; rm -rf "$d"

echo "lh"
$VT lh "$U" --min 90 --json | jq -e '.scores.performance >= 90 and (.screenshot|length)>0' >/dev/null && ok "lighthouse ≥ 90 + скриншот"

echo "pw"
$VT pw screenshot "$U" .vt/e2e-pwcli.png >/dev/null 2>&1 && [ -s .vt/e2e-pwcli.png ] && ok "штатный playwright screenshot"
echo "ALL OK"
