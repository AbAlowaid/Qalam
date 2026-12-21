import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { port, server } = await serve();
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const base = 'http://localhost:' + port + '/';
const errors = [];
try {
  const context = await browser.newContext({ serviceWorkers: 'block', locale: 'en-US', hasTouch: true });
  context.on('page', p => p.on('pageerror', e => errors.push(e.message)));
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  const names = { sheets: 'Budget <img src=x>', midad: 'وَرَقَة April', minbar: 'Review 2026' };
  await page.goto(base);
  await page.click('#recentBtn');
  await page.getByText('No files saved here yet.').waitFor();
  await page.keyboard.press('Escape');
  assert(await page.locator('#recentBtn').evaluate(el => document.activeElement === el));
  for (const [path, name] of Object.entries(names)) {
    await page.goto(base + path + '/');
    await page.click('.w-actions .btn:not(.primary)');
    await page.fill('.doc-name', name);
    await page.locator('.doc-name').blur();
    await page.evaluate(path => window[path === 'sheets' ? 'daftar' : path].persist(), path);
  }
  await page.goto(base);
  assert.equal(await page.locator('#recentFiles li').count(), 0);
  await page.click('#recentBtn');
  await page.waitForSelector('#recentFiles li:nth-child(3)');
  assert.equal(await page.locator('#recentFiles img').count(), 3);
  assert.equal(await page.locator('#recentFiles bdi').first().textContent(), names.minbar);
  await page.fill('#recentSearch', 'ورقة');
  assert.deepEqual(await page.locator('#recentFiles bdi:visible').allTextContents(), [names.midad]);
  await page.click('#recentClose');
  await page.click('#langBtn');
  await page.click('#themeBtn');
  await page.setViewportSize({ width: 320, height: 640 });
  for (const [path, name] of Object.entries(names)) {
    await page.tap('#recentBtn');
    await page.waitForSelector('#recentFiles li:nth-child(3)');
    assert(await page.locator('#recentDialog').evaluate(el => el.scrollWidth <= el.clientWidth));
    await page.locator('#recentFiles a[href^="' + path + '/"]').tap();
    await page.waitForSelector('#app[data-view=editor]');
    assert.equal(await page.inputValue('.doc-name'), name);
    await page.goBack();
    await page.waitForSelector('#recentBtn');
  }
  const blocked = await context.newPage();
  await blocked.addInitScript(() => Object.defineProperty(window, 'indexedDB', { value: undefined }));
  await blocked.goto(base);
  await blocked.click('#recentBtn');
  await blocked.getByText(/تعذر قراءة|تتعذر قراءة|unavailable/).waitFor({ timeout: 5000 });
  assert.deepEqual(errors, []);
  console.log('PASS recent file search, local reopening, Back, RTL touch and unavailable storage');
} finally {
  await browser.close();
  server.close();
}
