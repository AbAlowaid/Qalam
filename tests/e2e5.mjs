import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
page.on('console', m => { if (m.type() !== 'log') console.log('[console.' + m.type() + ']', m.text()); });
page.on('pageerror', e => console.log('[pageerror]', e.message, e.stack?.split('\n').slice(0,3).join(' | ')));
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.waitForTimeout(500);
// Arabic UI + dark theme, empty state
await page.click('#langBtn'); await page.click('#themeBtn');
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'e2e5-ar-empty.png' });
// blank page
await page.click('#emptyBlank');
await page.waitForSelector('.page-slot canvas');
await page.waitForTimeout(800);
const pt = (x, y) => page.evaluate(([x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [x, y]);
// Arabic text on blank page
await page.click('[data-tool=text]');
let p = await pt(300, 120);
await page.mouse.click(p.x, p.y);
await page.waitForTimeout(300);
await page.keyboard.insertText('مرحبا بكم في محرر وراق');
await page.keyboard.press('Escape');
await page.waitForTimeout(200);
// English text
await page.click('[data-tool=text]');
p = await pt(100, 200);
await page.mouse.click(p.x, p.y);
await page.keyboard.type('Hello world, mixed مثال 123');
await page.keyboard.press('Escape');
await page.waitForTimeout(200);
// signature: draw
await page.click('[data-tool=sign]');
await page.waitForSelector('#signDialog[open]');
const pad = await page.locator('#signPad').boundingBox();
await page.mouse.move(pad.x + 40, pad.y + 100); await page.mouse.down();
for (let i = 0; i < 30; i++) await page.mouse.move(pad.x + 40 + i * 12, pad.y + 100 + Math.sin(i / 3) * 40);
await page.mouse.up();
await page.screenshot({ path: SP + 'e2e5-sign.png' });
await page.click('#signUse');
await page.waitForTimeout(500);
console.log('objs', await page.evaluate(() => window.__qalam.state.objects[window.__qalam.state.pages[0].id].map(o => o.type + ':' + (o.text||'') + ':' + o.dir)));
await page.screenshot({ path: SP + 'e2e5-ar-doc.png' });
const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), bad: [...r.warnings.badChars] }; });
fs.writeFileSync(SP + 'e2e5-out.pdf', Buffer.from(r.b));
console.log('export', r.b.length, r.bad);
await browser.close(); server.close();
