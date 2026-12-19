// Warraq home page: language and theme, the tool shelf, and a live spreadsheet that runs Daftar's real engine.
import { Doc } from '../sheets/js/engine/doc.js';
import '../sheets/js/engine/doc-ops.js';
import { toJSON } from '../sheets/js/engine/serialize.js';
import { toolMark, warraqMark, icon } from '../sheets/js/icons.js';
import { saveDoc, newId } from '../sheets/js/store.js';
import { getLang, setLang, getTheme, setTheme, onChange, t, isAr } from '../sheets/js/i18n.js';

const $ = s => document.querySelector(s);
const STR = {
  skip: ['Skip to the tools', 'انتقل إلى الأدوات'], navTools: ['Tools', 'الأدوات'], navWhy: ['Why Warraq', 'لماذا وَرَّاق'], navPrivacy: ['Privacy', 'الخصوصية'], navCta: ['Open Daftar', 'افتح دفتر'],
  kicker: ['Editors for PDF, spreadsheets, documents and slides', 'محررات لملفات PDF والجداول والمستندات والعروض'],
  h1: ['Office tools that read Arabic properly.', 'أدوات مكتبية تفهم العربية كما ينبغي.'],
  lede: ['Warraq is a set of editors built for Arabic and English together. Right-to-left, Hijri dates and mixed-language text work from the first keystroke, and your files never leave your device.', 'وَرَّاق مجموعة محررات صُمّمت للعربية والإنجليزية معاً. الكتابة من اليمين إلى اليسار والتاريخ الهجري والنص المختلط تعمل منذ أول حرف، ولا تغادر ملفاتك جهازك.'],
  ctaSheets: ['Open a spreadsheet', 'افتح جدولاً'], ctaPdf: ['Edit a PDF', 'حرّر ملف PDF'],
  note: ['No account. No upload. Works offline once installed.', 'بلا حساب. بلا رفع. يعمل دون اتصال بعد التثبيت.'],
  liveTitle: ['Try Daftar right here', 'جرّب دفتر هنا مباشرة'], liveOpen: ['Open in Daftar', 'افتحه في دفتر'],
  toolsH: ['Four tools, one workshop', 'أربع أدوات في ورشة واحدة'], toolsP: ['Each tool has its own name and its own colour. They share the same fonts, shortcuts and settings.', 'لكل أداة اسمها ولونها، وتشترك في الخطوط والاختصارات والإعدادات.'],
  whyH: ['Made for the way people here actually work', 'صُنعت لطريقة عمل الناس هنا فعلاً'],
  why1h: ['Arabic is the starting point', 'العربية هي نقطة البداية'], why1p: ['Sheets can run right-to-left. Text shapes and aligns by itself, Arabic-Indic digits and Hijri dates (Umm al-Qura) are formats, and amounts can be written out in words for cheques and invoices.', 'يمكن للأوراق أن تعمل من اليمين إلى اليسار. يتشكّل النص ويتحاذى تلقائياً، والأرقام العربية والتاريخ الهجري (أم القرى) تنسيقات جاهزة، ويمكن كتابة المبالغ بالحروف للشيكات والفواتير.'],
  why2h: ['Familiar from the first minute', 'مألوفة من الدقيقة الأولى'], why2p: ['Daftar opens and saves .xlsx files, understands more than two hundred of the formulas you know, and keeps the shortcuts from Excel and Google Sheets.', 'يفتح دفتر ملفات ‎.xlsx ويحفظها، ويفهم أكثر من مئتي دالة تعرفها، ويحتفظ باختصارات Excel وجداول Google.'],
  why3h: ['Yours, on your device', 'ملكك على جهازك'], why3p: ['Files open and save inside the browser. Nothing is uploaded, nothing needs an account, and everything keeps working when you are offline.', 'تُفتح الملفات وتُحفظ داخل المتصفح. لا شيء يُرفع، ولا حاجة إلى حساب، ويستمر كل شيء بالعمل دون اتصال.'],
  privH: ['Your files stay where they are', 'ملفاتك تبقى حيث هي'], privP: ['Warraq runs entirely in your browser. A spreadsheet you open is read on your device, saved on your device, and downloaded to your device. We never see it.', 'يعمل وَرَّاق بالكامل داخل متصفحك. الجدول الذي تفتحه يُقرأ على جهازك ويُحفظ على جهازك ويُنزَّل إلى جهازك. لا نراه أبداً.'],
  footNote: ['Built for Arabic and English.', 'صُنع للعربية والإنجليزية.'],
};
const TOOLS = [
  { id: 'qalam', ar: 'قلم', en: 'Qalam', role: ['PDF editor', 'محرر PDF'], desc: ['Edit text in place, fill forms, sign, annotate and merge pages, with Arabic shaped correctly in the saved file.', 'حرّر النص في مكانه، واملأ النماذج، ووقّع، وعلّق، وادمج الصفحات، مع تشكيل صحيح للعربية في الملف المحفوظ.'], fmt: ['.pdf', '.docx', '.pptx'], href: 'pdf/', color: '#BF3B24', dark: '#F07456' },
  { id: 'daftar', ar: 'دفتر', en: 'Daftar', role: ['Spreadsheets', 'جداول البيانات'], desc: ['Formulas, charts, filters and Excel files. Right-to-left sheets, Hijri dates and amounts written in words.', 'الصيغ والرسوم والتصفية وملفات Excel. أوراق من اليمين إلى اليسار، وتاريخ هجري، ومبالغ مكتوبة بالحروف.'], fmt: ['.xlsx', '.csv'], href: 'sheets/', color: '#1B7A53', dark: '#4CC38A' },
  { id: 'midad', ar: 'مداد', en: 'Midad', role: ['Documents', 'المستندات'], desc: ['A word processor with real Arabic typography. Coming next.', 'معالج نصوص بطباعة عربية حقيقية. قادم قريباً.'], fmt: ['.docx'], href: null, color: '#2D5FA8', dark: '#7FAEF0' },
  { id: 'minbar', ar: 'منبر', en: 'Minbar', role: ['Presentations', 'العروض'], desc: ['Slides that flip right-to-left without a fight. After that.', 'شرائح تنقلب من اليمين إلى اليسار بلا عناء. بعد ذلك.'], fmt: ['.pptx'], href: null, color: '#B8620A', dark: '#F0A24A' },
];

