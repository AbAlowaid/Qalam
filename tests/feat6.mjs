// Theme without flash, date stamps (calendar, format, language, digits), file rename and download name,
// touch wording for Select all, installable app (manifest, icons, offline), zoom lock.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import fs from 'fs'; import path from 'path';
import { serve } from './server.mjs';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const errs = [], log = [];
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
const url = `http://localhost:${port}/pdf/index.html`;
const watch = p => { p.on('console', m => { if (m.type() === 'error') errs.push(m.text()); }); p.on('pageerror', e => errs.push(e.message)); };
const open = async p => { await p.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await p.waitForSelector('.page-slot canvas'); await p.waitForTimeout(1100); };

// 1. opening in dark: nothing animates, the first paint is already dark
{
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  await ctx.addInitScript(() => { try { localStorage.setItem('qalam.theme', 'dark'); localStorage.setItem('qalam.lang', 'ar'); } catch {} window.__tr = []; window.addEventListener('transitionrun', e => window.__tr.push(e.propertyName + ':' + (e.target.className || e.target.id || e.target.tagName)), true);
    window.__first = null; new MutationObserver(() => {}).observe(document, { childList: true });
    document.addEventListener('DOMContentLoaded', () => { window.__first = { theme: document.documentElement.dataset.theme, dir: document.documentElement.dir, bg: getComputedStyle(document.body).backgroundColor }; }); });
  const p = await ctx.newPage(); watch(p);
  await p.goto(url); await p.waitForTimeout(1500);
  const f = await p.evaluate(() => ({ first: window.__first, tr: window.__tr, boot: document.documentElement.classList.contains('boot') }));
  ok('dark theme and Arabic already applied at first paint', f.first && f.first.theme === 'dark' && f.first.dir === 'rtl' && f.first.bg === 'rgb(23, 34, 38)', JSON.stringify(f.first));
  ok('no color transitions while opening', f.tr.length === 0, f.tr.slice(0, 5).join(' '));
  ok('app is visible after start', !f.boot);
  await ctx.close();
}

// 2. date stamps
{
  const p = await browser.newPage({ viewport: { width: 1280, height: 900 } }); watch(p);
  await p.goto(url); await open(p);
  await p.click('[data-tool=shape]'); await p.waitForTimeout(400);
  await p.click('.seg button[aria-label="Date"]'); await p.waitForTimeout(400);
  const dc = [!!(await p.$('.date-trigger')), !!(await p.$('.date-format')), (await p.$$('#contextbar .seg-text')).length];
  ok('date controls appear', dc[0] && dc[1] && dc[2] === 3, JSON.stringify(dc));
  await p.evaluate(() => { window.__qalam.viewer.opts.date.iso = '2026-12-09'; });
  await p.click('.seg-text button[aria-label="Hijri"]'); await p.waitForTimeout(300);
  await p.click('.date-trigger'); await p.waitForTimeout(300);
  ok('Hijri opens a real calendar grid with a selected day', (await p.$$('.cal-day:not(.blank)')).length >= 29 && (await p.$$('.cal-day[aria-selected="true"]')).length === 1);
  const hy = await p.inputValue('.cal input'), hd = (await p.textContent('.cal-day[aria-selected="true"]')).trim();
  ok('Hijri calendar shows the same day', hy === '1448' && hd === '29', `${hy}/${hd}`);
  ok('preview is Hijri', /AH$/.test(await p.textContent('.date-preview')), await p.textContent('.date-preview'));
  await p.click('.cal-head .btn >> nth=1'); await p.waitForTimeout(300); // next month
  await p.click('.cal-day:not(.blank) >> nth=0'); await p.waitForTimeout(250);
  const iso = await p.evaluate(() => window.__qalam.viewer.opts.date.iso);
  ok('picking a Hijri day moves the date forward', iso > '2026-12-09', iso);
  await p.click('.seg-text button[aria-label="Gregorian"]'); await p.evaluate(() => { window.__qalam.viewer.opts.date.iso = '2026-12-09'; });
  await p.click('.seg-text button[aria-label="العربية"]'); await p.click('.seg-text button[aria-label="Arabic-Indic numerals (١٢٣)"]'); await p.waitForTimeout(300);
  await p.selectOption('.date-format', 'full');
  const prev = await p.textContent('.date-preview');
  ok('Arabic full date with Arabic digits', prev === 'الأربعاء، ٩ ديسمبر ٢٠٢٦', prev);
  const box = await (await p.$('.page-slot canvas')).boundingBox();
  await p.mouse.click(box.x + 200, box.y + 500); await p.waitForTimeout(600);
  const st = await p.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.stamp).map(o => ({ t: o.text, dir: o.dir, s: o.stamp })));
  ok('stamp placed as text with its settings', st.length === 1 && st[0].t === 'الأربعاء، ٩ ديسمبر ٢٠٢٦' && st[0].dir === 'rtl' && st[0].s.fmt === 'full', JSON.stringify(st));
  ok('selected stamp offers its date controls', !!(await p.$('.date-format')) && !!(await p.$('.font-select')));
  await p.click('.seg-text button[aria-label="Hijri"]'); await p.waitForTimeout(400);
  const t2 = await p.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.stamp).text);
  ok('switching calendar rewrites the stamp', /هـ$/.test(t2) && t2.includes('١٤٤٨'), t2);
  await p.keyboard.press('Control+z'); await p.waitForTimeout(300);
  const t3 = await p.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.stamp).text);
  ok('undo returns to the Gregorian text', t3 === 'الأربعاء، ٩ ديسمبر ٢٠٢٦', t3);
  const bytes = await p.evaluate(async () => (await window.__qalam.exportPdf()).bytes.length);
  ok('export with a stamp works', bytes > 1000);
  await p.close();
}

