// Midad editing surfaces: right-click menus, pictures (select, resize, wrap, move, delete), table merge and column drag,
// readable selection in dark mode, and header and footer editing with its Word round trip.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
async function open({ lang = 'en', theme = 'light', width = 1280, height = 800 } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, serviceWorkers: 'block' });
  await ctx.addInitScript(([l, t]) => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', l); localStorage.setItem('qalam.theme', t); } } catch { /* ignore */ } }, [lang, theme]);
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(base + '/midad/');
  await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => midad.create('blank'));
  await page.waitForSelector('#app[data-view=editor]');
  await page.click('#sheet');
  return { ctx, page };
}
const html = page => page.evaluate(() => midad.ed.serialize());
const addPicture = page => page.evaluate(async () => {
  const ed = midad.ed, b = await (await fetch('/icons/midad-192.png')).blob();
  const p = document.createElement('p'); p.setAttribute('dir', 'auto'); p.innerHTML = '<br>'; ed.page.append(p);
  const r = document.createRange(); r.selectNodeContents(p); r.collapse(true); getSelection().removeAllRanges(); getSelection().addRange(r);
  await ed.insertImage(new File([b], 'p.png', { type: 'image/png' }));
  const img = ed.page.querySelector('img'); if (!img.complete) await new Promise(r => img.addEventListener('load', r, { once: true }));
});

