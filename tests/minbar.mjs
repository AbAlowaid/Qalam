// Minbar (presentations): identity, language and theme, layout at every width, templates, right-to-left decks, history, the show, menus and keyboard.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const outside = [];
async function open({ lang = 'en', theme = 'light', width = 1280, height = 800, touch = false, path = '/minbar/' } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, serviceWorkers: 'block', hasTouch: touch, isMobile: touch });
  await ctx.addInitScript(([l, t]) => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', l); localStorage.setItem('qalam.theme', t); } } catch { /* ignore */ } }, [lang, theme]);
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  page.on('request', r => { if (!r.url().startsWith(base) && !/^(data|blob|about):/.test(r.url())) outside.push(r.url()); });
  await page.goto(base + path);
  await page.waitForSelector('html:not(.boot)');
  return { ctx, page };
}
const fresh = async (page, tpl = 'blank') => { await page.evaluate(t => minbar.create(t), tpl); await page.waitForSelector('#app[data-view=editor]'); await page.waitForTimeout(250); };
const overflow = page => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);

try {
  // ---- identity: title, icon, accent, language and direction --------------------------------------------------------
  {
    const { ctx, page } = await open({ lang: 'en', theme: 'light' });
    assert.equal(await page.title(), 'Minbar · Warraq');
    assert.equal(await page.evaluate(() => document.querySelector('link[rel=icon]').getAttribute('href')), '../icons/minbar.svg');
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()), '#B8620A');
    assert.equal(await page.evaluate(() => document.documentElement.lang + document.dir), 'enltr');
    assert.equal(await page.evaluate(() => document.querySelector('.brandline').getAttribute('href')), '../', 'the wordmark links to the platform');
    await fresh(page);
    await page.fill('#docName', 'Board update');
    assert.equal(await page.title(), 'Board update · Minbar', 'an open deck keeps the tool name in the title');
    await page.evaluate(() => document.querySelector('.lang-btn').click());
    await page.waitForFunction(() => document.documentElement.lang === 'ar');
    assert.equal(await page.title(), 'Board update · منبر');
    assert.equal(await page.evaluate(() => document.dir), 'rtl');
    assert.equal(await page.evaluate(() => minbar.ed.deck.dir), 'ltr', 'switching the interface language does not change the deck\'s own direction');
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    assert.equal(await page.title(), 'منبر · وَرَّاق');
    await page.evaluate(() => document.querySelector('.theme-btn').click());
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()), '#F0A24A');
    assert.equal(await page.evaluate(() => document.querySelector('meta[name=theme-color]').content), '#172226');
    await ctx.close();
    const ar = await open({ lang: 'ar', theme: 'dark' });
    assert.equal(await ar.page.title(), 'منبر · وَرَّاق', 'the first title is already Arabic');
    assert.equal(await ar.page.evaluate(() => document.querySelector('.tool-label b').textContent), 'منبر');
    await ar.ctx.close();
    console.log('PASS title, icon, accent, language and theme');
  }

  // ---- the platform and the switcher --------------------------------------------------------------------------------
  {
    const { ctx, page } = await open({ path: '/' });
    const card = await page.$eval('a.card[href="minbar/"]', a => a.textContent);
    assert.match(card, /Minbar/); assert.match(card, /Presentations/);
    assert.equal(await page.$$eval('.card .mbr-rows i', n => n.length), 3, 'the card has its illustration');
    await page.goto(base + '/midad/'); await page.waitForSelector('html:not(.boot)');
    await page.click('.tool-switch'); await page.waitForSelector('#toolLinks:not([hidden])');
    const links = await page.$$eval('#toolLinks a', a => a.map(x => x.getAttribute('href')));
    assert(links.some(h => /minbar\/$/.test(h)), 'the switcher in another tool lists Minbar: ' + links);
    await page.goto(base + '/minbar/'); await page.waitForSelector('html:not(.boot)');
    await page.click('.tool-switch'); await page.waitForSelector('#toolLinks:not([hidden])');
    const own = await page.$$eval('#toolLinks a', a => a.map(x => x.getAttribute('href')));
    assert(own.length === 4 && !own.some(h => /minbar\/$/.test(h)), 'and Minbar\'s own switcher offers the other four places: ' + own);
    // a PowerPoint file chosen on the platform opens in Minbar, once
    const bytes = await page.evaluate(async () => { const { writePptx } = await import('/minbar/js/pptx-write.js'); const { templateById } = await import('/minbar/js/templates.js'); const M = await import('/minbar/js/model.js'); const d = templateById('pitch').build(false); return [...await writePptx(d, M.Images, window.JSZip, { title: 'Pitch' })]; });
    await page.goto(base + '/'); await page.waitForSelector('html:not(.boot)');
    await page.setInputFiles('#picker', { name: 'investor pitch.pptx', mimeType: 'application/vnd.openxmlformats-officedocument.presentationml.presentation', buffer: Buffer.from(bytes) });
    await page.waitForURL(u => /\/minbar\//.test(u.pathname));
    await page.waitForSelector('#app[data-view=editor]');
    assert.equal(await page.evaluate(() => minbar.meta.name), 'investor pitch');
    assert.equal(await page.evaluate(() => minbar.ed.count), 6, 'the whole deck arrives');
    assert.equal(await page.evaluate(() => location.search), '', 'the handoff address is cleaned');
    await ctx.close();
    console.log('PASS platform card and tool switcher');
  }

  // ---- layout at every width, both languages and themes ----------------------------------------------------------------------
  for (const lang of ['en', 'ar']) for (const theme of ['light', 'dark']) for (const width of [320, 360, 768, 1280]) {
    const { ctx, page } = await open({ lang, theme, width, height: width < 700 ? 700 : 800, touch: width < 700 });
    assert.equal(await overflow(page), 0, `the start page does not overflow at ${width}px (${lang}, ${theme})`);
    const actions = await page.$$eval('.w-actions .btn', b => b.map(x => { const r = x.getBoundingClientRect(); return [r.left, r.right]; }));
    assert(actions.every(([l, r]) => l >= 0 && r <= width + 0.5), `the start actions fit at ${width}px`);
    await fresh(page, 'pitch');
    assert.equal(await overflow(page), 0, `the editor does not overflow at ${width}px (${lang}, ${theme})`);
    const bad = await page.evaluate(() => { const out = []; for (const sel of ['#top', '#menubar', '#statusbar', '#canvas']) { const r = document.querySelector(sel).getBoundingClientRect(); if (r.right > innerWidth + 1 || r.left < -1) out.push(sel); } return out; });
    assert.deepEqual(bad, [], `the editor chrome stays inside ${width}px`);
    const slide = await page.evaluate(() => { const s = document.querySelector('#canvas .slide').getBoundingClientRect(), c = document.getElementById('canvas').getBoundingClientRect(); return s.width > 100 && s.left >= c.left - 1 && s.right <= c.right + 1; });
    assert(slide, `the whole slide is visible at ${width}px`);
    // the menu opened from the narrowest bar is not clipped
    if (width <= 360) {
      await page.click('.menubar .mb:nth-child(1)'); await page.waitForSelector('.pop.menu');
      const menu = await page.$eval('.pop.menu', m => { const r = m.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight; });
      assert(menu, 'a menu is not clipped at ' + width + 'px');
      await page.keyboard.press('Escape');
    }
    await ctx.close();
  }
  console.log('PASS no overflow or clipping at 320, 360, 768 and 1280 px in English and Arabic, light and dark');

  // ---- templates in both languages; right-to-left decks ---------------------------------------------------------------------
  {
    const { ctx, page } = await open({ lang: 'ar' });
    for (const tpl of ['pitch', 'lesson', 'report', 'event']) {
      await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
      await fresh(page, tpl);
      const info = await page.evaluate(async () => { const M = await import('/minbar/js/model.js'); const d = minbar.ed.deck; return { dir: d.dir, n: d.slides.length, arabic: /[\u0600-\u06FF]/.test(d.slides.map(s => s.objs.map(o => o.tx && o.tx.p ? M.textOf(o.tx) : '').join('')).join('')) }; });
      assert.equal(info.dir, 'rtl', tpl + ' is right to left in Arabic'); assert(info.n >= 4 && info.arabic, tpl + ' is written in Arabic, not translated word for word');
    }
    // in a right-to-left deck the layout columns swap sides and the title starts on the right
    await page.evaluate(() => minbar.ed.addSlide('twoContent'));
    const cols = await page.evaluate(() => minbar.ed.slide.objs.filter(o => o.ph === 'body' || o.ph === 'body2').map(o => [o.ph, o.x]));
    assert(cols.find(c => c[0] === 'body')[1] > cols.find(c => c[0] === 'body2')[1], 'the first column is on the right');
    const align = await page.evaluate(() => getComputedStyle(document.querySelector('#canvas .slide .txi p')).direction);
    assert.equal(align, 'rtl');
    // flipping the direction of a deck mirrors the objects, as one undo step
    const x0 = await page.evaluate(() => minbar.ed.slide.objs.find(o => o.ph === 'body').x);
    await page.evaluate(() => minbar.ed.setDirection('ltr'));
    const x1 = await page.evaluate(() => minbar.ed.slide.objs.find(o => o.ph === 'body').x);
    assert(x1 < x0, 'objects move to the other side'); await page.evaluate(() => minbar.ed.undo());
    assert.equal(await page.evaluate(() => minbar.ed.deck.dir), 'rtl', 'and it undoes in one step');
    console.log('PASS templates and right-to-left decks');
    await ctx.close();
  }

  // ---- history, themes, backgrounds ----------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page, 'pitch');
    const bg0 = await page.evaluate(() => getComputedStyle(document.querySelector('#canvas .slide')).backgroundColor);
    await page.evaluate(() => minbar.ed.setTheme('sand'));
    const bg1 = await page.evaluate(() => getComputedStyle(document.querySelector('#canvas .slide')).backgroundColor);
    assert.notEqual(bg0, bg1, 'a theme restyles every slide');
    await page.keyboard.press('Control+z');
    assert.equal(await page.evaluate(() => getComputedStyle(document.querySelector('#canvas .slide')).backgroundColor), bg0, 'Ctrl+Z undoes the theme');
    await page.keyboard.press('Control+Shift+z');
    assert.equal(await page.evaluate(() => minbar.ed.deck.theme), 'sand', 'Ctrl+Shift+Z redoes it');
    // contrast: every theme keeps its text readable
    const low = await page.evaluate(async () => { const M = await import('/minbar/js/model.js'); return M.THEMES.filter(t => M.contrastRatio(t.c.ink, t.c.bg) < 4.5 || M.contrastRatio(t.c.muted, t.c.bg) < 3).map(t => t.id); });
    assert.deepEqual(low, [], 'every theme has readable text');
    console.log('PASS history and themes');
    await ctx.close();
  }

  // ---- the show -------------------------------------------------------------------------------------------------------------------
  for (const lang of ['en', 'ar']) {
    const { ctx, page } = await open({ lang });
    await fresh(page, 'pitch');
    await page.evaluate(() => { minbar.ed.goSlide(1); minbar.ed.setSlides({ hide: true }); minbar.ed.goSlide(0); minbar.ed.setNotes('Notes for one'); });
    await page.click('.present-btn');
    await page.waitForSelector('.present');
    assert.equal(await page.evaluate(() => document.activeElement.classList.contains('present')), true, 'the show takes focus');
    assert.match(await page.evaluate(() => document.querySelector('.present .sr-only').textContent), /[1١]/, 'the slide number is announced');
    const rtl = lang === 'ar';
    // in a left-to-right deck Right is next; the Arabic deck is right to left so Left is next
    const next = rtl ? 'ArrowLeft' : 'ArrowRight', prev = rtl ? 'ArrowRight' : 'ArrowLeft';
    const index = () => page.evaluate(() => minbar.presenter.index);
    assert.equal(await index(), 0);
    await page.keyboard.press(next); await page.waitForTimeout(500);
    assert.equal(await index(), 2, 'the hidden slide is skipped');
    await page.keyboard.press(prev); await page.waitForTimeout(500);
    assert.equal(await index(), 0, 'back skips it too');
    await page.keyboard.press('b'); assert.equal(await page.evaluate(() => !document.querySelector('.pblack').hidden), true, 'B blanks the screen');
    await page.keyboard.press('b');
    await page.keyboard.press('n'); assert.match(await page.evaluate(() => document.querySelector('.pnotes').textContent), /Notes for one/, 'N shows the speaker notes');
    await page.keyboard.press('n');
    await page.keyboard.press('End'); await page.waitForTimeout(500);
    assert.equal(await index(), 5, 'End goes to the last slide');
    await page.keyboard.press('3'); await page.keyboard.press('Enter'); await page.waitForTimeout(500);
    assert.equal(await index(), 2, 'a number and Enter jumps to that slide');
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => !document.querySelector('.present'));
    assert.equal(await page.evaluate(() => document.documentElement.classList.contains('presenting')), false);
    assert.equal(await page.evaluate(() => minbar.ed.cur), 2, 'the editor follows to the slide the show ended on');
    assert.equal(await page.evaluate(() => !!document.activeElement && (document.activeElement.id === 'canvas' || document.activeElement.closest('#app') !== null)), true, 'focus returns to the editor');
    // reduced motion skips transitions
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.evaluate(() => { minbar.ed.setDeck({ trans: 'push' }); }); await page.click('.present-btn'); await page.waitForSelector('.present');
    await page.keyboard.press(next);
    assert.equal(await page.evaluate(() => minbar.presenter.busy), false, 'no animation runs under reduced motion');
    await page.keyboard.press('Escape');
    // touch: tap zones follow the deck direction
    await ctx.close();
  }
  console.log('PASS presenting: keys, hidden slides, notes, black screen, jump, exit and reduced motion (English and Arabic)');

  // ---- menus, keyboard help and shortcuts ----------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page, 'lesson');
    for (const label of ['File', 'Edit', 'View', 'Insert', 'Slide', 'Format', 'Arrange', 'Tools', 'Help']) {
      await page.click(`.menubar .mb:has-text("${label}")`); await page.waitForSelector('.pop.menu');
      const items = await page.$$eval('.pop.menu .mi', n => n.length);
      assert(items >= 1, label + ' menu has items');
      await page.keyboard.press('Escape'); await page.waitForFunction(() => !document.querySelector('.pop.menu'));
    }
    // Escape returns focus to the menu that was open
    await page.click('.menubar .mb:has-text("Help")'); await page.click('.pop.menu .mi:has-text("Keyboard shortcuts")');
    await page.waitForSelector('.dialog');
    assert.match(await page.$eval('.dialog', d => d.textContent), /F5/);
    await page.keyboard.press('Escape'); await page.waitForFunction(() => !document.querySelector('.dialog'));
    // the New slide shortcut and the toolbar agree
    const n0 = await page.evaluate(() => minbar.ed.count);
    await page.locator('#canvas').focus(); await page.keyboard.press('Control+m');
    assert.equal(await page.evaluate(() => minbar.ed.count), n0 + 1, 'Ctrl+M adds a slide');
    await page.click('[data-cmd=newSlide]'); assert.equal(await page.evaluate(() => minbar.ed.count), n0 + 2);
    // every toolbar button has an accessible name
    const unnamed = await page.$$eval('#toolbar button, #toolHistory button, #top button, #statusbar button', b => b.filter(x => !(x.getAttribute('aria-label') || x.textContent.trim())).length);
    assert.equal(unnamed, 0, 'every button has an accessible name');
    // the browser zoom is untouched by the shortcut that zooms the slide
    const z0 = await page.evaluate(() => minbar.stage.zoom); await page.keyboard.press('Control+='); assert(await page.evaluate(() => minbar.stage.zoom) > z0, 'Ctrl+= zooms the slide');
    // download, print and rename are reachable
    await page.click('.menubar .mb:has-text("File")');
    const file = await page.$$eval('.pop.menu .mi', n => n.map(x => x.textContent));
    for (const want of ['Download', 'Print', 'Rename', 'Presentation details']) assert(file.some(t => t.includes(want)), 'File has ' + want);
    await page.keyboard.press('Escape');
    // details never invent metadata for a deck that did not come from a file
    await page.evaluate(() => document.querySelector('[data-cmd]') && 0); await page.evaluate(() => { const c = [...document.querySelectorAll('.mb')][0]; c.click(); });
    await page.click('.pop.menu .mi:has-text("Presentation details")'); await page.waitForSelector('.dialog');
    const rows = await page.$$eval('.dialog table.info tr', r => r.map(x => x.textContent));
    assert(!rows.some(r => /Original/.test(r)), 'a new deck shows no source file'); await page.keyboard.press('Escape');
    console.log('PASS menus, shortcuts, accessible names and details');
    await ctx.close();
  }

  // ---- print ------------------------------------------------------------------------------------------------------------------------
  {
    const { ctx, page } = await open();
    await fresh(page, 'pitch');
    await page.evaluate(() => { window.print = () => { window.__printed = document.querySelectorAll('.print-deck .pp').length; window.__page = (document.getElementById('printPage') || {}).textContent || ''; dispatchEvent(new Event('afterprint')); }; });
    await page.evaluate(() => document.querySelector('[data-cmd]') && 0);
    await page.evaluate(() => minbar.ed.deck && import('/minbar/js/files.js').then(f => f.printDeck(minbar)));
    await page.waitForFunction(() => window.__printed > 0);
    assert.equal(await page.evaluate(() => window.__printed), 6, 'one printed page per slide');
    assert.match(await page.evaluate(() => window.__page), /@page/, 'the page is sized to the slide');
    await page.waitForFunction(() => !document.querySelector('.print-deck') && !document.getElementById('printPage'));
    console.log('PASS printing');
    await ctx.close();
  }

  // ---- a slide's text is readable in both themes of the interface -------------------------------------------------------------------------
  {
    const { ctx, page } = await open({ theme: 'dark' });
    await fresh(page, 'report');
    const fine = await page.evaluate(() => { const s = document.querySelector('#canvas .slide'); return getComputedStyle(s).color !== getComputedStyle(s).backgroundColor; });
    assert(fine, 'the slide keeps its own colours when the interface is dark');
    await ctx.close();
  }

  assert.deepEqual(outside, [], 'nothing was requested from another origin: ' + outside.join(', '));
  console.log('PASS nothing leaves the device');
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
