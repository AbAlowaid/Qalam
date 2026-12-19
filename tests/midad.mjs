// Midad (the word processor): identity, editing, history, lists, tables, pasted content, pages and zoom, language and theme.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const outside = [];
async function open(opts = {}) {
  const { lang = 'en', theme = 'light', width = 1280, height = 800, touch = false } = opts;
  const ctx = await browser.newContext({ viewport: { width, height }, serviceWorkers: 'block', hasTouch: touch, isMobile: touch });
  await ctx.addInitScript(([l, t]) => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', l); localStorage.setItem('qalam.theme', t); } } catch { /* ignore */ } }, [lang, theme]);
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  page.on('request', r => { const u = new URL(r.url()); if (!r.url().startsWith(base) && !/^(data|blob|about):/.test(r.url())) outside.push(r.url()); void u; });
  await page.goto(base + '/midad/');
  await page.waitForSelector('html:not(.boot)');
  return { ctx, page };
}
const fresh = async (page, tpl = 'blank') => { await page.evaluate(t => midad.create(t), tpl); await page.waitForSelector('#app[data-view=editor]'); await page.click('#sheet'); };
const html = page => page.evaluate(() => midad.ed.serialize());
const settle = page => page.waitForFunction(() => midad.ed.dirty === false && midad.state === 'saved');
const load = (page, h, settings) => page.evaluate(([h, s]) => { const ed = midad.ed; ed.setHTML(h, s ? { ...ed.settings, ...s } : ed.settings); }, [h, settings]);
const paste = (page, h, t = '') => page.evaluate(([h, t]) => { const dt = new DataTransfer(); if (h) dt.setData('text/html', h); dt.setData('text/plain', t); const ev = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }); document.getElementById('sheet').dispatchEvent(ev); return ev.defaultPrevented; }, [h, t]);

