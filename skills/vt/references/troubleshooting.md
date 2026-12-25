# Продолжение и результаты

```bash
vt session start draft
vt flow round.yaml --session draft --strict --agent --group round
vt session snap draft
# Исправь шаг в YAML. Номер берётся из failed.step.
vt flow round.yaml --session draft --from-step 10 --strict --agent --group round
vt session stop draft
```

Сессия привязана к каталогу проекта внутри HOME. Вкладки остаются открытыми до `stop` или остановки `serve`, в том числе при сбое. Можно явно выполнить `vt session click draft 'dialog button'`. Нумерация с 1 после раскрытия include/each/repeat. Продолжение с matrix не поддерживается. Запись trace и video доступна в обычном flow.

Шаги с побочными эффектами помечай `destructive: true`. Для выполнения нужен `--allow-destructive`. В таком сценарии vt проводит перехваченные запросы записи без транспортных повторов. При `operations[].outcome: unknown` сначала проверь журнал сервера и интерфейс получателя. Потеря ответа не доказывает отмену. Серверная идемпотентность и проверка повторов в самом приложении остаются важны. Повтор шага возможен только по явному решению.

```bash
vt last --error
vt inspect RUN_ID --shots --steps 5 --network-errors --console --json
vt runs --group round --limit 10
vt gc --group round --dry-run
```

Без `--dry-run` такая команда удалит все завершённые прогоны этой группы, включая последний. Группу прогона можно задать через `VT_RUN_GROUP`. Полный `manifest.json`, `steps.jsonl`, `network.jsonl`, `console.jsonl`, `error.png` и `error.dom.txt` ищи в `run_dir`. Пустые журналы не создаются. Файлы могут содержать приватные данные. Перед передачей подготовь обезличенную выдержку.

## Коды выхода и вывод

`0` ок · `1` проверка не прошла (`check`, шаг сценария, `lint`, `a11y`, `--fail-on`, `diff-run` нашёл отличия) · `2` ошибка использования (аргументы, сценарий, переменные, `--strict`) · `3` страница/сеть (документ ≥400, сбой goto после повторов, протухший вход) · `4` инфраструктура (docker, chrome, тайм-аут задания, память) · `5` не дождался слота.
`--json` — одна строка манифеста `"schema":"vt/1"` (`ok`, `exit`, `warnings`, `artifacts`, `page.http_status`, `diagnostics`, `steps`, `failed`, `run_dir`); та же структура — в `runs/<id>/manifest.json`. Схема: `vt schema manifest`.
