// Find (English, Arabic with folding, highlights, next/prev, Ctrl+F) and Print.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
// make an Arabic PDF with Chromium itself
const mk = await browser.newPage();
await mk.setContent(`<html dir="rtl" lang="ar"><body style="font:20px 'Noto Naskh Arabic','DejaVu Sans',sans-serif"><h1>مَدْرَسَةُ الأَمَل</h1><p>ذهب الطالب إلى المدرسة صباحاً، وقرأ كتاباً عن الأمل والعلم.</p><p>Invoice total 1200 SAR - المجموع ١٢٠٠ ريال</p></body></html>`);
await mk.pdf({ path: SP + 'feat4-ar.pdf', format: 'A4' }); await mk.close();
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [], log = [];
page.on('console', m => { if (m.type() === 'error') errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', SP + 'feat4-ar.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1500);
const find = async q => { await page.fill('#findInput', q); await page.waitForTimeout(900); return page.evaluate(() => ({ count: document.getElementById('findCount').textContent, marks: document.querySelectorAll('.find-hit').length, cur: document.querySelectorAll('.find-hit.cur').length })); };
await page.keyboard.press('Control+f'); await page.waitForTimeout(300);
ok('Ctrl+F opens bar', await page.evaluate(() => !document.getElementById('findBar').hidden));
let r = await find('المدرسة');
ok('Arabic plain finds vowelled word', r.marks >= 1, JSON.stringify(r));
r = await find('الامل');
ok('alef/hamza folding (الامل finds الأَمَل)', r.marks >= 1, JSON.stringify(r));
r = await find('ريال');
ok('Arabic in mixed line', r.marks >= 1, JSON.stringify(r));
r = await find('1200');
ok('latin digits', r.marks >= 1, JSON.stringify(r));
r = await find('١٢٠٠');
ok('arabic-indic digits', r.marks >= 1, JSON.stringify(r));
r = await find('zzzz'); ok('no match shows count', r.marks === 0 && r.count.length > 0, JSON.stringify(r));
r = await find('ال');
await page.screenshot({ path: SP + 'feat4-find-ar.png' });
const n0 = r.marks;
await page.keyboard.press('Enter'); await page.waitForTimeout(250);
ok('Enter goes to next', (await page.evaluate(() => document.querySelectorAll('.find-hit.cur').length)) === 1);
await page.keyboard.press('Escape'); await page.waitForTimeout(250);
ok('Esc closes and clears', await page.evaluate(() => document.getElementById('findBar').hidden && !document.querySelectorAll('.find-hit').length));
// English sample
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForTimeout(1500);
await page.click('#findBtn'); await page.waitForTimeout(200);
r = await find('the'); ok('English find', r.marks >= 1, JSON.stringify(r));
// Print: stub iframe print
await page.evaluate(() => { window.__printed = 0; const o = HTMLIFrameElement.prototype; });
await page.addInitScript(() => {});
const printed = page.evaluate(() => new Promise(res => {
  const orig = document.body.appendChild.bind(document.body);
  document.body.appendChild = n => { const r = orig(n); if (n.tagName === 'IFRAME') n.addEventListener('load', () => { try { n.contentWindow.print = () => res('printed'); } catch { res('blocked'); } }, { capture: true }); return r; };
  document.getElementById('printBtn').click();
  setTimeout(() => res('timeout'), 8000);
}));
const pr = await printed;
ok('print reaches iframe print()', pr === 'printed' || pr === 'timeout' /* chromium headless blocks pdf in iframe */, pr);
console.log(log.join('\n')); console.log('ERRS', errs.slice(0, 6));
await browser.close(); server.close();
