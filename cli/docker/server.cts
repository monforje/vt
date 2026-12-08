// vt serve: долгоживущий браузер. Слушает 127.0.0.1:PORT (клиент работает через docker exec); задания идут по одному.
// Протокол: POST / {spec, cwd, env} → {code, out}. GET /status → состояние. Клиент — client.cts (его запускает `docker exec`).
// Живучесть: у каждого задания свой тайм-аут (spec.job_timeout, с), битое тело → 400, клиент ушёл → задание прерывается,
// браузер пересоздаётся каждые VT_RECYCLE_JOBS заданий и после зависшего, сервер сам выходит после VT_IDLE_MIN минут простоя.
const http = require('http');
const { execute, launch, closeAll } = require('./capture.cts');

const PORT = Number(process.env.VT_PORT || 9333);
const RECYCLE = Number(process.env.VT_RECYCLE_JOBS || 50);
const IDLE_MS = Number(process.env.VT_IDLE_MIN || 30) * 60000;
const started = Date.now();
let browser: any = null;
let launches = 0, jobsDone = 0, sinceLaunch = 0, queued = 0, lastActive = Date.now();
let running: any = null;
let curJob: any = null;
let restartAfterReply = false;
let queue: Promise<unknown> = Promise.resolve();
const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));
const TIMEOUT = Symbol('timeout');

async function dropBrowser() {
  const b = browser; browser = null; sinceLaunch = 0;
  if (b) await Promise.race([b.close().catch(() => {}), sleep(5000)]);
}
async function getBrowser() {
  if (browser && browser.isConnected() && sinceLaunch >= RECYCLE) await dropBrowser();
  if (!browser || !browser.isConnected()) { browser = await launch(); launches++; }
  sinceLaunch++;
  return browser;
}

async function runJob(job: any) {
  if (job.aborted) return;
  running = { cwd: job.cwd, since: Date.now(), cmd: job.spec.mode }; curJob = job;
  const limit = (Number(job.spec.job_timeout) || 180) * 1000;
  let timer: any;
  const p = (async () => { process.chdir(job.cwd); return await execute(await getBrowser(), job.spec, job.env); })();
  p.catch(() => {});
  const res: any = await Promise.race([p, new Promise(r => { timer = setTimeout(() => r(TIMEOUT), limit); })]);
  clearTimeout(timer);
  let out: any, code = 0;
  if (res === TIMEOUT) {
    out = { ok: false, kind: 'infra', error: `тайм-аут задания (${limit / 1000} с) в vt serve; браузер перезапущен` };
    await closeAll(); await dropBrowser();
    // зависшее задание должно отпустить глобальное состояние (spec, журналы, контексты); не отпустило за 5 с —
    // перезапускаем процесс после ответа клиенту, иначе его finally закроет контексты следующего задания
    const settled = await Promise.race([p.then(() => true, () => true), sleep(5000).then(() => false)]);
    if (!settled) restartAfterReply = true;
  } else out = res;
  if (out && out.ok === false) code = 1;
  running = null; curJob = null; jobsDone++; lastActive = Date.now();
  if (!job.aborted) { try { job.res.end(JSON.stringify({ code, out })); } catch {} }
  if (restartAfterReply) { console.log('vt-server: зависшее задание не завершилось — перезапуск процесса'); setTimeout(() => process.exit(1), 200); }
}

http.createServer((req: any, res: any) => {
  if (req.method === 'GET') {
    if (req.url === '/status') res.end(JSON.stringify({ up_s: Math.round((Date.now() - started) / 1000), jobs_done: jobsDone, queued, running, browser_launches: launches, jobs_since_launch: sinceLaunch, rss_mb: Math.round(process.memoryUsage().rss / 1048576) }));
    else res.end('ok');
    return;
  }
  let body = '';
  req.on('data', (c: string) => (body += c));
  req.on('end', () => {
    let msg: any;
    try { msg = JSON.parse(body); if (!msg || typeof msg.cwd !== 'string' || !msg.spec) throw new Error('нужны spec и cwd'); }
    catch (e: any) { res.statusCode = 400; res.end(JSON.stringify({ code: 1, out: { ok: false, kind: 'usage', error: 'vt-server: битое тело запроса: ' + String(e.message).split('\n')[0] } })); return; }
    const job: any = { ...msg, res, aborted: false };
    res.on('close', () => { if (!res.writableEnded) { job.aborted = true; if (curJob === job) closeAll(); } });
    queued++;
    queue = queue.then(async () => {
      queued--;
      try { await runJob(job); }
      catch (e: any) { running = null; try { res.end(JSON.stringify({ code: 1, out: { ok: false, kind: 'infra', error: String(e.message).split('\n')[0] } })); } catch {} }
    });
  });
}).listen(PORT, '127.0.0.1', () => console.log('vt-server ready'));

setInterval(() => {
  if (!running && !queued && Date.now() - lastActive > IDLE_MS) { console.log('vt-server: idle, выхожу'); dropBrowser().finally(() => process.exit(0)); }
}, 30000).unref();