try {
  // ---- identity: title, icon, accent, language and direction --------------------------------------------------------
  {
    const { ctx, page } = await open({ lang: 'en', theme: 'light' });
    assert.equal(await page.title(), 'Midad · Warraq');
    assert.equal(await page.evaluate(() => document.querySelector('link[rel=icon]').getAttribute('href')), '../icons/midad.svg');
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()), '#2D5FA8');
    assert.equal(await page.evaluate(() => document.documentElement.lang + document.dir), 'enltr');
    await fresh(page);
    await page.fill('#docName', 'My report');
    assert.equal(await page.title(), 'My report · Midad', 'an open document keeps the tool name in the title');
    await page.evaluate(() => document.querySelector('.lang-btn').click());
    await page.waitForFunction(() => document.documentElement.lang === 'ar');
    assert.equal(await page.title(), 'My report · مداد');
    assert.equal(await page.evaluate(() => document.dir), 'rtl');
    await page.evaluate(() => midad.goHome());
    await page.waitForSelector('#app[data-view=home]');
    assert.equal(await page.title(), 'مداد · وَرَّاق');
    await page.evaluate(() => document.querySelector('.theme-btn').click());
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()), '#7FAEF0');
    assert.equal(await page.evaluate(() => document.querySelector('meta[name=theme-color]').content), '#172226');
    await ctx.close();
    const ar = await open({ lang: 'ar', theme: 'dark' });
    assert.equal(await ar.page.title(), 'مداد · وَرَّاق', 'the first title is already Arabic');
    assert.equal(await ar.page.evaluate(() => document.querySelector('.tool-label b').textContent), 'مداد');
    await ar.ctx.close();
    console.log('PASS title, icon, accent, language and theme');
  }

  // ---- typing, marks, history ---------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await page.keyboard.type('Plain text');
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Control+b');
    assert.equal(await html(page), '<p dir="auto"><b>Plain text</b></p>');
    await page.keyboard.press('Control+i'); await page.keyboard.press('Control+u');
    assert.equal(await html(page), '<p dir="auto"><b><i><u>Plain text</u></i></b></p>');
    await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z');
    assert.equal(await html(page), '<p dir="auto">Plain text</p>', 'each command is one undo step and typing is its own step');
    await page.keyboard.press('Control+z');
    assert.equal(await html(page), '<p dir="auto"><br></p>');
    await page.keyboard.press('Control+y'); await page.keyboard.press('Control+y');
    assert.equal(await html(page), '<p dir="auto"><b>Plain text</b></p>');
    // size, colour and font go through the same path
    await page.keyboard.press('Control+a');
    await page.evaluate(() => { midad.ed.setSize(18); midad.ed.setColor('#ff0000'); midad.ed.setFont('Cairo'); });
    const styled = await html(page);
    assert.match(styled, /font-size:\s*18pt/); assert.match(styled, /color:\s*(#ff0000|rgb\(255, 0, 0\))/i); assert.match(styled, /Cairo/);
    assert(!/xxx-large|<font/.test(styled), 'no browser keyword sizes or font tags are left behind');
    // the toolbar tells the truth about the caret
    await page.waitForFunction(() => document.querySelector('[data-cmd=bold]').getAttribute('aria-pressed') === 'true', null, { timeout: 3000 }).catch(async () => { throw new Error('bold not shown as active; html=' + await html(page)); });
    await page.waitForFunction(() => document.querySelector('.size-in').value === '18');
    // Enter at the end of a heading starts normal text; an empty list item ends the list
    await load(page, '<h1 dir="auto">Title</h1>');
    await page.click('#sheet h1'); await page.keyboard.press('End'); await page.keyboard.press('Enter'); await page.keyboard.type('body');
    assert.equal(await html(page), '<h1 dir="auto">Title</h1><p dir="auto">body</p>');
    await ctx.close();
    console.log('PASS typing, marks, history steps and toolbar state');
  }

  // ---- lists ----------------------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Control+Shift+L');
    await page.keyboard.press('Enter'); await page.keyboard.type('two');
    await page.keyboard.press('Tab'); await page.keyboard.press('Enter'); await page.keyboard.type('nested');
    let h = await html(page);
    assert.match(h, /data-lvl="0"[^>]*>one<\/p><p[^>]*data-lvl="1"[^>]*>two<\/p><p[^>]*data-lvl="1"[^>]*>nested/);
    await page.keyboard.press('Shift+Tab');
    assert.match(await html(page), /data-lvl="0"[^>]*>nested/);
    await page.keyboard.press('Enter'); await page.keyboard.press('Enter');
    h = await html(page);
    assert.match(h, /nested<\/p><p dir="auto"><br><\/p>$/, 'Enter on an empty item leaves the list');
    // numbering is derived, never typed: the marker is an attribute
    await load(page, '<p dir="rtl" data-list="number" data-lvl="0" data-lid="x" data-nf="arabicAlpha">أول</p><p dir="rtl" data-list="number" data-lvl="0" data-lid="x" data-nf="arabicAlpha">ثان</p><p dir="ltr" data-list="number" data-lvl="0" data-lid="y">a</p><p dir="ltr" data-list="number" data-lvl="0" data-lid="y">b</p>');
    assert.deepEqual(await page.$$eval('#sheet p', ps => ps.map(p => p.getAttribute('data-n'))), ['أ.', 'ب.', '1.', '2.']);
    assert.equal(await page.evaluate(() => /data-n=/.test(midad.ed.serialize())), false, 'the marker is not saved');
    assert.equal(await page.evaluate(() => getComputedStyle(document.querySelector('#sheet p'), '::before').content), '"أ."');
    await ctx.close();
    console.log('PASS lists, nesting, leaving a list and derived numbers');
  }

  // ---- tables ----------------------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await page.evaluate(() => midad.ed.insertTable(2, 2));
    await page.keyboard.type('a'); await page.keyboard.press('Tab'); await page.keyboard.type('b'); await page.keyboard.press('Tab'); await page.keyboard.type('c'); await page.keyboard.press('Tab'); await page.keyboard.type('d');
    await page.keyboard.press('Tab'); await page.keyboard.type('e');
    assert.equal(await page.$$eval('#sheet tr', r => r.length), 3, 'Tab in the last cell adds a row');
    const cells = () => page.$$eval('#sheet td', t => t.map(c => c.textContent));
    assert.deepEqual(await cells(), ['a', 'b', 'c', 'd', 'e', '']);
    // merged cells survive row and column edits
    await load(page, '<table dir="ltr"><colgroup><col style="width:50%"><col style="width:50%"></colgroup><tbody><tr><td colspan="2"><p>wide</p></td></tr><tr><td rowspan="2"><p>tall</p></td><td><p>x</p></td></tr><tr><td><p>y</p></td></tr></tbody></table><p><br></p>');
    await page.click('#sheet td >> nth=3'); // "y"
    await page.evaluate(() => midad.ed.tableOp('rowAbove'));
    assert.match(await html(page), /rowspan="3"/, 'a row inserted inside a merged cell grows it');
    await page.evaluate(() => midad.ed.undo());
    await page.click('#sheet td >> nth=1'); // "tall"
    await page.evaluate(() => midad.ed.tableOp('colAfter'));
    assert.equal(await page.$$eval('#sheet col', c => c.length), 3);
    assert.match(await html(page), /colspan="3"/, 'a column inserted under a merged cell widens it');
    assert.deepEqual(await cells(), ['wide', 'tall', '', 'x', '', 'y'].map((x, i) => x), 'new cells land in the right place under and beside merged cells');
    await page.evaluate(() => midad.ed.tableOp('delCol'));
    assert.equal(await page.$$eval('#sheet col', c => c.length), 2);
    assert.match(await html(page), /colspan="2"/, 'deleting the column narrows the merged cell again');
    await page.evaluate(() => midad.ed.tableOp('delTable'));
    assert.equal(await page.$$eval('#sheet table', t => t.length), 0);
    await ctx.close();
    console.log('PASS tables: Tab adds rows, merged cells, row and column edits');
  }

  // ---- pasted content stays inside the allowlist ------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await paste(page, '<p onclick="alert(1)" style="color:red;background:url(javascript:alert(1));font-family:evil">Hi <b>there</b><script>window.hacked=1</script><img src="http://evil.example/x.png" onerror="window.hacked=2"><a href="javascript:alert(3)">bad</a> <a href="https://ok.example/">ok</a><iframe src="https://evil.example/"></iframe><style>p{color:blue}</style><svg onload="window.hacked=3"></svg></p><ul><li>one<li>two</ul><table><tr><td>a<td>b</table><h5>H</h5>', 'Hi there');
    const h = await html(page);
    assert(!/script|onclick|onerror|onload|javascript:|evil|iframe|<style|<svg|<img/i.test(h), 'dangerous markup is gone: ' + h);
    assert.match(h, /<a href="https:\/\/ok\.example\/">/);
    assert.match(h, /data-list="bullet"/); assert.match(h, /<table/);
    assert.equal(await page.evaluate(() => window.hacked), undefined);
    await page.waitForTimeout(300);
    assert.deepEqual(outside, [], 'pasting never contacts another site');
    // text pasted as plain text keeps lines and tabs
    await load(page, '<p><br></p>');
    await page.click('#sheet p');
    await paste(page, '', 'line one\nline two\tx');
    assert.equal(await html(page), '<p dir="auto">line one</p><p dir="auto">line two\tx</p>');
    // a link typed with a hostile address is refused
    await load(page, '<p dir="auto">text</p>');
    await page.click('#sheet p'); await page.keyboard.press('Control+a');
    assert.equal(await page.evaluate(() => midad.ed.insertLink('javascript:alert(1)')), false);
    assert.equal(await page.evaluate(() => midad.ed.insertLink('https://example.com/')), true);
    await ctx.close();
    console.log('PASS pasted content is sanitized and nothing is requested');
  }

  // ---- pages and zoom: real sizes, no block across a page end, the point under the cursor stays ------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    const paras = Array.from({ length: 90 }, (_, i) => `<p dir="auto">Paragraph ${i} lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore. فقرة عربية رقم ${i}</p>`).join('');
    await load(page, '<h1 dir="auto">Heading</h1>' + paras + '<table><colgroup><col><col></colgroup><tbody>' + Array.from({ length: 30 }, (_, i) => `<tr><td><p>r${i}</p></td><td><p>x</p></td></tr>`).join('') + '</tbody></table><p><br></p>');
    await page.evaluate(() => { midad.ed.layout.setMode('print'); midad.ed.layout.zoom = 1; midad.ed.layout.apply(); midad.ed.layout.paginate(); });
    const geo = await page.evaluate(() => {
      const L = midad.ed.layout, s = midad.ed.settings, sheet = midad.ed.page;
      const pt = v => v * 96 / 72, h = pt(Math.max(s.page.w, s.page.h)), stride = h + L.gap, mt = pt(s.margins[0]), mb = pt(s.margins[2]), content = h - mt - mb;
      const bad = [];
      const items = [...sheet.children].flatMap(b => b.localName === 'table' ? [...b.rows].filter(r => !r.classList.contains('pgsp')).map(r => [r, b.offsetTop + r.offsetTop, r.offsetHeight]) : [[b, b.offsetTop, b.offsetHeight]]);
      for (const [el, top, hh] of items) { const k = Math.floor(top / stride); if (top + hh > k * stride + mt + content + 1.5 || top < k * stride + mt - 1.5) bad.push([el.textContent.slice(0, 20), Math.round(top), Math.round(hh), k]); }
      return { pages: L.pages, widthPx: sheet.offsetWidth, widthPt: s.page.w, bad, layers: document.querySelectorAll('.pgs .pg').length };
    });
    assert(geo.pages >= 4, 'pages: ' + geo.pages);
    assert.equal(geo.layers, geo.pages);
    assert.deepEqual(geo.bad, [], 'no paragraph or table row crosses the end of a page');
    assert(Math.abs(geo.widthPx - 595.28 * 96 / 72) < 1, 'an A4 page is 210 mm wide whatever the zoom: ' + geo.widthPx);
    const widthAt = z => page.evaluate(z => { midad.ed.layout.setZoom(z); return [midad.ed.page.offsetWidth, Math.round(midad.ed.page.getBoundingClientRect().width), midad.ed.layout.zoom]; }, z);
    const [w1] = await widthAt(1), [w2, r2, z2] = await widthAt(2);
    assert.equal(w1, w2, 'zoom changes the picture, not the page'); assert(Math.abs(r2 - w2 * 2) <= 2 && z2 === 2);
    // the pinch or wheel point stays under the cursor
    await page.evaluate(() => midad.ed.layout.setZoom(1));
    const probe = await page.evaluate(() => { const c = midad.ed.canvas, r = c.getBoundingClientRect(); const els = [...midad.ed.page.querySelectorAll('p')]; const el = els[12]; el.scrollIntoView({ block: 'center' }); const b = el.getBoundingClientRect(); return { x: b.left + 40, y: b.top + b.height / 2, id: els.indexOf(el), canvas: [r.left, r.top] }; });
    await page.mouse.move(probe.x, probe.y);
    await page.keyboard.down('Control'); await page.mouse.wheel(0, -300); await page.keyboard.up('Control');
    const after = await page.evaluate(([x, y, id]) => { const el = midad.ed.page.querySelectorAll('p')[id]; const b = el.getBoundingClientRect(); return { inside: y >= b.top - 1 && y <= b.bottom + 1 && x >= b.left && x <= b.right, zoom: midad.ed.layout.zoom, browserScale: visualViewport.scale }; }, [probe.x, probe.y, probe.id]);
    assert(after.zoom > 1.2 && after.browserScale === 1, 'Ctrl and the wheel zoom the page, not the browser: ' + JSON.stringify(after));
    assert(after.inside, 'the text under the cursor stays under it');
    await page.keyboard.press('Control+0');
    assert.equal(await page.evaluate(() => midad.ed.layout.zoom), 1);
    await page.keyboard.press('Control+Equal'); assert(await page.evaluate(() => midad.ed.layout.zoom) > 1);
    await page.keyboard.press('Control+Minus'); await page.keyboard.press('Control+Minus');
    assert(await page.evaluate(() => midad.ed.layout.zoom) < 1);
    // page setup changes the real size
    await page.evaluate(() => midad.ed.setSettings({ page: { size: 'Letter', w: 612, h: 792, landscape: true } }));
    await page.waitForFunction(() => Math.abs(midad.ed.page.offsetWidth - 792 * 96 / 72) < 1);
    assert.equal(await page.evaluate(() => midad.ed.serialize().includes('data-pg')), false, 'page-break layout never reaches the saved copy');
    assert.equal(await page.evaluate(() => /pgsp|--push/.test(midad.ed.serialize())), false);
    await ctx.close();
    console.log('PASS real page size, page ends, zoom anchored to the cursor, page setup');
  }

  // ---- phones and narrow windows: nothing clipped, nothing sideways ------------------------------------------------------
  for (const lang of ['en', 'ar']) for (const width of [320, 360, 768, 1280]) {
    const { ctx, page } = await open({ lang, width, height: 760, touch: width < 768 });
    const check = async where => {
      const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth, top: document.getElementById('top').scrollWidth, topW: document.getElementById('top').clientWidth, stat: document.getElementById('statusbar').scrollWidth - document.getElementById('statusbar').clientWidth }));
      assert(m.sw <= m.cw, `${where} ${lang} ${width}: page scrolls sideways (${m.sw} > ${m.cw})`);
      assert(m.top <= m.topW + 1, `${where} ${lang} ${width}: the top bar overflows`);
    };
    await check('home');
    await fresh(page, 'report');
    await page.waitForTimeout(300);
    await check('editor');
    for (const i of [0, 3, 4]) { // File, Insert and Format menus stay on screen
      await page.evaluate(i => document.querySelectorAll('#menubar .mb')[i].click(), i);
      const r = await page.evaluate(() => { const p = document.querySelector('.pop'); const b = p.getBoundingClientRect(); return [b.left, b.right, b.top, b.bottom, innerWidth, innerHeight]; });
      assert(r[0] >= 0 && r[1] <= r[4] && r[2] >= 0 && r[3] <= r[5] + 1, `menu ${i} ${lang} ${width} is clipped: ${r}`);
      await page.keyboard.press('Escape');
    }
    const steps = await page.evaluate(() => { const tb = document.getElementById('toolbar'); return { over: tb.scrollWidth > tb.clientWidth, next: !document.getElementById('toolsNext').hidden || !document.getElementById('toolsBack').hidden }; });
    if (steps.over) assert(steps.next, `${lang} ${width}: hidden tools have a visible step button`);
    // the page is readable: on a phone it follows the screen width instead of being a shrunken sheet
    if (width < 700) { const fit = await page.evaluate(() => ({ mode: midad.ed.layout.mode, w: midad.ed.page.getBoundingClientRect().width, vw: innerWidth })); assert.equal(fit.mode, 'web'); assert(fit.w <= fit.vw, 'the web layout fits the screen'); }
    await ctx.close();
  }
  console.log('PASS 320, 360, 768 and 1280 wide in English and Arabic: no sideways scroll, no clipped menus');

  // ---- language and theme switches keep the document and do not duplicate handlers; other tabs follow ---------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await page.keyboard.type('Keep me مرحبا');
    await page.waitForTimeout(700);
    const before = await page.evaluate(() => [midad.ed.serialize(), midad.ed.stack.length]);
    for (let i = 0; i < 3; i++) { await page.evaluate(() => document.querySelector('.lang-btn').click()); await page.evaluate(() => document.querySelector('.theme-btn').click()); }
    assert.deepEqual(await page.evaluate(() => [midad.ed.serialize(), midad.ed.stack.length]), before, 'switching language and theme leaves text and history alone');
    assert.equal(await page.evaluate(() => document.documentElement.lang), 'ar');
    await page.click('#sheet'); await page.keyboard.press('Control+a'); await page.keyboard.press('Control+b');
    assert.equal((await html(page)).match(/<b>/g).length, 1, 'one shortcut press applies once (no duplicated listeners)');
    assert.equal(await page.evaluate(() => document.querySelectorAll('#top .brandline, #menubar, #toolbar').length), 3);
    // a second tab changes the language: this one follows without losing the document
    const other = await ctx.newPage();
    await other.goto(base + '/midad/'); await other.waitForSelector('html:not(.boot)');
    await other.evaluate(() => document.querySelector('.lang-btn').click());
    await page.waitForFunction(() => document.documentElement.lang === 'en', null, { timeout: 4000 });
    assert.match(await html(page), /Keep me/);
    await ctx.close();
    console.log('PASS language and theme switching keeps edits; other tabs and history restore follow');
  }

  // ---- find, replace, dialogs and focus ---------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page);
    await load(page, '<p dir="rtl">قال محمد: إِنَّ الكتابَ مفيد. وأحمد قال إن الكتاب ممتع.</p><p dir="ltr">Apple apple APPLE pineapple</p>');
    const n = (q, o) => page.evaluate(([q, o]) => midad.ed.find(q, o).length, [q, o]);
    assert.equal(await n('الكتاب', { marks: true }), 2, 'diacritics are ignored when asked');
    assert.equal(await n('الكتابَ', { marks: false }), 1, 'a typed mark must match exactly when marks are not ignored'); assert.equal(await n('الكتابَ', { marks: true }), 2);
    assert.equal(await n('ان', { marks: true }), 2, 'alef forms match each other'); assert.equal(await n('إن', { marks: true }), 2);
    assert.equal(await n('apple', { matchCase: false }), 4); assert.equal(await n('apple', { matchCase: true }), 2);
    assert.equal(await n('apple', { whole: true }), 3);
    await page.keyboard.press('Control+f');
    await page.waitForSelector('#findQ:focus');
    await page.keyboard.type('apple');
    assert.match(await page.textContent('.fb-count'), /1 of 4/);
    await page.keyboard.press('Enter'); assert.match(await page.textContent('.fb-count'), /2 of 4/);
    await page.keyboard.press('Escape');
    assert.equal(await page.evaluate(() => document.getElementById('findBar').hidden), true);
    assert.equal(await page.evaluate(() => document.activeElement.id), 'sheet', 'Escape returns to the page');
    assert.equal(await page.evaluate(() => midad.ed.replaceAll('apple', 'pear', { matchCase: false })), 4);
    assert.match(await html(page), /pear pear pear pinepear/);
    await page.evaluate(() => midad.ed.undo());
    assert.match(await html(page), /Apple apple APPLE pineapple/, 'Replace all is one undo step');
    await page.evaluate(() => midad.ed.redo());
    assert.match(await html(page), /pear pear pear pinepear/, 'and Redo brings all four replacements back together');
    // a dialog returns focus to where it came from, and Escape closes it
    await page.click('#sheet p');
    await page.keyboard.press('Control+/');
    await page.waitForSelector('.dialog');
    assert.match(await page.textContent('.dialog h2'), /Keyboard shortcuts/);
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => !document.querySelector('.dialog'));
    assert.equal(await page.evaluate(() => document.activeElement.id), 'sheet', 'focus returns to the page after a dialog');
    await ctx.close();
    console.log('PASS find with Arabic folding, replace as one step, Escape and focus return');
  }

} catch (e) {
  console.error(e);
  process.exitCode = 1;
}
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
