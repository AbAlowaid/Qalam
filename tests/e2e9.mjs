import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
page.on('console', m => { if (m.type() !== 'log') console.log('[console.' + m.type() + ']', m.text()); });
page.on('pageerror', e => console.log('[pageerror]', e.message, e.stack?.split('\n').slice(0,3).join(' | ')));
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas');
await page.waitForTimeout(1500);
// merge
await page.setInputFiles('#mergeInput', 'tests/samples/sample1.pdf');
await page.waitForTimeout(1500);
console.log('pages after merge', await page.evaluate(() => window.__qalam.state.pages.length));
// scroll back to top
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 0));
await page.waitForTimeout(400);
const pt = (x, y) => page.evaluate(([x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [x, y]);
// place a text then drag it near the paragraph's left edge to trigger a guide
await page.click('[data-tool=text]');
let p = await pt(300, 400);
await page.mouse.click(p.x, p.y); await page.waitForTimeout(300); await page.keyboard.type('Drag me'); await page.keyboard.press('Escape');
await page.waitForTimeout(200);
await page.click('[data-tool=select]');
let a = await pt(310, 405);
let b = await pt(62, 405);   // paragraph left edge is x=56.7
await page.mouse.move(a.x, a.y); await page.mouse.down();
await page.mouse.move((a.x + b.x) / 2, b.y); await page.mouse.move(b.x, b.y);
const guides = await page.locator('.guide').count();
console.log('guides visible while dragging', guides);
await page.screenshot({ path: SP + 'e2e9-a.png' });
await page.mouse.up();
console.log('final x', await page.evaluate(() => { const q = window.__qalam; return q.state.objects[q.state.pages[0].id][0].x; }));
// keyboard only: Tab through the chrome
await page.focus('#openBtn');
const order = [];
for (let i = 0; i < 14; i++) { await page.keyboard.press('Tab'); order.push(await page.evaluate(() => { const e = document.activeElement; return (e.id || e.dataset.tool || e.getAttribute('aria-label') || e.tagName); })); }
console.log('tab order', order.join(' > '));
await browser.close(); server.close();
