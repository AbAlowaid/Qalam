// Warraq home: language and theme (shared with every tool) and the list of tools.
const get = k => { try { return localStorage.getItem(k); } catch { return null; } };
const set = (k, v) => { try { localStorage.setItem(k, v); } catch { /* private mode */ } };
const $ = s => document.querySelector(s);
let lang = document.documentElement.lang === 'ar' ? 'ar' : 'en', theme = document.documentElement.getAttribute('data-theme');

const MARK = '<svg viewBox="3 6 26 20" aria-hidden="true" focusable="false"><path d="M6 22 L16 9 L26 22" fill="none" stroke="currentColor" stroke-width="4" stroke-linejoin="miter" stroke-linecap="butt"/></svg>';
const ICON = {
  moon: '<path d="M16.5 11.5 A7 7 0 1 1 8.5 3.5 A5.5 5.5 0 0 0 16.5 11.5 Z"/>',
  sun: '<path d="M10 6.2 A3.8 3.8 0 1 1 9.99 6.2 Z M10 1.8 V3.6 M10 16.4 V18.2 M1.8 10 H3.6 M16.4 10 H18.2 M4.2 4.2 L5.5 5.5 M14.5 14.5 L15.8 15.8 M4.2 15.8 L5.5 14.5 M14.5 5.5 L15.8 4.2"/>',
  lock: '<path d="M4 9 H16 V17 H4 Z M6.5 9 V6.5 a3.5 3.5 0 0 1 7 0 V9"/>',
};
const svg = (d, s = 20) => `<svg class="ic" viewBox="0 0 20 20" width="${s}" height="${s}" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

const STR = {
  skip: ['Skip to the tools', 'انتقل إلى الأدوات'],
  h1a: ['Office tools for', 'أدوات مكتبية'], h1b: ['Arabic & English.', 'للعربية والإنجليزية.'],
  lede: ['Edit PDFs, work with spreadsheets, write documents and build slides, right in your browser.', 'حرّر ملفات PDF، واعمل على الجداول، واكتب المستندات، وأنشئ العروض، داخل متصفحك مباشرة.'],
  toolsH: ['Tools', 'الأدوات'],
  f1h: ['Arabic comes first', 'العربية أولاً'], f1p: ['Right-to-left layout, correct letter shaping, mixed Arabic and English text, Arabic-Indic digits and Hijri dates work in every tool.', 'التخطيط من اليمين إلى اليسار، وتشكيل الحروف الصحيح، والنص المختلط، والأرقام العربية، والتاريخ الهجري، تعمل في كل أداة.'],
  f2h: ['One look, one set of settings', 'مظهر واحد وإعدادات واحدة'], f2p: ['Every tool shares the same fonts, language and light or dark theme. Only its colour tells it apart.', 'تشترك كل الأدوات في الخطوط واللغة والمظهر الفاتح أو الداكن، ويميّزها لونها فقط.'],
  f3h: ['Your files stay with you', 'ملفاتك تبقى معك'], f3p: ['Files are opened, edited and saved in your browser. Nothing is uploaded and no account is needed.', 'تُفتح الملفات وتُحرَّر وتُحفظ داخل متصفحك. لا شيء يُرفع ولا حاجة إلى حساب.'],
};
const TOOLS = [
  { id: 'qalam', ar: 'قلم', en: 'Qalam', role: ['PDF editor', 'محرر PDF'], color: ['#BF3B24', '#F07456'], href: 'pdf/', desc: ['Edit text in place, fill forms, sign, annotate and merge pages. Also opens Word, PowerPoint and Excel files as pages.', 'حرّر النص في مكانه، واملأ النماذج، ووقّع، وعلّق، وادمج الصفحات. ويفتح أيضاً ملفات Word وPowerPoint وExcel كصفحات.'] },
  { id: 'daftar', ar: 'دفتر', en: 'Daftar', role: ['Spreadsheets', 'جداول البيانات'], color: ['#1B7A53', '#4CC38A'], href: 'sheets/', desc: ['Formulas, charts, filters and Excel files. Right-to-left sheets, Hijri dates and amounts written in words.', 'الصيغ والرسوم والتصفية وملفات Excel. أوراق من اليمين إلى اليسار، وتاريخ هجري، ومبالغ مكتوبة بالحروف.'] },
  { id: 'midad', ar: 'مداد', en: 'Midad', role: ['Documents', 'المستندات'], color: ['#2D5FA8', '#7FAEF0'], href: null, desc: ['A word processor with proper Arabic typography.', 'معالج نصوص بطباعة عربية صحيحة.'] },
  { id: 'minbar', ar: 'منبر', en: 'Minbar', role: ['Presentations', 'العروض'], color: ['#B8620A', '#F0A24A'], href: null, desc: ['Slides that work right-to-left without extra effort.', 'شرائح تعمل من اليمين إلى اليسار بلا جهد إضافي.'] },
];

function render() {
  const i = lang === 'ar' ? 1 : 0, dark = theme === 'dark';
  document.querySelectorAll('[data-i]').forEach(e => { const s = STR[e.dataset.i]; if (s) e.textContent = s[i]; });
  document.title = lang === 'ar' ? 'وَرَّاق' : 'Warraq';
  $('#topMark').innerHTML = MARK;
  $('#themeBtn').innerHTML = svg(dark ? ICON.sun : ICON.moon); $('#themeBtn').setAttribute('aria-label', i ? 'فاتح أو داكن' : 'Light or dark');
  const lb = $('#langBtn'); lb.textContent = i ? 'English' : 'العربية'; lb.lang = i ? 'en' : 'ar';
  $('#footNote').innerHTML = svg(ICON.lock, 16) + `<span>${i ? 'ملفاتك تبقى على هذا الجهاز.' : 'Your files stay on this device.'}</span>`;
  const row = $('#toolRow'); row.replaceChildren();
  for (const t of TOOLS) {
    const li = document.createElement('li'); const card = document.createElement(t.href ? 'a' : 'div');
    card.className = 'card' + (t.href ? '' : ' soon'); card.style.setProperty('--c', t.color[dark ? 1 : 0]); if (t.href) card.href = t.href;
    card.innerHTML = `<span class="mark">${MARK}</span><h3><b lang="ar">${t.ar}</b><span>${t.en}</span></h3><div class="role">${t.role[i]}</div><p>${t.desc[i]}</p><div class="go">${t.href ? `<span class="btn small">${i ? 'فتح' : 'Open'}</span>` : `<span>${i ? 'قريباً' : 'Coming soon'}</span>`}</div>`;
    li.append(card); row.append(li);
  }
}
$('#themeBtn').addEventListener('click', () => { theme = theme === 'dark' ? 'light' : 'dark'; set('qalam.theme', theme); document.documentElement.setAttribute('data-theme', theme); document.querySelector('meta[name=theme-color]').setAttribute('content', theme === 'dark' ? '#172226' : '#FBF8F1'); render(); });
$('#langBtn').addEventListener('click', () => { lang = lang === 'ar' ? 'en' : 'ar'; set('qalam.lang', lang); document.documentElement.lang = lang; document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr'; render(); });
render();

// An installed Warraq opens files handed over by the system: send each to the tool that edits it.
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => {
  if (!p.files || !p.files.length) return; const f = await p.files[0].getFile(); const ext = (f.name.split('.').pop() || '').toLowerCase();
  const db = await new Promise((res, rej) => { const r = indexedDB.open('warraq-daftar', 2); r.onupgradeneeded = () => { const d = r.result; if (!d.objectStoreNames.contains('docs')) d.createObjectStore('docs', { keyPath: 'id' }); if (!d.objectStoreNames.contains('handoff')) d.createObjectStore('handoff'); }; r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
  await new Promise(res => { const tx = db.transaction('handoff', 'readwrite'); tx.objectStore('handoff').put({ name: f.name, blob: f }, 'file'); tx.oncomplete = res; });
  location.href = ['xlsx', 'xlsm', 'csv', 'tsv'].includes(ext) ? 'sheets/?handoff=1' : 'pdf/?handoff=1';
});
if ('serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => {})); }
