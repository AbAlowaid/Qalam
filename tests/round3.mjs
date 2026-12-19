// Round 3: pan, zoom anchoring, group resize, text defaults, colors, links, triangle, page tools, dialogs.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const ctx = await browser.newContext({ viewport: { width: 1280, height: 860 }, acceptDownloads: true });
const page = await ctx.newPage();
const errors = [], log = [];
page.on('console', m => { if (m.type() === 'error' || m.type() === 'warning') errors.push(m.type() + ': ' + m.text()); });
page.on('pageerror', e => errors.push('pageerror: ' + e.message));
const ok = (name, cond, extra = '') => log.push(`${cond ? 'PASS' : 'FAIL'}  ${name} ${extra}`);
const Q = fn => page.evaluate(fn);
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.waitForTimeout(600);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1500);

// ---- brand and title
ok('brand shows only the logo', (await page.locator('.brand-name').count()) === 0 && (await page.locator('.brand svg').count()) === 1);
ok('English title', (await page.title()) === 'Qalam · Warraq');
await page.click('#langBtn'); await page.waitForTimeout(200);
ok('Arabic title is قلم · وَرَّاق', (await page.title()) === 'قلم · وَرَّاق');
await page.click('#langBtn'); await page.waitForTimeout(200);

// ---- zoom follows the pointer
const pageRect = async () => page.evaluate(() => { const r = document.querySelector('.page-frame').getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height }; });
await page.evaluate(() => window.__qalam.fitWidth());
await page.waitForTimeout(300);
const cx = 600, cy = 400;
const before = await pageRect();
const fx0 = (cx - before.l) / before.w, fy0 = (cy - before.t) / before.h;
await page.mouse.move(cx, cy);
await page.keyboard.down('Control');
for (let i = 0; i < 4; i++) { await page.mouse.wheel(0, -100); await page.waitForTimeout(40); }
await page.keyboard.up('Control');
await page.waitForTimeout(900);
const after = await pageRect();
const fx1 = (cx - after.l) / after.w, fy1 = (cy - after.t) / after.h;
ok('wheel zoom grew the page', after.w > before.w * 1.3, `(${Math.round(before.w)} -> ${Math.round(after.w)})`);
ok('the point under the pointer stays under the pointer', Math.abs(fx1 - fx0) < 0.01 && Math.abs(fy1 - fy0) < 0.01, `(dx ${(fx1 - fx0).toFixed(4)}, dy ${(fy1 - fy0).toFixed(4)})`);
await page.keyboard.down('Control');
for (let i = 0; i < 6; i++) { await page.mouse.wheel(0, 100); await page.waitForTimeout(40); }
await page.keyboard.up('Control');
await page.waitForTimeout(900);
await page.evaluate(() => window.__qalam.fitWidth());
await page.waitForTimeout(300);

// ---- panning
const ws = () => page.evaluate(() => { const w = document.getElementById('workspace'); return { x: w.scrollLeft, y: w.scrollTop }; });
await page.evaluate(() => window.__qalam.viewer.hooks && 0);
let s0 = await ws();
await page.keyboard.down('Shift');
await page.mouse.move(700, 600); await page.mouse.down(); await page.mouse.move(700, 450, { steps: 6 }); await page.mouse.up();
await page.keyboard.up('Shift');
let s1 = await ws();
ok('Shift + drag moves the view (down the page)', s1.y > s0.y + 100, `(${s0.y} -> ${s1.y})`);
await page.waitForTimeout(700);
s0 = await ws();
await page.keyboard.down('Shift');
await page.mouse.move(1100, 600); await page.mouse.down(); await page.mouse.move(1100, 520, { steps: 6 }); await page.mouse.up();
await page.keyboard.up('Shift');
s1 = await ws();
ok('Shift + drag on empty page space moves the view', s1.y > s0.y + 50, `(${s0.y} -> ${s1.y})`);
ok('no selection box appeared from the shift drag', (await page.locator('.marquee').count()) === 0);
await page.waitForTimeout(700);
s0 = await ws();
await page.mouse.move(265, 500); await page.mouse.down(); await page.mouse.move(265, 420, { steps: 5 }); await page.mouse.up();
s1 = await ws();
ok('dragging the desk beside the page moves the view', s1.y > s0.y + 40, `(${s0.y} -> ${s1.y})`);
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 0));
await page.waitForTimeout(300);

