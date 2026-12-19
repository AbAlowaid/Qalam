// Regressions for frozen-pane selection, border double-click, menu state and icons, the Map chart,
// the dark tool switcher and fonts at the first visible frame.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];

async function open(lang, theme, viewport = { width: 1280, height: 800 }) {
  const ctx = await browser.newContext({ viewport, serviceWorkers: 'block' });
  await ctx.addInitScript(([l, t]) => { try { localStorage.setItem('qalam.lang', l); localStorage.setItem('qalam.theme', t); } catch { /* ignore */ } }, [lang, theme]);
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
  return { ctx, page };
}
async function blank(page) {
  await page.goto(base + '/sheets/');
  await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank'));
  await page.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor');
  await page.waitForTimeout(300);
}

try {
  // ---- double-click on a header border fits the column or row ----
  {
    const { ctx, page } = await open('en', 'light');
    await blank(page);
    await page.evaluate(() => { const d = daftar.doc, s = daftar.sheet; d.setInput(s, 0, 0, 'A very long piece of text that overflows the column'); d.setInput(s, 2, 1, 'x'); d.setSizes(s, 'row', [2], 70); });
    const before = await page.evaluate(() => ({ col: daftar.sheet.colSize.get(0), row: daftar.sheet.rowSize.get(2) }));
    const spot = await page.evaluate(() => { const g = daftar.grid, r = g.canvas.getBoundingClientRect(); return { colX: r.x + g.vx(1), colY: r.y + g.headH / 2, rowX: r.x + g.headW / 2, rowY: r.y + g.vy(3) }; });
    await page.mouse.dblclick(spot.colX, spot.colY);
    await page.waitForTimeout(150);
    const col = await page.evaluate(() => daftar.sheet.colSize.get(0));
    assert(col > before.col + 80, `column ${before.col} -> ${col}`);
    await page.mouse.dblclick(spot.rowX, spot.rowY);
    await page.waitForTimeout(150);
    const row = await page.evaluate(() => daftar.sheet.rowSize.get(2));
    assert(row < before.row, `row ${before.row} -> ${row}`);
    // one undo step per fit
    await page.evaluate(() => daftar.run('undo'));
    assert.equal(await page.evaluate(() => daftar.sheet.rowSize.get(2)), before.row);
    // a double click on a cell still edits it
    await page.evaluate(() => daftar.sel.set([{ r1: 5, c1: 3, r2: 5, c2: 3 }], { r: 5, c: 3 }));
    const cell = await page.evaluate(() => { const g = daftar.grid, r = g.canvas.getBoundingClientRect(), b = g.blockRect(5, 3); return { x: r.x + b.x + b.w / 2, y: r.y + b.y + b.h / 2 }; });
    await page.mouse.dblclick(cell.x, cell.y);
    await page.waitForTimeout(150);
    assert(await page.evaluate(() => daftar.editor.active), 'cell double click opens the editor');
    await ctx.close();
    console.log('PASS border double-click fits columns and rows, one undo step, cells still edit');
  }

  // ---- selection never paints over frozen rows or columns ----
  {
    const { ctx, page } = await open('en', 'light');
    await blank(page);
    await page.evaluate(() => {
      const d = daftar.doc, s = daftar.sheet;
      for (let r = 0; r < 400; r++) for (let c = 0; c < 6; c++) d.setInput(s, r, c, r === 0 ? 'H' + c : String(r * 10 + c));
      s.freeze = { r: 2, c: 1 }; daftar.grid.invalidate();
    });
    const band = () => page.evaluate(() => {
      const g = daftar.grid, f = g.frozenSize(), dpr = g.dpr, ctx = g.canvas.getContext('2d');
      const x = Math.round((g.headW + f.w + 2) * dpr), y = Math.round(g.headH * dpr), w = Math.round((g.W - g.headW - f.w - 2) * dpr), h = Math.round((f.h - 2) * dpr);
      const left = ctx.getImageData(Math.round(g.headW * dpr), Math.round((g.headH + f.h + 2) * dpr), Math.round((f.w - 2) * dpr), Math.round(200 * dpr));
      return { top: Array.from(ctx.getImageData(x, y, w, h).data).join(','), left: Array.from(left.data).join(',') };
    });
    const place = async (range, active, scroll) => {
      await page.evaluate(([rg, a, sc]) => { daftar.sel.set([rg], a); daftar.sheet.scroll.x = sc.x; daftar.sheet.scroll.y = sc.y; daftar.grid.invalidate(); }, [range, active, scroll]);
      await page.waitForTimeout(120);
    };
    // scrolled 5 rows down: rows 6-8 (index 5-7) are now partly under the frozen band
    const away = await (async () => { await place({ r1: 300, c1: 2, r2: 300, c2: 2 }, { r: 300, c: 2 }, { x: 0, y: 130 }); return band(); })();
    await place({ r1: 5, c1: 1, r2: 7, c2: 3 }, { r: 5, c: 1 }, { x: 0, y: 130 });
    const near = await band();
    assert.equal(near.top, away.top, 'frozen rows stay clear of a scrolled selection');
    // and for columns: scroll sideways with a selection that begins under the frozen column
    await place({ r1: 6, c1: 1, r2: 8, c2: 4 }, { r: 6, c: 1 }, { x: 60, y: 0 });
    const side = await band();
    await place({ r1: 300, c1: 5, r2: 300, c2: 5 }, { r: 300, c: 5 }, { x: 60, y: 0 });
    const sideAway = await band();
    assert.equal(side.left, sideAway.left, 'frozen columns stay clear of a scrolled selection');
    // the selection itself is still drawn in the scrolling pane
    await place({ r1: 8, c1: 2, r2: 9, c2: 3 }, { r: 8, c: 2 }, { x: 0, y: 0 });
    const shown = await page.evaluate(() => { const g = daftar.grid, b = g.blockRect(8, 2), d = g.dpr; const px = g.canvas.getContext('2d').getImageData(Math.round((b.x + b.w / 2) * d), Math.round(b.y * d + 1), 1, 1).data; return Array.from(px); });
    assert(shown[1] > shown[0], 'selection outline is visible in the scrolling pane');
    await ctx.close();
    console.log('PASS selection stays out of frozen rows and columns');
  }

  // ---- menu button state, menu icons, dialog icons ----
  {
    const { ctx, page } = await open('ar', 'light');
    await blank(page);
    const bars = await page.locator('.mb').count();
    const missing = [];
    for (let i = 0; i < bars; i++) {
      await page.locator('.mb').nth(i).click();
      await page.waitForSelector('.pop.menu .mi');
      const rows = await page.$$eval('.pop.menu .mi', els => els.map(e => ({ label: e.textContent.trim(), icon: !!e.querySelector('.mi-ic svg, .check') })));
      for (const r of rows) if (!r.icon) missing.push(r.label);
      await page.keyboard.press('Escape');
    }
    assert.deepEqual(missing, [], 'every menu row has an icon: ' + missing.join(', '));
    await page.locator('.mb').nth(4).click();
    await page.waitForSelector('.pop.menu');
    await page.mouse.click(640, 520);
    await page.waitForTimeout(150);
    assert.equal(await page.locator('.mb[aria-expanded="true"]').count(), 0, 'closing a menu clears the highlighted button');
    const bg = await page.locator('.mb').nth(4).evaluate(e => getComputedStyle(e).backgroundColor);
    assert.match(bg, /rgba\(0, 0, 0, 0\)|transparent/);
    // submenus are not stripped either
    await page.locator('.mb').nth(1).click();
    await page.locator('.pop.menu .mi:has(.sub-arrow)').first().hover();
    await page.waitForSelector('.pop.menu >> nth=1');
    assert(await page.$$eval('.pop.menu >> nth=1 >> .mi', els => els.every(e => e.querySelector('.mi-ic svg, .check'))), 'submenu rows have icons');
    await page.keyboard.press('Escape'); await page.keyboard.press('Escape');
    await page.evaluate(() => daftar.run('formatCells'));
    await page.waitForSelector('.dialog > header .dlg-ic svg');
    await page.keyboard.press('Escape');
    // shortcuts stay left to right inside the Arabic menus
    await page.locator('.mb').nth(4).click();
    assert.equal(await page.locator('.pop.menu .kbd').first().evaluate(e => getComputedStyle(e).direction), 'ltr');
    await ctx.close();
    console.log('PASS menu highlight clears, menus and dialogs carry icons');
  }

  // ---- Map chart ----
  {
    const { ctx, page } = await open('ar', 'dark');
    await blank(page);
    await page.evaluate(() => {
      const d = daftar.doc, s = daftar.sheet;
      [['Country', 'Users'], ['السعودية', 90], ['Egypt', 70], ['US', 120], ['UK', 40], ['Narnia', 5]].forEach((row, r) => row.forEach((v, c) => d.setInput(s, r, c, String(v))));
      daftar.sel.set([{ r1: 0, c1: 0, r2: 5, c2: 1 }], { r: 0, c: 0 });
      daftar.run('chart', 'map');
    });
    await page.waitForFunction(() => document.querySelectorAll('.obj.chart svg path').length > 150);
    const info = await page.evaluate(() => ({
      shaded: [...document.querySelectorAll('.obj.chart svg path title')].map(t => t.textContent),
      note: document.querySelector('.obj.chart svg')?.textContent || '',
      type: daftar.sheet.charts[0].type,
    }));
    assert.equal(info.type, 'map');
    assert.equal(info.shaded.length, 4);
    assert(info.shaded.some(x => x.startsWith('المملكة العربية السعودية') || x.startsWith('السعودية')), info.shaded.join('|'));
    assert(info.note.includes('1'), 'unknown names are reported');
    await page.evaluate(() => daftar.run('chartEdit', daftar.sheet.charts[0]));
    await page.waitForSelector('.ch-hint:not([hidden])');
    // English labels and light theme
    await page.evaluate(() => { document.documentElement.lang = 'en'; });
    await ctx.close();
    console.log('PASS map chart matches Arabic names, ISO codes and aliases');
  }

  // ---- tool switcher mark follows the theme ----
  for (const theme of ['dark', 'light']) {
    const { ctx, page } = await open('en', theme);
    await page.goto(base + '/pdf/');
    await page.waitForSelector('html:not(.boot)');
    await page.locator('.tool-switch').click();
    const colors = await page.evaluate(() => {
      const mark = document.querySelector('#toolLinks svg'), panel = document.querySelector('#toolLinks');
      const lum = c => { const m = c.match(/\d+/g).map(Number); return (0.299 * m[0] + 0.587 * m[1] + 0.114 * m[2]); };
      return { mark: lum(getComputedStyle(mark.querySelector('path')).stroke === 'currentColor' ? getComputedStyle(mark).color : getComputedStyle(mark.querySelector('path')).stroke), panel: lum(getComputedStyle(panel).backgroundColor) };
    });
    assert(Math.abs(colors.mark - colors.panel) > 100, `${theme}: mark ${colors.mark} on panel ${colors.panel}`);
    await ctx.close();
  }
  console.log('PASS Warraq mark in the tool switcher is visible in light and dark');

  // ---- fonts are ready at the first visible frame ----
  for (const path of ['/sheets/', '/']) {
    const { ctx, page } = await open('ar', 'light');
    await page.addInitScript(() => {
      const iv = setInterval(() => {
        const h = document.documentElement;
        if (!h || !document.body || window.__shown) return;
        if (!h.classList.contains('boot')) { window.__shown = { fonts: document.fonts.status, dir: h.dir, text: document.body.innerText.slice(0, 40) }; clearInterval(iv); }
      }, 2);
    });
    await page.goto(base + path);
    await page.waitForFunction(() => window.__shown, null, { timeout: 8000 });
    const shown = await page.evaluate(() => window.__shown);
    assert.equal(shown.fonts, 'loaded', path + ' revealed while fonts were still loading');
    assert.equal(shown.dir, 'rtl');
    await ctx.close();
  }
  console.log('PASS first visible frame has its fonts');

  // ---- start page icons ----
  {
    const { ctx, page } = await open('en', 'light', { width: 1280, height: 800 });
    await page.goto(base + '/sheets/');
    await page.waitForSelector('html:not(.boot)');
    assert.equal(await page.locator('.w-features li svg').count(), 4);
    assert(await page.locator('.w-empty-ic svg').count() >= 1);
    await ctx.close();
    const phone = await open('en', 'light', { width: 360, height: 740 });
    await phone.page.goto(base + '/sheets/');
    await phone.page.waitForSelector('html:not(.boot)');
    assert.equal(await phone.page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, 'no horizontal overflow at 360px');
    await phone.ctx.close();
    console.log('PASS start page icons and narrow layout');
  }

  assert.deepEqual(errors.filter(e => !/favicon|Failed to load resource/.test(e)), [], 'console errors');
} finally {
  await browser.close();
  server.close();
}
