// Round 4b: sign dialog (no shake, closes on outside press) and mobile checks for the new UI.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const log = [], errors = [];
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); process.exit(1); });

// ---------- desktop: sign dialog
{
  const ctx = await browser.newContext({ viewport: { width: 1360, height: 880 } });
  const page = await ctx.newPage();
  page.on('console', m => { if (['error', 'warning'].includes(m.type())) errors.push(m.text()); });
  await page.goto(`http://localhost:${port}/pdf/index.html`); await page.waitForTimeout(400);
  await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForSelector('.page-slot canvas.ready');
  await page.click('[data-tool=sign]'); await page.waitForSelector('#signDialog[open]'); await page.waitForTimeout(500);
  const tabs = await page.$$('#signDialog .tabs button, #signDialog [role=tab]');
  const sizes = [];
  const sample = async () => page.evaluate(() => { const d = document.getElementById('signDialog'); const st = d.querySelector('.tab-stage'); const r = d.getBoundingClientRect(); return { dw: Math.round(r.width), dh: Math.round(r.height), sh: Math.round(st.getBoundingClientRect().height), sx: d.scrollWidth - d.clientWidth }; });
  sizes.push(await sample());
  for (let round = 0; round < 2; round++) for (const [ti, t] of tabs.entries()) { await t.click(); for (let i = 0; i < 6; i++) { await page.waitForTimeout(60); const z = await sample(); z.tag = round + ':' + ti + ':' + i; sizes.push(z); } }
  const uniq = k => new Set(sizes.map(s => s[k])).size;
  ok('sign dialog: width, height and stage height never change while switching tabs', uniq('dw') === 1 && uniq('dh') === 1 && uniq('sh') === 1, sizes.map(s => s.tag + '=' + s.dh).join(' '));
  ok('and no horizontal overflow appears', sizes.every(s => s.sx <= 0));
  await page.mouse.click(20, 440); await page.waitForTimeout(300);
  ok('pressing outside the sign window closes it', !(await page.evaluate(() => document.getElementById('signDialog').open)));
  await page.click('[data-tool=sign]'); await page.waitForSelector('#signDialog[open]');
  const box = await page.locator('#signDialog .dialog-inner').boundingBox();
  await page.mouse.move(box.x + 50, box.y + 50); await page.mouse.down(); await page.mouse.move(20, 440); await page.mouse.up(); await page.waitForTimeout(250);
  ok('dragging from inside to outside does not close it', await page.evaluate(() => document.getElementById('signDialog').open));
  await page.keyboard.press('Escape');
  await ctx.close();
}

// ---------- mobile
for (const dark of [false, true]) for (const rtl of [false, true]) {
  const ctx = await browser.newContext({ viewport: { width: 390, height: 780 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true });
  const page = await ctx.newPage();
  page.on('console', m => { if (['error', 'warning'].includes(m.type())) errors.push('mobile: ' + m.text()); });
  await page.goto(`http://localhost:${port}/pdf/index.html`); await page.waitForTimeout(400);
  if (dark) await page.evaluate(() => document.getElementById('themeBtn').click()); if (rtl) await page.evaluate(() => document.getElementById('langBtn').click());
  const tag = `m-${dark ? 'dark' : 'light'}-${rtl ? 'ar' : 'en'}`;
  await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForSelector('.page-slot canvas.ready'); await page.waitForTimeout(900);
  ok(`${tag}: no tab bar on mobile`, (await page.locator('#docTabs').isHidden()));
  ok(`${tag}: no horizontal overflow`, await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
  const rects = await page.evaluate(() => ['downloadBtn', 'dlMenuBtn'].map(id => { const r = document.getElementById(id).getBoundingClientRect(); return { id, w: Math.round(r.width), h: Math.round(r.height), vis: r.width > 0 && r.right <= innerWidth + 1 && r.left >= -1 }; }));
  ok(`${tag}: download split fits on screen, targets >= 28 wide / 40 high`, rects.every(r => r.vis && r.h >= 40 && r.w >= 28), JSON.stringify(rects));
  await page.screenshot({ path: SP + tag + '-top.png' });
  if (!dark && !rtl) {
    await page.tap('#dlMenuBtn'); await page.waitForTimeout(350); await page.screenshot({ path: SP + tag + '-dlmenu.png' });
    const m = await page.evaluate(() => { const r = document.querySelector('.menu.cm').getBoundingClientRect(); return { l: r.left, r: r.right, w: innerWidth, items: [...document.querySelectorAll('.menu.cm .cm-item')].map(e => Math.round(e.getBoundingClientRect().height)) }; });
    ok(`${tag}: arrow menu stays inside the screen with tall rows`, m.l >= 0 && m.r <= m.w && m.items.every(h => h >= 40), JSON.stringify(m));
    await page.tap('.menu.cm .cm-item:has-text("More options")'); await page.waitForSelector('#dlDialog[open]'); await page.waitForTimeout(300);
    await page.screenshot({ path: SP + tag + '-dldialog.png' });
    ok(`${tag}: options dialog fits the screen`, await page.evaluate(() => { const r = document.querySelector('#dlDialog').getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight + 1 && document.getElementById('dlDialog').scrollWidth <= document.getElementById('dlDialog').clientWidth; }));
    await page.tap('#dlCancel'); await page.waitForTimeout(250);
  }
  // thumbs drawer and crop
  await page.tap('#pagesToggle');
  await page.waitForTimeout(500);
  await page.screenshot({ path: SP + tag + '-drawer.png' });
  const act = await page.evaluate(() => { const a = document.querySelector('.thumb-actions'); if (!a) return null; const r = a.getBoundingClientRect(); const bs = [...a.children].map(b => { const q = b.getBoundingClientRect(); return [Math.round(q.width), Math.round(q.height)]; }); return { w: Math.round(r.width), inView: r.right <= innerWidth && r.left >= 0, bs }; });
  ok(`${tag}: page action buttons are 44px and inside the drawer`, act && act.inView && act.bs.every(([w, h]) => w >= 44 && h >= 44), JSON.stringify(act));
  const cropBtn = page.locator('.thumb-actions button[aria-label], .thumb-actions button').nth(3);
  await cropBtn.tap(); await page.waitForTimeout(700);
  if (await page.locator('#cropDialog[open]').count()) {
    await page.screenshot({ path: SP + tag + '-crop.png' });
    ok(`${tag}: crop dialog fits the screen`, await page.evaluate(() => { const d = document.getElementById('cropDialog'), r = d.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight + 1 && d.scrollWidth <= d.clientWidth; }));
    const hs = await page.evaluate(() => [...document.querySelectorAll('#cropBox i')].map(i => { const r = i.getBoundingClientRect(); return Math.min(r.width, r.height); }));
    const hit = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('#cropBox i'), '::after').top));
    ok(`${tag}: crop handles have a generous touch area (size + invisible margin)`, hs.length === 8 && hs.every(h => h + 2 * Math.abs(hit) >= 32), hs[0] + ' + ' + hit);
    await page.tap('#cropCancel'); await page.waitForTimeout(200);
  } else ok(`${tag}: crop dialog opens from the drawer`, false);
  // right-click menu must not be installed for touch
  await page.evaluate(() => document.querySelector('#workspace').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 200, clientY: 300 })));
  ok(`${tag}: no custom context menu on touch devices`, (await page.locator('.menu.cm').count()) === 0);
  await ctx.close();
}
console.log(log.join('\n'));
console.log('console errors:', errors.length ? errors : 'none');
await browser.close(); process.exit(0);
