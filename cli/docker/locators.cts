// Один и тот же строгий локатор остаётся у Playwright и при повторном разрешении после перерисовки.
function locator(page: any, o: any) {
  const sel = o.selector;
  const invalid = (message: string) => Object.assign(new Error(message), { kind: 'usage' });
  if (typeof sel !== 'string' || !sel.trim()) throw invalid('нужен selector');
  const text = sel.startsWith('text=') ? sel.slice(5) : '';
  const l = text && !/^["'/]|>>/.test(text) ? page.getByText(text) : page.locator(sel);
  if (o.nth === undefined) return l;
  const n = typeof o.nth === 'string' && /^\d+$/.test(o.nth) ? Number(o.nth) : o.nth;
  if (!Number.isSafeInteger(n) || n < 0) throw invalid('nth должен быть целым числом ≥ 0');
  return l.nth(n);
}

// Выполняется в странице. Не используем textContent родителя для видимого текста:
// там остаются скрытые потомки, исходное содержимое textarea и невыбранные option.
function hasText(root: Element, o: any) {
  const normal = (s: string) => s.replace(/[\u200b\u00ad]/g, '').replace(/\s+/g, ' ').trim();
  const needle = normal(o.text);
  const match = (s: string) => o.exact ? normal(s) === needle : normal(s).toLowerCase().includes(needle.toLowerCase());
  let found = false;
  function read(el: any): string {
    if (found || el.matches('script,style,noscript,template,head')) return '';
    const style = getComputedStyle(el);
    const visible = o.visible === false || el.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true });
    if (o.visible !== false && (style.display === 'none' || style.opacity === '0' || style.contentVisibility === 'hidden')) return '';
    if (el.matches('input,textarea,select')) {
      if (!visible || el.type === 'password') return '';
      if (el.localName === 'select') found = Array.from(el.selectedOptions).some((option: any) => match(option.label));
      else if (!/^(checkbox|radio|file|range|color|image)$/.test(el.type)) found = match(el.value);
      return ' ';
    }
    if (el.localName === 'br') return ' ';
    let text = '';
    for (const n of (el.shadowRoot || el).childNodes) {
      if (n.nodeType === 3 && (visible || style.display === 'contents')) {
        if (o.visible === false) text += n.nodeValue;
        else {
          const range = document.createRange();
          range.selectNodeContents(n);
          if (range.getClientRects().length) text += n.nodeValue;
        }
      } else if (n.nodeType === 1) text += read(n);
      if (found) break;
    }
    if (text && match(text)) found = true;
    return style.display.startsWith('inline') || style.display === 'contents' ? text : ' ' + text + ' ';
  }
  read(root);
  return found;
}

// Данные кандидата без значений полей. Проверяем уникальность CSS в текущем документе.
function describe(elements: any[], index?: number) {
  const compact = (s: string) => (s || '').replace(/\s+/g, ' ').trim().slice(0, 80);
  const label = (e: any) => compact(e.getAttribute('aria-label') || e.labels?.[0]?.innerText ||
    (e.matches('input,textarea,select') ? e.placeholder : e.innerText));
  const suggest = (el: any) => {
    let suffix = '';
    for (let n = el; n; n = n.parentElement) {
      const tag = n.localName;
      const parts = [n.id && '#' + CSS.escape(n.id), ...['data-testid','aria-label','name'].map(k =>
        n.getAttribute(k) && tag + '[' + k + '="' + CSS.escape(n.getAttribute(k)) + '"]'), tag];
      for (const part of parts.filter(Boolean)) {
        const selector = part + suffix;
        const matches = document.querySelectorAll(selector);
        if (matches.length === 1 && matches[0] === el) return selector;
      }
      const siblings = Array.from(n.parentElement?.children || []).filter((s: any) => s.localName === tag);
      suffix = ' > ' + tag + (siblings.length > 1 ? ':nth-of-type(' + (siblings.indexOf(n) + 1) + ')' : '') + suffix;
    }
  };
  const list = index === undefined ? elements.slice(0, 10) : elements.slice(index, index + 1);
  return { count: elements.length, items: list.map((e, i) => {
    const p = e.parentElement?.closest('dialog,[role=dialog],[role=alertdialog],tr,form,section,article,fieldset,label,main') || e.parentElement;
    const role = e.getAttribute('role') || ({ a:'link', input:({ checkbox:'checkbox',radio:'radio',number:'spinbutton' } as any)[e.type] || 'textbox',
      textarea:'textbox',select:'combobox' } as any)[e.localName] || e.localName;
    const parent = p && [p.getAttribute('role') || p.localName, compact(p.getAttribute('aria-label') || p.querySelector('legend,h1,h2,h3,th')?.innerText || p.id || p.innerText)].filter(Boolean).join(': ');
    const r = e.getBoundingClientRect();
    const visible = !!r.width && !!r.height && e.checkVisibility({opacityProperty:true, visibilityProperty:true});
    const enabled = !e.matches(':disabled') && !e.closest('[aria-disabled=true],[inert]');
    const readonly = !!e.readOnly || e.getAttribute('aria-readonly') === 'true';
    const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
    const dialog = top && !e.contains(top) && top.closest('dialog,[role=dialog],[role=alertdialog]');
    return { nth: index ?? i, tag:e.localName, role, text:label(e), parent, visible, enabled, readonly,
      editable: enabled && !readonly && (e.matches('input,textarea,select') || e.isContentEditable),
      ...(dialog ? {dialog:label(dialog)} : {}), suggested_selector:suggest(e) };
  }) };
}

async function explain(page: any, o: any, e: any) {
  if (e.kind || !o.selector || /Target .*closed|browser has disconnected/i.test(e.message)) return e;
  const raw = String(e.message || e);
  const strict = raw.match(/strict mode violation:[^\n]*?resolved to (\d+) elements/)?.[1];
  const index = o.nth === undefined ? undefined : Number(o.nth);
  const info = await locator(page, {selector:o.selector}).evaluateAll(describe, index).catch(() => null);
  if (!info) return e;
  const matched = strict ? Number(strict) : info.count;
  const candidates = info.items;
  const item = candidates[0];
  const log = raw.split(/\r?\n/).slice(1).map(s => s.trim().replace(/^(?:\d+\s*×\s*)?-\s*/, ''));
  const last = log.filter(s => /intercepts pointer events|element is not |element was detached|outside of the viewport|unexpected value|did not find some options/.test(s)).pop();
  const ambiguous = !!strict || (matched > 1 && index === undefined);
  const reason = ambiguous ? 'ambiguous_selector' : !item ? (index === undefined ? 'missing_element' : 'nth_out_of_range')
    : !item.visible ? 'element_hidden' : !item.enabled ? 'element_disabled' : item.readonly ? 'element_readonly'
    : item.dialog ? 'blocked_by_dialog' : last?.includes('intercepts') ? 'blocked' : e.name === 'TimeoutError' ? 'timeout' : 'assertion_failed';
  const details = { selector:o.selector, matched, reason, ...(ambiguous ? {candidates} : item || {}), ...(index === undefined ? {} : {nth:index}) };
  const why = ambiguous ? 'неоднозначный локатор, уточните селектор или задайте nth'
    : reason === 'nth_out_of_range' ? 'nth: ' + index + ' вне диапазона'
    : !item ? 'элемента нет в DOM' : raw.split('\n')[0];
  const msg = why + ': ' + o.selector + '; matched ' + matched + ' elements; ' + reason + (last ? '; ' + last.slice(0, 250) : '');
  return Object.assign(new Error(msg), {kind:'step', details});
}
module.exports = { locator, hasText, explain };
