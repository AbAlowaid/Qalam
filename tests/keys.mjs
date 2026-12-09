import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/943202106052/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
const errs = []; page.on('pageerror', e => errs.push(e.message)); page.on('console', m => { if (m.type() === 'error') errs.push(m.text()); });
await page.goto(`http://localhost:${port}/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1200);
await page.click('#workspace', { position: { x: 5, y: 5 } });
const res = {};
for (const [k, tool] of [['t', 'text'], ['p', 'draw'], ['h', 'markup'], ['r', 'shape'], ['w', 'cover'], ['m', 'mark'], ['v', 'select']]) {
  await page.keyboard.press(k); await page.waitForTimeout(80);
  res[k] = await page.evaluate(() => window.__qalam.viewer.tool) === tool;
}
console.log('tool shortcuts', JSON.stringify(res));
const order0 = await page.evaluate(() => window.__qalam.state.pages.map(p => p.src).join(','));
await page.focus('.thumb:nth-child(1) .thumb-btn'); await page.keyboard.press('Alt+ArrowDown'); await page.waitForTimeout(300);
console.log('alt+down reorder', order0, '->', await page.evaluate(() => window.__qalam.state.pages.map(p => p.src).join(',')), '| focus kept on a thumbnail button:', await page.evaluate(() => document.activeElement.className));
await page.keyboard.press('Control+z'); await page.waitForTimeout(200);
console.log('undo reorder ->', await page.evaluate(() => window.__qalam.state.pages.map(p => p.src).join(',')));
console.log('errors', errs);
await browser.close(); server.close();
