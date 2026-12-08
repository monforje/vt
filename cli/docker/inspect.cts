// Проверки страницы, общие для всех проектов: эвристики вёрстки (lint), доступность (axe-core),
// оверлей ошибки dev-сервера и «пустой» DOM. Ничего проектного: только стандартный DOM и ARIA.
const fs = require('fs');

// Выполняется В СТРАНИЦЕ. Возвращает нарушения [{rule, selector, box:[x,y,w,h], text}].
function lintInPage(opts: any) {
  const rules = new Set(opts && opts.rules && opts.rules.length ? opts.rules : ['page-h-scroll', 'element-h-scroll', 'offscreen', 'covered', 'overlap', 'truncated-no-title', 'word-break-mid', 'contrast', 'duplicate-name', 'status-in-name']);
  const max = (opts && opts.max) || 60;
  const out: any[] = [];
  const lintError = (text: string) => [{ rule: 'lint_error', text }];
  let roots: Element[] | null = null;
  if (opts.selector != null) {
    try { roots = [...document.querySelectorAll(opts.selector)]; }
    catch { return lintError(`lint: некорректный CSS-селектор области: ${opts.selector}`); }
    if (!roots.length) return lintError(`lint: область не найдена: ${opts.selector}`);
  }
  const query = (css: string) => [...document.querySelectorAll(css)].filter(e => !roots || roots.some(root => root.contains(e)));
  const ignore = opts.ignore || [];
  for (const entry of ignore) {
    try { document.documentElement.matches(entry.selector); }
    catch { return lintError(`lint.ignore: некорректный CSS-селектор: ${entry.selector}`); }
  }
  const ignored = (rule: string, e: Element) => ignore.some((o: any) => (!o.rule || o.rule === rule) && e.closest(o.selector));
  const vw = innerWidth, vh = innerHeight;
  const sel = (e: any) => {
    if (!e || e.nodeType !== 1) return '';
    if (e.id) return '#' + CSS.escape(e.id);
    const parts: string[] = [];
    for (let n = e, d = 0; n && n.nodeType === 1 && d < 4; n = n.parentElement, d++) {
      if (n.id) { parts.unshift('#' + CSS.escape(n.id)); break; }
      let p = n.tagName.toLowerCase();
      const tid = n.getAttribute('data-testid'); if (tid) { parts.unshift(`[data-testid="${tid}"]`); break; }
      const cls = [...n.classList].filter((c: string) => /^[a-zA-Z][\w-]{0,30}$/.test(c)).slice(0, 2);
      if (cls.length) p += '.' + cls.join('.');
      const par = n.parentElement;
      if (par) { const same = [...par.children].filter((c: any) => c.tagName === n.tagName); if (same.length > 1) p += `:nth-of-type(${same.indexOf(n) + 1})`; }
      parts.unshift(p);
    }
    return parts.join(' > ');
  };
  const box = (r: any) => [Math.round(r.x + scrollX), Math.round(r.y + scrollY), Math.round(r.width), Math.round(r.height)];
  const visible = (e: any) => { const r = e.getBoundingClientRect(), cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && Number(cs.opacity) > 0.05; };
  const push = (rule: string, e: any, text = '', extra: any = {}) => {
    if (out.length >= max || !rules.has(rule) || ignored(rule, e)) return false;
    out.push({ rule, selector: sel(e), box: box(e.getBoundingClientRect()), text: String(text).trim().replace(/\s+/g, ' ').slice(0, 80), ...extra });
    return true;
  };
  const name = (e: any) => (e.getAttribute('aria-label') || e.getAttribute('title') || e.innerText || e.value || e.getAttribute('alt') || '').trim().replace(/\s+/g, ' ');
  const INTERACTIVE = 'a[href],button,input:not([type=hidden]),select,textarea,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[tabindex]:not([tabindex="-1"])';
  const inter = query(INTERACTIVE).filter(visible).slice(0, 400) as any[];

  const de = document.documentElement;
  if (!roots && de.scrollWidth > de.clientWidth + 1 && rules.has('page-h-scroll') && !ignored('page-h-scroll', de)) out.push({ rule: 'page-h-scroll', selector: 'html', box: [0, 0, de.scrollWidth, de.clientHeight], text: `ширина документа ${de.scrollWidth} > окна ${de.clientWidth}` });
  // элементы за правым краем окна: вызывают горизонтальный скролл или обрезаются overflow:hidden у body/html.
  // Внутри своих скролл-контейнеров (overflow-x auto/scroll/hidden у промежуточного предка — карусели, таблицы) не считаем.
  const elements = query(roots ? 'html, body, body *' : 'body *');
  if (rules.has('offscreen')) {
    let n = 0;
    for (const e of elements) {
      if (n >= 5) break;
      const r = e.getBoundingClientRect();
      if (r.right <= vw + 1 || r.width <= 0 || !visible(e)) continue;
      let inner = false;
      for (let p = e.parentElement; p && p !== document.body && p !== de; p = p.parentElement) { if (getComputedStyle(p).overflowX !== 'visible') { inner = true; break; } }
      // отчитываемся о самом внешнем виновнике: предок, тоже вылезающий за край, уже в списке
      if (!inner && !out.some(v => v.rule === 'offscreen' && v.__el?.contains(e)) &&
          push('offscreen', e, name(e) || e.tagName.toLowerCase(), { right: Math.round(r.right), viewport: vw })) {
        Object.defineProperty(out[out.length - 1], '__el', { value: e, enumerable: false }); n++;
      }
    }
  }
  // горизонтальная прокрутка элемента: крупный контейнер (≥50% ширины окна) прокручивается вбок — обычно что-то не влезло
  if (rules.has('element-h-scroll')) {
    let n = 0;
    for (const e of elements) {
      if (n >= 5) break;
      const cs = getComputedStyle(e);
      if (!/(auto|scroll)/.test(cs.overflowX) || e.scrollWidth <= e.clientWidth + 1 || e.clientWidth < vw * 0.5 || !visible(e)) continue;
      if (/^(PRE|CODE|TABLE|TEXTAREA)$/.test(e.tagName) || e.querySelector(':scope > table, :scope > pre')) continue;
      if (push('element-h-scroll', e, `${e.scrollWidth} > ${e.clientWidth}`)) n++;
    }
  }
  for (const e of inter) {
    const r = e.getBoundingClientRect();
    if (r.left < -1) push('offscreen', e, name(e));
    // перекрыт другим элементом: в центре кнопки — чужой узел
    if (r.top >= 0 && r.bottom <= vh && r.left >= 0 && r.right <= vw) {
      const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      if (top && top !== e && !e.contains(top) && !top.contains(e) && !(e.labels && [...e.labels].some((l: any) => l.contains(top)))) push('covered', e, name(e), { covered_by: sel(top) });
    }
  }
  const overlap = rules.has('overlap') ? inter.filter(e => !ignored('overlap', e)) : [];
  for (let i = 0; i < overlap.length && out.length < max; i++) {
    const a = overlap[i].getBoundingClientRect();
    for (let j = i + 1; j < overlap.length; j++) {
      const b = overlap[j].getBoundingClientRect();
      if (overlap[i].contains(overlap[j]) || overlap[j].contains(overlap[i])) continue;
      const w = Math.min(a.right, b.right) - Math.max(a.left, b.left), h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (w > 0 && h > 0 && w * h > 0.25 * Math.min(a.width * a.height, b.width * b.height)) push('overlap', overlap[i], name(overlap[i]), { with: sel(overlap[j]) });
    }
  }
  const texty = elements.filter((e: any) => [...e.childNodes].some((n: any) => n.nodeType === 3 && n.textContent.trim())).slice(0, 1500) as any[];
  let contrastN = 0, breakN = 0;
  const parse = (c: string) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number); return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 }; };
  const lum = (c: any) => { const f = (v: number) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b); };
  const bgOf = (e: any) => { for (let n = e; n; n = n.parentElement) { const cs = getComputedStyle(n); if (cs.backgroundImage !== 'none') return null; const c = parse(cs.backgroundColor); if (c && c.a > 0.9) return c; } return { r: 255, g: 255, b: 255, a: 1 }; };
  for (const e of texty) {
    if (!visible(e)) continue;
    const cs = getComputedStyle(e);
    const text = [...e.childNodes].filter((n: any) => n.nodeType === 3).map((n: any) => n.textContent).join(' ').trim();
    if ((cs.textOverflow === 'ellipsis' || /hidden|clip/.test(cs.overflowX)) && e.scrollWidth > e.clientWidth + 1 && !e.getAttribute('title') && !e.getAttribute('aria-label')) push('truncated-no-title', e, text);
    if (contrastN < 15 && rules.has('contrast')) {
      const fg = parse(cs.color), bg = bgOf(e);
      if (fg && bg && fg.a > 0.5) {
        const [l1, l2] = [lum(fg), lum(bg)].sort((x, y) => y - x);
        const ratio = (l1 + 0.05) / (l2 + 0.05);
        const size = parseFloat(cs.fontSize), bold = Number(cs.fontWeight) >= 700;
        const need = size >= 24 || (bold && size >= 18.66) ? 3 : 4.5;
        if (ratio < need && push('contrast', e, text, { ratio: Math.round(ratio * 100) / 100, need })) contrastN++;
      }
    }
    if (breakN < 10 && rules.has('word-break-mid')) {
      for (const n of e.childNodes as any) {
        if (n.nodeType !== 3) continue;
        const re = /[\p{L}\p{N}]{4,}/gu; let m;
        while ((m = re.exec(n.textContent)) && breakN < 10) {
          const rg = document.createRange(); rg.setStart(n, m.index); rg.setEnd(n, m.index + m[0].length);
          const rects = [...rg.getClientRects()].filter(r => r.width > 0);
          if (rects.length > 1 && Math.abs(rects[0].top - rects[rects.length - 1].top) > 2) { if (push('word-break-mid', e, m[0])) breakN++; break; }
        }
      }
    }
  }
  // одинаковые доступные имена: ссылки с разными адресами, кнопки внутри одной формы
  const groups = new Map<string, any[]>();
  for (const e of inter) { if (ignored('duplicate-name', e)) continue; const n = name(e).toLowerCase(); if (!n) continue; const k = (e.closest('form') ? 'f' + [...document.forms].indexOf(e.closest('form')) : '') + '|' + n; (groups.get(k) || groups.set(k, []).get(k)).push(e); }
  for (const [k, list] of groups) {
    if (list.length < 2) continue;
    const links = list.filter((e: any) => e.tagName === 'A');
    const hrefs = new Set(links.map((e: any) => e.getAttribute('href')));
    if ((links.length >= 2 && hrefs.size > 1) || (k.startsWith('f') && list.filter((e: any) => e.tagName === 'BUTTON').length >= 2)) push('duplicate-name', list[1], name(list[1]), { count: list.length });
  }
  const STATUS = /(^|[\s(—–-])(loading|загрузка|error|ошибка|failed|не удалось|undefined|null|NaN|\[object Object\])([\s).,…!]|$)/i;
  for (const e of query('h1,h2,h3,h4,h5,h6,label,legend,[role=heading]') as any) {
    if (visible(e) && STATUS.test(e.innerText || '')) push('status-in-name', e, e.innerText);
  }
  for (const e of inter) { const n = e.getAttribute('aria-label') || e.getAttribute('placeholder') || ''; if (STATUS.test(n)) push('status-in-name', e, n); }
  return out;
}

