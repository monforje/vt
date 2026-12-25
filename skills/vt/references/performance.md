## Ресурсы и параллельность

Не больше `VT_SLOTS` (по умолчанию 2) браузерных контейнеров на всю машину — лишний вызов ждёт слот (`exit 5` после `VT_SLOT_TIMEOUT`). Контейнер: `--memory 3g --cpus 4` (`VT_MEMORY`, `VT_CPUS`, `limits` в vt.yaml), тайм-аут задания 180 с (`VT_JOB_TIMEOUT`, `job_timeout:`). Ctrl-C, SIGTERM, SIGKILL клиента контейнеров не оставляют. **Не запускай `vt` пачкой фоновых процессов** — для серии кадров бери матрицу (`--matrix`, шаг `matrix`) или `vt serve start` и вызывай по одному.

## Подводные камни

- Только `chrome-headless-shell`: рендер может чуть отличаться от обычного Chrome. Шрифты в образе: DejaVu, Liberation, WenQuanYi Zen Hei (CJK), Noto Color Emoji.
- После обновления vt старый `vt serve` останавливается сам — запусти `vt serve start` заново.
- Playwright-конфиг: расширяй `require('/usr/local/lib/vt/playwright.default.cjs')`.

Для замеров страницы используй `vt lh URL --min 90`, для нагрузки на свой стенд — `vt k6 run load.js`. Время команды смотри в `duration_ms`.
