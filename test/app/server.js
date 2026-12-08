// Тестовое SPA для приёмки vt: логин по cookie, внутренний скролл (прокручивается main), тема в localStorage,
// лоадер с aria-busy, загрузка файла, один запрос с 401 и один отменённый. Без зависимостей.
const http = require('http');
const crypto = require('crypto');
const sessions = new Set();
const PORT = Number(process.env.PORT || 8788);

const css = `
:root{--bg:#fff;--fg:#111;--card:#f3f4f6}
[data-theme=dark]{--bg:#111827;--fg:#f9fafb;--card:#1f2937}
html,body{height:100%;margin:0}body{background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,sans-serif;display:flex;flex-direction:column;overflow:hidden}
header{padding:10px 16px;background:var(--card);display:flex;gap:12px;align-items:center}
main{flex:1;overflow:auto;padding:16px}.row{height:120px;margin:0 0 12px;background:var(--card);border-radius:8px;padding:12px}
form.login{max-width:320px;margin:80px auto;display:flex;flex-direction:column;gap:10px}input,button{font:inherit;padding:8px}
[aria-busy=true]{opacity:.4}
`;
const theme = `try{var t=localStorage.getItem('app:theme');if(t)document.documentElement.dataset.theme=t}catch(e){}`;
const page = (body, script) => `<!doctype html><html><head><meta charset=utf-8><title>vt test app</title><style>${css}</style><script>${theme}</script></head><body>${body}<script>${script}</script></body></html>`;

const loginPage = page(`<form class=login id=login><h1>Вход</h1><input id=email type=email placeholder=email><input id=password type=password placeholder=password><button type=submit>Войти</button><p id=err role=alert></p></form>`,
  `document.getElementById('login').onsubmit=async e=>{e.preventDefault();const r=await fetch('/api/login',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({email:email.value,password:password.value})});if(r.ok)location.href='/';else err.textContent='Неверный логин или пароль'}`);

const appPage = page(`<header><b>App</b><span id=who></span><button id=theme>Тема</button><nav><a href=/>Главная</a></nav></header>
<main id=main aria-busy=true><h1 id=title>Загрузка…</h1><section id=list></section>
<label>Файл <input type=file id=file></label><button id=upload>Загрузить</button><p id=uploaded role=status></p></main>`,
  `
const main=document.getElementById('main');
(async()=>{
  const me=await fetch('/api/me');
  if(me.status===401){location.replace('/login');return}
  const u=await me.json();who.textContent=u.email;
  fetch('/api/maybe401').catch(()=>{});            // всегда 401, приложение его игнорирует
  const ac=new AbortController();fetch('/api/slow',{signal:ac.signal}).catch(()=>{});setTimeout(()=>ac.abort(),50); // отменённый запрос
  await new Promise(r=>setTimeout(r,700));         // лоадер
  title.textContent='Панель';
  list.innerHTML=Array.from({length:40},(_,i)=>'<div class=row>Строка '+(i+1)+(i===39?' — КОНЕЦ СПИСКА':'')+'</div>').join('');
  main.setAttribute('aria-busy','false');
})();
theme.onclick=()=>{const t=document.documentElement.dataset.theme==='dark'?'light':'dark';document.documentElement.dataset.theme=t;localStorage.setItem('app:theme',t)};
upload.onclick=async()=>{const f=file.files[0];if(!f)return;const r=await fetch('/api/upload',{method:'POST',body:f});uploaded.textContent='Загружено: '+f.name+' ('+(await r.json()).bytes+' байт)'};
`);

const badPage = page(`<main style="padding:16px"><h1>Заказы — ошибка</h1>
<div style="width:1600px;height:20px;background:#eee">слишком широкий блок</div>
<p style="width:120px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">Очень длинное название, которое не влезает</p>
<p style="color:#bbb;background:#fff">Бледный текст с плохим контрастом</p>
<div style="position:relative;height:60px"><button style="position:absolute;left:0;top:0;width:120px">Сохранить</button><button style="position:absolute;left:30px;top:5px;width:120px">Отмена</button></div>
<form><button type=button>Удалить</button><button type=button>Удалить</button></form>
<p lang=zh>中文 日本語 한국어 ✅</p></main>`, '');

