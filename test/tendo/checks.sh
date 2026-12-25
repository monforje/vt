#!/usr/bin/env bash
# Вызывается из exam.sh с локальным URL и уже запущенным vt serve.
set -euo pipefail
vt=$1
url=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${VT_REVIEW_DIR:-$HOME/.cache}/checks-XXXXXXXX")
echo "Проверки  $work"
cd "$work"
unset VT_RUN_GROUP
# pipefail должен видеть нормальное завершение vt даже при раннем закрытии stdout.
for lines in 0 1; do
  "$vt" ps 2>"pipe-$lines.log" | head -n "$lines" >/dev/null
  test ! -s "pipe-$lines.log"
done
"$vt" schema steps | head -n 5 >/dev/null
# Закрытый канал не должен превращать ошибку использования в успех.
code=0
"$vt" flow missing.yaml --agent 2>missing.err | head -n 0 || code=$?
[[ $code == 2 ]]
test ! -s missing.err

# Нативная форма, кириллица в имени и двоичные данные, включая NUL и не-UTF-8.
printf 'PK\x03\x04\x00\xff\x80\r\n' >Прайс.bin
for mode in plain marked session; do
  flags=()
  mark=false
  if [[ $mode == marked ]]; then
    flags+=(--allow-destructive)
    mark=true
  elif [[ $mode == session ]]; then
    "$vt" session start upload >upload-start.json
    flags+=(--session upload)
  fi
  cat >upload.yaml <<EOF
steps:
  - goto: "$url/$mode/upload"
  - upload: {selector: input, file: Прайс.bin}
  - click: button
    destructive: $mark
  - expect_text: {selector: output, text: MATCH, exact: true}
EOF
  "$vt" flow upload.yaml --strict --agent "${flags[@]}" >"upload-$mode.json"
  curl -fsS "$url/$mode/journal" | jq -e '.attempts==1' >/dev/null
done
"$vt" session stop upload >upload-stop.json
echo "OK  multipart в трёх режимах, раннее закрытие stdout"

