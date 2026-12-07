// Пример плагина шага: `greet: {name}` — пишет приветствие в заголовок и возвращает его.
module.exports = async ({ page, args }) => page.evaluate((n) => { const t = 'Привет, ' + n; document.title = t; return t; }, String(args.name));
