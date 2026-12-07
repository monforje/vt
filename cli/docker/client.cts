// Клиент vt serve: node client.cts '<json-spec>' <cwd> <ENV_NAME…>. Печатает результат так же, как capture.cts (всегда JSON в stdout).
// Код выхода 97 — сервер недоступен (Rust уходит в холодный режим); иначе 0 (смысл результата — в самом JSON).
const http = require('http');
const [specJson, cwd, ...names] = process.argv.slice(2);
const env: Record<string, string | undefined> = {};
for (const n of names) env[n] = process.env[n];
const parsed = JSON.parse(specJson.startsWith('@') ? require('fs').readFileSync(specJson.slice(1), 'utf8') : specJson);
if (parsed.alive) setInterval(() => { try { if (Date.now() - require("fs").statSync(parsed.alive).mtimeMs > 8000) process.exit(5); } catch { process.exit(5); } }, 2000).unref();
const body = JSON.stringify({ spec: parsed, cwd, env });
const req = http.request({ host: '127.0.0.1', port: Number(process.env.VT_PORT || 9333), method: 'POST', path: '/' }, (res: any) => {
  let d = '';
  res.on('data', (c: string) => (d += c));
  res.on('end', () => {
    try { console.log(JSON.stringify(JSON.parse(d).out)); }
    catch { console.log(JSON.stringify({ ok: false, kind: 'infra', error: 'vt-server вернул не JSON' })); }
    process.exit(0);
  });
});
// 97 — только если сервер не принял соединение (задание не начиналось): Rust запустит его холодно.
// Обрыв посреди задания — ошибка infra: повторный прогон мог бы второй раз выполнить destructive-шаги.
req.on('error', (e: any) => {
  if (!sent && /ECONNREFUSED|ENOENT/.test(e.code || '')) { console.error('vt-server недоступен: ' + e.message); process.exit(97); }
  console.log(JSON.stringify({ ok: false, kind: 'infra', error: 'связь с vt-server оборвалась посреди задания: ' + e.message + ' (vt serve status; задание не повторялось)' }));
  process.exit(0);
});
let sent = false;
req.on('socket', (s: any) => s.on('connect', () => { sent = true; }));
req.end(body);
