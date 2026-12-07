import { browser } from 'k6/browser';
import { check } from 'k6';
const base = __ENV.BASE_URL || 'http://localhost:8787';
export const options = {
  scenarios: { ui: { executor: 'shared-iterations', options: { browser: { type: 'chromium' } } } },
  thresholds: { checks: ['rate==1'] },
};
export default async function () {
  const page = await browser.newPage();
  try {
    await page.goto(base);
    await page.locator('#inc').click();
    check(await page.locator('#count').textContent(), { 'счётчик = 1': v => v === '1' });
    await page.screenshot({ path: '.vt/shots/k6-home.png' });
  } finally { await page.close(); }
}