function applyStrings() {
  const i = isAr() ? 1 : 0;
  document.querySelectorAll('[data-i]').forEach(e => { const s = STR[e.dataset.i]; if (s) e.textContent = s[i]; });
  document.title = isAr() ? 'وَرَّاق · أدوات مكتبية تفهم العربية كما ينبغي' : 'Warraq · Office tools that read Arabic properly';
  $('#themeBtn').innerHTML = icon(getTheme() === 'dark' ? 'sun' : 'moon'); $('#themeBtn').setAttribute('aria-label', t('Light or dark', 'فاتح أو داكن'));
  const lb = $('#langBtn'); lb.textContent = isAr() ? 'EN' : 'عربي'; lb.lang = isAr() ? 'en' : 'ar';
  document.querySelectorAll('[data-ic]').forEach(e => { e.innerHTML = icon(e.dataset.ic, '', 24); });
  renderTools(); renderFormats(); buildLive();
}
function renderTools() {
  const i = isAr() ? 1 : 0, dark = getTheme() === 'dark'; const row = $('#toolRow'); row.replaceChildren();
  for (const tl of TOOLS) {
    const el = document.createElement(tl.href ? 'a' : 'div'); el.className = 'tool' + (tl.href ? '' : ' soon'); el.style.setProperty('--c', dark ? tl.dark : tl.color); if (tl.href) el.href = tl.href; else el.setAttribute('aria-disabled', 'true');
    const li = document.createElement('li'); li.append(el);
    el.innerHTML = `<span class="tool-tab">${tl.role[i]}</span><div class="tool-top"><span class="tool-name" lang="ar">${tl.ar}</span>${toolMark(tl.id, 52)}</div><div class="tool-en">${tl.en}</div><p class="tool-desc">${tl.desc[i]}</p><div class="tool-foot"><span class="fmt">${tl.fmt.map(f => `<span>${f}</span>`).join('')}</span><span class="tool-go">${tl.href ? (i ? 'افتح' : 'Open') + icon('next', '', 18) : (i ? 'قريباً' : 'Coming soon')}</span></div>`;
    el.querySelector('.tool-mark').style.setProperty('--c', dark ? tl.dark : tl.color);
    row.append(li);
  }
}
function renderFormats() { const f = $('#formats'); f.replaceChildren(...['.pdf', '.xlsx', '.csv', '.tsv', '.docx → PDF', '.pptx → PDF'].map(x => { const li = document.createElement('li'); li.textContent = x; return li; })); }

