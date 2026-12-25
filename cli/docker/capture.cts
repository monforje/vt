// Скрипт съёмки внутри образа (Node 24: TypeScript без сборки, type stripping; .cts = CommonJS, чтобы работал NODE_PATH).
// Холодный режим: node capture.cts '<json-spec>' → ОДНА строка JSON в stdout, файлы пишет в /work (= cwd на хосте).
// Серверный режим (vt serve): server.cts держит браузер и вызывает execute().
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');

let spec: any = {};
let jobEnv: Record<string, string | undefined> = process.env;

// Размер картинки по заголовку: PNG (IHDR) или JPEG (маркер SOFn).
const pngSize = (f: string) => {
  const b = fs.readFileSync(mapPath(f));
  if (b[0] === 0x89 && b[1] === 0x50) return { w: b.readUInt32BE(16), h: b.readUInt32BE(20) };
  for (let i = 2; i + 9 < b.length;) {
    if (b[i] !== 0xff) { i++; continue; }
    const m = b[i + 1];
    if (m >= 0xc0 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) return { w: b.readUInt16BE(i + 7), h: b.readUInt16BE(i + 5) };
    i += 2 + b.readUInt16BE(i + 2);
  }
  return { w: 0, h: 0 };
};

// Путь хоста внутри проекта → путь контейнера (serve на Windows монтирует home в /vt-home).
const windowsPaths = process.env.VT_WINDOWS_PATHS === '1';
const hostPath = (p: string) => windowsPaths ? p.replace(/^\\\\\?\\UNC\\/i, '\\\\').replace(/^\\\\\?\\/, '').replace(/\\/g, '/') : p;
function mapPath(p: string) {
  const h = hostPath(spec.host_cwd || '').replace(/\/$/, '');
  const n = hostPath(p);
  const host = windowsPaths ? h.toLowerCase() : h;
  const candidate = windowsPaths ? n.toLowerCase() : n;
  if (host && (candidate === host || candidate.startsWith(host + '/'))) return path.join(process.cwd(), n.slice(h.length));
  if (windowsPaths && /^(?:[a-z]:|\/\/)/i.test(n)) throw tagged('usage', `путь вне проекта: ${p}`);
  return n;
}

// Docker Desktop: loopback внутри VM — не loopback хоста. Переносим только host прямых HTTP(S) URL.
function hostUrl(u: string) {
  if (process.env.VT_DOCKER_DESKTOP !== '1') return u;
  try {
    const parsed = new URL(u);
    if (!['http:', 'https:'].includes(parsed.protocol) || !['localhost', '127.0.0.1', '[::1]'].includes(parsed.hostname)) return u;
    parsed.hostname = 'host.docker.internal';
    return parsed.href;
  } catch { return u; }
}

// Локальные стенды часто с самоподписанным CA.
const isLocal = (u: string) => { try { const h = new URL(u).hostname; return h === 'localhost' || h.endsWith('.localhost') || /^127\./.test(h) || h === '[::1]' || h === 'host.docker.internal'; } catch { return false; } };

// Считаем «живые» запросы страницы (документы, скрипты, fetch/xhr, картинки…). WebSocket/SSE/media не в счёте —
// поэтому SPA с вечными соединениями не заставляет ждать потолок, а быстрая страница не ждёт лишние 500 мс networkidle.
const COUNTED = new Set(['document', 'stylesheet', 'script', 'image', 'font', 'fetch', 'xhr']);
const pendingOf = new WeakMap<object, Set<any>>();
function trackPending(page: any) {
  const set = new Set<any>();
  pendingOf.set(page, set);
  page.on('request', (r: any) => { if (COUNTED.has(r.resourceType())) set.add(r); });
  const done = (r: any) => set.delete(r);
  page.on('requestfinished', done); page.on('requestfailed', done);
}

// DOM загружен и сеть притихла на `quiet` мс (потолок `ms`).
async function settle(page: any, ms = 2000, quiet = 250) {
  await page.waitForLoadState('domcontentloaded').catch(() => {});
  const set = pendingOf.get(page);
  if (!set) { await page.waitForLoadState('networkidle', { timeout: ms }).catch(() => {}); return; }
  const end = Date.now() + ms;
  let calm = Date.now();
  while (Date.now() < end) {
    if (set.size > 0) calm = Date.now();
    else if (Date.now() - calm >= quiet) return;
    await new Promise(r => setTimeout(r, 50));
  }
}

// Рамки с номерами по реальным координатам элементов. Возвращает [{selector,label,x,y,w,h}] (CSS px, от начала страницы).
async function highlight(page: any, list: any[]) {
  const found: any[] = [], missing: string[] = [];
  let n = 0;
  for (const h of list || []) {
    const o = typeof h === 'string' ? { selector: h } : h;
    const bb = await locator(page, o).boundingBox({ timeout: 3000 }).catch(() => null);
    if (!bb) { missing.push(o.selector); continue; }
    const [sx, sy] = await page.evaluate(() => [window.scrollX, window.scrollY]);
    found.push({ selector: o.selector, label: o.label === false || spec.no_numbers ? '' : String(o.label ?? ++n), color: o.color || '#e11d48',
      x: Math.round(bb.x + sx), y: Math.round(bb.y + sy), w: Math.round(bb.width), h: Math.round(bb.height) });
  }
  if (found.length) await page.evaluate(bs => {
    const root = document.createElement('div');
    root.id = '__vt_hl';
    root.style.cssText = 'position:absolute;left:0;top:0;width:0;height:0;z-index:2147483647;pointer-events:none';
    for (const b of bs) {
      const box = document.createElement('div');
      box.style.cssText = `position:absolute;left:${b.x - 3}px;top:${b.y - 3}px;width:${b.w + 6}px;height:${b.h + 6}px;border:3px solid ${b.color};border-radius:4px;box-sizing:border-box`;
      if (b.label) {
        const t = document.createElement('div');
        t.textContent = b.label;
        t.style.cssText = `position:absolute;left:-3px;top:-24px;min-width:22px;height:22px;padding:0 6px;box-sizing:border-box;border-radius:11px;background:${b.color};color:#fff;font:700 13px/22px sans-serif;text-align:center`;
        box.appendChild(t);
      }
      root.appendChild(box);
    }
    document.documentElement.appendChild(root);
  }, found);
  return { found, missing };
}
// Область вокруг элемента (+pad) в координатах документа, обрезанная по размерам страницы.
async function cropClip(page: any, selector: string, pad = 40) {
  const bb = await locator(page, norm(selector)).boundingBox({ timeout: 5000 }).catch((e:any) => {
    if (e.name === 'TimeoutError') return null;
    throw e;
  });
  if (!bb) return null;
  const [sx, sy, pw, ph] = await page.evaluate(() => [scrollX, scrollY, document.documentElement.scrollWidth, document.documentElement.scrollHeight]);
  const x = Math.max(0, Math.floor(bb.x + sx - pad)), y = Math.max(0, Math.floor(bb.y + sy - pad));
  return { x, y, width: Math.max(1, Math.min(pw - x, Math.ceil(bb.width + 2 * pad))), height: Math.max(1, Math.min(ph - y, Math.ceil(bb.height + 2 * pad))) };
}

// ${VAR} в значениях шага → переменные окружения контейнера (пробрасываются Rust-ом по имени, значения не попадают в argv).
const envsub = (v: any): any => typeof v === 'string' ? v.replace(/\$\{([A-Za-z_][A-Za-z0-9_]*)\}/g, (_, n) => jobEnv[n] ?? '')
  : Array.isArray(v) ? v.map(envsub) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, envsub(x)])) : v;

// Подсказка при сбое: что реально есть на экране (кнопки, ссылки, поля).
async function pageHints(page: any) {
  return page.evaluate(() => {
    const vis = e => {
      if (e.closest('[inert],[aria-hidden=true]')) return false;
      const r = e.getBoundingClientRect(), cs = getComputedStyle(e);
      return r.width > 0 && r.height > 0 && cs.visibility === 'visible';
    };
    const out = [];
    const groups = [[], [], []];
    for (const e of document.querySelectorAll('button,a[href],[role=button],[role=link],[role=tab],[role=menuitem],input:not([type=hidden]),select,textarea')) {
      const dialog = e.closest('dialog[open],[role=dialog],[role=alertdialog]');
      groups[dialog && vis(dialog) ? 0 : e.closest('main,[role=main]') ? 1 : 2].push(e);
    }
    for (const e of groups.flat()) {
      if (!vis(e)) continue;
      const tag = e.tagName.toLowerCase(), role = e.getAttribute('role');
      const text = (e.getAttribute('aria-label') || e.innerText || '').trim().replace(/\s+/g, ' ').slice(0, 50);
      if (['input', 'select', 'textarea'].includes(tag)) {
        const id = e.id ? '#' + e.id : e.name ? `[name=${e.name}]` : '';
        out.push(`${tag}${id}${e.type && tag === 'input' ? '(' + e.type + ')' : ''}${e.placeholder ? ' placeholder="' + e.placeholder.slice(0, 30) + '"' : ''}`);
      } else if (text) out.push(`${role || (tag === 'a' ? 'link' : tag)} "${text}"${e.id ? ' #' + e.id : ''}`);
      if (out.length >= 30) break;
    }
    return out;
  }).catch(() => []);
}