// ---- text: one click places one box, tool returns to Select, direction follows the letters
await page.click('[data-tool=text]');
await page.mouse.click(700, 700);
await page.waitForTimeout(400);
ok('tool is Select right after placing text', (await Q(() => window.__qalam.viewer.tool)) === 'select');
await page.keyboard.insertText('Hello world');
await page.waitForTimeout(150);
let t1 = await Q(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'text' && o.text === 'Hello world'); const el = document.querySelector(`.obj[data-id="${o.id}"] .txt`); return { dir: getComputedStyle(el).direction, align: getComputedStyle(el).textAlign, odir: o.dir }; });
ok('English text is left-to-right', t1.dir === 'ltr' && t1.align === 'left', JSON.stringify(t1));
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
await page.click('[data-tool=text]');
await page.mouse.click(700, 760);
await page.waitForTimeout(400);
await page.keyboard.insertText('مرحبا بالعالم');
await page.waitForTimeout(150);
t1 = await Q(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'text' && o.text === 'مرحبا بالعالم'); const el = document.querySelector(`.obj[data-id="${o.id}"] .txt`); return { dir: getComputedStyle(el).direction, align: getComputedStyle(el).textAlign }; });
ok('Arabic text is right-to-left', t1.dir === 'rtl' && t1.align === 'right', JSON.stringify(t1));
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
await page.mouse.click(700, 725);
ok('clicking empty space after a text did not add another one', (await Q(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').length)) === 2);

// ---- direction buttons show the resolved direction, in Arabic UI the row starts right-first
const dirState = await page.evaluate(async () => {
  const o = Object.values(window.__qalam.state.objects).flat().find(o => o.text === 'Hello world');
  window.__qalam.select({ pageId: Object.keys(window.__qalam.state.objects).find(k => window.__qalam.state.objects[k].includes(o)), id: o.id });
  return 1;
});
await page.waitForTimeout(250);
await page.click('.para-btn'); await page.waitForTimeout(200);
const pressed = await page.evaluate(() => [...document.querySelectorAll('#paraPop .btn[aria-pressed="true"]')].map(b => b.getAttribute('aria-label')));
ok('paragraph popover marks left alignment and left-to-right for English text', pressed.includes('Align left') && pressed.includes('Left to right'), pressed.join(','));
await page.screenshot({ path: SP + 'para-en.png' });
await page.click('#langBtn'); await page.waitForTimeout(400);
await page.click('.para-btn'); await page.waitForTimeout(250);
const order = await page.evaluate(() => {
  const x = a => [...document.querySelectorAll('#paraPop .pop-row')[a].querySelectorAll('.btn')].map(b => Math.round(b.getBoundingClientRect().left) + ':' + b.getAttribute('aria-label'));
  return { align: x(0), dir: x(1) };
});
const sortedAlign = order.align.slice().sort((a, b) => parseInt(a) - parseInt(b)).map(x => x.split(':')[1]);
ok('Arabic UI: alignment buttons run right, center, left from the right edge', sortedAlign[sortedAlign.length - 1].includes('يمين'), sortedAlign.join(' | '));
await page.screenshot({ path: SP + 'para-ar.png' });
await page.keyboard.press('Escape');
await page.click('#langBtn'); await page.waitForTimeout(300);

// ---- the context bar does not shift when a slider changes its number
await page.click('[data-tool=shape]'); await page.waitForTimeout(250);
const barX = () => page.evaluate(() => [...document.querySelectorAll('#contextbar .ctx-group')].map(g => Math.round(g.getBoundingClientRect().left)).join(','));
const range = page.locator('#contextbar input[type=range]').first();
const b0 = await barX();
await range.evaluate(el => { el.value = 9.5; el.dispatchEvent(new Event('input', { bubbles: true })); });
const b1 = await barX();
await range.evaluate(el => { el.value = 14; el.dispatchEvent(new Event('input', { bubbles: true })); });
const b2 = await barX();
ok('context bar items keep their places while a slider value changes', b0 === b1 && b1 === b2, `${b0} | ${b2}`);

// ---- shapes: triangle, colors row, select after placing
ok('triangle is offered in Shapes', (await page.locator('#contextbar [aria-label="Triangle"]').count()) === 1);
await page.click('#contextbar [aria-label="Triangle"]');
await page.mouse.move(400, 300); await page.mouse.down(); await page.mouse.move(520, 400, { steps: 5 }); await page.mouse.up();
await page.waitForTimeout(300);
ok('shape placed as triangle and tool went back to Select', (await Q(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'shape'); return o && o.kind === 'triangle' && window.__qalam.viewer.tool === 'select'; })));
ok('triangle drawn as a polygon', (await page.locator('.obj.t-shape svg polygon').count()) === 1);
const sw = await page.evaluate(() => [...document.querySelectorAll('#contextbar .swatch-row')].map(r => [...r.querySelectorAll('.swatch:not(.custom)')].map(b => (b.title || '') ).join(' ')));
ok('stroke row: basics then document colors', sw.length >= 2 && sw[0].startsWith('#FFFFFF #1E7B4F #1F4E9C #BF3B24 #000000'), JSON.stringify(sw[0]));
await page.screenshot({ path: SP + 'shape.png' });

// ---- deselect leaves no ring
await page.mouse.click(900, 700);
await page.waitForTimeout(200);
const ring = await page.evaluate(() => { const a = document.activeElement; return a && a.classList.contains('obj'); });
ok('no object keeps focus after deselecting', !ring);
ok('selection box is gone', (await page.locator('.sel').count()) === 0);

// ---- export contains the triangle path and no errors
const out = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return r.bytes.length; });
ok('export works with a triangle', out > 1000);

await page.screenshot({ path: SP + 'final.png' });
console.log(log.join('\n'));
console.log('console errors:', errors.length ? errors : 'none');
await browser.close(); process.exit(0);
