// Изолированный синтетический стенд. Почта и журнал существуют только в памяти.
const http = require('node:http');
const rounds = new Map();

async function readUpload(req, name, expected) {
  const form = await new Response(req, {headers:req.headers}).formData();
  const file = form.get('file');
  const bytes = Buffer.from(await file.arrayBuffer());
  if (file.name !== name || !bytes.equals(expected)) throw Error('invalid upload');
  return form;
}

http.createServer(async (req, res) => {
  const [, id, action] = req.url.split('/');
  if (!id) return res.end('ok');
  const [variant, reverse, delay] = id.split('-');
  if (!rounds.has(id)) rounds.set(id, {drafts:0, attempts:0, sends:0, alpha:0, beta:0, mail:[], rates:[100,200]});
  const data = rounds.get(id);
  const user = req.headers.cookie?.match(/user=(staff|alpha|beta)/)?.[1];
  if (action === 'journal') return res.end(JSON.stringify(data));
  if (action === 'upload') {
    res.setHeader('Content-Type', 'text/html; charset=utf-8');
    if (req.method === 'GET') return res.end('<form method="post" enctype="multipart/form-data"><input type="file" name="file"><button>Загрузить</button></form>');
    data.attempts++;
    try {
      await readUpload(req, 'Прайс.bin', Buffer.from([80,75,3,4,0,255,128,13,10]));
      return res.end('<output>MATCH</output>');
    } catch {
      res.statusCode = 400;
      return res.end('<output>INVALID</output>');
    }
  }
  if (action === 'unauthorized') { res.statusCode = 401; return res.end('Нет доступа'); }
  if (action === 'broken') { res.statusCode = 504; return res.end(); }
  if (req.method === 'POST' && user === 'staff') {
    if (action === 'draft') { data.drafts++; return res.end('ok'); }
    if (action === 'invite') {
      data.attempts++;
      let rate, comment;
      try {
        if (variant === 'lostjson') {
          ({rate, comment} = await new Response(req).json());
        } else {
          const form = await readUpload(req, 'rates.csv', Buffer.from('rate\r\n475\r\n'));
          rate = form.get('rate');
          comment = form.get('comment');
        }
        if (comment !== 'Черновик') throw Error('invalid comment');
      } catch {
        res.statusCode = 400;
        return res.end();
      }
      data.sends++;
      data.rates[variant === 'neighbor' ? 0 : 1] = Number(rate);
      const notify = who => { data[who]++; data.mail.push(who); };
      notify('alpha');
      if (variant === 'duplicate') notify('alpha');
      if (variant === 'leak' || variant === 'edit') notify('beta');
      if (variant === 'lost' || variant === 'lostjson') return res.destroy();
      return setTimeout(() => res.end(JSON.stringify(data.rates)), Number(delay));
    }
  }
  res.setHeader('Content-Type', 'text/html; charset=utf-8');
  const html = content => res.end('<!doctype html><html lang="ru"><meta name="viewport" content="width=device-width"><title>Тендер</title><main>' + content + '</main></html>');
  if (action === 'empty') return html('');
  if (action === 'errors') return html('<button>Отмена</button><img src="broken"><script>console.error("Ошибка загрузки")</script>');
  if (!user) { res.statusCode = 401; return html('Войдите'); }
  const identity = '<b id="user">' + user + '</b><b id="store"></b><script>localStorage.user ||= document.querySelector("#user").textContent; document.querySelector("#store").textContent = localStorage.user</script>';
  if (user !== 'staff') return html(identity + '<h1>Уведомления</h1><p id="count">' + data[user] + '</p>' +
    '<p id="mail">' + data.mail.filter(who => who === user).length + '</p>' + '<div>Новый раунд</div>'.repeat(data[user]));
  const rows = data.rates.map((value, i) => '<tr><th>Корпус ' + (i+1) + '</th><td>Штукатурка</td><td><input style="width:4em" id="r' + (i+1) + '" class="rate" value="' + value + '"></td></tr>');
  if (reverse === '1') rows.reverse();
  html(identity + '<table>' + rows.join('') + '</table>' +
    '<dialog aria-label="Прошлый"><button>Отмена</button></dialog>' +
    '<section><button>Отмена</button></section>'.repeat(4) +
    '<button id="draft">Черновик</button><input type="file" id="file"><textarea id="comment"></textarea>' +
    '<button id="preview" onclick="document.querySelector(\'#new\').showModal()" disabled>Проверить</button>' +
    '<dialog id="new" aria-label="Новый раунд"><p>Альфа</p><button>Отмена</button><button id="send">' +
    (variant === 'edit' ? 'Обновить для обоих' : 'Отправить') + '</button></dialog><output></output>' +
    '<script>const q = s => document.querySelector(s);' +
    'q("#draft").onclick = async () => {await fetch("draft", {method:"POST"});q("#preview").disabled=false};' +
    'q("#send").onclick = async () => {' +
    'const rate=q("#r2").value, comment=q("#comment").value;' +
    (variant === 'lostjson' ? 'const body=JSON.stringify({rate,comment});' :
      'const body=new FormData();body.append("rate",rate);body.append("comment",comment);body.append("file",q("#file").files[0]);') +
    'q("#new").close();try {const r = await fetch("invite",{method:"POST",body});const rates=await r.json();' +
    'q("#r1").value=rates[0];q("#r2").value=rates[1];q("output").hidden=' + (variant === 'hidden') + ';q("output").textContent="Отправлено"' +
    '} catch { q("output").textContent="Исход неизвестен" }}</script>');
}).listen(8790,'0.0.0.0');
