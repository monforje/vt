#!/usr/bin/env bash
# Снимает фактическое поведение и сравнивает его с 0.2.0. Критерии оценки в retest.md.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
scratch=${VT_REVIEW_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/codex/scratchpad/${CODEX_THREAD_ID:-vt-review}}
mkdir -p "$scratch"
work=$(mktemp -d "$scratch/vt-review-XXXXXXXX")
cd "$work"
printf 'Артефакты  %s\n' "$PWD"
{
  date -Iseconds
  git -C "$repo" rev-parse HEAD
  git -C "$repo" status --short -- cli bin/vt skills/vt
  "$repo/bin/vt" --version
} | tee version.txt

printf 'case\texit\tfailed_steps\tsteps_run\n' >results.tsv
incomplete=0
for test_case in ambiguous check only selectors nth; do
  cp "$here/$test_case.yaml" .
  code=0
  "$repo/bin/vt" flow "$test_case.yaml" --strict --json >"$test_case.json" || code=$?
  if ! jq -es 'length == 1 and (.[0].ok | type == "boolean")' "$test_case.json" >/dev/null; then
    printf 'Нет результата JSON для %s (exit %s)\n' "$test_case" "$code" >&2
    incomplete=1
    continue
  fi
  jq -r --arg name "$test_case" --argjson code "$code" '
    [$name, $code, ([.steps[]? | select(.ok == false) | .n] | join(",")), (.steps | length)] | @tsv
  ' "$test_case.json" >>results.tsv
  printf '\n%s (exit %s)\n' "$test_case" "$code"
  jq -r '.error // empty, (.steps[]? | select(.ok == false) | "  #\(.n) \(.action)  \(.error)")' "$test_case.json"
  # В старой версии nth не проходит валидацию. Любой другой отказ до шагов требует проверки.
  if ((code > 2)) || { ((code == 2)) && [[ $test_case != nth ]]; }; then
    incomplete=1
  fi
done
printf '\n'
cat results.tsv
if [[ -f $here/baseline.tsv ]]; then
  diff -u "$here/baseline.tsv" results.tsv || [[ $? == 1 ]]
fi
exit "$incomplete"