const unhighlight = (page: any) => page.evaluate(() => document.getElementById('__vt_hl')?.remove()).catch(() => {});
const { lintInPage, pageStateInPage, axe } = require('./inspect.cts');

// ── контексты задания: всё, что открыто, закрывается в finally (в vt serve браузер живёт долго — утечки недопустимы) ──
const jobCtxs = new Set<any>();
// Promise с потолком; таймер снимается, чтобы не держать процесс живым лишние секунды
function withTimeout(p: Promise<any>, ms: number) {
  let t: any;
  return Promise.race([p, new Promise(r => { t = setTimeout(r, ms); })]).finally(() => clearTimeout(t));
}
async function closeCtx(ctx: any, failed = false) {
  if (!ctx || ctx.__closed) return;
  ctx.__closed = true;
  jobCtxs.delete(ctx);
  if (ctx.__trace) await ctx.tracing.stop({ path: ctx.__trace }).catch(() => {});
  const videos = ctx.pages().map((p: any) => p.video()).filter(Boolean);
  await withTimeout(ctx.close().catch(() => {}), 5000);
  // видео нужно только при сбое (или video: always)
  if (videos.length && !failed && spec.video !== 'always') for (const v of videos) { const f = await v.path().catch(() => null); if (f) fs.rmSync(f, { force: true }); }
}
async function closeAll() { await Promise.all([...jobCtxs].map(c => closeCtx(c))); }
const tagged = (kind: string, msg: string) => Object.assign(new Error(msg), { kind });
const firstLine = (e: any) => String(e && e.message || e).split('\n')[0];
// Вид ошибки: явный (tagged) или по тексту Playwright — закрытый браузер/контекст это инфраструктура, а не шаг сценария.
const kindOf = (e: any, dflt = 'infra') => (e && e.kind) || (/Target page, context or browser has been closed|Browser has been closed|browser has disconnected|Target closed/i.test(String(e && e.message)) ? 'infra' : dflt);
const runDir = () => spec.run_dir || '.vt/flow';

// ── журналы задания: network.jsonl / console.jsonl / steps.jsonl в каталоге прогона ──
let netLog: any[] = [], conLog: any[] = [], stepLog: any[] = [];
// для проверок (expect_*) — отдельно: ошибки без потолка журнала (до 20000) и кольцо последних 2000 запросов
let errNet: any[] = [], errCon: any[] = [], recentNet: any[] = [], dropped = 0;
function logNet(e: any) {
  if (netLog.length < LOG_MAX) netLog.push(e); else dropped++;
  recentNet.push(e); if (recentNet.length > 2000) recentNet.shift();
  if ((e.status >= 400 || (e.error && !e.aborted)) && errNet.length < 20000) errNet.push(e);
}
function logCon(e: any) {
  if (conLog.length < LOG_MAX) conLog.push(e); else dropped++;
  if ((e.level === 'error' || e.level === 'pageerror') && errCon.length < 20000) errCon.push(e);
}
let curStep = 0;
const LOG_MAX = 5000;
function flushLogs() {
  if (!spec.run_dir) return;
  const w = (f: string, a: any[]) => { if (a.length) fs.writeFileSync(path.join(spec.run_dir, f), a.map(x => JSON.stringify(x)).join('\n') + '\n'); };
  try { fs.mkdirSync(spec.run_dir, { recursive: true }); w('network.jsonl', netLog); w('console.jsonl', conLog); w('steps.jsonl', stepLog); if (dropped) fs.appendFileSync(path.join(spec.run_dir, 'network.jsonl'), JSON.stringify({ truncated: dropped, note: 'журнал обрезан на ' + LOG_MAX + ' записях' }) + '\n'); } catch {}
}

// Протухший вход: сессия загружена из --auth, а страница оказалась на логине, хотя туда не просили.
// Страница входа: первый сегмент пути — login/signin/auth/sso/oauth/session (…/new), или последний — login/signin.
// /settings/auth/tokens и /admin/sso — не вход.
const isLoginPath = (p: string) => {
  const seg = p.toLowerCase().split('/').filter(Boolean);
  if (!seg.length) return false;
  const LOGIN = /^(log[-_]?in|sign[-_]?in)$/;
  if (LOGIN.test(seg[0]) || /^(sso|oauth2?)$/.test(seg[0])) return true;                 // /login, /sso/…, /oauth/…
  if (/^(auth(enticate)?|sessions?|accounts?|users?)$/.test(seg[0]) && seg[1] && /^(log[-_]?in|sign[-_]?in|new|authorize)$/.test(seg[1])) return true; // /auth/login, /session/new
  return seg[0] === 'auth' && seg.length === 1 || LOGIN.test(seg[seg.length - 1]);      // /auth, /app/login
};
const pathOf = (u: string) => { try { return new URL(u).pathname; } catch { return ''; } };
const authLoaded = () => !!(spec.storage_in && fs.existsSync(spec.storage_in));
const isStale = (page: any, requested?: string) => authLoaded() && isLoginPath(pathOf(page.url())) && !(requested && isLoginPath(pathOf(requested)));

// Путь обязан лежать внутри проекта (cwd): иначе контейнер падает с EACCES или пишет «в никуда».
// Возвращает путь для записи внутри контейнера (абсолютные пути хоста переводятся).
function inside(p: string, what: string) {
  const root = fs.realpathSync(process.cwd());
  let abs = path.resolve(process.cwd(), mapPath(p));
  try { abs = fs.realpathSync(abs); } catch { try { abs = path.join(fs.realpathSync(path.dirname(abs)), path.basename(abs)); } catch {} }
  if (abs !== root && !abs.startsWith(root + path.sep)) throw tagged('usage', `${what} вне проекта: ${p} (${what === 'путь' ? 'пишите внутрь рабочего каталога; в vt flow относительные out лежат в каталоге прогона .vt/runs/<id>/shots, а не в .vt/flow' : 'контейнер видит только рабочий каталог — положите файл внутрь него'})`);
  return abs;
}
function safeOut(p: string) {
  const abs = inside(p, 'путь');
  fs.mkdirSync(path.dirname(abs), { recursive: true });
  return abs;
}

// ── тема: colorScheme + (по конфигу проекта) ключ localStorage, атрибут или класс на <html> ──
function themeArgs(theme: string | null) {
  const cfg = spec.theme_cfg || {};
  const map = (o: any) => (o && o.values && o.values[theme as string] !== undefined ? o.values[theme as string] : theme);
  const a: any = { ls: { ...(spec.local_storage || {}) } };
  if (theme && cfg.storage && cfg.storage.key) a.ls[cfg.storage.key] = String(map(cfg.storage));
  if (theme && cfg.attr && cfg.attr.name) a.attr = { name: cfg.attr.name, value: String(map(cfg.attr)) };
  if (theme && cfg.class) a.cls = { all: Object.values(cfg.class.values || { dark: 'dark' }), value: (cfg.class.values || { dark: 'dark' })[theme] || '' };
  return a;
}
function initState(a: any) {
  try { for (const k of Object.keys(a.ls || {})) localStorage.setItem(k, a.ls[k]); } catch {}
  const apply = () => {
    const de = document.documentElement; if (!de) return;
    if (a.attr) de.setAttribute(a.attr.name, a.attr.value);
    if (a.cls) { for (const c of a.cls.all) if (c) de.classList.remove(c); if (a.cls.value) de.classList.add(a.cls.value); }
  };
  apply(); document.addEventListener('DOMContentLoaded', apply);
}
async function applyTheme(ctx: any, page: any, theme: string | null) {
  if (!theme) return;
  await ctx.addInitScript(initState, themeArgs(theme));
  if (page) await page.emulateMedia({ colorScheme: theme === 'dark' ? 'dark' : 'light' });
}

// Моки: [{url: glob | "re:…", method?, status?, json?, body?, headers?, delay?, abort?}] — состояния loading/error без поломки стенда.
async function addRoutes(target: any, routes: any[]) {
  for (const r of routes || []) {
    const pat = typeof r.url === 'string' && r.url.startsWith('re:') ? new RegExp(r.url.slice(3)) : r.url;
    await target.route(pat, async (route: any) => {
      if (r.method && route.request().method() !== String(r.method).toUpperCase()) return route.fallback();
      if (r.delay) await new Promise(res => setTimeout(res, r.delay));
      if (r.abort) return route.abort(typeof r.abort === 'string' ? r.abort : 'failed');
      if (r.passthrough) return route.continue();
      const body = r.json !== undefined ? JSON.stringify(r.json) : r.body ?? '';
      return route.fulfill({ status: r.status || 200, headers: { 'content-type': r.json !== undefined ? 'application/json' : 'text/plain', ...(r.headers || {}) }, body });
    }, r.times ? { times: r.times } : undefined);
  }
}

