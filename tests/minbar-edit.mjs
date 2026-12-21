// Minbar editing: selecting, moving, resizing, rotating, snapping, typing, tables, pictures, the clipboard, menus, the slide panel and zoom.
// A drag is one undo step and Escape cancels it.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
async function open({ lang = 'en', theme = 'light', width = 1280, height = 800, touch = false } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, serviceWorkers: 'block', hasTouch: touch, isMobile: touch });
  await ctx.addInitScript(([l, t]) => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', l); localStorage.setItem('qalam.theme', t); } } catch { /* ignore */ } }, [lang, theme]);
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(base + '/minbar/');
  await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => minbar.create('blank'));
  await page.waitForSelector('#app[data-view=editor]');
  await page.waitForTimeout(300);
  return { ctx, page };
}
const objs = page => page.evaluate(() => minbar.ed.slide.objs.map(o => ({ id: o.id, k: o.k, ph: o.ph, x: o.x, y: o.y, w: o.w, h: o.h, rot: o.rot || 0, text: o.tx && o.tx.p ? o.tx.p.map(p => p.r.map(r => r.t).join('')).join('\n') : '' })));
const rectOf = (page, id) => page.evaluate(i => { const r = minbar.stage.elOf(i).getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }; }, id);
const undoDepth = page => page.evaluate(() => { let n = 0; while (minbar.ed.canUndo) { minbar.ed.undo(); n++; } for (let i = 0; i < n; i++) minbar.ed.redo(); return n; });
const addBox = (page, x, y, w, h, text = '') => page.evaluate(([x, y, w, h, text]) => { const ed = minbar.ed; const o = ed.insertText(); ed.patch([o.id], b => { b.x = x; b.y = y; b.w = w; b.h = h; if (text) b.tx.p = [{ r: [{ t: text }] }]; }); ed.select([]); return o.id; }, [x, y, w, h, text]);
const drag = async (page, from, to, steps = 8) => { await page.mouse.move(from.x, from.y); await page.mouse.down(); await page.mouse.move(to.x, to.y, { steps }); await page.mouse.up(); };

