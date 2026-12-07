const { test, expect } = require('@playwright/test');

test('главная: заголовок и счётчик', async ({ page }) => {
  await page.goto('/');
  await expect(page).toHaveTitle(/Vibe Harness/);
  await page.click('#inc'); await page.click('#inc');
  await expect(page.locator('#count')).toHaveText('2');
});

test('форма приветствия', async ({ page }) => {
  await page.goto('/');
  await page.fill('#name', 'Dan');
  await page.click('button[type=submit]');
  await expect(page.locator('#result')).toHaveText('Hello, Dan!');
});

test('навигация на About', async ({ page }) => {
  await page.goto('/');
  await page.click('nav >> text=About');
  await expect(page.locator('h1')).toHaveText('About');
});

test('скриншот сохраняется для агента', async ({ page }, info) => {
  await page.goto('/');
  const p = '.vt/shots/playwright-home.png';
  await page.screenshot({ path: p, fullPage: true });
  expect(require('fs').statSync(p).size).toBeGreaterThan(1000);
});