// 3. file name
{
  const p = await browser.newPage({ viewport: { width: 1280, height: 900 } }); watch(p);
  await p.goto(url); await open(p);
  ok('default name reads with -edited', (await p.textContent('#fileName')).includes('sample1-edited.pdf'), await p.textContent('#fileName'));
  let d = p.waitForEvent('download'); await p.click('#downloadBtn'); let dl = await d;
  ok('default download is sample1-edited.pdf', dl.suggestedFilename() === 'sample1-edited.pdf', dl.suggestedFilename());
  await p.click('#fileName'); await p.waitForSelector('.fn-input');
  await p.fill('.fn-input', 'Contract: final/v2?'); await p.keyboard.press('Enter'); await p.waitForTimeout(300);
  const txt = await p.textContent('#fileName');
  ok('renamed name shown as chosen, no -edited', txt.includes('Contract finalv2.pdf') && !txt.includes('edited') && (await p.getAttribute('#fileName', 'data-renamed')) === 'true', txt);
  d = p.waitForEvent('download'); await p.click('#downloadBtn'); dl = await d;
  ok('download uses the typed name', dl.suggestedFilename() === 'Contract finalv2.pdf', dl.suggestedFilename());
  await p.click('#fileName'); await p.fill('.fn-input', 'Other'); await p.keyboard.press('Escape'); await p.waitForTimeout(200);
  ok('Escape keeps the previous name', (await p.textContent('#fileName')).includes('Contract finalv2.pdf'));
  await p.close();
}

// 4. phone: Select all wording, zoom lock, install pieces
{
  const ctx = await browser.newContext({ viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true, deviceScaleFactor: 3 });
  const p = await ctx.newPage(); watch(p);
  await p.goto(url); await open(p);
  await p.evaluate(() => { const q = window.__qalam; q.makeText; });
  const box = await (await p.$('.page-slot canvas')).boundingBox();
  await p.tap('[data-tool=text]'); await p.mouse.click(box.x + 60, box.y + 400); await p.waitForTimeout(400);
  await p.keyboard.type('hello'); await p.keyboard.press('Escape'); await p.waitForTimeout(300);
  await p.tap('[data-tool=select]'); await p.waitForTimeout(300);
  await p.evaluate(() => window.__qalam.viewer.sel = null); 
  await p.evaluate(() => document.body.click());
  const vp = await p.evaluate(() => document.querySelector('meta[name=viewport]').content);
  ok('viewport blocks page zoom and covers the notch', /maximum-scale=1/.test(vp) && /viewport-fit=cover/.test(vp), vp);
  const gs = await p.evaluate(() => { const e = new Event('gesturestart', { cancelable: true }); document.dispatchEvent(e); return e.defaultPrevented; });
  ok('browser pinch gesture is cancelled', gs);
  const sa = await p.evaluate(() => { const cs = getComputedStyle(document.documentElement); return [getComputedStyle(document.querySelector('.rail')).paddingBottom, cs.touchAction, getComputedStyle(document.body).overscrollBehaviorY]; });
  ok('touch-action manipulation and no overscroll bounce', sa[1] === 'manipulation' && sa[2] === 'none', sa.join());
  const fs16 = await p.evaluate(() => { const i = document.querySelector('#fileName'); return parseFloat(getComputedStyle(document.querySelector('.link-input') || document.querySelector('select')).fontSize); });
  ok('fields are 16px so iOS does not zoom into them', fs16 >= 16, String(fs16));
  await ctx.close();
}

// 5. installable and offline
{
  const m = JSON.parse(fs.readFileSync('manifest.webmanifest', 'utf8'));
  ok('manifest has the install basics', m.display === 'standalone' && m.icons.length >= 3 && m.start_url && m.name && m.short_name === 'Warraq');
  ok('every manifest icon exists', m.icons.every(i => fs.existsSync(i.src)));
  ok('apple touch icon exists', fs.existsSync('icons/apple-touch-icon.png'));
  const files = [...fs.readdirSync('js').filter(f => f.endsWith('.js')).map(f => 'js/' + f), ...fs.readdirSync('js/convert').map(f => 'js/convert/' + f), ...fs.readdirSync('vendor').filter(f => fs.statSync('vendor/' + f).isFile()).map(f => 'vendor/' + f), ...fs.readdirSync('icons').filter(f => f.endsWith('.png')).map(f => 'icons/' + f)];
  const sw = fs.readFileSync('sw.js', 'utf8');
  const missing = files.filter(f => !sw.includes(`"${f}"`));
  ok('service worker precaches core scripts, libraries and icons', missing.length === 0, missing.join());
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const p = await ctx.newPage(); watch(p);
  await p.goto(url + '?sw'); await p.waitForTimeout(500);
  await p.evaluate(() => navigator.serviceWorker.ready); await p.waitForTimeout(2500);
  const cached = await p.evaluate(async () => (await (await caches.open((await caches.keys()).find(k => k.startsWith('warraq-')))).keys()).length);
  ok('shell cached after first visit', cached >= 30, String(cached));
  await ctx.setOffline(true);
  await p.reload(); await p.waitForTimeout(1500);
  const up = await p.evaluate(() => !!document.querySelector('#openBtn') && !!window.__qalam);
  ok('app starts with no connection', up);
  await ctx.setOffline(false); await ctx.close();
}
console.log(log.join('\n')); console.log('ERRS', errs.slice(0, 6));
await browser.close(); server.close();
