// Arabic text read back from Chrome-made PDFs: joined letter pairs, vowel signs, numbers, and a clean
// edit round trip (the edited line keeps its letters and wraps without overlapping).
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const gen = await browser.newPage();
for (const [html, out] of [['lig.html', 'arabic1-lig.pdf'], ['ar-corpus.html', 'arabic1-corpus.pdf']]) {
  await gen.goto(`http://localhost:${port}/tests/${html}`); await gen.waitForTimeout(700);
  await gen.pdf({ path: SP + out, preferCSSPageSize: true, printBackground: true });
}
await gen.close();
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [], log = [];
page.on('console', m => { if (m.type() === 'error') errs.push(m.text()); }); page.on('pageerror', e => errs.push(e.message));
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${c ? '' : x}`);
await page.goto(`http://localhost:${port}/pdf/index.html`);
const blocks = async file => {
  await page.setInputFiles('#fileInput', SP + file); await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1500);
  return page.evaluate(async () => { const q = window.__qalam; const out = []; for (const p of q.state.pages) { const pv = q.viewer.pageViews.get(p.id); let n = 0; while (!pv.blocks && n++ < 60) await new Promise(r => setTimeout(r, 100)); out.push(...(pv.blocks || []).map(b => ({ text: b.text, corrupt: !!b.corrupt }))); } return out; });
};
let b = await blocks('arabic1-lig.pdf');
ok('joined pairs keep their order (حبر نبر كبر)', b[0].text.startsWith('حبر نبر كبر شبر'), b[0].text);
ok('ligature ending (على)', b[1].text.includes('على'), b[1].text);
ok('font without joined pairs unchanged', b[2].text === b[0].text, b[2].text);
b = await blocks('arabic1-corpus.pdf');
const all = b.map(x => x.text).join('\n');
ok('vowel signs kept (يُعدّ ... ملخصاً)', all.includes('يُعدّ') && all.includes('ملخصاً') && all.includes('نمواً'), all.slice(0, 120));
ok('tanween on short words (ثانٍ، قليلاً)', all.includes('ثانٍ') && all.includes('قليلاً'));
ok('Arabic-Indic numbers keep digit order (١٢٠, ٣٫٥٠)', all.includes('١٢٠') && all.includes('٣٫٥٠') && !all.includes('٠٢١'));
ok('Latin and digits inside Arabic kept', all.includes('INV-2026-0042') && all.includes('4,800.00'));
ok('reconstructs Naskh letters and marks from dots and bases', all.includes('ذهب الطالبُ إلى المدرسةِ صباحاً وقرأ كتاباً'));
ok('reconstructs Kufi dots', all.includes('بسم الله الرحمن الرحيم'));
ok('reconstructs Lateef combined vowels', all.includes('اللُّغَةُ العَرَبِيَّةُ مِنْ أَجْمَلِ اللُّغَاتِ وَأَغْنَاهَا'));
ok('clean text is not flagged', b.filter(x => /^الشركة العربية|^سياسة الخصوصية/.test(x.text)).every(x => !x.corrupt));
// edit round trip on the 3-line justified paragraph
await page.selectOption('#zoomSelect', 'fitw'); await page.waitForTimeout(700);
const pos = await page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const bk = pv.blocks.find(x => x.text.startsWith('يُعدّ')); const fr = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom; return { x: fr.left + (bk.x + bk.w / 2) * z, y: fr.top + (bk.y + 8) * z }; });
await page.mouse.dblclick(pos.x, pos.y); await page.waitForTimeout(400);
await page.keyboard.press('Control+End'); await page.keyboard.insertText(' نهاية');
await page.keyboard.press('Escape'); await page.waitForTimeout(400);
const lay = await page.evaluate(async () => {
  const q = window.__qalam; const o = Object.values(q.state.objects).flat().find(o => o.type === 'text' && o.replaces);
  const { layoutText } = await import('/js/textlayout.js'); const l = await layoutText(o, { fresh: true });
  return l.lines.map(x => +x.baseline.toFixed(1));
});
ok('wrapped lines have distinct, increasing baselines', lay.length >= 2 && lay.every((v, i) => i === 0 || v > lay[i - 1] + 5), lay.join());
const bytes = await page.evaluate(async () => Array.from((await window.__qalam.exportPdf()).bytes));
fs.writeFileSync(SP + 'arabic1-out.pdf', Buffer.from(bytes));
ok('export succeeds', bytes.length > 2000);
console.log(log.join('\n')); console.log('ERRS', errs.slice(0, 4));
await browser.close(); server.close();
