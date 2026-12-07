// Конфиг Playwright по умолчанию в образе vt. Свои конфиги могут расширять его:
//   const base = require('/usr/local/lib/vt/playwright.default.cjs');
module.exports = {
  testDir: process.cwd(),
  reporter: 'list',
  outputDir: require('path').join(process.cwd(), '.vt/pw-results'),
  use: {
    ignoreHTTPSErrors: true, // локальные стенды с самоподписанным CA
    launchOptions: { executablePath: process.env.CHROME_PATH, args: ['--no-sandbox'] },
  },
};