async function newCtx(browser: any, o: any) {
  const theme = o.theme || spec.theme || (spec.dark ? 'dark' : null);
  const st = o.storageState ?? (authLoaded() ? spec.storage_in : undefined);
  const opts: any = {
    viewport: { width: o.w, height: o.h },
    deviceScaleFactor: spec.scale || 1,
    colorScheme: theme === 'dark' ? 'dark' : 'light',
    reducedMotion: spec.motion ? 'no-preference' : 'reduce',
    ignoreHTTPSErrors: !!spec.insecure || (o.url ? isLocal(o.url) : isLocal(spec.base_url || '')),
    ...(st ? { storageState: st } : {}),
  };
  if (spec.headers) opts.extraHTTPHeaders = spec.headers;
  // При обрыве ответа Chromium может незаметно повторить POST на старом
  // HTTP/1.1-соединении. Не даём предыдущему запросу оставить такой сокет.
  // Тело отправляет сам браузер: в копии для route.fetch нет байтов файлов
  // из multipart. При HTTP/2 Chromium сам исключает Connection из заголовков.
  if (spec.guard_writes) {
    const headers = { ...spec.headers };
    for (const name of Object.keys(headers)) {
      if (name.toLowerCase() === 'connection') delete headers[name];
    }
    opts.extraHTTPHeaders = { ...headers, Connection: 'close' };
  }
  if (spec.offline) opts.offline = true;
  if (spec.video) opts.recordVideo = { dir: path.join(runDir(), 'video'), size: { width: o.w, height: o.h } };
  const ctx = await browser.newContext(opts);
  jobCtxs.add(ctx);
  ctx.__theme = theme;
  if (theme || spec.local_storage) await ctx.addInitScript(initState, themeArgs(theme));
  if (spec.init_script) await ctx.addInitScript({ content: spec.init_script });
  if (spec.cookies) await ctx.addCookies(spec.cookies).catch(() => {});
  if (spec.routes) await addRoutes(ctx, spec.routes);
  if (spec.trace && !o.noTrace) {
    await ctx.tracing.start({ screenshots: true, snapshots: true });
    ctx.__trace = path.join(runDir(), o.traceName || 'trace.zip');
  }
  return ctx;
}

const cap = (list: any[], x: any, n = 20) => { if (list.length < n) list.push(x); };
const emptyDiag = () => ({ console_errors: [], failed_requests: 0, http_errors: 0, aborted_requests: 0, http_error_list: [], failed_list: [] });
function trackDiag(page: any, item?: number, diag: any = emptyDiag(), actor?: string) {
  const tag = () => (item !== undefined ? { item } : { step: curStep, ...(actor ? {actor} : {}) });
  const listeners: any[] = [];
  const on = (event:string, fn:any) => { page.on(event, fn); listeners.push([event, fn]); };
  page.__vtDetach = () => { for (const [event, fn] of listeners) page.off(event, fn); delete page.__vtDetach; };
  on('console', (m: any) => {
    const level = m.type();
    if (level === 'error' && diag.console_errors.length < 3) diag.console_errors.push(m.text().slice(0, 200));
    if (level === 'error' || level === 'warning') logCon({ t: Date.now(), ...tag(), level, text: m.text().slice(0, 1000), source: m.location()?.url || '' });
  });
  on('pageerror', (e: any) => {
    if (diag.console_errors.length < 3) diag.console_errors.push(String(e.message).slice(0, 200));
    logCon({ t: Date.now(), ...tag(), level: 'pageerror', text: String(e.stack || e.message).slice(0, 1500) });
    diag.__newConsole = (diag.__newConsole || 0) + 1;
  });
  on('request', (r: any) => {
    r.__t = Date.now();
    r.__vt = tag();
    if (item === undefined && !/^(GET|HEAD|OPTIONS)$/.test(r.method())) {
      r.__op = { ...r.__vt, method:r.method(), path:pathOf(r.url()), outcome:'unknown' };
      (diag.operations ??= []).push(r.__op);
    }
  });
  on('requestfailed', (r: any) => {
    const error = r.failure()?.errorText || '';
    const aborted = /ERR_ABORTED|aborted|cancel/i.test(error);
    logNet({ t: Date.now(), ...(r.__vt || tag()), method: r.method(), url: r.url().slice(0, 500), type: r.resourceType(), error, aborted, ms: Date.now() - (r.__t || Date.now()) });
    if (aborted) { diag.aborted_requests++; return; } // отменённые запросы — не сбои
    diag.failed_requests++; cap(diag.failed_list, { method: r.method(), url: r.url().slice(0, 200), error });
  });
  on('response', (r: any) => {
    const q = r.request();
    if (q.__op) Object.assign(q.__op, { status:r.status(), outcome:'response' });
    logNet({ t: Date.now(), ...(q.__vt || tag()), method: q.method(), url: r.url().slice(0, 500), status: r.status(), type: q.resourceType(), ms: Date.now() - (q.__t || Date.now()) });
    if (r.status() >= 400) { diag.http_errors++; cap(diag.http_error_list, { method: q.method(), url: r.url().slice(0, 200), status: r.status(), type: q.resourceType() }); }
  });
  return diag;
}
const RETRY = /ERR_(NETWORK_CHANGED|CONNECTION_(RESET|CLOSED|REFUSED|TIMED_OUT)|NAME_NOT_RESOLVED|INTERNET_DISCONNECTED|EMPTY_RESPONSE|ADDRESS_UNREACHABLE)/;
async function gotoRetry(page: any, url: string, waitUntil: string, timeout: number) {
  for (let i = 1; ; i++) {
    try { return await page.goto(hostUrl(url), { waitUntil, timeout }); }
    catch (e: any) {
      if (i < 3 && RETRY.test(String(e.message))) { await new Promise(r => setTimeout(r, 500 * i)); continue; }
      throw tagged('page', `не открылась ${url}: ${firstLine(e)}`);
    }
  }
}

// Готовность страницы: settle по выбору, «нет лоадеров» (по умолчанию видимых [aria-busy=true]), свой селектор, fonts.ready + 2×rAF.
async function ready(page: any, warnings: string[], o: any = {}) {
  const r = { not: '[aria-busy="true"]', ...(spec.ready || {}), ...o };
  const t = r.timeout || 5000;
  if (r.settle ?? spec.settle) await settle(page, 10000, 500);
  if (r.not) {
    const ok = await page.waitForFunction((s: string) => ![...document.querySelectorAll(s)].some((e: any) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0; }), r.not, { timeout: t, polling: 100 }).then(() => true, () => false);
    if (!ok) warnings.push(`not_ready: ${r.not} не исчез за ${t / 1000} с`);
  }
  if (r.selector) {
    const ok = await page.locator(r.selector).filter({visible:true}).first().waitFor({ state: 'visible', timeout: t }).then(() => true, () => false);
    if (!ok) warnings.push(`not_ready: ${r.selector} не появился за ${t / 1000} с`);
  }
  await page.evaluate(async () => { try { await (document as any).fonts.ready; } catch {} await new Promise(res => requestAnimationFrame(() => requestAnimationFrame(res))); }).catch(() => {});
  if (spec.wait > 0) await page.waitForTimeout(spec.wait);
}
async function pageState(page: any, warnings: string[]) {
  const s = await page.evaluate(pageStateInPage).catch(() => null);
  if (!s) return;
  if (s.overlay) warnings.push(`dev_error_overlay: ${s.overlay.selector}: ${s.overlay.text}`);
  if (s.blank_dom) warnings.push('blank_dom');
}

