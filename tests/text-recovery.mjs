// Run with Playwright and its Chromium browser installed. CHROMIUM_PATH is optional.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const { server, port } = await serve();
const url = 'http://localhost:' + port;
const errors = [];
try {
  const gen = await browser.newPage();
  await gen.goto(url + '/tests/ar-corpus.html');
  await gen.evaluate(() => document.fonts.ready);
  const buffer = await gen.pdf({ preferCSSPageSize: true });
  await gen.close();

  const page = await browser.newPage({ viewport: { width: 1350, height: 870 } });
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(url + '/pdf/');
  await page.waitForFunction(() => !!window.__qalam);
  await page.setInputFiles('#fileInput', { name: 'Arabic.pdf', mimeType: 'application/pdf', buffer });
  await page.waitForSelector('.page-canvas.ready');
  const blocks = async () => page.evaluate(async () => {
    const q = window.__qalam;
    const pv = q.viewer.pageViews.get(q.state.pages[0].id);
    await (await import('/js/viewer.js')).loadPageText(pv);
    return pv.blocks.map(b => ({ text: b.text, reason: b.fontMatch.reason, corrupt: b.corrupt, color: b.color }));
  });
  const edit = async prefix => {
    await page.evaluate(async prefix => {
      const q = window.__qalam;
      const pv = q.viewer.pageViews.get(q.state.pages[0].id);
      q.select({ pageId: pv.id, block: pv.blocks.find(b => b.text.startsWith(prefix)) });
      await (await import('/js/viewer.js')).editSelected();
    }, prefix);
    await page.waitForSelector('[contenteditable]');
  };
  const save = async () => page.evaluate(async () => {
    const { bytes, warnings } = await window.__qalam.exportPdf();
    await window.__qalam.openFile(new File([bytes], 'Edited.pdf'));
    return { covered: warnings.covered, missing: warnings.badChars.size };
  });
  const original = await blocks();
  assert(original.some(b => b.text.startsWith('الشركة العربية')));
  assert(original.some(b => b.text === 'بسم الله الرحمن الرحيم'));
  assert(original.some(b => b.text.startsWith('اللُّغَةُ العَرَبِيَّةُ')));
  assert(!original.some(b => b.corrupt));
  await edit('ذهب الطالبُ');
  await page.keyboard.press('Escape');
  assert.equal(await page.evaluate(() => window.__qalam.state.cursor), 0);
  let prefix = 'ذهب الطالبُ';
  for (const value of ['هذا اختبار للتصدير رقم ١٢٣٤٥ و ABC-123.', 'المجموع ٣٠٠ ريال (ABC-123)']) {
    await edit(prefix);
    await page.keyboard.press('Control+a');
    await page.keyboard.insertText(value);
    await page.click('.edit-done');
    assert.deepEqual(await save(), { covered: false, missing: 0 });
    const output = await blocks();
    assert(output.some(b => b.text === value && !b.corrupt));
    assert(!output.some(b => b.text.startsWith(prefix)));
    assert.deepEqual(output.filter(b => b.text !== value).map(b => b.text),
      original.filter(b => !b.text.startsWith('ذهب الطالبُ')).map(b => b.text));
    prefix = value;
  }
  console.log('PASS Arabic glyph recovery, untouched lines and two saves');

  // These full programs use contextual alternates, ligatures and dot
  // components. Some of the PDF mappings expose glyph IDs as characters.
  const families = ['amiri', 'cairo', 'kufi', 'naskh', 'lateef', 'plexar', 'tajawal', 'almarai'];
  await page.evaluate(async names => {
    const d = await PDFLib.PDFDocument.create();
    d.registerFontkit(fontkit);
    const sheet = d.addPage([550, 720]);
    for (const [i, name] of names.entries()) {
      const bytes = await (await fetch('/fonts/' + name + '-400.ttf')).arrayBuffer();
      const font = await d.embedFont(bytes, { subset: false });
      sheet.drawText('ذهب الطالب إلى المدرسة', { font, x: 40, y: 650 - i * 65, size: 23 });
    }
    await window.__qalam.openFile(new File([await d.save()], 'ArabicFonts.pdf'));
  }, families);
  const embedded = await blocks();
  assert.equal(embedded.length, families.length);
  for (const [i, b] of embedded.entries()) {
    assert.equal(b.text, 'ذهب الطالب إلى المدرسة', families[i]);
    assert.equal(b.reason, 'embedded', families[i]);
    assert.equal(b.corrupt, false, families[i]);
  }
  console.log('PASS eight embedded Arabic typefaces');

  // Caveat uses alternate glyph names for C and D that some readers turn into §Â.
  await page.evaluate(async () => {
    const d = await PDFLib.PDFDocument.create();
    d.registerFontkit(fontkit);
    const font = await d.embedFont(await (await fetch('/fonts/caveat-400.ttf')).arrayBuffer(), { subset: false });
    d.addPage([500, 500]).drawText('My original ABCD', {
      font, size: 30, x: 30, y: 400, color: PDFLib.rgb(.2, .4, .6),
    });
    await window.__qalam.openFile(new File([await d.save()], 'FullFont.pdf'));
  });
  const face = { text: 'My original ABCD', reason: 'embedded', corrupt: false, color: '#336699' };
  assert.deepEqual((await blocks())[0], face);
  await edit('My original');
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText(' extra');
  await page.click('.edit-done');
  assert.deepEqual(await save(), { covered: false, missing: 0 });
  assert.deepEqual(await blocks(), [{ ...face, text: face.text + ' extra' }]);
  console.log('PASS embedded font, alternate Latin glyphs, color and export');

  // No text objects. Recognize only the rectangle, then require explicit review.
  await page.evaluate(async () => {
    const d = await PDFLib.PDFDocument.create();
    const c = document.createElement('canvas');
    c.width = 1000; c.height = 200;
    const ctx = c.getContext('2d');
    ctx.fillStyle = 'white'; ctx.fillRect(0, 0, c.width, c.height);
    ctx.fillStyle = 'black'; ctx.font = 'bold 80px sans-serif';
    ctx.fillText('Quarterly Report', 30, 125);
    const image = await d.embedPng(c.toDataURL());
    d.addPage([500, 500]).drawImage(image, { x: 50, y: 350, width: 400, height: 80 });
    await window.__qalam.openFile(new File([await d.save()], 'Scan.pdf'));
  });
  await page.waitForSelector('.page-canvas.ready');
  assert.deepEqual(await blocks(), []);
  await page.click('[data-tool=scan]');
  const [x, y, z] = await page.evaluate(() => {
    const v = window.__qalam.viewer, r = [...v.pageViews.values()][0].frame.getBoundingClientRect();
    return [r.left, r.top, v.zoom];
  });
  await page.mouse.move(x + 50*z, y + 70*z);
  await page.mouse.down();
  await page.mouse.move(x + 440*z, y + 150*z, { steps: 6 });
  await page.mouse.up();
  await page.waitForSelector('#reviewDialog[open]');
  await page.waitForFunction(() => !document.querySelector('#reviewRead').disabled);
  assert.equal(await page.inputValue('#reviewText'), 'Quarterly Report');
  assert.equal(await page.evaluate(() => window.__qalam.state.cursor), 0);
  await page.fill('#reviewText', 'Annual Report');
  await page.click('#reviewApply');
  await page.waitForSelector('.obj.t-text');
  assert.equal((await save()).covered, true);
  assert.equal((await blocks())[0].text, 'Annual Report');
  console.log('PASS image-only PDF, local OCR, manual review and save');

  const phone = await browser.newPage({ viewport: { width: 360, height: 740 }, isMobile: true, hasTouch: true, locale: 'ar-SA' });
  phone.on('pageerror', e => errors.push(e.message));
  await phone.goto(url + '/pdf/');
  await phone.tap('#emptySample');
  await phone.waitForSelector('.page-canvas.ready');
  await phone.tap('#moreBtn');
  await phone.tap('#moreMenuBox .menu-item:nth-child(2)');
  await phone.fill('#findInput', 'oasis');
  await phone.tap('#findToggle');
  await phone.fill('#replaceInput', 'garden');
  await phone.tap('#replaceAll');
  await phone.waitForFunction(() => Object.values(__qalam.state.objects).flat().filter(o => o.text?.includes('garden')).length >= 2);
  await phone.tap('#findClose');
  await phone.tap('#undoBtn');
  assert.equal(await phone.evaluate(() => Object.values(__qalam.state.objects).flat().length), 0);
  assert(await phone.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  assert.deepEqual(errors, []);
  console.log('PASS mobile replace all and single-step undo');
} finally {
  await browser.close();
  server.close();
}
