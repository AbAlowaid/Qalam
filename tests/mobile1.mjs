// Touch behavior on a phone-sized screen.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const ctx = await browser.newContext({ viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 });
const page = await ctx.newPage();
const errs = [], log = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); process.exit(1); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1500);
const cdp = await ctx.newCDPSession(page);
const swipe = async (x, y, dy) => {
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  for (let i = 1; i <= 10; i++) { await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y + dy * i / 10 }] }); await new Promise(r => setTimeout(r, 16)); }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
};
const st = () => page.evaluate(() => document.getElementById('workspace').scrollTop);
const ws = await page.evaluate(() => { const r = document.getElementById('workspace').getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; });

// 1. a finger drag on the page scrolls it (select tool)
const s0 = await st(); await swipe(ws.x + ws.w / 2, ws.y + ws.h * 0.7, -300); await page.waitForTimeout(500);
ok('swiping on the page scrolls it', (await st()) > s0 + 100, `${s0} -> ${await st()}`);
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 0)); await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'm_start.png' });

// 2. tap the document's own text: selects it; tap again: edit
const blk = await page.evaluate(async () => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); await new Promise(r => setTimeout(r, 300)); const b = pv.blocks.find(b => b.text.length > 8); const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom; return { x: r.x + (b.x + b.w / 2) * z, y: r.y + (b.y + b.h / 2) * z, t: b.text }; });
await page.touchscreen.tap(blk.x, blk.y); await page.waitForTimeout(300);
ok('tap on document text selects it', await page.evaluate(() => !!(window.__qalam.viewer.sel && window.__qalam.viewer.sel.block)), blk.t.slice(0, 20));
ok('the bar shows text controls for it (font, size)', await page.locator('#contextbar .font-select').isVisible());
await page.screenshot({ path: SP + 'm_selected_block.png' });
await page.touchscreen.tap(blk.x, blk.y); await page.waitForTimeout(700);
ok('second tap starts editing', await page.evaluate(() => !!window.__qalam.viewer.editing));
await page.keyboard.type(' ok'); await page.waitForTimeout(100);
await page.evaluate(() => document.activeElement && document.activeElement.blur());
await page.evaluate(() => window.__qalam.viewer.hooks); 
await page.touchscreen.tap(ws.x + ws.w / 2, ws.y + ws.h * 0.97); await page.waitForTimeout(400);
ok('edit finished by tapping elsewhere', await page.evaluate(() => !window.__qalam.viewer.editing));

// 3. pinch zooms the document
const z0 = await page.evaluate(() => window.__qalam.viewer.zoom);
await cdp.send('Input.synthesizePinchGesture', { x: ws.x + ws.w / 2, y: ws.y + ws.h / 2, scaleFactor: 1.6, relativeSpeed: 300, gestureSourceType: 'touch' }); await page.waitForTimeout(600);
const z1 = await page.evaluate(() => window.__qalam.viewer.zoom);
ok('pinch changes the document zoom', z1 > z0 * 1.2, `${z0.toFixed(2)} -> ${z1.toFixed(2)}`);
await page.evaluate(() => { const s = document.getElementById('zoomSelect'); });

// 4. multi-select by tapping with the switch
await page.evaluate(() => { const q = window.__qalam; q.viewer.hooks.onToolKey && 0; });
await page.tap('[data-tool=text]');
const place = async (fx, fy, text) => { const pos = await page.evaluate(([fx, fy]) => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { x: r.x + r.width * fx, y: Math.max(170, Math.min(r.y + r.height * fy, 640)) }; }, [fx, fy]); await page.touchscreen.tap(pos.x, pos.y); await page.waitForTimeout(500); await page.keyboard.type(text); await page.evaluate(() => window.__qalam.viewer.hooks); await page.keyboard.press('Escape'); await page.waitForTimeout(250); };
await page.evaluate(() => { window.__qalam.fitWidth(); document.getElementById('workspace').scrollTo(0, 0); }); await page.waitForTimeout(500);
await place(0.3, 0.45, 'One'); await page.tap('[data-tool=text]'); await place(0.3, 0.7, 'Two');
await page.tap('[data-tool=select]'); await page.evaluate(() => window.__qalam.select(null)); await page.waitForTimeout(200);
const nT = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text' && !o.replaces).length);
await page.tap('[data-tool=select]'); await page.waitForTimeout(200);
ok('two text boxes made by touch', nT >= 2, String(nT));
await page.screenshot({ path: SP + 'm_select_tool.png' });
const several = page.locator('#contextbar .multi-btn');
ok('"Several" switch is visible in the select tool', await several.isVisible());
await several.tap(); await page.waitForTimeout(150);
for (const idx of [-2, -1]) {
  const [x, y] = await page.evaluate(i => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const o = Object.values(q.state.objects).flat().filter(o => o.type === 'text' && !o.replaces).slice(i)[0]; const el = pv.objEls.get(o.id); el.scrollIntoView({ block: 'center' }); const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }, idx);
  await page.waitForTimeout(150);
  await page.touchscreen.tap(x, y); await page.waitForTimeout(250);
  console.log('tap', x, y, JSON.stringify(await page.evaluate(() => ({ mm: window.__qalam.viewer.multiMode, multi: window.__qalam.viewer.multi.length, sel: !!window.__qalam.viewer.sel, tool: window.__qalam.viewer.tool, top: (() => { const e = document.elementFromPoint(0, 0); return e && e.className; })() }))));
}
ok('tapping two boxes with the switch on selects both', (await page.evaluate(() => window.__qalam.viewer.multi.length)) === 2);
await page.screenshot({ path: SP + 'm_multi.png' });
await page.locator('#contextbar .swatch[aria-label="#1F4E9C"]').tap(); await page.waitForTimeout(200);
const cols = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text' && !o.replaces).slice(-2).map(o => o.color));
ok('color changes both on a phone', cols.every(c => c === '#1F4E9C'), cols.join());
await page.tap('#contextbar .para-btn').catch(() => {}); await page.waitForTimeout(450);
const small = await page.evaluate(() => [...document.querySelectorAll('#paraPop button')].map(b => ({ n: b.getAttribute('aria-label') || b.textContent.trim(), r: b.getBoundingClientRect() })).filter(x => x.r.width && (x.r.width < 44 || x.r.height < 44)).map(x => x.n + ' ' + Math.round(x.r.width) + 'x' + Math.round(x.r.height)).join(', ') || '0');
ok('paragraph popover buttons are 44px or larger', small === '0', small);
await page.tap('[data-tool=select]');
// undo button works with the keyboard closed
await page.tap('#undoBtn'); await page.waitForTimeout(200);
const cols2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text' && !o.replaces).slice(-2).map(o => o.color));
ok('Undo button reverts the color', cols2.every(c => c !== '#1F4E9C'), cols2.join());
const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
ok('no horizontal page overflow', overflow <= 0, String(overflow));
ok('no console errors', errs.length === 0, JSON.stringify(errs.slice(0, 3)));
console.log(log.join('\n'));
await browser.close(); server.close();