// Снимок: элемент / кроп вокруг элемента / окно / вся страница. --full учитывает внутренний скролл (прокручивается main, а не документ).
async function shoot(page: any, o: any, out: string, warnings: string[]) {
  const base = { path: out, animations: 'disabled', caret: 'hide', timeout: 15000 };
  // Прямоугольники в пикселях файла, с началом в левом верхнем углу кадра.
  async function frame(options: any, element?: any) {
    const result: any = {};
    if (o.anchors) {
      const [sx, sy, scale] = await page.evaluate(() => [scrollX, scrollY, devicePixelRatio]);
      const origin = element ? await element.boundingBox() :
        options.fullPage ? {x:(options.clip?.x || 0) - sx, y:(options.clip?.y || 0) - sy} : {x:0, y:0};
      if (!origin) throw tagged('step', 'элемент снимка скрыт');
      result.anchors = Object.create(null);
      result.anchor_units = 'image_px';
      for (const [key, value] of Object.entries(o.anchors)) {
        const target = norm(value);
        const l = locator(page, target);
        if (!(await l.count())) { warnings.push('anchor_missing: ' + key); continue; }
        const box = await l.boundingBox({timeout:1000}).catch(async (e:any) => { throw await explain(page, target, e); });
        if (!box) { warnings.push('anchor_missing: ' + key); continue; }
        result.anchors[key] = { x:Math.round((box.x - origin.x) * scale), y:Math.round((box.y - origin.y) * scale),
          w:Math.round(box.width * scale), h:Math.round(box.height * scale) };
      }
    }
    if (element) await element.screenshot(base);
    else await page.screenshot({ ...base, ...options });
    if (result.anchors) {
      const {w,h} = pngSize(out);
      for (const [key, b] of Object.entries<any>(result.anchors)) {
        if (b.x >= w || b.y >= h || b.x + b.w <= 0 || b.y + b.h <= 0) {
          delete result.anchors[key];
          warnings.push('anchor_outside: ' + key);
        }
      }
    }
    return result;
  }
  if (o.selector) {
    const element = locator(page, o);
    if (o.anchors) await element.scrollIntoViewIfNeeded();
    return frame({}, element);
  }
  if (o.crop_around) {
    const clip = await cropClip(page, o.crop_around, o.pad);
    if (clip) return frame({fullPage:true, clip});
    warnings.push('crop_target_missing: ' + o.crop_around + ' (снят экран целиком)');
    return frame({});
  }
  if (!o.full) return frame({});
  const inner = await page.evaluate(() => {
    const de = document.documentElement;
    if (de.scrollHeight > innerHeight + 2) return null; // прокручивается документ — штатный fullPage справится
    let best: any = null, area = 0;
    for (const e of document.querySelectorAll('body *') as any) {
      const cs = getComputedStyle(e);
      if (!/(auto|scroll|overlay)/.test(cs.overflowY) || e.scrollHeight <= e.clientHeight + 2) continue;
      const r = e.getBoundingClientRect();
      if (r.width >= innerWidth * 0.4 && r.height >= innerHeight * 0.3 && r.width * r.height > area) { best = e; area = r.width * r.height; }
    }
    return best ? { extra: best.scrollHeight - best.clientHeight, tag: best.tagName.toLowerCase() + (best.id ? '#' + best.id : '') } : null;
  });
  if (!inner) return frame({fullPage:true});
  const vp = page.viewportSize();
  const h = Math.min(vp.height + inner.extra, 16000);
  warnings.push(`inner_scroll_container: ${inner.tag} (окно растянуто до ${h}px на время снимка)`);
  await page.setViewportSize({ width: vp.width, height: h });
  await page.evaluate(() => new Promise(res => requestAnimationFrame(() => requestAnimationFrame(res))));
  try { return await frame({}); } finally { await page.setViewportSize(vp); }
}

// Проверка сессии до работы: auth.check из профиля (GET url → ожидаемый код). Протухла — не тратим время на страницы.
async function authPrecheck(browser: any) {
  const c = spec.auth_check;
  if (!c || !c.url || !authLoaded() || spec.allow_stale) return null; // allow_stale: сценарий входит сам
  const ctx = await newCtx(browser, { w: 800, h: 600, url: c.url, noTrace: true });
  try {
    const st = await ctx.request.get(hostUrl(c.url), { timeout: 5000, maxRedirects: 0 }).then((r: any) => r.status()).catch((e: any) => 'error: ' + firstLine(e));
    if (st === (c.expect || 200)) return null;
    return `сессия протухла: ${c.url} вернул ${st}, ожидалось ${c.expect || 200}`;
  } finally { await closeCtx(ctx); }
}

async function open(browser: any, o: any, item?: number) {
  const ctx = await newCtx(browser, o);
  try {
    const page = await ctx.newPage();
    const diag = trackDiag(page, item);
    trackPending(page);
    const resp = await gotoRetry(page, o.url, 'load', 30000);
    const warnings: string[] = [];
    await ready(page, warnings);
    if (isStale(page, o.url)) warnings.push('auth_stale');
    await pageState(page, warnings);
    return { ctx, page, diag, status: resp ? resp.status() : null, warnings };
  } catch (e) { await closeCtx(ctx, true); throw e; }
}

// Параллельно, но не больше n контекстов сразу; порядок результатов сохраняется.
async function pool<T, R>(items: T[], n: number, fn: (x: T, i: number) => Promise<R>): Promise<R[]> {
  const out: R[] = new Array(items.length);
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (next < items.length) { const i = next++; out[i] = await fn(items[i], i); }
  }));
  return out;
}

async function inspect(page: any, o: any, res: any) {
  if (o.lint) res.lint = await runLint(page, typeof o.lint === 'object' ? o.lint : {}).catch((e: any) => [{ rule: 'lint_error', text: firstLine(e) }]);
  if (o.a11y) res.a11y = await axe(page, typeof o.a11y === 'object' ? o.a11y : {}).catch((e: any) => [{ id: 'axe_error', impact: 'critical', help: firstLine(e), nodes: 0 }]);
}

const runLint = (page: any, o: any) => page.evaluate(lintInPage, { ...o, ignore: spec.lint_ignore || [] });

async function shots(browser: any) {
  let stateSaved = false;
  const results = await pool<any, any>(spec.items, spec.concurrency || 2, async (it: any, i: number) => {
    let o: any;
    try {
      if (it.nth === null) delete it.nth;
      o = await open(browser, { ...it, traceName: `trace-${i + 1}.zip` }, i);
      const out = safeOut(it.out);
      const { page, diag, status, warnings } = o;
      const res: any = { url: it.url, final_url: page.url(), theme: it.theme || spec.theme || (spec.dark ? 'dark' : 'light'), viewport: `${it.w}x${it.h}` };
      await inspect(page, { lint: it.lint ?? spec.lint, a11y: it.a11y ?? spec.a11y }, res);
      const hlList = [...(it.highlight || []), ...((res.lint || []).filter((v: any) => v.selector).slice(0, spec.lint_highlight ?? 0).map((v: any) => ({ selector: v.selector, color: '#f59e0b' })))];
      const hl = await highlight(page, hlList);
      await shoot(page, it, out, warnings);
      // состояние пишет только первый удачный кадр: параллельные записи в один файл портят JSON
      if (spec.storage_out && spec.save_state && !warnings.includes('auth_stale') && !stateSaved) { stateSaved = true; await o.ctx.storageState({ path: spec.storage_out }).catch(() => {}); }
      return { ...res, file: it.out, ...pngSize(out), status, title: await page.title(), ...diag, warnings,
        highlights: hl.found, highlight_missing: hl.missing };
    } catch (e: any) {
      if (o) o.failed = true;
      if (o && it.selector) e = await explain(o.page, it, e);
      return { url: it.url, error: firstLine(e), kind: kindOf(e), failed:e.details, warnings: [] };
    } finally { if (o) await closeCtx(o.ctx, !!o.failed); }
  });
  return { ok: true, shots: results };
}

const INTERACTIVE = /^\s*- (button|link|textbox|checkbox|radio|combobox|slider|switch|tab|menuitem|searchbox|spinbutton|option)\b/;

function compactDom(root, depthMax) {
  const KEEP = ['id', 'class', 'role', 'aria-label', 'data-testid', 'href', 'type', 'name', 'placeholder', 'alt', 'for'];
  const SKIP = new Set(['script', 'style', 'noscript', 'template', 'svg', 'link', 'meta', 'head']);
  const lines = [];
  const walk = (el, d) => {
    const tag = el.tagName.toLowerCase();
    if (SKIP.has(tag) || getComputedStyle(el).display === 'none') return;
    const attrs = KEEP.filter(a => el.hasAttribute(a)).map(a => `${a}="${(el.getAttribute(a) || '').slice(0, 40)}"`).join(' ');
    const own = [...el.childNodes].filter(n => n.nodeType === 3).map(n => n.textContent.trim()).filter(Boolean).join(' ').slice(0, 80);
    lines.push('  '.repeat(d) + `<${tag}${attrs ? ' ' + attrs : ''}>${own ? ' ' + own : ''}`);
    if (d < depthMax) for (const c of el.children) walk(c, d + 1);
  };
  walk(root, 0);
  return lines.join('\n');
}

// Снимок виртуализированного списка показывает только существующий DOM.
function scrollableIn(root: Element) {
  const out: { selector: string; top: number; height: number; scroll_height: number }[] = [];
  for (const el of new Set([root, ...root.querySelectorAll('*')])) {
    if (out.length >= 8) break;
    if (!el.clientWidth || !el.clientHeight || el.scrollHeight <= el.clientHeight + 2 || getComputedStyle(el).visibility !== 'visible') continue;
    if (!/^(auto|scroll|overlay)$/.test(getComputedStyle(el).overflowY)) continue;
    const selector = el.id ? '#' + CSS.escape(el.id) : el.localName;
    out.push({ selector, top: Math.round(el.scrollTop), height: el.clientHeight, scroll_height: el.scrollHeight });
  }
  return out;
}

