// Run with Playwright installed. WARRAQ_URL can point at a production deployment.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const context = await browser.newContext({ serviceWorkers: 'block' });
const errors = [];
context.on('page', p => p.on('pageerror', err => errors.push(err.message)));
const page = await context.newPage();
page.setDefaultTimeout(7000);
try {
  await page.goto(base + '/');
  const pdf = await context.newPage();
  const sheet = await context.newPage();
  const midad = await context.newPage();
  const minbar = await context.newPage();
  await Promise.all([pdf.goto(base + '/pdf/'), sheet.goto(base + '/sheets/'), midad.goto(base + '/midad/'), minbar.goto(base + '/minbar/')]);
  const reduced = await browser.newPage({ reducedMotion: 'reduce', locale: 'ar', colorScheme: 'dark', hasTouch: true,
    viewport: { width: 320, height: 740 }, serviceWorkers: 'block' });
  await reduced.goto(base + '/');
  await reduced.waitForSelector('.tool-switch');
  // A tiny nonzero duration on every element also transitions inherited visibility during boot.
  assert.equal(await reduced.locator('.hero-h').evaluate(el => getComputedStyle(el).transitionDuration), '0s');
  await reduced.close();
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.locator('#dropArea').click({ position: { x: 12, y: 12 } }),
  ]);
  assert.equal(await chooser.element().getAttribute('id'), 'picker');
  await chooser.setFiles([]);
  for (const lang of ['en', 'ar']) {
    if (lang === 'ar') {
      await page.click('#langBtn');
      await page.click('#themeBtn');
    }
    for (const width of [1280, 768, 360, 320]) {
      let origin;
      for (const p of [page, pdf, sheet, midad, minbar]) {
        await p.setViewportSize({ width, height: 820 });
        await p.waitForSelector('html[lang=' + lang + '] a:is(.brandline,.brand)');
        const info = await p.evaluate(async () => {
          await document.fonts.ready;
          const b = document.querySelector('a:is(.brandline,.brand)');
          const { x, y, right } = b.getBoundingClientRect();
          const main = document.querySelector('.home,.workspace,body > .page');
          return [b.textContent.trim(), document.documentElement.dataset.theme, Math.round(document.dir === 'rtl' ? innerWidth - right : x), y, main.scrollWidth - main.clientWidth];
        });
        assert.deepEqual(info, origin || [lang === 'ar' ? 'وَرَّاق' : 'Warraq', lang === 'ar' ? 'dark' : 'light', Math.round(Math.max(width * .06, (width - 1080)/2)), width > 860 ? 20 : 14, 0]);
        origin = info;
        // Let the viewport resize event (which dismisses menus) run before opening one.
        await p.evaluate(() => new Promise(resolve => requestAnimationFrame(resolve)));
        assert(await p.locator('.top,.topbar').first().evaluate(el => el.scrollWidth <= el.clientWidth));
        const toggle = p.locator('.tool-switch');
        await toggle.press('ArrowUp');
        assert(await p.locator('#toolLinks a').last().evaluate(el => el === document.activeElement));
        await p.keyboard.press('Home');
        assert(await p.locator('#toolLinks a').first().evaluate(el => el === document.activeElement));
        await p.keyboard.press('End');
        assert(await p.locator('#toolLinks a').last().evaluate(el => el === document.activeElement));
        await p.keyboard.press('Escape');
        assert(await toggle.evaluate(el => el === document.activeElement && el.getAttribute('aria-expanded') === 'false'));
      }
    }
  }
  console.log('PASS shared masthead, language, theme and phone widths');
  await sheet.click('.w-actions .btn:last-child');
  await sheet.waitForSelector('#app[data-view=editor]');
  assert(await sheet.evaluate(() => daftar.sheet.rtl));
  assert(await sheet.evaluate(() => top.document.getElementById('top').scrollWidth <= innerWidth));
  await sheet.evaluate(() => {
    daftar.doc.setInput(daftar.sheet, 0, 0, '42');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ئ', code: 'KeyZ', ctrlKey: true }));
  });
  assert.equal(await sheet.evaluate(() => daftar.sheet.getCell(0, 0)?.v), undefined);
  await sheet.keyboard.press('Control+Shift+z');
  assert.equal(await sheet.evaluate(() => daftar.sheet.getCell(0, 0)?.v), 42);
  await sheet.click('#fxExpand');
  assert.equal(await sheet.getAttribute('#fxExpand','aria-expanded'), 'true');
  await sheet.evaluate(() => { daftar.addSheet(); daftar.run('undo'); });
  assert(await sheet.evaluate(() => daftar.wb.sheets.length === 1 && daftar.grid.sheet === daftar.sheet));
  await sheet.evaluate(() => daftar.run('redo'));
  assert(await sheet.evaluate(() => daftar.wb.sheets.length === 2 && daftar.grid.sheet === daftar.sheet && daftar.sheet.rtl));
  await sheet.fill('#fbarInput', '=1+2');
  await sheet.click('#applyCell');
  await sheet.fill('#fbarInput', 'discard');
  await sheet.click('#cancelCell');
  assert.equal(await sheet.evaluate(() => daftar.sheet.getCell(0,0).v), 3);
  console.log('PASS Arabic keyboard shortcuts, formula bar and sheet history');
  await sheet.evaluate(async () => {
    const a = daftar;
    a.setName('Workbook');
    a.doc.setInput(a.sheet, 0, 0, '7');
    const save = a.persist();
    a.doc.setInput(a.sheet, 0, 1, '5');
    await save;
  });
  assert.equal(await sheet.evaluate(() => daftar.meta.saved), false);
  await sheet.evaluate(() => {
    const a = daftar;
    a.goTo('A1:B1'); a.autoFunction('SUM');
    a.goTo('A1:B1'); a.autoFunction('AVERAGE');
  });
  assert.equal(await sheet.evaluate(() => daftar.sheet.getCell(0,2)?.v),12);
  const original = sheet.url();
  await sheet.evaluate(() => daftar.newDocument());
  await sheet.goBack();
  await sheet.waitForFunction(() => daftar.meta.name === 'Workbook');
  assert.equal(sheet.url(),original);
  assert.equal(await sheet.evaluate(() => daftar.sheet.getCell(0,2)?.v),12);
  await sheet.evaluate(() => daftar.goHome());
  await sheet.fill('.w-recent input','book');
  assert.equal(await sheet.locator('.w-row:visible').count(),1);
  console.log('PASS autosave race, horizontal AutoSum, overwrite protection, Back and recent search');
  await page.setInputFiles('#picker',{ name:'data.csv', mimeType:'text/csv',buffer: Buffer.from('Name,Code,Value\rسارة,00123,12\rSalma,123456789012345678,23') });
  await page.waitForURL('**/sheets/**');
  await page.waitForSelector('#app[data-view=editor]');
  await page.waitForFunction(() => daftar.meta.saved);
  assert(page.url().includes('#/doc/'));
  await page.reload();
  await page.waitForSelector('#app[data-view=editor]');
  assert.deepEqual(await page.evaluate(() => [daftar.sheet.getCell(1,0).v,daftar.sheet.getCell(1,1).v,daftar.sheet.getCell(2,1).v]), ['سارة','00123','123456789012345678']);
  const result = await page.evaluate(async () => {
    const { writeXlsx } = await import('/sheets/js/engine/xlsx-write.js');
    const { readXlsx } = await import('/sheets/js/engine/xlsx-read.js');
    const { TEMPLATES } = await import('/sheets/js/templates.js');
    const checks = [];
    for (const tpl of TEMPLATES) {
      const doc = tpl.build();
      const back = await readXlsx(await writeXlsx(doc, JSZip), JSZip);
      const [s] = back.wb.sheets;
      checks.push([tpl.id, s.rtl === doc.wb.sheets[0].rtl, s.charts.length === doc.wb.sheets[0].charts.length, tpl.id !== 'budget' || s.getCell(6,2).v === 10950]);
    }
    return checks;
  });
  for (const [id, ...checks] of result) assert(checks.every(Boolean), id + ' ' + checks);
  console.log('PASS CSV handoff, reload, identifiers and XLSX round trips for all templates');
  const phone = await browser.newPage({ viewport: { width: 360, height: 740 }, isMobile: true, hasTouch: true, locale: 'ar-SA' });
  phone.on('pageerror', e => errors.push(e.message));
  await phone.goto(base + '/sheets/');
  await phone.tap('.w-actions .btn:last-child');
  await phone.waitForFunction(() => daftar.grid.W > 300);
  const tapCell = async (r, c) => {
    const [x,y] = await phone.evaluate(([r,c]) => {
      const g = daftar.grid, box = g.canvas.getBoundingClientRect(), cell = g.blockRect(r,c);
      return [box.x + cell.x + cell.w / 2, box.y + cell.y + cell.h / 2];
    }, [r,c]);
    await phone.touchscreen.tap(x,y);
  };
  await tapCell(2,1);
  assert.deepEqual(await phone.evaluate(() => daftar.sel.active), { r: 2, c: 1 });
  await tapCell(2,1);
  await phone.locator('.cell-editor textarea').fill('فاتورة');
  await phone.tap('#applyCell');
  assert.equal(await phone.evaluate(() => daftar.sheet.getCell(2,1).v), 'فاتورة');
  await phone.tap('.compact-menu');
  await phone.waitForSelector('.pop.menu');
  console.log('PASS phone tap, double tap, Arabic input, Apply and compact menu');
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
