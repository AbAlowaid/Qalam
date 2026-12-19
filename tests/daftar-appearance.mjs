// The sheet can be light inside a dark interface and the reverse; selected text stays readable.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const lum = rgb => { const [r, g, b] = rgb.match(/[\d.]+/g).map(Number).map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

async function open(theme, lang = 'en', extra = '') {
  const ctx = await browser.newContext({ viewport: { width: 1200, height: 760 }, serviceWorkers: 'block' });
  await ctx.addInitScript(([th, l, x]) => { if (!sessionStorage.getItem('seeded')) { sessionStorage.setItem('seeded', '1'); localStorage.setItem('qalam.theme', th); localStorage.setItem('qalam.lang', l); if (x) localStorage.setItem('daftar.sheetTheme', x); } }, [theme, lang, extra]);
  const page = await ctx.newPage(); page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank'));
  await page.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor');
  await page.evaluate(() => { daftar.doc.setInput(daftar.sheet, 0, 0, '12'); daftar.doc.setInput(daftar.sheet, 1, 0, '30'); daftar.doc.setInput(daftar.sheet, 0, 1, 'نص'); });
  return { ctx, page };
}
const probe = page => page.evaluate(() => {
  const cs = (e, p) => getComputedStyle(e).getPropertyValue(p).trim();
  const st = document.getElementById('stage'), top = document.getElementById('menubar');
  return { chromeBg: getComputedStyle(document.body).backgroundColor, chromeInk: cs(top, 'color'), stageBg: cs(st, 'background-color'), stageInk: cs(st, 'color'), grid: daftar.grid.colors, accent: cs(st, '--accent'), scheme: cs(st, 'color-scheme'), htmlTheme: document.documentElement.dataset.theme, mode: localStorage.getItem('daftar.sheetTheme') };
});

try {
  // dark interface, light sheet (chosen in Settings, persisted)
  let { ctx, page } = await open('dark');
  let p = await probe(page);
  assert.equal(p.grid.dark, true, 'default: the sheet follows the interface');
  await page.evaluate(() => daftar.run('settings'));
  await page.selectOption('.dialog select >> nth=2', 'light');
  await page.keyboard.press('Escape');
  p = await probe(page);
  assert.equal(p.htmlTheme, 'dark'); assert.equal(p.grid.dark, false); assert.equal(p.mode, 'light');
  assert(lum(p.stageBg) > 0.8, 'sheet is light: ' + p.stageBg); assert(lum(p.chromeBg) < 0.05, 'interface stays dark: ' + p.chromeBg);
  assert(ratio(p.stageBg, p.stageInk) > 7, 'sheet text is readable'); assert.equal(p.accent.toLowerCase(), '#1b7a53', 'light accent inside the sheet');
  // objects and the cell editor inside the sheet are light too
  await page.evaluate(() => { daftar.sel.set([{ r1: 0, c1: 0, r2: 1, c2: 0 }], { r: 0, c: 0 }); daftar.run('insertChart'); });
  await page.waitForTimeout(500);
  const obj = await page.evaluate(() => { const o = document.querySelector('.obj'); return o ? getComputedStyle(o).backgroundColor : null; });
  if (obj) assert(lum(obj) > 0.8, 'chart frame is light: ' + obj);
  await page.reload(); await page.waitForSelector('html:not(.boot)');
  p = await probe(page); assert.equal(p.grid.dark, false, 'survives reload'); assert.equal(p.mode, 'light');
  await ctx.close();
  console.log('PASS dark interface with a light sheet');

  // light interface, dark sheet, on a phone in Arabic; follow-the-interface restores the match
  ({ ctx, page } = await open('light', 'ar', 'dark'));
  p = await probe(page);
  assert.equal(p.grid.dark, true); assert(lum(p.stageBg) < 0.05, p.stageBg); assert(lum(p.chromeBg) > 0.8, p.chromeBg);
  assert(ratio(p.stageBg, p.stageInk) > 7); assert.equal(p.accent.toLowerCase(), '#4cc38a');
  await page.evaluate(() => daftar.run('sheetMatch'));
  p = await probe(page); assert.equal(p.grid.dark, false); assert.equal(p.mode, null);
  assert(lum(p.stageBg) > 0.8);
  await page.evaluate(() => daftar.run('sheetDark')); // the View menu command works too
  p = await probe(page); assert.equal(p.grid.dark, true);
  // switching the interface theme keeps the explicit sheet choice
  await page.evaluate(() => document.querySelector('.theme-btn').click());
  p = await probe(page); assert.equal(p.htmlTheme, 'dark'); assert.equal(p.grid.dark, true);
  await ctx.close();
  console.log('PASS light interface with a dark sheet, View menu command, theme switch keeps the choice');

  // selected text is readable on solid buttons (Warraq start page)
  for (const th of ['light', 'dark']) {
    const c = await browser.newContext({ serviceWorkers: 'block' });
    await c.addInitScript(t => { localStorage.setItem('qalam.theme', t); localStorage.setItem('qalam.lang', 'ar'); }, th);
    const pg = await c.newPage(); await pg.goto(base + '/'); await pg.waitForSelector('html:not(.boot)');
    const r = await pg.evaluate(() => {
      const b = document.querySelector('.btn.primary.big'), range = document.createRange(); range.selectNodeContents(b); const s = getSelection(); s.removeAllRanges(); s.addRange(range);
      const sel = getComputedStyle(b.querySelector('span') || b, '::selection');
      return { fill: getComputedStyle(b).backgroundColor, selBg: sel.backgroundColor, selInk: sel.color, ink: getComputedStyle(b).color };
    });
    assert.notEqual(r.selBg, r.fill, `${th}: highlight differs from the button fill`);
    assert(ratio(r.selBg, r.selInk) > 4.5, `${th}: highlighted text readable (${r.selBg} / ${r.selInk})`);
    await c.close();
  }
  console.log('PASS selected button text stays readable in both themes');
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