// ---- the live sheet --------------------------------------------------------------------------------------------------------------------------
let liveDoc = null;
function buildLive() {
  const ar = isAr(); const d = new Doc(); const sh = d.wb.sheets[0]; sh.name = ar ? 'عرض' : 'Demo'; sh.rtl = ar; liveDoc = d;
  const rows = ar
    ? [['البند', 'الكمية', 'السعر', 'الإجمالي'], ['دفتر حسابات', '12', '18', '=B2*C2'], ['قلم حبر', '4', '65', '=B3*C3'], ['دواة حبر', '6', '22', '=B4*C4'], ['المجموع', '=SUM(B2:B4)', '', '=SUM(D2:D4)'], ['', '', '', ''], ['بالحروف', '=SPELLNUMBER(D5,"ar","SAR")', '', ''], ['التاريخ الهجري', '=HIJRI(TODAY(),"[$-ar]d mmmm yyyy")', '', '']]
    : [['Item', 'Qty', 'Price', 'Total'], ['Notebook', '12', '18', '=B2*C2'], ['Fountain pen', '4', '65', '=B3*C3'], ['Ink bottle', '6', '22', '=B4*C4'], ['Total', '=SUM(B2:B4)', '', '=SUM(D2:D4)'], ['', '', '', ''], ['In words', '=SPELLNUMBER(D5,"en","SAR")', '', ''], ['Hijri date', '=HIJRI(TODAY(),"d mmmm yyyy")', '', '']];
  d.run('demo', () => { rows.forEach((row, r) => row.forEach((v, c) => { if (v !== '') d.setInput(sh, r, c, v); })); d.styleRange(sh, [{ r1: 2, c1: 2, r2: 4, c2: 3 }, { r1: 1, c1: 2, r2: 1, c2: 3 }], { nf: '#,##0.00' }); });
  d.undoStack.length = 0;
  const grid = $('#liveGrid'); grid.replaceChildren(); grid.dir = ar ? 'rtl' : 'ltr';
  const colL = ['A', 'B', 'C', 'D']; grid.append(Object.assign(document.createElement('div'), { className: 'lh col' })); colL.forEach(c => grid.append(Object.assign(document.createElement('div'), { className: 'lh col', textContent: c })));
  const inputs = [];
  rows.forEach((row, r) => {
    grid.append(Object.assign(document.createElement('div'), { className: 'lh', textContent: String(r + 1) }));
    const wideRow = r >= 6;
    for (let c = 0; c < 4; c++) {
      if (wideRow && c >= 2) continue;
      const inp = document.createElement('input'); inp.type = 'text'; inp.autocomplete = 'off'; inp.spellcheck = false; inp.dataset.r = r; inp.dataset.c = c; inp.setAttribute('aria-label', colL[c] + (r + 1));
      if (r === 0) inp.classList.add('hd'); if (c >= 1 && r > 0 && !wideRow) inp.classList.add('num'); if (r === 4) inp.classList.add('tot'); if (wideRow) { inp.classList.add('words'); if (c === 1) { inp.style.gridColumn = 'span 3'; } }
      if (wideRow && c === 0) inp.classList.add('soft');
      inputs.push(inp); grid.append(inp);
    }
  });
  const show = (inp, editing) => { const r = +inp.dataset.r, c = +inp.dataset.c; inp.value = editing ? d.editText(sh, r, c) : d.display(sh, r, c, { maxLen: 40 }).text; };
  const refresh = () => inputs.forEach(i => { if (document.activeElement !== i) show(i, false); });
  inputs.forEach(inp => {
    show(inp, false);
    inp.addEventListener('focus', () => { show(inp, true); inp.select(); $('#liveName').textContent = 'ABCD'[+inp.dataset.c] + (+inp.dataset.r + 1); $('#liveFx').textContent = inp.value; });
    inp.addEventListener('input', () => { $('#liveFx').textContent = inp.value; });
    inp.addEventListener('blur', () => { const r = +inp.dataset.r, c = +inp.dataset.c; const res = d.setInput(sh, r, c, inp.value); if (res.ok === false) { inp.value = d.editText(sh, r, c); } refresh(); show(inp, false); $('#liveFx').textContent = ''; });
    inp.addEventListener('keydown', e => {
      const r = +inp.dataset.r, c = +inp.dataset.c; let to = null;
      if (e.key === 'Enter') to = [r + (e.shiftKey ? -1 : 1), c]; else if (e.key === 'ArrowDown') to = [r + 1, c]; else if (e.key === 'ArrowUp') to = [r - 1, c]; else if (e.key === 'Escape') { show(inp, true); inp.blur(); return; }
      else if (e.key === 'Tab') return;
      if (to) { e.preventDefault(); const nx = inputs.find(i => +i.dataset.r === to[0] && +i.dataset.c === to[1]) || inputs.find(i => +i.dataset.r === to[0]); if (nx) nx.focus(); else inp.blur(); }
    });
  });
  $('#liveFoot').textContent = ar ? 'غيّر رقماً أو صيغة وسيتبعه المجموع. هذا هو المحرك نفسه الذي يعمل في دفتر.' : 'Change a number or a formula and the totals follow. This is the same engine that runs inside Daftar.';
  $('#liveOpen').onclick = async () => { const rec = { id: newId(), name: ar ? 'مثال من الصفحة الرئيسية' : 'Example from the home page', created: Date.now(), updated: Date.now(), sheets: 1, cells: 20, data: toJSON(d) }; await saveDoc(rec); location.href = 'sheets/#/doc/' + rec.id; };
}