try {
  // A selection rectangle is a preview until release. A lost pointer must never follow the mouse.
  {
    const { ctx, page } = await open();
    await page.evaluate(() => minbar.ed.addSlide('blank'));
    const a = await addBox(page, 130, 130, 150, 80, 'First');
    const b = await addBox(page, 360, 130, 150, 80, 'Second');
    const one = await rectOf(page, a), two = await rectOf(page, b);
    const selection = () => page.evaluate(() => minbar.ed.sel);
    const start = async () => {
      await page.mouse.move(one.x - 20, one.y - 20);
      await page.mouse.down();
      await page.mouse.move(two.cx, two.y + two.h + 20, { steps: 5 });
    };
    await start();
    assert.deepEqual(await selection(), [], 'dragging across objects does not select them');
    await page.mouse.up();
    assert.deepEqual(await selection(), [a], 'only fully enclosed objects are selected');
    await start();
    await page.keyboard.press('Escape');
    await page.mouse.up();
    assert.deepEqual(await selection(), [a], 'Escape preserves the previous selection');
    await start();
    await page.evaluate(() => {
      const s = minbar.stage;
      s.host.releasePointerCapture(s.g.id);
    });
    await page.mouse.move(two.cx, two.cy);
    await page.mouse.up();
    await page.mouse.move(one.cx, one.cy);
    assert.deepEqual(await selection(), [a]);
    assert(await page.evaluate(() => !minbar.stage.g && !document.querySelector('.marq')));
    await page.mouse.move(one.cx, one.cy);
    await page.mouse.down();
    await page.mouse.move(one.cx + 40, one.cy + 30, { steps: 5 });
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await page.mouse.up();
    assert.equal((await rectOf(page, a)).x, one.x, 'losing focus rolls back a drag');
    await page.mouse.click(two.cx, two.cy);
    assert.deepEqual(await selection(), [b], 'the next click works immediately');
    await ctx.close();
    console.log('PASS selection preview, interrupted drags and passive hover');
  }
  // ---- select, move, resize, rotate: each a single undo step ----------------------------------------------------------
  {
    const { ctx, page } = await open();
    const id = await addBox(page, 100, 100, 200, 80, 'Box');
    const z = await page.evaluate(() => minbar.stage.zoom);
    let c = await rectOf(page, id);
    await page.mouse.click(c.cx, c.cy);
    assert.deepEqual(await page.evaluate(() => minbar.ed.sel), [id], 'a click selects');
    const start = await undoDepth(page);
    await drag(page, { x: c.cx, y: c.cy }, { x: c.cx + 120 * z, y: c.cy + 60 * z });
    let o = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(o.x - 220) < 3 && Math.abs(o.y - 160) < 3, `moved by the drag distance in slide units (${o.x}, ${o.y})`);
    assert.equal(await undoDepth(page), start + 1, 'a drag is one undo step');
    await page.evaluate(() => minbar.ed.undo());
    o = (await objs(page)).find(x => x.id === id); assert.equal(o.x, 100);
    await page.evaluate(() => minbar.ed.redo());

    // Escape cancels a drag in progress
    c = await rectOf(page, id);
    await page.mouse.move(c.cx, c.cy); await page.mouse.down(); await page.mouse.move(c.cx + 90, c.cy + 90, { steps: 5 });
    await page.keyboard.press('Escape'); await page.mouse.up();
    const after = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(after.x - 220) < 3 && Math.abs(after.y - 160) < 3, 'Escape puts the object back');
    assert.equal(await undoDepth(page), start + 1, 'a cancelled drag adds no step');

    // resize with the corner handle keeps the opposite corner still
    await page.mouse.click(c.cx, c.cy);
    const hse = await page.evaluate(() => { const r = document.querySelector('.overlay .sel .h[data-h=se]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; });
    const before = (await objs(page)).find(x => x.id === id);
    await drag(page, hse, { x: hse.x + 50 * z, y: hse.y + 30 * z });
    const grown = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(grown.x - before.x) < 1 && Math.abs(grown.y - before.y) < 1, 'the opposite corner stays put');
    assert(grown.w > before.w + 40 && grown.h > before.h + 20, 'the box grew');
    // rotate with the handle
    const hr = await page.evaluate(() => { const r = document.querySelector('.overlay .sel .h.rot').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; });
    c = await rectOf(page, id);
    await drag(page, hr, { x: c.cx + 150, y: c.cy }, 10);
    const turned = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(turned.rot - 90) < 8 || Math.abs(turned.rot - 90 + 360) < 8 || (turned.rot > 60 && turned.rot < 120), 'the rotate handle turns it (' + turned.rot + '°)');
    // arrow keys nudge, Shift nudges by ten
    await page.evaluate(() => minbar.ed.patch([minbar.ed.sel[0]], o => { o.rot = 0; }));
    const n0 = (await objs(page)).find(x => x.id === id);
    await page.locator('#canvas').focus();
    await page.keyboard.press('ArrowRight'); await page.keyboard.press('Shift+ArrowDown');
    const n1 = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(n1.x - n0.x - 1) < 0.01 && Math.abs(n1.y - n0.y - 10) < 0.01, 'arrows nudge by 1 and Shift by 10');
    console.log('PASS select, move, resize, rotate, nudge and Escape');
    await ctx.close();
  }

  // ---- snapping guides, alignment and distribution --------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    const a = await addBox(page, 100, 120, 160, 60), b = await addBox(page, 500, 300, 160, 60);
    const z = await page.evaluate(() => minbar.stage.zoom);
    const rb = await rectOf(page, b);
    await page.mouse.click(rb.cx, rb.cy);
    await page.mouse.move(rb.cx, rb.cy); await page.mouse.down(); await page.mouse.move(rb.cx - 400 * z, rb.cy - 3 * z, { steps: 8 });
    const guides = await page.$$eval('.overlay .guide', g => g.length);
    await page.mouse.up();
    const ob = (await objs(page)).find(x => x.id === b);
    assert(guides >= 1, 'guides show while dragging near another object');
    assert(Math.abs(ob.x - 100) < 0.01 || Math.abs(ob.y - 120) < 0.01 || Math.abs(ob.y + ob.h / 2 - 150) < 0.01 || Math.abs(ob.x + ob.w / 2 - 180) < 0.01, 'the box snapped to the other one (' + ob.x + ',' + ob.y + ')');
    await page.evaluate(([a, b]) => { minbar.ed.select([a, b]); minbar.ed.align('left'); }, [a, b]);
    const lefts = (await objs(page)).filter(x => x.id === a || x.id === b).map(x => x.x);
    assert.equal(lefts[0], lefts[1], 'align left');
    const c3 = await addBox(page, 700, 50, 100, 60);
    await page.evaluate(([a, b, c]) => { minbar.ed.patch([a], o => { o.x = 50; o.y = 50; }); minbar.ed.patch([b], o => { o.x = 200; o.y = 50; }); minbar.ed.select([a, b, c]); minbar.ed.distribute('h'); }, [a, b, c3]);
    const xs = (await objs(page)).filter(x => [a, b, c3].includes(x.id)).sort((p, q) => p.x - q.x);
    const gap1 = xs[1].x - (xs[0].x + xs[0].w), gap2 = xs[2].x - (xs[1].x + xs[1].w);
    assert(Math.abs(gap1 - gap2) < 0.5, 'distribute horizontally leaves equal gaps');
    console.log('PASS snapping, alignment and distribution');
    await ctx.close();
  }

  // ---- typing: placeholders, marks, bullets, mixed languages, undo ---------------------------------------------------------
  {
    const { ctx, page } = await open();
    const [title, sub] = (await objs(page)).map(o => o.id);
    let c = await rectOf(page, title);
    await page.mouse.click(c.cx, c.cy);
    assert(await page.evaluate(() => !!minbar.stage.edit), 'the first click in an empty placeholder starts typing');
    await page.keyboard.type('Quarterly خطة العمل');
    await page.keyboard.press('Control+a'); await page.keyboard.press('Control+i');
    await page.waitForTimeout(700);
    let t = (await page.evaluate(() => minbar.ed.slide.objs[0].tx.p[0].r.map(r => [r.t, r.i])));
    assert.deepEqual(t, [['Quarterly خطة العمل', true]], 'Ctrl+I italicises the selected text');
    await page.keyboard.press('Escape');
    assert(!await page.evaluate(() => !!minbar.stage.edit) && (await page.evaluate(() => minbar.ed.sel)).length === 1, 'Escape leaves the text and keeps the object selected');
    await page.keyboard.press('Control+z');
    assert.equal(await page.evaluate(() => minbar.ed.slide.objs[0].tx.p[0].r.some(r => r.i)), false, 'undo reverses the formatting without losing the typing');
    assert.match((await objs(page))[0].text, /Quarterly/);
    // typing on a selected object starts editing it
    c = await rectOf(page, sub); await page.mouse.click(c.cx, c.cy); await page.keyboard.type('One');
    await page.click('[data-cmd=bullets]'); await page.keyboard.press('Enter'); await page.keyboard.type('Two'); await page.keyboard.press('Tab'); await page.keyboard.press('Enter'); await page.keyboard.type('مرحبا');
    await page.waitForTimeout(700);
    const paras = await page.evaluate(() => minbar.ed.slide.objs[1].tx.p.map(p => [p.r.map(r => r.t).join(''), p.bu, p.lv || 0]));
    assert.deepEqual(paras, [['One', 'dot', 0], ['Two', 'dot', 1], ['مرحبا', 'dot', 1]], 'bullets, Enter and Tab indent');
    const dirs = await page.$$eval('.stage-slide .ob[data-ph=sub] p, .slide .ob .txi p', ps => ps.map(p => getComputedStyle(p).direction).slice(-3));
    assert.equal(dirs[2], 'rtl', 'an Arabic paragraph runs right to left on its own');
    // pressing the toolbar button does not drop the text selection
    await page.keyboard.press('Control+a'); await page.click('[data-cmd=bold]'); await page.waitForTimeout(700);
    assert(await page.evaluate(() => minbar.ed.slide.objs[1].tx.p.every(p => p.r.every(r => r.b === true))), 'the toolbar formats the selected text');
    await page.keyboard.press('Escape');
    // typing in a field keeps native undo: the name box
    await page.fill('#docName', 'Plan'); await page.keyboard.press('Control+z');
    assert.equal(await page.evaluate(() => minbar.ed.canUndo), true, 'Ctrl+Z in a field is not taken by the slide history');
    console.log('PASS typing, formatting, lists and mixed languages');
    await ctx.close();
  }

  // ---- tables ---------------------------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    const t = await page.evaluate(() => minbar.ed.insertTable(3, 3).id);
    await page.waitForTimeout(200);
    const td = await page.evaluate(id => { const r = minbar.stage.elOf(id).querySelector('td[data-r="1"][data-c="1"]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; }, t);
    await page.mouse.click(td.x, td.y); await page.mouse.dblclick(td.x, td.y);
    await page.keyboard.type('cell'); await page.keyboard.press('Tab'); await page.keyboard.type('next');
    await page.waitForTimeout(700);
    assert.deepEqual(await page.evaluate(() => { const o = minbar.ed.slide.objs.find(o => o.k === 'table'); return [o.rows[1][1].p[0].r[0].t, o.rows[1][2].p[0].r[0].t]; }), ['cell', 'next'], 'Tab moves to the next cell');
    await page.keyboard.press('Escape'); await page.keyboard.press('Escape');
    await page.mouse.click(td.x, td.y, { button: 'right' });
    await page.waitForSelector('.pop.menu');
    await page.click('.pop.menu .mi:has-text("Table")'); await page.waitForTimeout(150);
    await page.click('.pop.menu .mi:has-text("Insert row below")');
    assert.equal(await page.evaluate(() => minbar.ed.slide.objs.find(o => o.k === 'table').rows.length), 4, 'a row can be inserted from the right-click menu');
    await page.evaluate(() => minbar.ed.undo());
    assert.equal(await page.evaluate(() => minbar.ed.slide.objs.find(o => o.k === 'table').rows.length), 3, 'and undone');
    await page.evaluate(() => { const ed = minbar.ed, o = ed.slide.objs.find(o => o.k === 'table'); ed.select([o.id]); });
    await page.mouse.click(td.x, td.y, { button: 'right' });
    await page.click('.pop.menu .mi:has-text("Table")'); await page.waitForTimeout(150);
    await page.click('.pop.menu .mi:has-text("Merge with the next cell")');
    assert.deepEqual(await page.evaluate(() => { const o = minbar.ed.slide.objs.find(o => o.k === 'table'); return [o.rows[1][1].cs, o.rows[1][2].merged]; }), [2, true], 'cells can be merged');
    // dragging an inner border resizes the column
    await page.evaluate(() => minbar.ed.select([minbar.ed.slide.objs.find(o => o.k === 'table').id]));
    const w0 = await page.evaluate(() => minbar.ed.slide.objs.find(o => o.k === 'table').cw.slice());
    const edge = await page.evaluate(id => { const r = minbar.stage.elOf(id).querySelector('td[data-r="0"][data-c="0"]').getBoundingClientRect(); return { x: r.right, y: r.y + r.height / 2 }; }, t);
    await drag(page, edge, { x: edge.x + 40, y: edge.y });
    const w1 = await page.evaluate(() => minbar.ed.slide.objs.find(o => o.k === 'table').cw.slice());
    assert(w1[0] > w0[0] + 10, 'a column border drags: ' + w0 + ' → ' + w1);
    console.log('PASS tables: typing, Tab, right-click menu, merge and column drag');
    await ctx.close();
  }

  // ---- pictures, copy and paste, delete -------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    const bytes = [...new Uint8Array(await (await fetch(base + '/icons/minbar-192.png')).arrayBuffer())];
    const img = await page.evaluate(async arr => { const o = await minbar.ed.insertImage(new File([new Uint8Array(arr)], 'logo.png', { type: 'image/png' })); return o.id; }, bytes);
    const o = (await objs(page)).find(x => x.id === img);
    assert(o && o.w > 20 && o.h > 20 && o.w <= 960, 'a picture is added at a sensible size');
    assert(Math.abs(o.w / o.h - 1) < 0.05, 'and keeps its proportions');
    const hse = await page.evaluate(() => { const r = document.querySelector('.overlay .sel .h[data-h=se]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; });
    await drag(page, hse, { x: hse.x + 60, y: hse.y + 10 });
    const g = (await objs(page)).find(x => x.id === img);
    assert(Math.abs(g.w / g.h - 1) < 0.05, 'a corner handle keeps a picture\'s proportions');
    await page.keyboard.press('Control+c'); await page.keyboard.press('Control+v');
    assert.equal((await objs(page)).filter(x => x.k === 'image').length, 2, 'copy and paste make a second picture');
    await page.keyboard.press('Control+z');
    assert.equal((await objs(page)).filter(x => x.k === 'image').length, 1, 'paste is one undo step');
    await page.keyboard.press('Delete');
    assert.equal((await objs(page)).filter(x => x.k === 'image').length, 0, 'Delete removes the selection');
    await page.keyboard.press('Control+z');
    assert.equal((await objs(page)).filter(x => x.k === 'image').length, 1);
    // alt text is kept
    await page.evaluate(id => minbar.ed.patch([id], x => { x.alt = 'A logo'; }), img);
    await page.waitForFunction(() => document.querySelector('.slide .ob-image') && document.querySelector('.slide .ob-image').getAttribute('aria-label') === 'A logo');
    // an unsupported file is refused with a message and nothing is added
    const bad = await page.evaluate(async () => { try { await minbar.ed.insertImage(new File([new Uint8Array([1, 2, 3])], 'x.png', { type: 'image/png' })); return 'added'; } catch (e) { return 'refused'; } });
    assert.equal(bad, 'refused', 'a broken picture is refused');
    console.log('PASS pictures, clipboard and delete');
    await ctx.close();
  }

  // A shape's SVG path can receive the pointer inside the nested slide preview.
  for (const touch of [false, true]) {
    const { ctx, page } = await open(touch ? { touch, lang: 'ar', theme: 'dark' } : {});
    const id = await page.evaluate(() => {
      const ed = minbar.ed;
      ed.addSlide('blank');
      const shape = ed.insertShape('rect');
      const [w, h] = ed.deck.size;
      ed.patch([shape.id], o => Object.assign(o, { x: 0, y: 0, w, h }));
      ed.goSlide(0);
      return shape.id;
    });
    const frame = page.locator('.film-list > li:nth-child(2) .tframe');
    await frame.locator('svg path').first().waitFor();
    if (touch) {
      const cdp = await ctx.newCDPSession(page);
      const r = await frame.boundingBox();
      const swipe = (type, dy) => cdp.send('Input.dispatchTouchEvent', { type,
        touchPoints: dy == null ? [] : [{ x: r.x + r.width / 2, y: r.y + r.height / 2 + dy }] });
      await swipe('touchStart', 0);
      await swipe('touchMove', -45);
      await swipe('touchEnd');
      assert.equal(await page.evaluate(() => minbar.ed.cur), 0, 'a swipe does not switch slides');
      await frame.tap();
    }
    else await frame.click();
    assert.equal(await page.evaluate(() => minbar.ed.cur), 1, 'one press selects a shape-covered slide');
    assert(await page.evaluate(id => !!minbar.stage.elOf(id), id), 'the canvas updates on the first press');
    assert.equal(await page.locator('.film-list > li.current').getAttribute('data-i'), '1');
    await ctx.close();
  }
  console.log('PASS shape-covered slide selection with mouse and touch');

  // ---- slide panel: reorder, duplicate, delete, layouts, notes ----------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await page.evaluate(() => { const ed = minbar.ed; ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: 'One' }] }]; }); ed.addSlide('titleContent'); ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: 'Two' }] }]; }); ed.addSlide('titleContent'); ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: 'Three' }] }]; }); });
    await page.waitForFunction(() => document.querySelectorAll('.film-list > .thumb').length === 3);
    const order = () => page.evaluate(async () => { const M = await import('/minbar/js/model.js'); return minbar.ed.deck.slides.map(s => M.textOf(s.objs[0].tx)); });
    // drag the third thumbnail above the first
    const [t1, , t3] = await page.$$eval('.film-list > .thumb', n => n.map(x => { const r = x.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, top: r.y }; }));
    await page.mouse.move(t3.x, t3.y); await page.mouse.down();
    await page.mouse.move(t1.x, t1.top + 4, { steps: 6 });
    await page.keyboard.press('Escape'); await page.mouse.up();
    assert.deepEqual(await order(), ['One', 'Two', 'Three'], 'Escape cancels a thumbnail drag');
    assert.equal(await page.locator('.film-ghost,.film-drop').count(), 0);
    await page.mouse.move(t3.x, t3.y); await page.mouse.down(); await page.mouse.move(t3.x, t3.y - 30, { steps: 4 }); await page.mouse.move(t1.x, t1.top + 4, { steps: 8 }); await page.mouse.up();
    assert.deepEqual(await order(), ['Three', 'One', 'Two'], 'dragging a thumbnail reorders the slides');
    await page.evaluate(() => minbar.ed.undo());
    assert.deepEqual(await order(), ['One', 'Two', 'Three'], 'reordering is one undo step');
    // keyboard: select the list, move a slide down
    await page.evaluate(() => minbar.ed.goSlide(0));
    await page.locator('.film-list > .thumb').first().focus();
    await page.keyboard.press('Alt+ArrowDown');
    assert.deepEqual(await order(), ['Two', 'One', 'Three'], 'Alt+Down moves the slide');
    await page.evaluate(() => minbar.ed.duplicateSlides());
    assert.equal(await page.evaluate(() => minbar.ed.count), 4, 'a slide can be duplicated');
    await page.evaluate(() => minbar.ed.deleteSlides());
    assert.equal(await page.evaluate(() => minbar.ed.count), 3, 'and deleted');
    // layouts keep the text
    await page.evaluate(() => minbar.ed.goSlide(0));
    await page.evaluate(() => minbar.ed.setLayout('twoContent'));
    assert.equal(await page.evaluate(() => minbar.ed.slide.objs.filter(o => o.ph === 'body' || o.ph === 'body2').length), 2, 'changing the layout adds the placeholders');
    assert.match((await order())[0], /Two/, 'and keeps the title text');
    // notes
    await page.fill('#notesBox', 'Remember the demo'); await page.waitForTimeout(100);
    assert.equal(await page.evaluate(() => minbar.ed.slide.notes), 'Remember the demo');
    await page.evaluate(() => minbar.ed.goSlide(1)); assert.equal(await page.inputValue('#notesBox'), '', 'notes belong to their own slide');
    console.log('PASS slide panel, layouts and notes');
    await ctx.close();
  }

  // ---- charts: keyboard-accessible editing, cancellation, undo and local reload -----------------------------------------------
  for (const options of [{ lang: 'en', theme: 'light' }, { lang: 'ar', theme: 'dark', width: 360, height: 780, touch: true }]) {
    const { ctx, page } = await open(options);
    const add = page.locator('[data-cmd="chart"]');
    await add.scrollIntoViewIfNeeded();
    if (options.touch) await add.tap(); else await add.click();
    const dlg = page.getByRole('dialog');
    await dlg.waitFor();
    assert.match(await dlg.getAttribute('aria-label'), options.lang === 'ar' ? /إدراج مخطط/ : /Insert chart/);
    await dlg.locator('input[maxlength="300"]').fill('Quarter / الربع <review>');
    await dlg.locator('.chart-options select').first().selectOption('line');
    const input = dlg.locator('.chart-data tbody tr').first().locator('td input').first();
    await input.fill('invalid');
    await dlg.locator('footer .primary').click();
    assert(await dlg.getByRole('alert').isVisible(), 'invalid data keeps the dialog open');
    await input.fill(options.lang === 'ar' ? '٢٥' : '25');
    const region = dlg.locator('.chart-data');
    assert(await region.evaluate(el => el.scrollWidth >= el.clientWidth));
    assert(await dlg.evaluate(el => { const r = el.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth + 1; }), 'the chart dialog fits the viewport');
    await dlg.locator('footer .primary').click();
    await dlg.waitFor({ state: 'hidden' });
    const chart = () => page.evaluate(() => minbar.ed.slide.objs.find(o => o.k === 'chart')?.chart);
    assert.equal((await chart()).series[0].values[0], 25);
    assert.equal((await chart()).type, 'line');
    await page.waitForSelector('.slide.edit .ob-chart svg');
    assert.match(await page.locator('.slide.edit .ob-chart svg').textContent(), /<review>/, 'user text is rendered as text');
    assert.equal(await page.locator('.ob-chart review').count(), 0);
    const initial = await chart();
    const edit = page.locator('.obj-bar button').filter({ has: page.locator('svg') }).last();
    await edit.click();
    await dlg.waitFor();
    await dlg.locator('.chart-data tbody tr').first().locator('td input').first().fill('11');
    await page.keyboard.press('Escape');
    await dlg.waitFor({ state: 'hidden' });
    assert.deepEqual(await chart(), initial, 'Escape cancels chart edits');
    await page.evaluate(() => document.querySelector('#canvas').focus());
    await page.keyboard.press('F2');
    await dlg.waitFor();
    await dlg.locator('.chart-data tbody tr').first().locator('td input').first().fill('40');
    await dlg.locator('footer .primary').click();
    await dlg.waitFor({ state: 'hidden' });
    assert.equal((await chart()).series[0].values[0], 40);
    await page.evaluate(() => minbar.ed.undo());
    assert.deepEqual(await chart(), initial, 'a chart edit is one undo step');
    await page.evaluate(() => minbar.ed.redo());
    assert.equal((await chart()).series[0].values[0], 40);
    await page.waitForFunction(() => minbar.state === 'saved');
    await page.reload();
    await page.waitForSelector('.slide.edit .ob-chart svg');
    assert.equal((await chart()).series[0].values[0], 40, 'chart data survives local save and reload');
    await ctx.close();
  }
  console.log('PASS charts in English desktop and Arabic touch layouts, including history and reload');

  // ---- rotated lines and merged table geometry --------------------------------------------------------
  {
    const { ctx, page } = await open();
    const state = await page.evaluate(async () => {
      const M = await import('/minbar/js/model.js');
      const ed = minbar.ed;
      ed.add(M.lineObj(150, 100, 220, 0, { rot: 45, tl: 'arrow' }));
      return { id: ed.selected[0].id, endpoints: M.linePoints(ed.selected[0]) };
    });
    const points = () => page.evaluate(() => [...document.querySelectorAll('.overlay .h.pt')].map(h => [parseFloat(h.style.left), parseFloat(h.style.top)]));
    await page.waitForSelector('.overlay .h.pt[data-h="p1"]');
    const expected = state.endpoints;
    (await points()).forEach((p, i) => p.forEach((v, j) => assert(Math.abs(v - expected[i][j]) < 0.01, 'handles track a rotated line')));
    const p1 = await page.locator('.overlay .h.pt[data-h="p1"]').boundingBox();
    await drag(page, { x: p1.x + p1.width / 2, y: p1.y + p1.height / 2 }, { x: p1.x + p1.width / 2 - 25, y: p1.y + p1.height / 2 + 30 });
    const newPoints = await points();
    assert(Math.abs(newPoints[1][0] - expected[1][0]) < 0.1 && Math.abs(newPoints[1][1] - expected[1][1]) < 0.1, 'the opposite end stays fixed');
    await page.evaluate(() => minbar.ed.undo());
    await page.waitForFunction(id => minbar.ed.obj(id)?.rot === 45, state.id);
    const mirrored = await page.evaluate(async () => {
      const M = await import('/minbar/js/model.js');
      const ed = minbar.ed;
      const tb = ed.insertTable(2, 3);
      ed.patch([tb.id], o => {
        o.rows[0][0].cs = 2; o.rows[0][0].rs = 2;
        o.rows[0][0].p = [M.para('Merged')];
        M.repairTable(o);
      });
      const before = M.clone(ed.obj(tb.id).rows);
      ed.setDirection('rtl');
      const after = M.clone(ed.obj(tb.id).rows);
      ed.setDirection('ltr');
      return { before, after, restored: ed.obj(tb.id).rows };
    });
    assert.equal(mirrored.after[0][1].p[0].r[0].t, 'Merged');
    assert(mirrored.after[0][2].merged && mirrored.after[1][1].merged && mirrored.after[1][2].merged);
    assert.deepEqual(mirrored.restored, mirrored.before, 'mirroring twice retains merged cells and text');
    await ctx.close();
    console.log('PASS rotated line handles and bidirectional merged cells');
  }

  // ---- zoom keeps the point under the pointer ------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    const id = await addBox(page, 700, 400, 100, 60, 'Z');
    const before = await rectOf(page, id);
    const z0 = await page.evaluate(() => minbar.stage.zoom);
    await page.mouse.move(before.cx, before.cy);
    await page.keyboard.down('Control'); await page.mouse.wheel(0, -200); await page.keyboard.up('Control');
    await page.waitForTimeout(200);
    const z1 = await page.evaluate(() => minbar.stage.zoom);
    assert(z1 > z0, 'Ctrl + wheel zooms the slide, not the page (' + z0 + ' → ' + z1 + ')');
    assert.equal(await page.evaluate(() => visualViewport.scale), 1, 'the browser page itself is not zoomed');
    const after = await rectOf(page, id);
    assert(Math.abs(after.cx - before.cx) < 2 && Math.abs(after.cy - before.cy) < 2, 'the point under the pointer stays under it');
    await page.keyboard.press('Control+0'); assert.equal(await page.evaluate(() => Math.round(minbar.stage.zoom * 100)), 100, 'Ctrl+0 is actual size');
    await page.click('.menubar .mb:has-text("View")'); await page.click('.pop.menu .mi:has-text("Fit to window")');
    assert(await page.evaluate(() => minbar.stage.fit), 'Fit returns to fitting');
    console.log('PASS zoom');
    await ctx.close();
  }

  // ---- touch: tap selects, drag moves, handles are large ----------------------------------------------------------------------
  {
    const { ctx, page } = await open({ touch: true, width: 820, height: 1000 });
    const id = await addBox(page, 100, 100, 240, 100, 'Touch');
    const c = await rectOf(page, id);
    await page.touchscreen.tap(c.cx, c.cy);
    assert.deepEqual(await page.evaluate(() => minbar.ed.sel), [id], 'a tap selects');
    const hs = await page.evaluate(() => document.querySelector('.overlay .sel .h[data-h=se]').getBoundingClientRect().width);
    assert(hs >= 16, 'handles are large enough to touch: ' + hs);
    const bar = await page.evaluate(() => { const b = document.querySelector('.obj-bar'); return b && !b.hidden && b.getBoundingClientRect().height; });
    assert(bar >= 40, 'the action bar is reachable by touch');
    // a finger drags the selected object, one undo step; two fingers zoom the slide and not the page
    const cdp = await ctx.newCDPSession(page);
    const touch = (type, pts) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: pts.map((p, i) => ({ x: p.x, y: p.y, id: i + 1 })) });
    await page.evaluate(() => minbar.ed.select([]));
    await touch('touchStart', [{ x: c.cx, y: c.cy }]);
    await touch('touchMove', [{ x: c.cx, y: c.cy + 60 }]);
    await touch('touchEnd', []);
    assert.deepEqual(await page.evaluate(() => minbar.ed.sel), [], 'a swipe over text does not select it');
    await page.touchscreen.tap(c.cx, c.cy);
    const o0 = (await objs(page)).find(x => x.id === id);
    const c2 = await rectOf(page, id), z = await page.evaluate(() => minbar.stage.zoom);
    await touch('touchStart', [{ x: c2.cx, y: c2.cy }]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [{ x: c2.cx + i * 8, y: c2.cy + i * 4 }]);
    await touch('touchEnd', []);
    const o1 = (await objs(page)).find(x => x.id === id);
    assert(Math.abs(o1.x - o0.x - 64 / z) < 3 && Math.abs(o1.y - o0.y - 32 / z) < 12, `a finger drag moves the object (${o1.x - o0.x}, ${o1.y - o0.y})`);
    const depth = await undoDepth(page);
    await page.evaluate(() => minbar.ed.undo());
    assert.equal(await undoDepth(page), depth - 1, 'a touch drag is one undo step');
    await page.evaluate(() => minbar.ed.select([]));
    const mid = { x: 410, y: 450 }, zz = await page.evaluate(() => minbar.stage.zoom);
    await touch('touchStart', [{ x: mid.x - 40, y: mid.y }, { x: mid.x + 40, y: mid.y }]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [{ x: mid.x - 40 - i * 10, y: mid.y }, { x: mid.x + 40 + i * 10, y: mid.y }]);
    await touch('touchEnd', []);
    assert(await page.evaluate(() => minbar.stage.zoom) > zz * 1.5, 'pinching zooms the slide');
    assert.equal(await page.evaluate(() => visualViewport.scale), 1, 'and not the page');
    console.log('PASS touch');
    await ctx.close();
  }
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