async function snap(browser: any) {
  let failedSnap = false;
  const { ctx, page, status, diag, warnings } = await open(browser, { url: spec.url, w: spec.w, h: spec.h });
  try {
    const loc = locator(page, { selector: spec.selector || 'body', nth: spec.nth ?? undefined });
    let text;
    if (spec.dom) text = await loc.evaluate(compactDom, spec.depth || 12);
    else {
      text = await loc.ariaSnapshot();
      if (spec.interactive) text = text.split('\n').filter((l: string) => INTERACTIVE.test(l)).join('\n');
    }
    const max = spec.max_chars || 8000, full = text.length;
    if (spec.storage_out && spec.save_state && !warnings.includes('auth_stale')) await ctx.storageState({ path: spec.storage_out }).catch(() => {});
    return { ok: true, url: spec.url, final_url: page.url(), title: await page.title(), status, chars: full, truncated: full > max, text: text.slice(0, max), warnings, ...diag, scrollable: await loc.evaluate(scrollableIn) };
  } catch (e:any) {
    failedSnap = true;
    if (spec.selector) e = await explain(page, {...spec, nth:spec.nth ?? undefined}, e);
    if (e.details) return {ok:false,failed:{...e.details,kind:e.kind,message:firstLine(e)},warnings};
    throw e;
  } finally { await closeCtx(ctx, failedSnap); }
}

// lint / a11y страницы: нарушения + кадр с рамками вокруг них.
async function inspectMode(browser: any) {
  const o = await open(browser, { url: spec.url, w: spec.w, h: spec.h });
  try {
    const { page, diag, status, warnings } = o;
    const res: any = {};
    await inspect(page, { lint: spec.lint, a11y: spec.a11y }, res);
    let file;
    if (spec.out) {
      const outC = safeOut(spec.out);
      const boxes = [...(res.lint || []).filter((v: any) => v.selector).slice(0, 12).map((v: any, i: number) => ({ selector: v.selector, label: String(i + 1), color: '#f59e0b' })),
        ...(res.a11y || []).flatMap((v: any) => v.targets || []).slice(0, 8).map((s: string) => ({ selector: s, label: 'a', color: '#7c3aed' }))];
      const hl = await highlight(page, boxes);
      await shoot(page, { full: spec.full }, outC, warnings);
      file = { file: spec.out, ...pngSize(outC), highlights: hl.found };
    }
    return { ok: true, url: spec.url, final_url: page.url(), title: await page.title(), status, ...res, ...(file || {}), warnings, ...diag };
  } catch (e) { o.failed = true; throw e; } finally { await closeCtx(o.ctx, !!o.failed); }
}

