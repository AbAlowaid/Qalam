import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
try {
  const p = await browser.newPage({ viewport: { width: 320, height: 720 }, hasTouch: true, isMobile: true, locale: 'en-US', serviceWorkers: 'block' });
  p.setDefaultTimeout(6000);
  p.on('pageerror', e => errors.push(e.message));
  await p.addInitScript(() => {
    localStorage.setItem('qalam.lang', 'ar');
    localStorage.setItem('qalam.theme', 'dark');
    window.framesSeen = [];
    function sample() {
      const logo = document.querySelector('.wm,.wordmark');
      if (document.title || logo?.offsetWidth) framesSeen.push([document.title, document.documentElement.lang, logo?.innerText]);
      requestAnimationFrame(sample);
    }
    requestAnimationFrame(sample);
  });
  for (const path of ['/', '/pdf/', '/sheets/']) {
    await p.goto(base + path);
    await p.locator('.tool-switch').tap();
    await p.waitForSelector('#toolLinks a');
    assert.equal(await p.locator('#toolLinks a').count(), 3); // every other page: Warraq, Qalam, Daftar and Midad without the current one
    assert(await p.evaluate(() => framesSeen.length && framesSeen.every(([title, lang, logo]) =>
      lang === 'ar' && !/Warraq|Daftar|Qalam/.test(title) && logo !== 'Warraq')));
    assert(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await p.keyboard.press('Escape');
    assert(await p.locator('#toolLinks').isHidden());
  }
  console.log('PASS saved Arabic on cold load and mobile tool navigation');
  await p.evaluate(async () => {
    const { Doc } = await import('/sheets/js/engine/doc.js');
    const { writeXlsx } = await import('/sheets/js/engine/xlsx-write.js');
    const { importFile } = await import('/sheets/js/files.js');
    const d = new Doc(), s = d.wb.sheets[0];
    d.setMatrix(s, 0, 0, [['Status', 'ID'], ...Array.from({ length: 4500 }, (_, i) => [i % 2 ? 'Open' : 'Closed', 'ID' + i])], { raw: true });
    for (let i = 1; i <= 4500; i += 2) s.rowSize.set(i, 0);
    s.rowSize.set(4, 0);
    s.freeze = { r: 1, c: 6 };
    const zip = await JSZip.loadAsync(await writeXlsx(d, JSZip));
    const path = 'xl/worksheets/sheet1.xml';
    zip.file(path, (await zip.file(path).async('string')).replace('</sheetData>',
      '</sheetData><autoFilter ref="A1:Z4501"><filterColumn colId="0"><filters><filter val="Open"/></filters></filterColumn></autoFilter>'));
    await importFile(daftar, new File([await zip.generateAsync({ type: 'uint8array' })], 'Filtered.xlsx'));
  });
  await p.waitForSelector('.cellmark.on');
  const history = p.locator('#toolHistory');
  const box = await history.boundingBox();
  await p.locator('#toolsNext').tap();
  await p.waitForFunction(() => Math.abs(document.querySelector('#toolbar').scrollLeft) > 30);
  assert.deepEqual(await history.boundingBox(), box);
  await p.locator('.tool-switch').tap();
  assert.equal(await p.locator('#toolLinks a').first().getAttribute('target'), '_blank');
  await p.keyboard.press('Escape');
  assert(await p.evaluate(() => daftar.grid.frozen.c < 6 && daftar.sheet.freeze.c === 6));
  const client = await p.context().newCDPSession(p);
  const grid = await p.locator('.grid-canvas').boundingBox();
  async function swipe(x, y, dx, dy) {
    for (let i = 0; i <= 8; i++) {
      await client.send('Input.dispatchTouchEvent', { type: i ? 'touchMove' : 'touchStart',
        touchPoints: [{ x: x + dx * i / 8, y: y + dy * i / 8 }] });
    }
    await p.waitForTimeout(115);
    await client.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  }
  await swipe(grid.x + 230, grid.y + 250, -4, -140);
  assert(await p.evaluate(() => daftar.sheet.scroll.y > 100 && daftar.sheet.scroll.x === 0));
  const filter = await p.locator('.cellmark.on').boundingBox();
  await swipe(filter.x + 9, filter.y + 9, -80, 0);
  assert(await p.evaluate(() => daftar.sheet.scroll.x > 50 && !document.querySelector('.fmenu')));
  console.log('PASS fixed history controls, filtered grid and swiping across filter buttons');
  await p.evaluate(() => { daftar.run('freezeNone'); daftar.grid.scrollTo(0, 0); });
  await p.locator('.cellmark.filter:visible').nth(1).tap();
  await p.fill('.fm-search', 'ID4499');
  assert.equal(await p.locator('.fm-val').allInnerTexts().then(x => x.join()), 'ID4499');
  await p.keyboard.press('Escape');
  await p.evaluate(() => daftar.run('sortDesc', { col: 1, filterRange: true }));
  assert(await p.evaluate(() => daftar.sheet.getCell(2, 0).v === 'Open' && daftar.sheet.getCell(1, 1).v === 'ID0' && daftar.sheet.getCell(2, 1).v !== 'ID1'));
  await p.evaluate(() => daftar.run('undo'));
  assert(await p.evaluate(async () => {
    const { writeXlsx } = await import('/sheets/js/engine/xlsx-write.js');
    const { readXlsx } = await import('/sheets/js/engine/xlsx-read.js');
    const back = await readXlsx(await writeXlsx(daftar.doc, JSZip), JSZip);
    const f = back.wb.sheets[0].filter;
    return f.hiddenRows.length === 2250 && f.cols[0].hide.has('Closed');
  }));
  await p.evaluate(() => daftar.run('clearFilters'));
  assert(await p.evaluate(() => !daftar.sheet.rowSize.isHidden(1) && daftar.sheet.rowSize.isHidden(4)));
  await p.evaluate(() => daftar.run('undo'));
  assert(await p.evaluate(() => daftar.sheet.rowSize.isHidden(1) && daftar.sheet.filter.cols[0].hide.has('Closed')));
  console.log('PASS value search beyond 2,000 results, XLSX round trip, clearing filters and undo');
  for (const rtl of [false, true]) {
    await p.evaluate(rtl => {
      const s = daftar.sheet;
      s.rtl = rtl;
      s.charts = [{ id: 'test', title: 'Chart', type: 'column', series: [], anchor: { r: 0, c: 0 }, w: 240, h: 200 }];
      daftar.run('freezeRow1');
      daftar.grid.scrollTo(0, 80);
    }, rtl);
    await p.waitForSelector('.obj.chart');
    assert(await p.evaluate(() => {
      const g = daftar.grid, b = g.canvas.getBoundingClientRect();
      const chartAt = y => document.elementFromPoint(b.left + b.width / 2, b.top + g.headH + y)?.closest('.obj.chart');
      return !chartAt(8) && !!chartAt(g.rh(0) + 30);
    }));
    await swipe(grid.x + 155, grid.y + 100, 0, -65);
    assert(await p.evaluate(() => daftar.sheet.scroll.y > 125 && daftar.sheet.charts[0].anchor.r === 0));
  }
  console.log('PASS frozen rows stay clear of charts and swipes pan in both sheet directions');
  assert.deepEqual(errors, []);
} finally { await browser.close(); server.close(); }
