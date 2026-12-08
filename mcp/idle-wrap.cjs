// Только для opt-in idle. Закрываем всю MCP-сессию, не подменяя уже выданные pageId и состояние.
const { spawn } = require("node:child_process");
const { createInterface } = require("node:readline");
const { performance } = require("node:perf_hooks");

const idle = Number(process.env.VT_MCP_IDLE_SEC) * 1000;
const pendingTtl = Number(process.env.VT_MCP_PENDING_SEC ?? 300) * 1000;
if (!Number.isFinite(idle) || idle <= 0 || !Number.isFinite(pendingTtl) || pendingTtl <= 0) {
  console.error("vt mcp: idle wrapper requires positive VT_MCP_IDLE_SEC and VT_MCP_PENDING_SEC");
  process.exit(2);
}

const child = spawn("chrome-devtools-mcp", process.argv.slice(2), { stdio: ["pipe", "pipe", "inherit"] });
const pending = new Map();
let last = performance.now();
let stopped = false;
let killTimer;

// Наблюдаем JSON-RPC по строкам, а исходные байты передаём через pipe с backpressure.
function observe(stream, onMessage) {
  return createInterface({ input: stream, crlfDelay: Infinity }).on("line", (line) => {
    last = performance.now();
    let message;
    try { message = JSON.parse(line); } catch { return; }
    if (message && typeof message === "object") onMessage(message);
  });
}

const client = observe(process.stdin, (m) => {
  if (m.id !== undefined && typeof m.method === "string") pending.set(m.id, last);
  if (m.method === "notifications/cancelled") pending.delete(m.params?.requestId);
});
const server = observe(child.stdout, (m) => {
  if (m.id !== undefined && m.method === undefined) pending.delete(m.id);
});
process.stdin.pipe(child.stdin);
child.stdout.pipe(process.stdout, { end: false });

function stop(signal = false) {
  if (stopped) return;
  stopped = true;
  process.stdin.unpipe(child.stdin);
  child.stdin.end();
  if (signal) child.kill("SIGTERM");
  // При зависшем shutdown завершение wrapper завершит и контейнер с его браузером.
  killTimer = setTimeout(() => child.kill("SIGKILL"), 5500).unref();
}

client.on("close", () => stop());
for (const signal of ["SIGTERM", "SIGINT"]) process.on(signal, () => stop(true));
child.stdin.on("error", (error) => {
  if (error.code !== "EPIPE") console.error(`vt mcp: upstream stdin: ${error.message}`);
  stop(true);
});
child.on("error", (error) => console.error(`vt mcp: ${error.message}`));
child.on("close", (code) => {
  clearTimeout(killTimer);
  clearInterval(ticker);
  stopped = true;
  client.close();
  server.close();
  process.stdin.destroy();
  process.exitCode = code ?? 1;
});

const ticker = setInterval(() => {
  if (stopped) return;
  const now = performance.now();
  for (const [id, time] of pending) if (now - time >= pendingTtl) pending.delete(id);
  if (!pending.size && now - last >= idle) {
    console.error("vt mcp: idle timeout; browser session closed. Reconnect to start a new session.");
    // Upstream handles EOF and exits cleanly, even with a live browser.
    stop();
  }
}, Math.min(idle, 1000)).unref();