// ── flow / guide: декларативный сценарий (goto, fill, click, wait_for, shot…) ──
const esc = (s: any) => String(s ?? '').replace(/[&<>"]/g, (c: string) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' } as any)[c]);
const norm = (v: any) => (typeof v === 'string' ? { selector: v } : v || {});

const { locator, hasText, explain } = require('./locators.cts');

async function guideOut(browser, g, title, shotsDone) {
  const pages = g.pages ?? shotsDone.map((s:any, i:number) => ({
    title:s.title || 'Шаг ' + (i+1), role:s.actor, shots:[{step:s.step, caption:s.caption}]
  }));
  if (!Array.isArray(pages) || !pages.length) throw tagged('usage', 'guide: нужен список pages');
  const section = (p:any, i:number) => esc(p.title || 'Шаг ' + (i+1));
  const links = pages.map((p:any,i:number) => '<a href="#p' + i + '">' + (i+1) + '. ' +
    (p.role ? esc(p.role) + ' · ' : '') + section(p,i) + '</a>').join('');
  function figure(item:any) {
    const o = typeof item === 'string' ? {file:item} : item;
    const found = shotsDone.filter((s:any) => o.step !== undefined ? s.step === o.step :
      path.basename(mapPath(s.file)) === o.file || s.file === o.file);
    if (found.length !== 1) throw tagged('usage','guide: нужен один кадр ' + (o.file ?? o.step) + ', найдено ' + found.length);
    const s = found[0];
    const data = fs.readFileSync(inside(s.file, 'кадр'));
    const mime = data[0] === 0xff ? 'jpeg' : 'png';
    const pins = (o.markers || []).map((key:string,j:number) => {
      const box = s.anchors?.[key];
      if (!box || !Number.isFinite(box.x) || !Number.isFinite(box.y)) throw tagged('usage','guide: нет координат ' + key);
      const x = Math.max(0, Math.min(100, 100 * box.x/s.w));
      const y = Math.max(0, Math.min(100, 100 * (box.y + box.h/2)/s.h));
      const left = x >= 7 ? 'calc(' + x + '% - 18px)' : 'calc(' + 100 * (box.x + box.w)/s.w + '% + 18px)';
      return '<b style="left:clamp(12px,' + left + ',calc(100% - 12px));top:' + y + '%">' + (j+1) + '</b>';
    }).join('');
    const caption = o.caption ?? s.caption;
    return '<figure><div class="frame"><img alt="' + esc(caption || s.title) + '" src="data:image/' + mime + ';base64,' +
      data.toString('base64') + '">' + pins + '</div>' + (caption ? '<figcaption>' + esc(caption) + '</figcaption>' : '') + '</figure>';
  }
  const toc = g.toc ?? !!g.pages;
  const body = pages.map((p:any, i:number) => {
    if (!Array.isArray(p.shots) || !p.shots.length) throw tagged('usage','guide: у страницы ' + (i+1) + ' нет shots');
    const height = Math.max(145, Math.floor(830 / p.shots.length) - 62);
    return '<section id="p' + i + '" style="--limit:' + height + 'px">' + (toc ? '<a class="back" href="#toc">К оглавлению</a>' : '') +
      (p.role ? '<small>' + esc(p.role) + '</small>' : '') + '<h2><span>' + (i+1) + '</span>' + section(p,i) + '</h2>' +
      (p.warning ? '<aside>' + esc(p.warning) + '</aside>' : '') + p.shots.map(figure).join('') + '</section>';
  }).join('');
  const html = `<!doctype html><html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${esc(title)}</title>
    <style>
    body{font:15px/1.5 'DejaVu Sans',sans-serif;color:#192d3e;max-width:900px;margin:auto;padding:24px}
    h1{font-size:27px;margin:0 0 24px} h2{font-size:20px;margin:6px 0 15px}
    section{margin:32px 0} figure{margin:14px 0 20px;break-inside:avoid}
    small,a{color:#006c69} a{text-decoration:underline;text-underline-offset:3px}
    nav a{display:block;margin:8px 0}.back{float:right;font-size:12px}
    aside{padding:10px 14px;background:#fff5da;border-left:4px solid #bf7800}
    .frame{display:inline-block;position:relative;max-width:100%}
    img{display:block;max-width:100%;outline:1px solid #d2dee5}
    span,b{background:#006c69;color:white;border-radius:50%;width:28px;height:28px;display:inline-flex;align-items:center;justify-content:center;font-size:14px;margin-right:10px}
    b{position:absolute;background:#b72e3a;transform:translate(-50%,-50%);box-shadow:0 0 0 2px white}
    figcaption{font-size:14px;white-space:pre-line}
    @media print{body{padding:0}img{max-height:var(--limit)}section{margin:0 0 18px;break-inside:avoid}
      ${g.pages ? (toc ? 'section' : 'section+section') + '{break-before:page}' : ''}}
    </style><h1 id="toc">${esc(title)}</h1>${toc ? '<nav>' + links + '</nav>' : ''}${body}</html>`;
  const out = safeOut(g.out);
  if (/\.html?$/i.test(g.out)) { fs.writeFileSync(out, html); return g.out; }
  const ctx = await browser.newContext();
  jobCtxs.add(ctx);
  try {
    const page = await ctx.newPage();
    await page.setContent(html, { waitUntil: 'load', timeout: 60000 });
    await page.pdf({ path: out, format: 'A4', printBackground: true, margin: { top: '15mm', bottom: '15mm', left: '12mm', right: '12mm' } });
  } finally { await closeCtx(ctx); }
  return g.out;
}

// Плагины шагов: .vt/plugins/<step>.js → module.exports = async ({page, ctx, args, vars, warn, step}) => значение
function loadPlugins() {
  const out: Record<string, any> = {};
  for (const p of spec.plugins || []) {
    try {
      const m: any = { exports: {} };
      new Function('module', 'exports', 'require', '__filename', p.source)(m, m.exports, require, p.file || p.name);
      const fn = typeof m.exports === 'function' ? m.exports : m.exports.run || m.exports.step || m.exports[p.name];
      if (typeof fn !== 'function') throw new Error('модуль должен экспортировать функцию');
      out[p.name] = fn;
    } catch (e: any) { throw tagged('usage', `плагин ${p.name}: ${firstLine(e)}`); }
  }
  return out;
}

const STEPS = 'actor goto fill press select check uncheck hover click dblclick type wait wait_for wait_http wait_for_stable scroll_into_view expect_text expect_visible expect_hidden expect_value expect_focused expect_url expect_request expect_no_console_errors expect_no_http_errors set_storage set_viewport set_theme route unroute offline upload eval script save_auth snap shot lint a11y matrix';
const META = new Set(['destructive', 'note', 'soft', 'name', 'timeout', 'on_error']);
const KNOWN = new Set(STEPS.split(' '));
const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;

async function flow(browser: any, session?: any) {
  const [w, h] = (spec.viewport || '1280x800').split('x').map(Number);
  const base = envsub(spec.base_url);
  const url = (u: string) => (base ? new URL(u, base.endsWith('/') ? base : base + '/').href.replace(/^(https?:\/\/[^/]+)\/\//, '$1/') : u);
  const abs = (u: string) => (/^[a-z]+:\/\//i.test(u) ? u : url(u));
  const outDir = spec.out_dir || path.join(runDir(), 'shots');
  fs.mkdirSync(runDir(), { recursive: true });
  const plugins = loadPlugins();
  const hasWrites = (steps:any[]):boolean => steps.some(s => s.destructive || (s.matrix?.steps && hasWrites(s.matrix.steps)));
  spec.guard_writes = !!session || hasWrites(spec.steps);
  const tabs: Map<string, any> = session?.tabs || new Map();
  const diag = emptyDiag();
  let actor = session?.active || '', page: any, ctx: any, failed: any = null;
  async function switchTo(name: string) {
    let entry = tabs.get(name);
    const profile = name ? spec.actors?.[name] : null;
    if (!entry) {
      if (name && !profile) throw tagged('usage', 'неизвестный actor ' + name);
      const context = await newCtx(browser, { w, h, storageState: profile?.storage_in,
        traceName: name ? 'trace-' + tabs.size + '.zip' : 'trace.zip' });
      const tab = await context.newPage();
      trackPending(tab);
      entry = { ctx:context, page:tab, auth:profile?.auth || spec.auth };
      tabs.set(name, entry);
    } else if (!spec.session_op && (name ? !profile || profile.auth !== entry.auth : spec.auth !== entry.auth)) {
      throw tagged('usage', 'нельзя менять профиль активной роли ' + name);
    }
    actor = name;
    ({page, ctx} = entry);
    if (!page.__vtDetach) trackDiag(page, undefined, diag, name);
    page.setDefaultTimeout(spec.timeout || 15000);
  }
  try {
    for (const [name, tab] of tabs) {
      jobCtxs.add(tab.ctx);
      trackDiag(tab.page, undefined, diag, name);
    }
    await switchTo(actor);
    if (session) session.used = true;
    safeOut(path.join(outDir, '.keep'));
    const done: any[] = [], texts: any[] = [], warnings: string[] = [], values: any[] = [], lints: any[] = [], a11ys: any[] = [], soft: any[] = [];
    const vars: Record<string, any> = { ...session?.vars, ...(spec.vars || {}) };
    const start = (spec.from_step || 1) - 1;
    let idx = start, stopped: any = null, lastGoto = '', saved = false;
    let matrixTag: any = null;
    // {{name}} — переменные сценария, в том числе значения из eval/script с `as:`
    const tpl = (v: any): any => typeof v === 'string' ? v.replace(/\{\{\s*([A-Za-z_][\w.]*)\s*\}\}/g, (m, n) => (vars[n] !== undefined ? String(vars[n]) : m))
      : Array.isArray(v) ? v.map(tpl) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, tpl(x)])) : v;
    const saveState = async () => { if (spec.storage_out) { await ctx.storageState({ path: spec.storage_out }); saved = true; } };
    // протухший вход: сессия из --auth загружена, а нас бросило на логин. Сценарий без своих шагов входа (allow_stale) дальше не идёт
    const checkStale = () => {
      const stale = actor ? tabs.get(actor)?.auth && isLoginPath(pathOf(page.url())) && !isLoginPath(pathOf(lastGoto)) : isStale(page, lastGoto);
      if (!stale) return;
      if (!warnings.includes('auth_stale')) warnings.push('auth_stale');
      if (!spec.allow_stale) throw tagged('auth_stale', `сессия из --auth протухла: страница ушла на ${pathOf(page.url())} (войдите заново: vt login <профиль> или vt flow <вход.yaml> --auth <профиль> --save-auth; если сценарий сам входит — allow_stale: true)`);
    };
    const loc = async (o: any, st: any) => {
      const l = locator(page, o);
      const timeout = Math.min(st.timeout || o.timeout || spec.timeout || 15000, spec.attach_timeout || 5000);
      await l.waitFor({ state: 'attached', timeout });
      return l;
    };
    const poll = async (fn: () => Promise<boolean>, t: number) => { const end = Date.now() + t; while (Date.now() < end) { if (await fn()) return true; await page.waitForTimeout(100); } return fn(); };
    const reqMatch = (o: any) => (e: any) => (!o.method || e.method === String(o.method).toUpperCase()) && (!o.path || pathOf(e.url).includes(o.path) || e.url.includes(o.path)) && (!o.url || new RegExp(o.url).test(e.url)) && (o.status === undefined || e.status === o.status);
    const marks = new Map<string, { http:number, console:number }>();

    async function step(act: string, v: any, st: any) {
      if (!marks.has(actor)) marks.set(actor, {http:0, console:0});
      const mark = marks.get(actor)!;
      switch (act) {
        case 'actor': await switchTo(v); lastGoto = ''; break;
        case 'goto': lastGoto = abs(typeof v === 'string' ? v : v.url); await gotoRetry(page, lastGoto, 'domcontentloaded', 30000); await settle(page); checkStale(); break;
        case 'fill': await (await loc(v, st)).fill(String(v.value ?? '')); break;
        case 'type': await (await loc(v, st)).pressSequentially(String(v.text ?? v.value ?? ''), { delay: v.delay ?? 20 }); break;
        case 'press': {
          if (v.selector) await (await loc(v, st)).press(v.key);
          else await page.keyboard.press(typeof v === 'string' ? v : v.key);
          await settle(page, 800); checkStale(); break;
        }
        case 'select': await (await loc(v, st)).selectOption(v.value); break;
        case 'check': case 'uncheck': case 'hover': case 'click': case 'dblclick': {
          const started = Date.now();
          const l = await loc(norm(v), st);
          await l[act]({ timeout: Math.max(1, (st.timeout || spec.timeout || 15000) - (Date.now() - started)) });
          if (act === 'hover') await page.waitForTimeout(200);
          if (act === 'click' || act === 'dblclick') { await settle(page); checkStale(); }
          break;
        }
        case 'wait': await page.waitForTimeout(typeof v === 'number' ? v : norm(v).ms || 500); break;
        case 'wait_for': {
          const o = norm(v);
          if (o.url) await page.waitForURL(hostUrl(o.url), { timeout: o.timeout });
          else {
            const l = locator(page, o);
            if (o.nth !== undefined && ['hidden','detached'].includes(o.state)) await l.waitFor({state:'attached', timeout:o.timeout});
            await l.waitFor({state:o.state || 'visible', timeout:o.timeout});
          }
          break;
        }
        case 'wait_http': { // ждать готовности стенда: GET url, пока не 2xx/3xx (по умолчанию до 60 с)
          const o = typeof v === 'string' ? { url: v } : v; const end = Date.now() + (o.timeout || 60000);
          let ok = false;
          while (Date.now() < end && !ok) { ok = await ctx.request.get(hostUrl(abs(o.url)), { timeout: 5000 }).then((r: any) => r.status() < 400).catch(() => false); if (!ok) await new Promise(r => setTimeout(r, 1000)); }
          if (!ok) throw tagged('page', `${o.url} не ответил за ${(o.timeout || 60000) / 1000} с`);
          break;
        }
        case 'wait_for_stable': { // рамка элемента не меняется ms миллисекунд (анимации, догрузка)
          const o = norm(v); const l = await loc({ selector: 'body', ...o }, st); const need = o.ms || 500; const end = Date.now() + (o.timeout || 10000);
          let prev = '', since = Date.now();
          while (Date.now() < end) { const b = JSON.stringify(await l.boundingBox()); if (b !== prev) { prev = b; since = Date.now(); } else if (Date.now() - since >= need) return; await page.waitForTimeout(50); }
          throw new Error(`wait_for_stable: ${o.selector || 'body'} не успокоился за ${(o.timeout || 10000) / 1000} с`);
        }
        case 'scroll_into_view': await (await loc(norm(v), st)).scrollIntoViewIfNeeded(); await page.waitForTimeout(100); break;
        case 'expect_visible': case 'expect_hidden': {
          const o = norm(v);
          const timeout = o.timeout || st.timeout || spec.timeout || 5000;
          const l = locator(page, o);
          if (o.nth !== undefined) await l.waitFor({ state: 'attached', timeout });
          await l.waitFor({ state: act === 'expect_hidden' ? 'hidden' : 'visible', timeout });
          break;
        }
        case 'expect_text': {
          const o = typeof v === 'string' ? { text: v } : v;
          const timeout = o.timeout || st.timeout || spec.timeout || 5000;
          const scope = locator(page, { selector: 'body', ...o });
          if (!(await poll(() => scope.evaluate(hasText, { text: o.text, visible: o.visible, exact: o.exact }, {timeout}), timeout))) {
            throw new Error('expect_text: текст «' + o.text + '» не найден' + (o.visible === false ? '' : ' среди видимых элементов'));
          }
          break;
        }
        case 'expect_value': {
          const l = await loc(v, st);
          const state = () => l.evaluate((e: any) => ({ masked: e.type === 'password', value: e.matches('input,select,textarea') ? e.value : e.textContent || '' }));
          let got: any;
          const ok = await poll(async () => {
            got = await state();
            return v.contains !== undefined ? got.value.includes(String(v.contains)) : got.value === String(v.value ?? '');
          }, v.timeout || st.timeout || spec.timeout || 5000);
          if (!ok) throw new Error('expect_value: ' + (got.masked ? 'значение пароля не совпало' : 'получено «' + got.value + '», ожидалось ' + (v.contains !== undefined ? 'содержит «' + v.contains + '»' : '«' + (v.value ?? '') + '»')));
          break;
        }
        case 'expect_focused': {
          const o = norm(v), l = await loc(o, st);
          if (!(await poll(() => l.evaluate((e: any) => e === document.activeElement), o.timeout || st.timeout || 3000))) throw new Error('expect_focused: нет фокуса');
          break;
        }
        case 'expect_url': { const o = typeof v === 'string' ? { contains: v } : v; if (!(await poll(async () => (o.regex ? new RegExp(o.regex).test(page.url()) : page.url().includes(o.contains)), o.timeout || 5000))) throw new Error(`expect_url: ${page.url()} не соответствует ${o.regex || o.contains}`); break; }
        case 'expect_request': { // в журнале сети есть запрос {method, path|url, status}; ждём до timeout
          const o = typeof v === 'string' ? { path: v } : v; const matches = reqMatch(o); const m = (e:any) => (!actor || e.actor === actor) && matches(e);
          if (!(await poll(async () => recentNet.some(m) || netLog.some(m), o.timeout || 5000))) throw new Error(`expect_request: нет запроса ${JSON.stringify(o)} (последние: ${recentNet.slice(-5).map(e => `${e.method} ${pathOf(e.url)} ${e.status ?? e.error}`).join('; ')})`);
          break;
        }
        case 'expect_no_console_errors': {
          const errs = errCon.slice(mark.console).filter(e => e.actor === (actor || undefined) && !(v && v.ignore || []).some((p: string) => e.text.includes(p)));
          mark.console = errCon.length;
          if (errs.length) throw new Error(`expect_no_console_errors: ${errs.length} ошибок, первая: ${errs[0].text.slice(0, 150)}`);
          break;
        }
        case 'expect_no_http_errors': {
          const errs = errNet.slice(mark.http).filter(e => e.actor === (actor || undefined) && !(v && v.ignore || []).some((p: string) => e.url.includes(p)));
          mark.http = errNet.length;
          if (errs.length) throw new Error(`expect_no_http_errors: ${errs.length}, первый: ${errs[0].method} ${errs[0].url} ${errs[0].status ?? errs[0].error}`);
          break;
        }
        case 'set_storage': { // localStorage/sessionStorage текущего origin; reload: true — перечитать приложение
          const o = v; const items = o.items || { [o.key]: o.value };
          await page.evaluate(({ items, session }: any) => { const s = session ? sessionStorage : localStorage; for (const k of Object.keys(items)) { const x = items[k]; if (x === null) s.removeItem(k); else s.setItem(k, typeof x === 'string' ? x : JSON.stringify(x)); } }, { items, session: !!o.session });
          if (o.reload) { await page.reload({ waitUntil: 'domcontentloaded' }); await settle(page); }
          break;
        }
        case 'set_viewport': { const [vw, vh] = String(typeof v === 'string' ? v : v.size).split('x').map(Number); await page.setViewportSize({ width: vw, height: vh }); await page.waitForTimeout(100); break; }
        case 'set_theme': {
          const th = typeof v === 'string' ? v : v.theme;
          await applyTheme(ctx, page, th); ctx.__theme = th;
          await page.evaluate(initState, themeArgs(th));
          if ((spec.theme_cfg && spec.theme_cfg.storage) || (v && v.reload)) { await page.reload({ waitUntil: 'domcontentloaded' }); await settle(page); }
          break;
        }
        case 'route': await addRoutes(page, Array.isArray(v) ? v : [v]); break;
        case 'unroute': await page.unroute(typeof v === 'string' ? v : v.url); break;
        case 'offline': await ctx.setOffline(v !== false && v !== 'false'); break;
        case 'upload': { // файлы — пути внутри проекта
          const o = v; const files = (Array.isArray(o.files) ? o.files : [o.files || o.file]).map((f: string) => { const p = inside(f, 'upload: файл'); if (!fs.existsSync(p)) throw tagged('usage', `upload: нет файла ${f}`); return p; });
          await (await loc({ selector: 'input[type=file]', ...o }, st)).setInputFiles(files);
          break;
        }
        case 'eval': { // JS-выражение в странице; значение — в вывод (values) и в переменную {{as}}
          const o = typeof v === 'string' ? { script: v } : v;
          const val = await page.evaluate(o.script);
          values.push({ step: idx, name: o.as, value: val });
          if (o.as) vars[o.as] = val;
          if (o.expect !== undefined && JSON.stringify(val) !== JSON.stringify(o.expect)) throw new Error(`eval: получено ${JSON.stringify(val)}, ожидалось ${JSON.stringify(o.expect)}`);
          break;
        }
        case 'script': { // аварийный выход: JS в контексте Playwright, доступны page, ctx, vars, args
          const o = typeof v === 'string' ? { code: v } : v;
          const val = await new AsyncFunction('page', 'ctx', 'vars', 'args', 'require', o.code)(page, ctx, vars, o.args, require);
          values.push({ step: idx, name: o.as, value: val === undefined ? null : val });
          if (o.as) vars[o.as] = val;
          break;
        }
        case 'save_auth': await saveState(); break;
        case 'snap': {
          const o = norm(v);
          const l = await loc({ selector: 'body', ...o }, st);
          let t = o.dom ? await l.evaluate(compactDom, o.depth || 12) : await l.ariaSnapshot();
          if (o.interactive) t = t.split('\n').filter((l: string) => INTERACTIVE.test(l)).join('\n');
          const rec: any = { step: idx, text: t.slice(0, o.max_chars || 4000), scrollable: await l.evaluate(scrollableIn) };
          if (o.out) { const f = path.join(runDir(), 'snaps', o.out.endsWith('.txt') ? o.out : o.out + '.txt'); fs.writeFileSync(safeOut(f), t); rec.file = f; rec.text = t.slice(0, 300); }
          texts.push(rec);
          break;
        }
        case 'lint': { const o = v && typeof v === 'object' ? v : {}; const r = await runLint(page, o); lints.push(...r.map((x: any) => ({ step: idx, ...x }))); if (o.fail && r.length) throw new Error(`lint: ${r.length} нарушений, первое: ${r[0].rule} ${r[0].selector || r[0].text}`); break; }
        case 'a11y': { const o = v && typeof v === 'object' ? v : {}; const r = await axe(page, o); a11ys.push(...r.map((x: any) => ({ step: idx, ...x }))); if (o.fail && r.length) throw new Error(`a11y: ${r.length} нарушений, первое: ${r[0].id} (${r[0].impact})`); break; }
        case 'shot': {
          const o = typeof v === 'string' ? { out: v } : v || {};
          let name = o.out || `${String(done.length + 1).padStart(2, '0')}.png`;
          if (matrixTag) name = name.replace(/(\.\w+)?$/, (ext: string) => `-${matrixTag.viewport}-${matrixTag.theme}${ext || '.png'}`);
          const out = path.isAbsolute(mapPath(name)) || hostPath(name).includes('/') ? name : path.join(outDir, name);
          const outC = safeOut(out);
          if (o.wait) await page.waitForTimeout(o.wait);
          const sw: string[] = [];
          await ready(page, sw, o.ready || {});
          await pageState(page, sw);
          const hl = await highlight(page, o.highlight);
          let frame;
          try { frame = await shoot(page, o, outC, sw); }
          finally { await unhighlight(page); }
          for (const x of sw) if (!warnings.includes(x)) warnings.push(x);
          done.push({ step: idx, ...(actor ? {actor} : {}), file: out, ...pngSize(outC), ...frame, url: page.url(), title: o.title, caption: o.caption, highlights: hl.found, highlight_missing: hl.missing, ...(matrixTag || {}), warnings: sw });
          break;
        }
        case 'matrix': { // {viewports, themes, steps}: одни и те же шаги в каждой комбинации, один вход, один браузер
          const o = v; const vps = o.viewports || spec.viewports || [`${w}x${h}`]; const ths = o.themes || spec.themes || [ctx.__theme || 'light'];
          const vp0 = page.viewportSize(); const th0 = ctx.__theme;
          for (const vp of vps) for (const th of ths) {
            await step('set_viewport', vp, {});
            if (th !== ctx.__theme) await step('set_theme', th, {});
            matrixTag = { viewport: vp, theme: th };
            try { await runSteps(o.steps || [{ shot: {} }]); } finally { matrixTag = null; }
            if (failed) return;
          }
          await page.setViewportSize(vp0); if (th0 && th0 !== ctx.__theme) await step('set_theme', th0, {});
          break;
        }
        default:
          if (plugins[act]) {
            const val = await plugins[act]({ page, ctx, args: v, vars, step: idx, warn: (m: string) => warnings.push(`${act}: ${m}`), outDir, runDir: runDir() });
            if (val !== undefined) values.push({ step: idx, name: (v && v.as) || act, value: val });
            if (v && v.as) vars[v.as] = val;
            break;
          }
          throw tagged('usage', `неизвестный шаг '${act}' (есть: ${STEPS}${Object.keys(plugins).length ? '; плагины: ' + Object.keys(plugins).join(' ') : ''})`);
      }
    }

    async function runSteps(steps: any[]) {
      for (const st of steps) {
        if (failed || stopped) return;
        idx++; curStep = idx;
        const act = (Object.keys(st).find(k => !META.has(k) && (KNOWN.has(k) || plugins[k])) ?? Object.keys(st).find(k => !META.has(k))) as string;
        const v = tpl(envsub(st[act]));
        if (st.destructive && !spec.allow_destructive) {
          stopped = { step: idx, action: act, actor: actor || undefined, reason: 'шаг помечен destructive: true; запустите с --allow-destructive, чтобы выполнить' };
          return;
        }
        const t0 = Date.now(), net0 = diag.http_errors + diag.failed_requests, con0 = errCon.length;
        const role = act === 'actor' ? v : actor;
        const rec: any = { n: idx, action: act, ...(role ? {actor:role} : {}), ...(st.name ? { name: st.name } : {}) };
        try {
          if (st.timeout) page.setDefaultTimeout(st.timeout);
          if (act === 'matrix') await step(act, st[act], st); else await step(act, v, st);
          rec.ok = true;
        } catch (e: any) {
          const o = typeof v === 'string' && !['click','check','uncheck','hover','dblclick','wait_for','wait_for_stable','scroll_into_view','expect_hidden','expect_visible','expect_focused','snap'].includes(act) ? {} : norm(v);
          if (act === 'upload' && !o.selector) o.selector = 'input[type=file]';
          if (o.selector && !e.details) e = await explain(page, o, e);
          rec.ok = false; rec.error = firstLine(e);
          if (e.details) Object.assign(rec, e.details);
          const isSoft = (st.soft || st.on_error === 'continue' || spec.on_error === 'continue') && e.kind !== 'usage' && e.kind !== 'auth_stale';
          if (isSoft) { soft.push({ step: idx, action: act, actor:role || undefined, message: rec.error, ...e.details }); rec.soft = true; }
          else {
            const errShot = path.join(runDir(), 'error.png');
            await page.screenshot({ path: errShot, timeout: 5000 }).catch(() => {});
            const dom = await page.locator('body').evaluate(compactDom, 8).catch(() => '');
            const domFile = path.join(runDir(), 'error.dom.txt');
            try { fs.writeFileSync(domFile, dom); } catch {}
            failed = { step: idx, action: act, name: st.name, actor:role || undefined, kind: kindOf(e, 'step'), message: rec.error, ...e.details, url: page.url(), screenshot: errShot, dom: domFile, visible_on_page: await pageHints(page) };
          }
        } finally {
          if (st.timeout) page.setDefaultTimeout(spec.timeout || 15000);
          rec.ms = Date.now() - t0; rec.url_after = page.url();
          const dn = diag.http_errors + diag.failed_requests - net0; if (dn) rec.new_http_errors = dn;
          const dc = errCon.length - con0; if (dc) rec.new_console_errors = dc;
          stepLog.push(rec);
        }
      }
    }

    await runSteps(spec.steps.slice(start));
    if (session) { session.active = actor; session.vars = vars; }
    if (spec.storage_out && spec.save_state && !failed && !stopped && !warnings.includes('auth_stale') && !saved) await saveState().catch(() => {});
    const count = (steps:any[]):number => steps.reduce((n:number, st:any) => {
      const m = st.matrix;
      if (!m) return n + 1;
      return n + 1 + (m.viewports || spec.viewports || [null]).length *
        (m.themes || spec.themes || [null]).length * count(m.steps || [{shot:{}}]);
    }, 0);
    const total = count(spec.steps);
    const progress = [failed ? failed.step - 1 : stopped ? stopped.step - 1 : idx, Math.max(idx, total)].join('/');
    const res: any = { ok: !failed, progress, console_error_count:errCon.length, steps_total: total, steps_run: stepLog.length, ...(start ? {from_step:start+1} : {}), shots: done, steps: stepLog, ...(texts.length ? { snaps: texts } : {}),
      ...(values.length ? { values } : {}), ...(lints.length ? { lint: lints } : {}), ...(a11ys.length ? { a11y: a11ys } : {}), ...(soft.length ? { soft_failures: soft } : {}), ...diag, warnings };
    if (diag.operations?.some((op:any) => op.outcome === 'unknown')) warnings.push('operation_unknown: ответ не получен, проверьте результат на сервере до повторной отправки');
    if (soft.length) warnings.push(`soft_failures: ${soft.length}`);
    if (failed) res.failed = failed;
    if (stopped) res.stopped = stopped;
    if (spec.guide && !failed && done.length) res.guide = await guideOut(browser, spec.guide, spec.guide.title || spec.title || 'Руководство', done);
    else if (spec.guide && !failed) { res.ok = false; res.failed = { kind: 'usage', message: 'в сценарии нет шагов shot — нечего класть в руководство' }; }
    if (ctx.__trace) res.trace = ctx.__trace;
    return res;
  } finally {
    for (const t of tabs.values()) {
      t.page.__vtDetach?.();
      if (session) jobCtxs.delete(t.ctx);
      else await closeCtx(t.ctx, !!failed);
    }
  }
}

// Выполнить задание на уже запущенном браузере. Используется и холодным запуском, и vt serve (последовательно, не параллельно).
// Что бы ни случилось, все контексты задания закрываются, журналы пишутся.
async function execute(browser: any, s: any, env?: Record<string, string | undefined>, session?: any) {
  spec = s;
  jobEnv = env || process.env;
  netLog = []; conLog = []; stepLog = []; errNet = []; errCon = []; recentNet = []; dropped = 0; curStep = 0;
  try {
    if (spec.mode === 'guide_build') {
      const guide = await guideOut(browser, spec.guide, spec.guide.title || 'Руководство', spec.shots);
      return {ok:true, guide};
    }
    if (spec.session && !session) throw tagged('infra', 'недоступна живая сессия, задание не выполнялось');
    const stale = session?.used ? null : await authPrecheck(browser);
    if (stale) {
      const failed = { step: 0, kind: 'auth_stale', message: stale };
      if (s.mode === 'shots') return { ok: true, shots: s.items.map((it: any) => ({ url: it.url, error: stale, kind: 'auth_stale', warnings: ['auth_stale'] })), warnings: ['auth_stale'] };
      return { ok: false, failed, warnings: ['auth_stale'], shots: [] };
    }
    return s.mode === 'snap' ? await snap(browser) : s.mode === 'flow' ? await flow(browser, session) : s.mode === 'inspect' ? await inspectMode(browser) : await shots(browser);
  } catch (e: any) {
    return { ok: false, kind: e.kind || 'infra', error: firstLine(e) };
  } finally { await closeAll(); flushLogs(); }
}

// Клиент (vt на хосте) обновляет файл-пульс; пропал на 8 с (SIGKILL, обрыв) — выходим сами.
function watchAlive(file: string, onDead: () => void) {
  setInterval(() => { try { if (Date.now() - fs.statSync(file).mtimeMs > 8000) onDead(); } catch { onDead(); } }, 2000).unref();
}
const launch = () => chromium.launch({ executablePath: process.env.CHROME_PATH, args: ['--no-sandbox'] });
module.exports = { execute, launch, closeAll };

if (require.main === module) {
  // stdout — только итоговый JSON: console.log из шагов script, плагинов и библиотек уходит в stderr
  const emitResult = (o: any) => process.stdout.write(JSON.stringify(o) + '\n');
  console.log = (...a: any[]) => console.error(...a);
  (async () => {
    // страховка от зависшего задания: Rust тоже убьёт контейнер, но если клиент убит SIGKILL-ом — выйдем сами
    const limit = Number(process.env.VT_JOB_TIMEOUT_MS || 0);
    if (limit > 0) setTimeout(() => { emitResult({ ok: false, kind: 'infra', error: `тайм-аут задания (${limit / 1000} с)` }); process.exit(4); }, limit + 5000).unref();
    const arg = process.argv[2] || '';
    const job = JSON.parse(arg.startsWith('@') ? fs.readFileSync(arg.slice(1), 'utf8') : arg); // @файл — задание из каталога прогона
    if (job.alive) watchAlive(job.alive, () => process.exit(5));
    const browser = await launch();
    try {
      const out = await execute(browser, job);
      emitResult(out); // всегда в stdout, в том числе при сбое
      if (out.ok === false) process.exitCode = 1;
    } finally { await browser.close().catch(() => {}); }
  })().catch(e => { emitResult({ ok: false, kind: (e && e.kind) || 'infra', error: firstLine(e) }); process.exit(1); });
}