cp "$root"/test/tendo/*.yaml .
"$vt" setup --agent agents --agent agy --project --json >setup.json
diff -r "$root/skills/vt" .agents/skills/vt
printf 'steps:\n  - click: {selector: button, timeout: 100, soft: true}\n  - wait_for: button\n    nth: 1\n' >bad.yaml
code=0
"$vt" flow bad.yaml --agent --strict >bad.json || code=$?
[[ $code == 2 ]]
jq -e '.error | contains("пример") and contains("шаг 2") and contains("шаг 1")' bad.json >/dev/null

code=0
"$vt" flow controls.yaml --strict --agent --group B >controls.json || code=$?
[[ $code == 1 ]]
dir=$(jq -r .run_dir controls.json)
test -s "$dir/error.png"
test -s "$dir/error.dom.txt"
if rg -q never-log-this "$dir/error.dom.txt" controls.json "$dir/manifest.json"; then exit 1; fi
jq -e '(.steps | map(select(.ok==false)|.n)) == [6,7,8,10,11,12,13,14,15,16,17,18,33] and
  .steps[17].reason=="nth_out_of_range" and (.failed.candidates|length)==6 and
  (.failed.candidates|map(select(.visible))|length)==5 and
  (.failed.candidates|map(.suggested_selector)|unique|length)==6' "$dir/manifest.json" >/dev/null
# Проверяем предложенный CSS на той же разметке.
jq -n --slurpfile m controls.json --slurpfile spec "$dir/spec.json" '
  {steps:[$spec[0].steps[0],{click:($m[0].failed.candidates[]|select(.parent=="dialog: Новый раунд")|.suggested_selector)}]}' >candidate.json
"$vt" flow candidate.json --agent --strict >picked.json
"$vt" inspect "$(jq -r .run controls.json)" --error --shots --steps 5 --json >found.json
jq -e '(.steps|length)==5 and .failed.matched==6 and (.shots|length)==1' found.json >/dev/null

cat >errors.yaml <<EOF
steps:
  - goto: "$url/test/errors"
  - expect_no_http_errors: {}
    soft: true
  - expect_no_console_errors: {}
    soft: true
EOF
"$vt" flow errors.yaml --agent --strict >errors.json
jq -e '.http_errors==1 and .console_errors>=1 and (.soft_failures|length)==2' errors.json >/dev/null
"$vt" last --network-errors --console --json >logs.json
jq -e 'any(.network_errors[]; .status==504) and any(.console[]; .text=="Ошибка загрузки")' logs.json >/dev/null
code=0
"$vt" shot "$url/test/unauthorized" --json >401.json || code=$?
[[ $code == 3 ]]
"$vt" shot "$url/test/empty" --json >empty.json
jq -e 'any(.warnings[]; startswith("blank_"))' empty.json >/dev/null
"$vt" session start clean >start.json
"$vt" flow candidate.json --session clean --group B --agent >active.json
VT_RUN_GROUP=A "$vt" flow candidate.json --agent >a1.json
"$vt" flow candidate.json --agent --group A >a2.json
"$vt" gc --group A --dry-run --json >dry.json
"$vt" runs --group A --json >list.json
jq -e --slurpfile dry dry.json '(.runs|length)==2 and ([.runs[].run_id]|sort)==([$dry[0].removed[]|split("/")[-1]]|sort)' list.json >/dev/null
"$vt" gc --group A --json >removed.json
jq -e '.runs_removed==2' removed.json >/dev/null
"$vt" last --json | jq -e '.group=="B"' >/dev/null
"$vt" inspect "$(jq -r .run errors.json)" --json >/dev/null
"$vt" session snap clean | jq -e '.snaps[0].text|contains("Отмена")' >/dev/null
"$vt" session click clean 'dialog[open] button' >/dev/null
"$vt" session stop clean >/dev/null
cat >blocked.yaml <<'EOF'
steps:
  - script: |
      await page.setContent('<button id="behind">Отправить</button><dialog>Новый раунд</dialog>')
      await page.locator('dialog').evaluate(el => el.showModal())
  - click: '#behind'
    timeout: 550
EOF
if "$vt" flow blocked.yaml --agent --strict >blocked.json; then exit 1; fi
jq -e '.failed.reason=="blocked_by_dialog" and .failed.dialog=="Новый раунд"' blocked.json >/dev/null

for width in 360 1280; do
  for cmd in shot snap lint; do
    opts=()
    if [[ $cmd == lint ]]; then opts+=(--no-shot); fi
    "$vt" "$cmd" "$url/test/errors" --selector main --viewport "${width}x800" --json "${opts[@]}" >"$cmd-$width.json" || [[ $cmd == lint && $? == 1 ]]
    jq -e '.schema=="vt/1" and .exit_code<=1' "$cmd-$width.json" >/dev/null
  done
done
echo "OK  селекторы, журналы, группы, сессии"

for scale in 1 2; do
  "$vt" flow frames.yaml --strict --scale "$scale" --json >"frames$scale.json"
  jq -e --argjson s "$scale" '
    ([.shots[].anchors.launch|[.x,.y,.w,.h]] == ([[130,220,160,30],[30,120,160,30],[45,135,160,30],[130,720,160,30],[130,220,160,30]] | map(map(. * $s)))) and
    (.shots|all(.anchor_units=="image_px" and .anchors.missing==null and .anchors.comment.w==160*$s and .anchors.recipients.h==30*$s)) and
    any(.warnings[]; contains("anchor_missing")) and .shots[4].highlights[0].label=="1"
  ' "frames$scale.json" >/dev/null
  "$vt" validate "$(jq -r .run_dir "frames$scale.json")/manifest.json" --strict >/dev/null
done
id=$(jq -r .run_id frames2.json)
jq '{crops:[.shots[0:4][] | {file,out:("cut-"+(.step|tostring)+".png")} + .anchors.launch]}' frames2.json >cuts.json
jq '.crops[3].x=9000' cuts.json >invalid.json
if "$vt" img batch invalid.json --json >invalid-result.json; then exit 1; fi
jq -e '.error|contains("crops #4")' invalid-result.json >/dev/null
test ! -e cut-2.png
"$vt" img batch cuts.json --json >cuts-result.json
jq -e '.crops|length==4 and all(.w==320 and .h==60)' cuts-result.json >/dev/null
while read -r file x y w h out; do
  "$vt" img crop "$file" "$x" "$y" "$w" "$h" -o "ref-$out" >/dev/null
  cmp "$out" "ref-$out"
  cmp "$out" cut-2.png
done < <(jq -r '.crops[]|[.file,.x,.y,.w,.h,.out]|@tsv' cuts.json)
"$vt" guide build layout.yaml --from-run "$id" -o manual.html --json >guide.json
rg -q 'href="#p1"' manual.html
rg -q 'id="p1"' manual.html
rg -q 'Специалист' manual.html
rg -q 'Контрагент' manual.html
sd 'Проверьте адресата' 'Уточните адресата' layout.yaml
"$vt" guide build layout.yaml --from-run "$id" -o revised.html --json >revised.json
rg -q 'Уточните адресата' revised.html
"$vt" guide build layout.yaml --from-run "$id" -o manual.pdf --json >pdf.json
test -s manual.pdf
if command -v pdfinfo >/dev/null; then
  [[ $(LC_ALL=C pdfinfo manual.pdf | awk '/^Pages/ {print $2}') == 3 ]]
fi
cat >links.yaml <<EOF
steps:
  - script: |
      await page.setContent(require('fs').readFileSync('manual.html', 'utf8'))
  - click: 'a[href="#p1"]'
  - expect_url: '#p1'
  - click: '#p1 a.back'
  - expect_url: '#toc'
EOF
"$vt" flow links.yaml --agent --strict >links.json
echo "OK  координаты, обрезка и руководство"