const reviewPage = page(`<nav id=toolbar>${Array.from({length: 35}, (_, i) => `<button>Навигация ${i}</button>`).join('')}<span id=nav-noise style="color:#bbb">Меню</span></nav>
<main id=review-main>
  <button id=vat-first>С НДС&nbsp;22&nbsp;%</button><button id=vat-second>С НДС&#8239;22&#8239;%</button><output id=clicked></output>
  <div style="position:relative;height:50px"><button id=blocked>Перекрытая кнопка</button><div id=blocker style="position:absolute;inset:0 auto auto 0;width:250px;height:45px"></div></div>
  <section id=decorations style="color:#bbb">${'<span>—</span>'.repeat(20)}</section>
  <p id=real-contrast style="color:#bbb">Проверяемый текст</p>
  <div style="width:1600px;height:1400px"></div>
</main>
<div role=dialog id=review-dialog style="position:fixed;right:30px;top:150px;background:white"><button>Действие диалога</button></div>`,
`for(const button of document.querySelectorAll('[id^=vat-]')) button.onclick=()=>document.querySelector('#clicked').textContent=button.id;`);

const sid = req => (/(?:^|; )sid=([a-f0-9]+)/.exec(req.headers.cookie || '') || [])[1];
const json = (res, code, o, h = {}) => { res.writeHead(code, { 'content-type': 'application/json', ...h }); res.end(JSON.stringify(o)); };

http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  const authed = sessions.has(sid(req));
  if (url.pathname === '/health') return json(res, 200, { ok: true });
  if (url.pathname === '/api/login' && req.method === 'POST') {
    let b = ''; req.on('data', c => (b += c)); req.on('end', () => {
      let u = {}; try { u = JSON.parse(b); } catch {}
      if (u.email === 'demo@example.com' && u.password === (process.env.APP_PASSWORD || 'secret')) {
        const id = crypto.randomBytes(8).toString('hex'); sessions.add(id);
        return json(res, 200, { ok: true }, { 'set-cookie': `sid=${id}; Path=/; HttpOnly; Max-Age=3600` });
      }
      json(res, 401, { error: 'bad credentials' });
    });
    return;
  }
  if (url.pathname === '/api/_expire') { sessions.clear(); return json(res, 200, { ok: true }); } // тест: все сессии протухли
  if (url.pathname === '/api/me') return authed ? json(res, 200, { email: 'demo@example.com' }) : json(res, 401, { error: 'unauthorized' });
  if (url.pathname === '/api/maybe401') return json(res, 401, { error: 'always' });
  if (url.pathname === '/api/slow') return setTimeout(() => json(res, 200, {}), 3000);
  if (url.pathname === '/api/upload' && req.method === 'POST') { let n = 0; req.on('data', c => (n += c.length)); req.on('end', () => json(res, 200, { bytes: n })); return; }
  // страницы с намеренными дефектами: для vt lint, детектора оверлея dev-сервера, пустого кадра и CJK-шрифтов
  if (url.pathname === '/review') { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); return res.end(reviewPage); }
  if (url.pathname === '/bad') { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); return res.end(badPage); }
  if (url.pathname === '/overlay') { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); return res.end(page('<h1>App</h1><vite-error-overlay></vite-error-overlay>', "customElements.define('vite-error-overlay',class extends HTMLElement{constructor(){super();this.attachShadow({mode:'open'}).innerHTML='<div class=message>[plugin:vite] Failed to resolve import ./missing.js</div>'}})")); }
  if (url.pathname === '/blank') { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); return res.end('<!doctype html><html><body style="background:#fff"></body></html>'); }
  if (url.pathname === '/login') { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); return res.end(loginPage); }
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); res.end(appPage); // SPA: любой путь — приложение
}).listen(PORT, '0.0.0.0', () => console.log('spa on ' + PORT));
