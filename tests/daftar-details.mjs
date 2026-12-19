// Integrated chart, file details, startup and canvas zoom regressions.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
try {
  const p = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: 'ar-SA', serviceWorkers: 'block' });
  p.setDefaultTimeout(7000);
  p.on('pageerror', e => errors.push(e.message));
  for (const [path, title, icon] of [['/', 'وَرَّاق', 'warraq'], ['/pdf/', 'قلم · وَرَّاق', 'qalam'], ['/sheets/', 'دفتر · وَرَّاق', 'daftar']]) {
    await p.goto(base + path);
    await p.waitForSelector('html:not(.boot) .wm,html:not(.boot) .wordmark');
    assert.equal(await p.title(), title);
    assert.equal(await p.locator('.wm,.wordmark').first().innerText(), 'وَرَّاق');
    assert((await p.getAttribute('link[rel=icon]', 'href')).endsWith(icon + '.svg'));
  }
  console.log('PASS Arabic wordmarks, localized titles and tool icons');
  const details = await p.evaluate(async () => {
    const { TEMPLATES } = await import('/sheets/js/templates.js');
    const { writeXlsx } = await import('/sheets/js/engine/xlsx-write.js');
    const { importFile } = await import('/sheets/js/files.js');
    const zip = await JSZip.loadAsync(await writeXlsx(TEMPLATES[1].build(), JSZip));
    const xml = (await zip.file('docProps/core.xml').async('string'))
      .replace(/(<dcterms:modified[^>]*>)[^<]+/, '$1' + '2021-06-07T11:45:00Z')
      .replace('Warraq Daftar', 'ليلى &amp; Omar')
      .replace('<dc:title></dc:title>', '<dc:title>Test budget</dc:title>');
    zip.file('docProps/core.xml', xml);
    const file = new File([await zip.generateAsync({ type: 'uint8array' })], 'Budget.xlsx', { lastModified: Date.UTC(2022, 1, 1) });
    await importFile(daftar, file);
    return daftar.wb.props;
  });
  assert.equal(details.modified, Date.UTC(2021, 5, 7, 11, 45));
  assert.equal(details.author, 'ليلى & Omar');
  assert.equal(details.title, 'Test budget');
  await p.waitForFunction(() => daftar.meta.saved);
  await p.reload();
  await p.waitForSelector('.obj.chart');
  await p.evaluate(() => daftar.run('docInfo'));
  const text = await p.innerText('.workbook-info');
  for (const part of ['٢٠٢١', '٢٠٢٢', 'ليلى & Omar', 'Test budget', 'Budget.xlsx']) assert(text.includes(part), part);
  await p.keyboard.press('Escape');
  console.log('PASS original XLSX metadata and separate file date after reload');
  const zoomAt = selector => p.evaluate(sel => {
    const el = document.querySelector(sel);
    const b = el.getBoundingClientRect();
    const e = new WheelEvent('wheel', { ctrlKey: true, deltaY: -60, bubbles: true, cancelable: true, clientX: b.x + b.width / 2, clientY: b.y + b.height / 2 });
    el.dispatchEvent(e);
    return [e.defaultPrevented, daftar.sheet.zoom, document.querySelector('#top').clientHeight, daftar.meta.edited];
  }, selector);
  const bar = await zoomAt('#top'), grid = await zoomAt('.grid-canvas');
  assert(bar[0] && grid[0] && bar[1] === 1 && grid[1] > 1 && grid[2] === bar[2] && grid[3] == null);
  await p.keyboard.press('Control+0');
  assert.equal(await p.evaluate(() => daftar.sheet.zoom), 1);
  console.log('PASS canvas-only zoom and edit timestamps');
  const chart = p.locator('.obj.chart').first();
  const dimensions = () => p.evaluate(() => { const ch = daftar.sheet.charts[0]; return [ch.w, ch.h]; });
  for (const rtl of [true, false]) {
    await p.evaluate(rtl => {
      daftar.sheet.rtl = rtl;
      daftar.grid.scrollTo(0,0);
      daftar.grid.invalidate();
    }, rtl);
    await chart.click();
    const before = await chart.boundingBox();
    const handle = await chart.locator('.h-se').boundingBox();
    await p.mouse.move(handle.x + 5, handle.y + 5);
    await p.mouse.down();
    await p.mouse.move(handle.x + 45, handle.y + 35, { steps: 6 });
    await p.mouse.up();
    const after = await chart.boundingBox();
    assert.equal(after.x, before.x);
    assert.deepEqual(await dimensions(), [560,360]);
    await p.keyboard.press('Control+z');
    assert.deepEqual(await dimensions(), [520,330]);
    await p.keyboard.press('Control+y');
    assert.deepEqual(await dimensions(), [560,360]);
    await p.keyboard.press('Control+z');
  }
  console.log('PASS chart resize and undo/redo in both directions');
  await chart.locator('.chart-edit').click();
  await p.locator('.chart-nav button').nth(1).click();
  await p.check('.chart-controls input[type=checkbox]');
  const width = p.locator('.chart-dimensions input').first();
  await width.fill('416');
  await width.press('Enter');
  assert.deepEqual(await dimensions(), [416,264]);
  await p.evaluate(() => daftar.run('undo'));
  assert.equal(await width.inputValue(), '520');
  await p.evaluate(() => daftar.run('redo'));
  const download = p.waitForEvent('download');
  await p.locator('.chart-actions button').last().click();
  assert((await download).suggestedFilename().endsWith('.svg'));
  const saved = await p.evaluate(async () => {
    const { writeXlsx } = await import('/sheets/js/engine/xlsx-write.js');
    const { readXlsx } = await import('/sheets/js/engine/xlsx-read.js');
    const back = await readXlsx(await writeXlsx(daftar.doc, JSZip), JSZip);
    const ch = back.wb.sheets[0].charts[0];
    return [ch.w, ch.h, back.wb.props.author, !!daftar.meta.edited];
  });
  assert.deepEqual(saved, [416,264,'ليلى & Omar',true]);
  console.log('PASS exact dimensions, aspect lock, SVG and XLSX export');
  await p.click('.panel-head button');
  await p.evaluate(() => {
    daftar.goTo('A3:B7');
    daftar.run('zoomSelection');
  });
  assert(await p.evaluate(() => daftar.sheet.zoom > 1 && daftar.grid.vy(2) >= daftar.grid.headH));
  await p.setViewportSize({ width: 360, height: 740 });
  await p.waitForFunction(() => daftar.grid.W <= 360);
  await p.click('#toolsNext');
  await p.waitForFunction(() => Math.abs(document.getElementById('toolbar').scrollLeft) > 10);
  await p.evaluate(() => daftar.run('chartEdit'));
  await p.waitForFunction(() => {
    const box = document.querySelector('.obj.chart').getBoundingClientRect();
    return box.width > 0 && box.left >= 0 && box.right <= innerWidth && box.bottom <= document.getElementById('panel').getBoundingClientRect().top;
  });
  assert.deepEqual(await dimensions(), [416,264]);
  console.log('PASS selection zoom, toolbar paging and mobile chart visibility');
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