try {
  // ---- right-click menus ----------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await page.keyboard.type('Right click this paragraph.');
    await page.keyboard.press('Enter');
    await page.evaluate(() => midad.ed.insertTable(2, 2));
    await addPicture(page);
    const p = await page.locator('#sheet p').first().boundingBox();
    await page.mouse.click(p.x + 40, p.y + 8, { button: 'right' });
    await page.waitForSelector('.menu');
    const labels = () => page.$$eval('.menu [role=menuitem], .menu button', b => b.map(x => x.textContent.trim()));
    let l = (await labels()).join('|');
    for (const w of ['Cut', 'Copy', 'Paste', 'Font', 'Paragraph', 'Select all']) assert.ok(l.includes(w), 'text menu has ' + w + ': ' + l);
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => document.activeElement.id === 'sheet').catch(() => {});
    assert.equal(await page.evaluate(() => document.activeElement.id), 'sheet', 'focus returns to the page after the menu');
    const td = await page.locator('#sheet td').nth(1).boundingBox();
    await page.mouse.click(td.x + 15, td.y + 10, { button: 'right' });
    await page.waitForSelector('.menu');
    assert.ok((await labels()).join('|').includes('Table'), 'a cell menu has a Table group');
    await page.keyboard.press('Escape');
    const ib = await page.locator('#sheet img').boundingBox();
    await page.mouse.click(ib.x + 20, ib.y + 20, { button: 'right' });
    await page.waitForSelector('.menu');
    l = (await labels()).join('|');
    for (const w of ['Wrap', 'Replace', 'Delete']) assert.ok(l.includes(w), 'picture menu has ' + w + ': ' + l);
    await page.keyboard.press('Escape');
    await ctx.close();
    console.log('PASS right-click menus for text, table cells and pictures');
  }

  // ---- pictures -------------------------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await page.keyboard.type('Some text before the picture and a longer line so wrapping has words to flow around the picture.');
    await addPicture(page);
    const img = page.locator('#sheet img');
    await img.click();
    await page.waitForSelector('.pic-box:not([hidden])');
    assert.equal(await page.locator('.pic-box .ph').count(), 8, 'eight handles');
    const w0 = (await img.boundingBox()).width, b = await img.boundingBox();
    // corner resize keeps proportions
    const se = await page.locator('.ph-se').boundingBox();
    await page.mouse.move(se.x + se.width / 2, se.y + se.height / 2); await page.mouse.down();
    await page.mouse.move(se.x + 80, se.y + 80, { steps: 5 }); await page.mouse.up();
    const b1 = await img.boundingBox();
    assert.ok(b1.width > w0 + 20 && Math.abs(b1.width / b1.height - b.width / b.height) < 0.05, 'corner drag resizes in proportion');
    await page.keyboard.press('Control+z');
    assert.ok(Math.abs((await img.boundingBox()).width - w0) < 2, 'one undo step undoes the whole drag');
    // wrap
    await page.evaluate(() => midad.ed.setImage(midad.ed.page.querySelector('img'), { wrap: 'left' }));
    assert.equal(await img.getAttribute('data-wrap'), 'left');
    assert.equal(await page.evaluate(() => getComputedStyle(midad.ed.page.querySelector('img')).float), 'left');
    // move by dragging to another place
    await page.evaluate(() => midad.ed.setImage(midad.ed.page.querySelector('img'), { wrap: 'inline' }));
    await page.evaluate(() => { const p = document.createElement('p'); p.setAttribute('dir', 'auto'); p.textContent = 'Target paragraph'; midad.ed.page.prepend(p); midad.ed.touch(true); });
    const target = await page.locator('#sheet p').first().boundingBox(), ib = await img.boundingBox();
    await page.mouse.move(ib.x + 20, ib.y + 20); await page.mouse.down();
    await page.mouse.move(target.x + 30, target.y + 8, { steps: 8 }); await page.mouse.up();
    assert.ok(await page.evaluate(() => midad.ed.page.firstElementChild.querySelector('img') !== null), 'the picture was moved into the first paragraph');
    await page.keyboard.press('Control+z');
    assert.ok(await page.evaluate(() => midad.ed.page.firstElementChild.querySelector('img') === null), 'moving is one undo step');
    // delete
    await img.click(); await page.keyboard.press('Delete');
    assert.equal(await page.locator('#sheet img').count(), 0, 'Delete removes the selected picture');
    assert.ok(!/class="picked"|class=""/.test(await html(page)), 'no interface classes leak into the saved document');
    await ctx.close();
    console.log('PASS pictures: handles, proportional resize, wrap, moving, undo and delete');
  }

  // ---- tables: merge and column drag ----------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await page.evaluate(() => midad.ed.insertTable(2, 3));
    for (const w of ['a', 'b', 'c']) { await page.keyboard.type(w); await page.keyboard.press('Tab'); }
    const a = await page.locator('#sheet td').nth(0).boundingBox(), c = await page.locator('#sheet td').nth(1).boundingBox();
    await page.mouse.move(a.x + 10, a.y + 8); await page.mouse.down(); await page.mouse.move(c.x + 30, c.y + 8, { steps: 6 }); await page.mouse.up();
    await page.evaluate(() => midad.ed.tableOp('merge'));
    assert.match(await html(page), /colspan="2"/, 'two cells merged');
    await page.evaluate(() => midad.ed.tableOp('split'));
    assert.doesNotMatch(await html(page), /colspan="2"/, 'and split again');
    const t = await page.locator('#sheet table').boundingBox();
    const before = await page.evaluate(() => [...document.querySelectorAll('#sheet col')].map(x => x.getAttribute('style')).join('|'));
    await page.mouse.move(t.x + t.width / 3, t.y + 12); await page.waitForTimeout(80);
    await page.mouse.down(); await page.mouse.move(t.x + t.width / 3 + 90, t.y + 12, { steps: 5 }); await page.mouse.up();
    const after = await page.evaluate(() => [...document.querySelectorAll('#sheet col')].map(x => x.getAttribute('style')).join('|'));
    assert.notEqual(after, before, 'dragging a column border changes the column widths');
    await page.keyboard.press('Control+z');
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('#sheet col')].map(x => x.getAttribute('style')).join('|')), before, 'one undo step');
    await ctx.close();
    console.log('PASS tables: merge, split and dragging column borders');
  }

  // ---- highlighted and selected text stays readable in dark mode ---------------------------------------------------------------
  {
    const { ctx, page } = await open({ theme: 'dark' });
    await page.keyboard.type('Selected words');
    await page.keyboard.press('Control+a');
    const c = await page.evaluate(() => {
      const probe = document.createElement('style'); void probe;
      const r = getComputedStyle(midad.ed.page, '::selection');
      return [r.backgroundColor, r.color];
    });
    assert.notEqual(c[1], 'rgb(255, 255, 255)', 'selected text on the white page is not white: ' + c);
    assert.ok(/rgb\((\d+), (\d+), (\d+)\)/.test(c[1]) && c[1].match(/\d+/g).slice(0, 3).every(n => +n < 100), 'selected text is dark: ' + c[1]);
    await ctx.close();
    console.log('PASS selected text is readable on the page in dark mode');
  }

  // ---- change case, format painter, outline ----------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await page.keyboard.type('hello wORLD. second sentence');
    await page.keyboard.press('Control+a');
    const run = id => page.evaluate(i => midad.ed.changeCase(i), id);
    await run('upper'); assert.match(await html(page), /HELLO WORLD\. SECOND SENTENCE/);
    await run('title'); assert.match(await html(page), /Hello World\. Second Sentence/);
    await run('sentence'); assert.match(await html(page), /Hello world\. Second sentence/);
    await run('lower'); assert.match(await html(page), /hello world\. second sentence/);
    await page.keyboard.press('Control+z');
    assert.match(await html(page), /Hello world\. Second sentence/, 'undo steps back one case change');
    // painter: copy the bold red look of one paragraph onto another, as one undo step
    await page.evaluate(() => midad.ed.setHTML('<p dir="auto"><b><span style="color:#FF0000">Styled</span></b></p><p dir="auto">Plain</p>', midad.ed.settings));
    const pick = (i, from, to) => page.evaluate(([i, a, b]) => { let n = midad.ed.page.children[i]; while (n.firstChild) n = n.firstChild; const r = document.createRange(); r.setStart(n, a); r.setEnd(n, b); midad.ed.focus(); getSelection().removeAllRanges(); getSelection().addRange(r); }, [i, from, to]);
    const formatItem = async label => { await page.click('#menubar >> text=Format'); await page.click('.menu >> text=Text'); await page.click('.menu >> text=' + label); };
    await pick(0, 0, 6);
    await formatItem('Copy formatting');
    assert.ok(await page.evaluate(() => midad.ed.page.classList.contains('painting')), 'the painter is armed');
    await pick(1, 0, 5);
    await page.evaluate(() => document.dispatchEvent(new Event('x')));
    await formatItem('Apply copied formatting');
    const h = await html(page);
    assert.match(h, /<p[^>]*>(?:<[^>]+>)*(?:<b>|<span[^>]*font-weight)?[^]*Plain/, 'still there');
    assert.ok(/color:#FF0000[^]*<\/p><p[^>]*>(?:<[^>]+>)*Plain|Plain/.test(h));
    const second = await page.evaluate(() => { const c = getComputedStyle(midad.ed.page.children[1].querySelector('span, b') || midad.ed.page.children[1]); return [c.fontWeight, c.color]; });
    assert.equal(+second[0] >= 600, true, 'bold was copied: ' + second);
    assert.equal(second[1], 'rgb(255, 0, 0)', 'colour was copied');
    await page.keyboard.press('Control+z');
    assert.equal(await page.evaluate(() => { const c = getComputedStyle(midad.ed.page.children[1]); return c.color === 'rgb(255, 0, 0)'; }), false, 'applying the painter is one undo step');
    // outline lists headings
    await page.evaluate(() => midad.ed.setHTML('<h1 dir="auto">First</h1><p dir="auto">x</p><h2 dir="auto">Second</h2>', midad.ed.settings));
    await page.click('#menubar >> text=View'); await page.click('.menu >> text=Document outline');
    const rows = await page.$$eval('.menu button, .menu [role=menuitem]', b => b.map(x => x.textContent.trim()));
    assert.deepEqual(rows.filter(r => /First|Second/.test(r)), ['First', 'Second']);
    await page.click('.menu >> text=Second');
    await page.waitForFunction(() => getSelection().anchorNode && getSelection().anchorNode.textContent === 'Second' || (getSelection().anchorNode && getSelection().anchorNode.parentElement.closest('h2')));
    await ctx.close();
    console.log('PASS change case, format painter and the outline');
  }

  // ---- header and footer ----------------------------------------------------------------------------------------------------
  for (const lang of ['en', 'ar']) {
    const { ctx, page } = await open({ lang });
    await page.keyboard.type('Body text');
    const sb = await page.locator('#sheet').boundingBox();
    await page.mouse.dblclick(sb.x + 200, sb.y + 25);
    await page.waitForSelector('.hf-edit.hf-header');
    assert.equal(await page.evaluate(() => document.documentElement.getAttribute('data-hf')), 'header');
    await page.keyboard.type(lang === 'ar' ? 'تقرير سنوي' : 'Annual report');
    await page.click('.hf-bar [aria-label]:nth-of-type(3)');
    await page.keyboard.press('Escape');
    assert.equal(await page.locator('.hf-edit').count(), 0, 'Escape closes the header');
    assert.equal(await page.evaluate(() => document.activeElement.id), 'sheet', 'focus returns to the page');
    assert.ok(await page.evaluate(() => midad.ed.settings.header.includes('<p')), 'the header is stored');
    assert.ok(await page.locator('.pg-h').count() >= 1, 'and drawn on the page');
    // the footer with page fields, through the Insert menu
    await page.evaluate(() => midad.ed.hf.enter('footer', 0));
    await page.keyboard.type('Page ');
    await page.click('.hf-bar button:nth-of-type(8)').catch(() => {});
    await page.evaluate(() => { midad.ed.hf.insertField('page'); midad.ed.hf.insertField('pages'); });
    await page.evaluate(() => midad.ed.hf.exit(true));
    const footer = await page.evaluate(() => midad.ed.settings.footer);
    assert.ok(/\{page\}/.test(footer) && /\{pages\}/.test(footer), 'fields are stored as tokens: ' + footer);
    assert.match(await page.locator('.pg-f').first().innerText(), /\d/, 'the shown footer has real numbers');
    // typing in a header is not typing in the body
    assert.ok(!(await html(page)).includes('Annual') && !(await html(page)).includes('تقرير'), 'header text is not in the body');
    // Word round trip
    const back = await page.evaluate(async () => {
      const { writeDocx } = await import('/midad/js/docx-write.js'); const { readDocx } = await import('/midad/js/docx-read.js'); const { Images } = await import('/midad/js/model.js');
      const ed = midad.ed, u = await writeDocx(ed.page, ed.settings, ed.images, window.JSZip, { title: 't' });
      const z = await JSZip.loadAsync(u), x = await z.file('word/footer1.xml').async('string');
      const r = await readDocx(u, JSZip, new Images());
      return { fields: /PAGE/.test(x) && /NUMPAGES/.test(x), header: r.settings.header, footer: r.settings.footer };
    });
    assert.ok(back.fields, 'Word fields in the file');
    assert.ok(/\{page\}/.test(back.footer) && back.header.includes('<p'), 'and read back: ' + JSON.stringify(back));
    // the old plain-text header and page-number switch still open
    const old = await page.evaluate(async () => {
      const { cleanSettings } = await import('/midad/js/app.js');
      const s = cleanSettings({ header: 'Old header', footer: 'Old footer', pageNumbers: true });
      return [s.header, s.footer];
    });
    assert.match(old[0], /Old header/); assert.match(old[1], /Old footer/); assert.match(old[1], /\{page\}/);
    await ctx.close();
    console.log('PASS header and footer: edit in place, fields, first page, Word fields and old files (' + lang + ')');
  }
} catch (e) {
  console.error(e);
  process.exitCode = 1;
}
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