// ---- boot --------------------------------------------------------------------------------------------------------------------------------------------
$('#navMark').innerHTML = warraqMark(30); $('#footMark').innerHTML = warraqMark(22);
$('#themeBtn').addEventListener('click', () => setTheme(getTheme() === 'dark' ? 'light' : 'dark'));
$('#langBtn').addEventListener('click', () => setLang(getLang() === 'ar' ? 'en' : 'ar'));
onChange(() => applyStrings());
applyStrings();

// An installed Warraq opens files handed over by the system: send each to the tool that edits it.
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => {
  if (!p.files || !p.files.length) return; const f = await p.files[0].getFile(); const ext = (f.name.split('.').pop() || '').toLowerCase();
  const db = await new Promise((res, rej) => { const r = indexedDB.open('warraq-daftar', 2); r.onupgradeneeded = () => { const d = r.result; if (!d.objectStoreNames.contains('docs')) d.createObjectStore('docs', { keyPath: 'id' }); if (!d.objectStoreNames.contains('handoff')) d.createObjectStore('handoff'); }; r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
  await new Promise(res => { const tx = db.transaction('handoff', 'readwrite'); tx.objectStore('handoff').put({ name: f.name, blob: f }, 'file'); tx.oncomplete = res; });
  location.href = ['xlsx', 'xlsm', 'csv', 'tsv'].includes(ext) ? 'sheets/?handoff=1' : 'pdf/';
});

if ('serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => {})); }
