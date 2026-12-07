const base = require('/usr/local/lib/vt/playwright.default.cjs'); // executablePath уже настроен
module.exports = {
  ...base,
  testDir: './tests',
  testMatch: '**/*.spec.cjs',
  use: { ...base.use, baseURL: process.env.BASE_URL || 'http://localhost:8787' },
};
