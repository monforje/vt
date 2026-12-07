// Обёртка над chrome-devtools-mcp: пока клиент молчит VT_MCP_IDLE_SEC секунд (по умолчанию 90), MCP-сервер
// вместе с браузером убивается — chrome не висит в фоне и не жрёт CPU/RAM. На следующем запросе сервер
// запускается заново, клиенту повторно проигрывается initialize (его ответ глотается), так что сессия
// для клиента не рвётся. Состояние страниц между простоями теряется (--isolated и так одноразовый профиль).
// Конец stdin → завершение контейнера.
const { spawn } = require("node:child_process");
const readline = require("node:readline");

const IDLE_MS = (Number(process.env.VT_MCP_IDLE_SEC) || 90) * 1000;
const ARGS = process.argv.slice(2);
const REINIT_ID = "vt-reinit";

let child = null;
let ready = false; // child инициализирован (для перезапущенного — после ответа на REINIT_ID)
let queue = []; // строки, ждущие готовности child
let initMsg = null; // первый initialize клиента
let initedMsg = null; // notifications/initialized клиента
let last = Date.now();
// запросы клиента без ответа: id → время. Ответ или notifications/cancelled снимают запись, зависшие истекают через
// VT_MCP_PENDING_SEC (по умолчанию 300 с) — иначе один потерянный ответ навсегда держал бы chrome живым.
const pending = new Map();
const PENDING_MS = (Number(process.env.VT_MCP_PENDING_SEC) || 300) * 1000;
const idKey = (id) => JSON.stringify(id);

function send(line) {
  child.stdin.write(line + "\n");
}

function start(replay) {
  ready = !replay;
  child = spawn("chrome-devtools-mcp", ARGS, { stdio: ["pipe", "pipe", "inherit"] });
  const me = child;
  readline.createInterface({ input: me.stdout }).on("line", (line) => {
    if (me !== child) return;
    if (line.includes(REINIT_ID)) {
      let m;
      try { m = JSON.parse(line); } catch { m = null; }
      if (m && m.id === REINIT_ID) {
        if (initedMsg) send(initedMsg);
        ready = true;
        for (const q of queue) send(q);
        queue = [];
        return;
      }
    }
    let r = null;
    try { r = JSON.parse(line); } catch {}
    if (r && r.id !== undefined && r.method === undefined) pending.delete(idKey(r.id)); // ответ на запрос клиента
    last = Date.now();
    process.stdout.write(line + "\n");
  });
  me.on("exit", (code) => {
    if (me !== child) return; // убит нами из-за простоя
    process.exit(code ?? 0);
  });
  if (replay && initMsg) {
    const m = JSON.parse(initMsg);
    m.id = REINIT_ID;
    send(JSON.stringify(m));
  }
}

function stopIdle() {
  const old = child;
  child = null;
  ready = false;
  old.kill("SIGTERM");
  // --init (tini) в контейнере добьёт осиротевший chrome; на всякий случай — SIGKILL через 3 с
  setTimeout(() => { try { old.kill("SIGKILL"); } catch {} }, 3000).unref();
}

start(false);

readline.createInterface({ input: process.stdin }).on("line", (line) => {
  last = Date.now();
  let m = null;
  try { m = JSON.parse(line); } catch {}
  if (m && m.method === "initialize" && !initMsg) initMsg = line;
  if (m && m.method === "notifications/initialized") initedMsg = line;
  if (m && m.id !== undefined && m.method) pending.set(idKey(m.id), Date.now());
  if (m && m.method === "notifications/cancelled" && m.params) pending.delete(idKey(m.params.requestId));
  if (!child) start(true);
  if (ready) send(line);
  else queue.push(line);
}).on("close", () => {
  if (child) child.stdin.end();
  setTimeout(() => process.exit(0), 2000);
});

for (const s of ["SIGTERM", "SIGINT"]) {
  process.on(s, () => {
    if (child) child.kill(s);
    setTimeout(() => process.exit(0), 2000);
  });
}

setInterval(() => {
  const now = Date.now();
  for (const [k, t] of pending) if (now - t > PENDING_MS) pending.delete(k);
  if (child && ready && pending.size === 0 && now - last > IDLE_MS) stopIdle();
}, 5000).unref();
