import { attachSwitcher } from './tool-switcher.js';
import { canInstall, install, isIOS, onInstallChange } from './pwa.js';
import { followPreferences, revealWhenFontsReady } from "./preferences.js";
// Warraq home: language and theme (shared with every tool) and the list of tools.
const get = k => { try { return localStorage.getItem(k); } catch { return null; } };
const set = (k, v) => { try { localStorage.setItem(k, v); } catch { /* private mode */ } };
const $ = s => document.querySelector(s);
let lang = document.documentElement.lang === 'ar' ? 'ar' : 'en', theme = document.documentElement.getAttribute('data-theme');

const MARK = '<svg viewBox="3 6 26 20" aria-hidden="true" focusable="false"><path d="M6 22 L16 9 L26 22" fill="none" stroke="currentColor" stroke-width="4" stroke-linejoin="miter" stroke-linecap="butt"/></svg>';
const ICON = {
  moon: '<path d="M16.5 11.5 A7 7 0 1 1 8.5 3.5 A5.5 5.5 0 0 0 16.5 11.5 Z"/>',
  sun: '<path d="M10 6.2 A3.8 3.8 0 1 1 9.99 6.2 Z M10 1.8 V3.6 M10 16.4 V18.2 M1.8 10 H3.6 M16.4 10 H18.2 M4.2 4.2 L5.5 5.5 M14.5 14.5 L15.8 15.8 M4.2 15.8 L5.5 14.5 M14.5 5.5 L15.8 4.2"/>',
  download: '<path d="M10 3 V12.5 M6 9 L10 13 L14 9 M3.5 16.5 H16.5"/>',
  lock: '<path d="M4 9 H16 V17 H4 Z M6.5 9 V6.5 a3.5 3.5 0 0 1 7 0 V9"/>',
};
const svg = (d, s = 20) => `<svg class="ic" viewBox="0 0 20 20" width="${s}" height="${s}" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

const STR = {
  brand: ['Warraq', 'وَرَّاق'],
  skip: ['Skip to the tools', 'انتقل إلى الأدوات'],
  h1a: ['Office tools for', 'أدوات مكتبية'], h1b: ['Arabic & English.', 'للعربية والإنجليزية.'],
  lede: ['Edit PDFs, spreadsheets and documents on your device. No account required.', 'حرّر ملفات PDF وجداول البيانات والمستندات على جهازك دون إنشاء حساب.'],
  open: ['Open a file', 'فتح ملف'], drop: ['or drop it here', 'أو أفلت الملف هنا'],
  toolsH: ['Tools', 'الأدوات'],
};
const TOOLS = [
  { id: 'qalam', ar: 'قلم', en: 'Qalam', role: ['PDF editor', 'محرر PDF'], color: ['#BF3B24', '#F07456'], href: 'pdf/', desc: ['Edit text, fill forms, sign and rearrange pages.', 'حرّر النصوص، واملأ النماذج، ووقّع ورتّب الصفحات.'] },
  { id: 'daftar', ar: 'دفتر', en: 'Daftar', role: ['Spreadsheets', 'جداول البيانات'], color: ['#1B7A53', '#4CC38A'], href: 'sheets/', desc: ['Work with Excel files, formulas, filters and charts.', 'اعمل على ملفات Excel والصيغ والفلاتر والرسوم البيانية.'] },
  { id: 'midad', ar: 'مداد', en: 'Midad', role: ['Documents', 'المستندات'], color: ['#2D5FA8', '#7FAEF0'], href: 'midad/', desc: ['A word processor with proper Arabic typography.', 'معالج نصوص بطباعة عربية صحيحة.'] },
  { id: 'minbar', ar: 'منبر', en: 'Minbar', role: ['Presentations', 'العروض'], color: ['#B8620A', '#F0A24A'], href: 'minbar/', desc: ['Slides that work right-to-left without extra effort.', 'شرائح تعمل من اليمين إلى اليسار بلا جهد إضافي.'] },
];

const INSTALL = {
  label: ['Install app', 'تثبيت التطبيق'],
  title: ['Install Warraq', 'تثبيت وَرَّاق'],
  iosTitle: ['Install Warraq on iPhone or iPad', 'تثبيت وَرَّاق على آيفون أو آيباد'],
  ios: ['In Safari, tap the Share button, then choose Add to Home Screen. Warraq opens full screen like an app and keeps working without a connection.', 'في سفاري، اضغط زر المشاركة ثم اختر «إضافة إلى الشاشة الرئيسية». يُفتح وَرَّاق بملء الشاشة كأي تطبيق، ويواصل العمل دون اتصال.'],
  other: ['Use your browser\'s menu and choose Install app, or Add to Home Screen. Warraq then opens in its own window and keeps working without a connection.', 'استخدم قائمة المتصفح واختر «تثبيت التطبيق» أو «إضافة إلى الشاشة الرئيسية». يُفتح وَرَّاق بعدها في نافذته الخاصة ويواصل العمل دون اتصال.'],
  close: ['Close', 'إغلاق'],
};
function syncInstall() {
  const i = lang === 'ar' ? 1 : 0, b = $('#installBtn');
  b.hidden = !canInstall();
  b.innerHTML = svg(ICON.download) + `<span class="label">${INSTALL.label[i]}</span>`;
  b.setAttribute('aria-label', INSTALL.label[i]); b.title = INSTALL.label[i];
}
function showInstallHelp() {
  const i = lang === 'ar' ? 1 : 0, ios = isIOS();
  const d = document.createElement('dialog'); d.className = 'note-dialog'; d.setAttribute('aria-labelledby', 'noteTitle');
  d.innerHTML = `<h2 id="noteTitle"></h2><p></p><button class="btn primary" type="button" autofocus></button>`;
  d.querySelector('h2').textContent = (ios ? INSTALL.iosTitle : INSTALL.title)[i];
  d.querySelector('p').textContent = (ios ? INSTALL.ios : INSTALL.other)[i];
  const ok = d.querySelector('button'); ok.textContent = INSTALL.close[i]; ok.addEventListener('click', () => d.close());
  d.addEventListener('close', () => d.remove());
  document.body.append(d); d.showModal();
}
$('#installBtn').addEventListener('click', async () => { if (await install() === 'manual') showInstallHelp(); });
onInstallChange(syncInstall);

function render() {
  const i = lang === 'ar' ? 1 : 0, dark = theme === 'dark';
  document.querySelectorAll('[data-i]').forEach(e => { const s = STR[e.dataset.i]; if (s) e.textContent = s[i]; });
  document.title = lang === 'ar' ? 'وَرَّاق' : 'Warraq';
  $('.brandline').setAttribute('aria-label', STR.brand[i]);
  $('#topMark').innerHTML = MARK;
  $('#themeBtn').innerHTML = svg(dark ? ICON.sun : ICON.moon); $('#themeBtn').setAttribute('aria-label', i ? 'فاتح أو داكن' : 'Light or dark');
  syncInstall();
  const lb = $('#langBtn'); lb.textContent = i ? 'English' : 'العربية'; lb.lang = i ? 'en' : 'ar';
  $('#footNote').innerHTML = svg(ICON.lock, 16) + `<span>${i ? 'ملفاتك تبقى على هذا الجهاز.' : 'Your files stay on this device.'}</span>`;
  const row = $('#toolRow'); row.replaceChildren();
  for (const t of TOOLS) {
    const li = document.createElement('li'); const card = document.createElement(t.href ? 'a' : 'div');
    card.className = 'card' + (t.href ? '' : ' soon'); card.style.setProperty('--c', t.color[dark ? 1 : 0]); if (t.href) card.href = t.href;
    const title = `<h3><b>${i ? t.ar : t.en}</b><span lang="${i ? 'en' : 'ar'}">${i ? t.en : t.ar}</span></h3>`;
    const art = t.id === 'qalam'
      ? '<strong>AlUla</strong><img width="320" height="149" decoding="async" src="assets/alula-card.webp" alt=""><span>بين جبال الحجر الرملي</span>'
      : t.id === 'minbar'
        ? '<strong lang="ar" dir="rtl">منبر</strong><em class="mbr-rule"></em><div class="mbr-rows"><i></i><i></i><i></i></div><div class="mbr-dots"><i class="on"></i><i></i><i></i></div>'
      : t.id === 'midad'
        ? '<strong lang="ar" dir="rtl">مداد</strong><em class="orn"></em><div class="lines"><i></i><i class="mk"></i><i></i><i></i><i class="cur"></i></div><div class="sig"><i></i><i></i></div><span lang="ar" dir="rtl">حبرٌ على ورق</span>'
        : '<strong>∑</strong><div class="bars"><i></i><i></i><i></i><i></i><i></i></div><span>=SUM(B2:B6)</span>';
    card.innerHTML = t.href
      ? `<div class="description">${title}<div class="role">${t.role[i]}</div><p>${t.desc[i]}</p><span class="go">${i ? 'فتح' : 'Open'} ${svg('<path d="M3 10h14m-6-6 6 6-6 6"/>',17)}</span></div><div class="mini ${t.id}" dir="ltr" aria-hidden="true">${art}</div>`
      : `${title}<span>${t.role[i]}</span><small>${i ? 'قريباً' : 'Coming soon'}</small>`;
    li.append(card); row.append(li);
  }
}
$('#themeBtn').addEventListener('click', () => { theme = theme === 'dark' ? 'light' : 'dark'; set('qalam.theme', theme); document.documentElement.setAttribute('data-theme', theme); document.querySelector('meta[name=theme-color]').setAttribute('content', theme === 'dark' ? '#172226' : '#FBF8F1'); render(); });
$('#langBtn').addEventListener('click', () => { lang = lang === 'ar' ? 'en' : 'ar'; set('qalam.lang', lang); document.documentElement.lang = lang; document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr'; render(); });
attachSwitcher($('.brandline'), 'home');
render();
revealWhenFontsReady();
followPreferences(() => $("#langBtn").click(), () => $("#themeBtn").click());

// The picker, drag & drop and OS file associations use the same local handoff.
import { handoff } from '../sheets/js/store.js';
async function openFile(file) {
  if (!file || $('#openFile').disabled) return;
  const sheet = /\.(xlsx|xlsm|ods|csv|tsv|daftar\.json)$/i.test(file.name);
  const doc = /\.(docx|txt)$/i.test(file.name);
  const deck = /\.(pptx|ppsx|potx)$/i.test(file.name);
  if (!sheet && !doc && !deck && !/\.(pdf|png|jpe?g|webp)$/i.test(file.name)) {
    $('#openError').textContent = lang === 'ar' ? 'صيغة الملف غير مدعومة.' : 'Unsupported file type.';
    return;
  }
  $('#openFile').disabled = true;
  $('#openError').textContent = '';
  try {
    const key = await handoff(file);
    location.href = (sheet ? 'sheets/' : doc ? 'midad/' : deck ? 'minbar/' : 'pdf/') + '?handoff=' + key;
  } catch {
    $('#openFile').disabled = false;
    $('#openError').textContent = lang === 'ar' ? 'افتح الملف من داخل الأداة مباشرة.' : 'Open the file directly from the editor.';
  }
}
$('#openFile').onclick = () => $('#picker').click();
$('#picker').onchange = e => { openFile(e.target.files[0]); e.target.value = ''; };
addEventListener('pageshow', () => { $('#openFile').disabled = false; });
addEventListener('dragover', e => { if (e.dataTransfer.types.includes('Files')) { e.preventDefault(); $('#dropArea').classList.add('over'); } });
addEventListener('dragleave', e => { if (!e.relatedTarget) $('#dropArea').classList.remove('over'); });
addEventListener('drop', e => { e.preventDefault(); $('#dropArea').classList.remove('over'); openFile(e.dataTransfer.files[0]); });
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => {
  if (p.files?.length) openFile(await p.files[0].getFile());
});
if ('serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => {})); }
