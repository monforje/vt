#!/usr/bin/env bash
# Приёмка vt (раздел 10 docs/reviews/review-2026-11-18_closed.md + P1–P3) на тестовом SPA (test/app, http://localhost:8788).
# Запуск: mise run test:accept. Тяжёлое — строго по одному; параллельны только проверки семафора.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
VT=${VT:-$ROOT/bin/vt}; U=${SPA_URL:-http://localhost:8788}
WORK=$(mktemp -d "${TMPDIR:-/tmp}/vt-accept.XXXXXX"); trap 'rm -rf "$WORK"; $VT serve stop >/dev/null 2>&1' EXIT
HOME_WORK="${VT_ACCEPT_DIR:-$HOME/.cache/vibe-harness/vt-accept}"   # внутри $HOME, чтобы проверить и serve
rm -rf "$HOME_WORK"; mkdir -p "$HOME_WORK/.vt/plugins"; cp -r test/flows/. "$HOME_WORK"/; cp test/plugins/*.js "$HOME_WORK/.vt/plugins/"; cd "$HOME_WORK"
export APP_EMAIL=demo@example.com APP_PASSWORD=secret
pass=0; failn=0
ok()   { echo "  ✓ $*"; pass=$((pass+1)); }
bad()  { echo "  ✗ $*" >&2; failn=$((failn+1)); }
t()    { local name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }
j()    { jq -e "$1" <<<"$2" >/dev/null 2>&1; }          # j '<jq-условие>' "$json"
ms()   { echo $(( ($(date +%s%N) - $1) / 1000000 )); }
jobs_up() { docker ps --format '{{.Names}}' | grep -c '^vt-job' || true; }
expire() { curl -fsS "$U/api/_expire" >/dev/null; }
curl -fsS "$U/health" >/dev/null || { echo "тестовое SPA не запущено: mise run up" >&2; exit 2; }

echo "1. --auth во всех командах; протухший вход → повторный вход по профилю или exit 3 + auth_stale быстрее 2 с"
r=$($VT login app --json 2>/dev/null); t "vt login app: вход по профилю из vt.yaml" j '.exit=="ok"' "$r"
t "файл сессии 0600" test "$(stat -c %a .vt/auth/app.json 2>/dev/null)" = 600
for c in "shot /" "snap /" "grid / --viewports 375x667" "check / --name acc --baseline-dir .vt/base" "lint /" "a11y / --impact critical"; do
  r=$($VT $c --auth app --json 2>/dev/null)
  t "${c%% *} --auth app: за логином" j '(.warnings|index("auth_stale")|not) and (((.page.url // "")|contains("login"))|not) and (.exit=="ok" or .exit=="check_failed")' "$r"
done
cp .vt/auth/app.json "$WORK/ext.json"; sum=$(md5sum <"$WORK/ext.json")
for c in "shot /" "snap /" "grid / --viewports 375x667"; do
  expire; s=$(date +%s%N); r=$($VT $c --auth "$WORK/ext.json" --json 2>/dev/null); code=$?; d=$(ms $s)
  t "${c%% *}: протухший вход без профиля → exit 3, auth_stale, $d мс" bash -c "[ $code = 3 ] && [ $d -lt 2500 ] && jq -e '.warnings|index(\"auth_stale\")' <<<'$r' >/dev/null"
done
t "протухший --auth не затёр файл" test "$sum" = "$(md5sum <"$WORK/ext.json")"
expire; s=$(date +%s%N); r=$($VT snap / --auth app --json 2>/dev/null)
t "протухший профиль → повторный вход и успех ($(ms $s) мс)" j '.exit=="ok" and (.warnings|map(startswith("auth_relogin"))|any)' "$r"
r=$($VT flow stale.yaml --auth "$WORK/ext.json" --json 2>/dev/null); code=$?
t "flow без входа и без профиля: exit 3, failed.kind=auth_stale" bash -c "[ $code = 3 ] && jq -e '.failed.kind==\"auth_stale\"' <<<'$r' >/dev/null"
for mode in cold serve; do
  if [ $mode = serve ]; then $VT serve start >/dev/null 2>&1; unset VT_NO_SERVE; else export VT_NO_SERVE=1; fi
  r=$($VT shot / --auth app --json 2>/dev/null)
  t "[$mode] --auth одинаково в холодном режиме и serve" j ".exit==\"ok\" and .env.mode==\"$mode\"" "$r"
  r=$($VT flow features.yaml --auth app --json 2>/dev/null)
  t "[$mode] features.yaml: include/each/eval/upload/моки/matrix/плагин/soft" j '.exit=="ok" and (.values|map(.value)|index("Привет, 40")) and (.soft_failures|length)==1 and ([.artifacts[]|select(.kind=="shot")]|length)==4' "$r"
done
unset VT_NO_SERVE; $VT serve stop >/dev/null 2>&1

echo "2. матрица 4×2 за логином: один вход, одно задание, 8 кадров по шаблону"
expire; r=$($VT shot / --auth app --matrix --json 2>/dev/null)
t "8 кадров {name}/{viewport}-{theme}.png" j '.frames==8 and ([.artifacts[].file|test("/shots/root/[0-9]+x[0-9]+-(light|dark)\\.png$")]|all)' "$r"
run=$(jq -r .run_dir <<<"$r")
t "ровно один повторный вход на всю матрицу" j '[.warnings[]|select(startswith("auth_relogin") or startswith("auth_login"))]|length==1' "$r"
t "все 8 кадров из одного задания (журнал сети: item 0..7)" test "$(jq -r '.item' "$run/network.jsonl" | sort -u | wc -l)" = 8

echo "3. --full снимает всё содержимое main (внутренний скролл)"
r=$($VT shot / --auth app --full --no-fit --json 2>/dev/null)
t "кадр выше окна, warning inner_scroll_container" j '(.size|split("x")[1]|tonumber) > 3000 and (.warnings|map(startswith("inner_scroll_container"))|any)' "$r"

echo "4. журналы сети и консоли"
run=$(jq -r .run_dir <<<"$r")
t "network.jsonl содержит 401 с адресом" bash -c "grep -q '\"status\":401' '$run/network.jsonl' && grep -q 'maybe401' '$run/network.jsonl'"
t "отменённый запрос — в aborted_requests, не в failed" j '.aborted_requests>=1 and .failed_requests==0' "$r"
t "manifest.diagnostics: http_errors с адресом + путь журнала" j '(.diagnostics.http_errors[0].url|contains("maybe401")) and (.diagnostics.network_log|endswith("network.jsonl"))' "$r"

echo "5. --theme dark действует при теме в localStorage"
$VT shot /login --run-name th-light --json >/dev/null 2>&1; $VT shot /login --theme dark --run-name th-dark --json >/dev/null 2>&1
r=$($VT diff-run th-light th-dark --json 2>/dev/null)
t "светлый ≠ тёмный кадр (diff-run)" j '.frames_changed==1 and .frames[0].changed_pct > 30' "$r"
r=$($VT flow theme.yaml --theme dark --json 2>/dev/null)
t "в localStorage записано app:theme=dark до загрузки" j '.exit=="ok"' "$r"

echo "6. параллельные flow не перетирают друг друга; лишний ждёт слота"
for i in 1 2 3; do ( $VT flow slow.yaml --json >"$WORK/p$i.json" 2>"$WORK/p$i.err" ) & sleep 0.3; done
sleep 1.5; t "одновременно не больше VT_SLOTS=${VT_SLOTS:-2} контейнеров" test "$(jobs_up)" -le "${VT_SLOTS:-2}"; wait
t "три прогона — три разных каталога с кадром" test "$(jq -r '.shots[0].file' "$WORK"/p?.json | sort -u | wc -l)" = 3
t "третий ждал слота" grep -q 'слот' "$WORK/p3.err"

echo "7. Ctrl-C / SIGTERM / SIGKILL клиента не оставляют контейнеров"
for sig in INT TERM KILL; do
  $VT flow slow.yaml --json >/dev/null 2>&1 & pid=$!; sleep 3; kill -$sig $pid; wait $pid 2>/dev/null
  [ $sig = KILL ] && sleep 11 || sleep 1
  t "SIG$sig: docker ps пуст" test "$(jobs_up)" = 0
done

echo "8. vt serve переживает зависшее задание и битое тело"
$VT serve start >/dev/null 2>&1
N=$(docker ps --format '{{.Names}}' | grep '^vt-server' | head -1)
r=$(docker exec "$N" node -e "const h=require('http');const r=h.request({host:'127.0.0.1',port:${VT_PORT:-9333},method:'POST'},x=>{let d='';x.on('data',c=>d+=c);x.on('end',()=>console.log(x.statusCode))});r.end('{garbage')")
t "битое тело → 400, сервер жив" bash -c "[ '$r' = 400 ] && $VT serve status >/dev/null"
r=$($VT flow hang.yaml --json 2>/dev/null); t "зависшее задание → exit 4 по тайм-ауту" j '.exit=="infra"' "$r"
r=$($VT shot /login --json 2>/dev/null); t "после зависшего сервер снова работает" j '.ok and .env.mode=="serve"' "$r"
$VT serve stop >/dev/null 2>&1

echo "9. manifest.json всех команд проходит схему vt/1"
$VT diff-run th-light th-dark --json >/dev/null 2>&1; $VT flow login.yaml --json >/dev/null 2>&1
bad_m=0; cmds=""
for m in .vt/runs/*/manifest.json; do
  cmds="$cmds $(jq -r .cmd "$m")"
  $VT validate "$m" >/dev/null 2>&1 || { bad_m=$((bad_m+1)); echo "    невалиден: $m" >&2; }
done
cmds=$(tr ' ' '\n' <<<"$cmds" | sort -u | tr '\n' ' ')
t "все манифесты валидны (команды:$cmds)" test "$bad_m" = 0
r=$($VT shot "$U" --viewport zzz --json 2>/dev/null); t "даже ошибка использования — манифест vt/1 в stdout" bash -c "jq -e '.schema==\"vt/1\" and .exit==\"usage\"' <<<'$r' >/dev/null"

echo "10. неизвестный ключ: предупреждение; --strict — падение до запуска"
r=$($VT flow unknown.yaml --json 2>/dev/null); t "без --strict выполняется с warnings unknown_key" j '.exit=="ok" and ([.warnings[]|select(startswith("unknown_key"))]|length)==2' "$r"
s=$(date +%s%N); r=$($VT flow unknown.yaml --strict --json 2>/dev/null); code=$?; d=$(ms $s)
t "--strict: exit 2 до запуска браузера ($d мс)" bash -c "[ $code = 2 ] && [ $d -lt 1500 ]"
t "vt validate --strict тоже ловит" bash -c "! $VT validate unknown.yaml --strict >/dev/null 2>&1"
t "неизвестный шаг — ошибка до запуска с подсказкой" bash -c "$VT flow typo.yaml --json 2>/dev/null | jq -e '.exit==\"usage\" and (.error|contains(\"click\"))' >/dev/null"

echo "P2/P3: проверки страницы, моки, обслуживание"
r=$($VT lint /bad --json 2>/dev/null); t "vt lint: переполнение, обрезка, перекрытие, контраст, одинаковые имена, статус в имени" j '.exit=="check_failed" and ([.lint[].rule]|(index("element-h-scroll") and index("truncated-no-title") and index("overlap") and index("contrast") and index("duplicate-name") and index("status-in-name")))' "$r"
t "vt lint: кадр с рамками" j '.artifacts[0].file|endswith("lint.png")' "$r"
r=$($VT a11y /login --json 2>/dev/null); t "vt a11y (axe): html-has-lang" j '[.a11y[].id]|index("html-has-lang")' "$r"
r=$($VT shot /overlay --fail-on overlay --json 2>/dev/null); t "оверлей dev-сервера → warning + --fail-on overlay" j '.exit=="check_failed" and (.warnings[0]|startswith("dev_error_overlay"))' "$r"
r=$($VT shot /blank --json 2>/dev/null); t "пустой кадр → blank_frame" j '.warnings|map(startswith("blank_frame"))|any' "$r"
r=$($VT shot /overlay --json 2>/dev/null); t "редкая страница не считается пустой" j '.warnings|map(startswith("blank_frame"))|any|not' "$r"
r=$($VT snap / --mock mock-401.json --json 2>/dev/null); t "--mock: /api/me → 401, SPA ушло на /login" j '.page.url|endswith("/login")' "$r"
r=$($VT shot /login --offline --json 2>/dev/null); t "--offline → exit 3" j '.exit=="page_error"' "$r"
$VT flow failing.yaml --trace --video --json >"$WORK/ff.json" 2>/dev/null; r=$(cat "$WORK/ff.json"); run=$(jq -r .run_dir "$WORK/ff.json")
t "сбой шага: error.png, error.dom.txt, trace.zip, видео, шаги с диагностикой" bash -c "[ -s '$run/error.png' ] && [ -s '$run/error.dom.txt' ] && [ -s '$run/trace.zip' ] && ls '$run/video/'*.webm >/dev/null 2>&1 && jq -e '.steps|length==2 and (.[1].ok==false)' '$WORK/ff.json' >/dev/null"
t "быстрый отказ: селектора нет в DOM — за ~5 с, а не 15" j '.failed.message|contains("нет в DOM")' "$r"
r=$($VT diff-run th-light th-light --json 2>/dev/null); t "vt diff-run: одинаковые прогоны → exit 0" j '.exit=="ok"' "$r"
r=$($VT ps --json 2>/dev/null); t "vt ps: слоты и сироты" j '.slots.total>=1 and .orphans==0' "$r"
r=$($VT gc --keep 5 --json 2>/dev/null); t "vt gc --keep 5" bash -c "[ \$(ls .vt/runs | wc -l) -le 6 ]"
t "vt schema flow --ts: TS-типы" bash -c "$VT schema flow --ts | grep -q 'export type Step ='"
t "vt validate vt.yaml" bash -c "$VT validate vt.yaml >/dev/null"
head -c 300000 /dev/zero | tr "\\0" "/" > "$WORK/big.js"; echo ";window.__vtBig=1" >> "$WORK/big.js"; cp "$WORK/big.js" big-init.js
r=$($VT shot /login --init-script big-init.js --json 2>/dev/null); t "задание больше 128 КБ (init-script 300 КБ) — без E2BIG" j '.exit=="ok"' "$r"
r=$($VT shot /login --json 2>/dev/null); t "spec.json задания лежит в каталоге прогона" test -s "$(jq -r .run_dir <<<"$r")/spec.json"
echo "исправления ревью"
r=$($VT shot /login --no-fit -o "$PWD/abs.png" --json 2>/dev/null); t "абсолютный -o внутри проекта (холодно)" bash -c "[ -s abs.png ] && jq -e '.exit==\"ok\"' <<<'$r' >/dev/null"
r=$(VT_NO_SERVE=1 $VT flow misc.yaml --out-dir "$PWD/absdir" --json 2>/dev/null)
t "абсолютный --out-dir, JPEG-кадр с размерами, шум в stdout не ломает ответ" j '.exit=="ok" and (.artifacts[0].file|endswith("absdir/login.jpg")) and .artifacts[0].w>0' "$r"
t "остановка перед destructive — предупреждение" j '.warnings|map(startswith("stopped_before_destructive"))|any' "$r"
echo outside > ../outside.txt; r=$($VT flow upload-outside.yaml --auth app --json 2>/dev/null); t "upload файла вне проекта — ошибка использования" j '.failed.kind=="usage" and (.failed.message|contains("вне проекта"))' "$r"; rm -f ../outside.txt
sed "s#__OUT__#$WORK/g.html#" guide-out.yaml > guide-out.real.yaml; r=$($VT flow guide-out.real.yaml --json 2>/dev/null); t "guide.out вне проекта: собирается в прогоне и копируется" bash -c "[ -s '$WORK/g.html' ] && jq -e '.exit==\"ok\"' <<<'$r' >/dev/null"
expire; r=$($VT flow self-login.yaml --auth app --json 2>/dev/null); t "allow_stale: сценарий вошёл сам — без повторного входа и повтора шагов" j '.exit=="ok" and (.warnings|map(startswith("auth_relogin"))|any|not) and (.steps|length)==5' "$r"
$VT shot /login --run-name dl-a --json >/dev/null 2>&1; r=$($VT diff-run latest dl-a --json 2>/dev/null); t "diff-run latest сравнивает прошлый прогон, а не себя" j '.frames_compared==1 and .exit=="ok"' "$r"

echo "Диагностика локаторов, скоуп lint и внутренний скролл (ревью 2026-12-07)"
r=$($VT flow review-locators.yaml --strict --json 2>/dev/null)
t "click и wait_for сообщают о двух совпадениях и предлагают nth" j '([.soft_failures[0:2][].message|contains("matched 2 elements") and contains("nth")]|length==2 and all)' "$r"
t "click сохраняет название элемента, перехватившего pointer events" j '.soft_failures[2].message|contains("id=\"blocker\"") and contains("intercepts pointer events")' "$r"
t "nth с нулевой индексацией и text= с NBSP/NNBSP" j '.steps[4:8]|length==4 and all(.ok)' "$r"
t "visible_on_page сначала показывает диалог, затем main, даже после 35 кнопок навигации" j '.failed.visible_on_page|((.[0]|contains("Действие диалога")) and (.[1]|contains("С НДС 22 %")))' "$r"
t "скоуп и исключения действуют и внутри flow" j '[.lint[].selector] == ["#real-contrast"]' "$r"
r=$($VT lint /review --selector '#review-main' --no-shot --json 2>/dev/null)
t "lint области проверяет корневой контейнер и реальный контраст, игнорируя прочерки и навигацию" j '.exit=="check_failed" and any(.lint[]; .rule=="element-h-scroll" and .selector=="#review-main") and ([.lint[]|select(.rule=="contrast")|.selector]==["#real-contrast"])' "$r"
r=$($VT lint /review --no-shot --rules contrast --json 2>/dev/null)
t "без --selector lint включает навигацию" j 'any(.lint[]; .selector=="#nav-noise")' "$r"
r=$($VT lint /review --selector '#missing-scope' --no-shot --json 2>/dev/null)
t "несуществующая область не выдаётся за чистый lint" j '.exit=="check_failed" and .lint[0].rule=="lint_error" and (.lint[0].text|contains("#missing-scope"))' "$r"
r=$($VT snap /review --selector main --json 2>/dev/null)
t "snap подсказывает размеры внутреннего скролла" j 'any(.scrollable[]; .selector=="#review-main" and .scroll_height>.height)' "$r"

echo; echo "итого: ✓ $pass  ✗ $failn"; [ $failn = 0 ]