// Оверлей ошибки dev-сервера (Vite, webpack, Next, React) и пустой DOM — в странице.
function pageStateInPage() {
  const res: any = { overlay: null, blank_dom: false };
  const ov = document.querySelector('vite-error-overlay, nextjs-portal, #webpack-dev-server-client-overlay, [data-nextjs-dialog], #react-refresh-overlay, .svelte-kit-error');
  if (ov) {
    const sr = (ov as any).shadowRoot;
    const t = (sr && (sr.querySelector('.message, .message-body, [data-nextjs-dialog-header]') || sr).textContent) || (ov as any).innerText || '';
    res.overlay = { selector: ov.tagName.toLowerCase(), text: String(t).trim().replace(/\s+/g, ' ').slice(0, 200) };
  }
  const body = document.body;
  const media = body && [...body.querySelectorAll('img,svg,canvas,video,iframe,input,button')].some((e: any) => { const r = e.getBoundingClientRect(); return r.width > 4 && r.height > 4; });
  res.blank_dom = !body || (!(body.innerText || '').trim() && !media);
  return res;
}

let axeSrc: string | null = null;
async function axe(page: any, o: any = {}) {
  if (!axeSrc) axeSrc = fs.readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');
  await page.addScriptTag({ content: axeSrc });
  const order = ['minor', 'moderate', 'serious', 'critical'];
  const min = order.indexOf(o.impact || 'serious');
  const r = await page.evaluate(async (opts: any) => {
    const res = await (window as any).axe.run(document, { resultTypes: ['violations'], ...(opts.tags ? { runOnly: { type: 'tag', values: opts.tags } } : {}) });
    return res.violations.map((v: any) => ({ id: v.id, impact: v.impact, help: v.help, nodes: v.nodes.length, targets: v.nodes.slice(0, 3).map((n: any) => String(n.target[0])) }));
  }, { tags: o.tags });
  return r.filter((v: any) => order.indexOf(v.impact || 'minor') >= min);
}

module.exports = { lintInPage, pageStateInPage, axe };
