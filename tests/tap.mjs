import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
for (const [name, vp] of [['phone 390x780', { width: 390, height: 780 }], ['phone 360x640', { width: 360, height: 640 }], ['tablet 820x1180', { width: 820, height: 1180 }]]) {
  const ctx = await browser.newContext({ viewport: vp, hasTouch: true, isMobile: true, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  await page.goto(`http://localhost:${port}/pdf/index.html`);
  await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
  await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1200);
  const small = [];
  for (const tool of ['select', 'text', 'draw', 'shape', 'link']) {
    await page.tap(`[data-tool=${tool}]`);
    const r = await page.evaluate(() => [...document.querySelectorAll('button, select, input:not([type=file]):not([hidden]), [role=tab]')].filter(e => e.offsetParent !== null || e.getClientRects().length).map(e => { const b = e.getBoundingClientRect(); return { id: e.id || e.getAttribute('aria-label') || e.textContent.trim().slice(0, 18), w: Math.round(b.width), h: Math.round(b.height), vis: b.width > 0 && b.height > 0 }; }).filter(x => x.vis && (x.w < 44 || x.h < 44)));
    r.forEach(x => small.push(`${tool}: ${x.id} ${x.w}x${x.h}`));
  }
  // states with a selection: a picture (background removal), several texts, text with the font picker
  const audit = label => page.evaluate(() => [...document.querySelectorAll('#contextbar button, #contextbar select, #contextbar input:not([hidden])')].filter(e => e.getClientRects().length).map(e => { const b = e.getBoundingClientRect(); return { id: e.id || e.getAttribute('aria-label') || e.textContent.trim().slice(0, 18), w: Math.round(b.width), h: Math.round(b.height) }; }).filter(x => x.w < 44 || x.h < 44)).then(r => r.forEach(x => small.push(`${label}: ${x.id} ${x.w}x${x.h}`)));
  await page.setInputFiles('#imageInput', '/tmp/claude-1000/s/816967906895/scratchpad/bgtest.png'); await page.waitForTimeout(500);
  await audit('picture selected');
  await page.tap('#contextbar button:has-text("Remove background")'); await page.waitForTimeout(900);
  await audit('picture after removal');
  await page.evaluate(() => { const q = window.__qalam; const pid = q.state.pages[0].id; const a = q.makeText({ x: 60, y: 60, text: 'a' }), b = q.makeText({ x: 60, y: 120, text: 'b' }); (q.state.objects[pid] = q.state.objects[pid] || []).push(a, b); q.commit({ all: true }); setTimeout(() => { q.viewer.multi = [{ pageId: pid, id: a.id }, { pageId: pid, id: b.id }]; q.viewer.sel = q.viewer.multi[1]; q.select(q.viewer.multi[0]); }, 50); });
  await page.waitForTimeout(300);
  await page.tap('#pagesToggle'); await page.waitForTimeout(300);
  const th = await page.evaluate(() => [...document.querySelectorAll('.thumbs button')].map(e => { const b = e.getBoundingClientRect(); return { id: e.getAttribute('aria-label') || e.textContent.trim(), w: Math.round(b.width), h: Math.round(b.height) }; }).filter(x => x.w < 44 || x.h < 44));
  th.forEach(x => small.push(`thumbs: ${x.id} ${x.w}x${x.h}`));
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  const u = [...new Set(small)].filter(x => !/: (#[0-9A-Fa-f]{6}|No fill|Pick a color) 32x32/.test(x)); console.log(name, "overflow px:", overflow, "| controls under 44px:", u.length ? u.length + " e.g. " + u.slice(0, 6).join("; ") : "none");
  await page.tap('#thumbsClose').catch(() => {}); await page.waitForTimeout(250);
  await page.tap('[data-tool=text]'); await page.waitForTimeout(500);
  const hit = await page.evaluate(() => { const sw = document.querySelector('#contextbar .swatch'); sw.scrollIntoView({ inline: 'center', block: 'nearest' }); const b = sw.getBoundingClientRect(); const pts = [[b.left - 5, b.top + b.height / 2], [b.right + 5, b.top + b.height / 2], [b.left + b.width / 2, b.top - 5], [b.left + b.width / 2, b.bottom + 5]]; return pts.map(([x, y]) => { const e = document.elementFromPoint(x, y); return !!(e && e.closest('.swatch')); }); });
  console.log('   swatch hit area reaches 42px+ on all four sides:', hit.every(Boolean));
  await ctx.close();
}
await browser.close(); server.close();
