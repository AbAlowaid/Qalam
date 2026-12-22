// Opening and saving files. Everything happens in the browser.
import { Images, convertHtml, textToBlocks, defaultSettings, serialize, plainText, makeBlock, finishBlock, firstStrong } from './model.js';
import { readDocx } from './docx-read.js';
import { writeDocx } from './docx-write.js';
import { t, isAr, num } from '../../sheets/js/i18n.js';
import { toast, dialog } from '../../sheets/js/ui-kit.js';
import { download, baseName, el } from '../../sheets/js/util.js';

const need = () => { if (!window.JSZip) throw new Error('JSZip missing'); return window.JSZip; };
export const ACCEPT = '.docx,.txt,.text,.html,.htm,.md,application/vnd.openxmlformats-officedocument.wordprocessingml.document,text/plain,text/html';
export const DOCX = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
const MAX_BYTES = 120e6;

export function pickAndOpen(app) {
  const inp = document.createElement('input');
  inp.type = 'file'; inp.accept = ACCEPT;
  inp.addEventListener('change', () => { const f = inp.files && inp.files[0]; if (f) importFile(app, f); });
  inp.click();
}
const decode = bytes => {
  if (bytes[0] === 0xFF && bytes[1] === 0xFE) return new TextDecoder('utf-16le').decode(bytes.subarray(2));
  if (bytes[0] === 0xFE && bytes[1] === 0xFF) return new TextDecoder('utf-16be').decode(bytes.subarray(2));
  try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { /* not UTF-8 */ }
  // Older Arabic text files are usually Windows-1256.
  try { return new TextDecoder('windows-1256').decode(bytes); } catch { return new TextDecoder().decode(bytes); }
};

// What the file held that Midad does not keep, said plainly right after opening.
function importNotice(name, notes) {
  const show = () => dialog({ icon: 'info', title: t('About this file', 'عن هذا الملف'), body: el('div', { class: 'consent' },
    el('p', { text: t('“' + name + '” opened. Some things in it are handled differently:', 'تم فتح «' + name + '». بعض ما فيه يُعامل بشكل مختلف:') }),
    el('ul', { class: 'consent-list' }, ...notes.map(n => el('li', { text: isAr() ? n.ar : n.en })))), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
  toast(t('Opened ' + name + '. ' + notes.length + (notes.length === 1 ? ' thing is handled differently.' : ' things are handled differently.'), 'تم فتح ' + name + '. ' + num(notes.length) + ' من العناصر تُعامل بشكل مختلف.'), { ms: 9000, action: { label: t('Details', 'التفاصيل'), run: show } });
}

export async function importFile(app, file) {
  const ext = (/\.([a-z0-9]+)$/i.exec(file.name) || [, ''])[1].toLowerCase();
  const name = baseName(file.name);
  if (file.size > MAX_BYTES) { toast(t('This file is too large to open here.', 'هذا الملف أكبر من أن يُفتح هنا.'), { kind: 'bad', ms: 6000 }); return false; }
  const busy = toast(t('Opening ' + file.name + '…', 'جارٍ فتح ' + file.name + '…'), { ms: 60000 });
  try {
    await new Promise(r => setTimeout(r, 30));
    const bytes = new Uint8Array(await file.arrayBuffer());
    const images = new Images();
    let nodes, settings, notes = [];
    const lang = isAr() ? 'ar' : 'en';
    if (ext === 'docx' || ext === 'dotx' || ext === 'docm') {
      const out = await readDocx(bytes, need(), images);
      nodes = out.blocks; settings = out.settings; notes = out.notes || [];
    } else if (ext === 'txt' || ext === 'text' || ext === 'md') {
      const text = decode(bytes);
      settings = defaultSettings(lang);
      const dir = firstStrong(text) === 'rtl' ? 'rtl' : (firstStrong(text) === 'ltr' ? 'ltr' : settings.dir);
      settings.dir = dir;
      nodes = textToBlocks(text, 'auto');
    } else if (ext === 'html' || ext === 'htm') {
      settings = defaultSettings(lang);
      nodes = convertHtml(decode(bytes), { images });
      if (!nodes.length) nodes = [finishBlock(makeBlock('p'))];
      notes.push({ en: 'Only the text and its basic formatting were kept from this web page. Scripts, styles and layout were dropped.', ar: 'حُفظ النص وتنسيقه الأساسي فقط من هذه الصفحة. أُسقطت السكربتات والأنماط والتخطيط.' });
    } else if (ext === 'doc' || ext === 'rtf' || ext === 'odt' || ext === 'pages') {
      busy.remove();
      toast(t('This format can\'t be opened here. Save it as DOCX first.', 'لا يمكن فتح هذه الصيغة هنا. احفظها بصيغة DOCX أولاً.'), { kind: 'bad', ms: 6500 });
      return false;
    } else {
      busy.remove();
      toast(t('Midad opens DOCX, TXT and HTML files.', 'يفتح مداد ملفات DOCX وTXT وHTML.'), { kind: 'bad' });
      return false;
    }
    busy.remove();
    const source = { name: file.name, size: file.size, modified: file.lastModified, format: ext.toUpperCase() };
    if (!await app.openFile({ nodes, settings, images, name, source })) return false;
    app.emit('shown');
    if (notes.length) importNotice(name, notes); else toast(t('Opened ' + name, 'تم فتح ' + name), { ms: 1800 });
    return true;
  } catch (err) {
    busy.remove();
    console.warn("Midad could not open the file:", err && err.message);
    toast(t('Could not open this file. It may be damaged or password-protected.', 'تعذّر فتح هذا الملف. قد يكون تالفاً أو محمياً بكلمة مرور.'), { kind: 'bad', ms: 6000 });
    return false;
  }
}

const fname = app => (app.meta.name || t('Untitled document', 'مستند بلا عنوان'));
export async function officeFile(app) {
  const name = fname(app) + '.docx';
  const ed = app.ed;
  const bytes = await writeDocx(ed.page, ed.settings, ed.images, need(), { title: app.meta.name });
  return new File([bytes], name, { type: DOCX });
}
export async function exportDocx(app) {
  if (!app.meta) return false;
  const ed = app.ed;
  ed.commit();
  try {
    const file = await officeFile(app);
    download(file.name, file);
    toast(t('Downloaded ' + fname(app) + '.docx', 'تم تنزيل ' + fname(app) + '.docx'), { ms: 2200 });
    return true;
  } catch (e) { console.error(e); toast(t('Could not create the Word file.', 'تعذّر إنشاء ملف Word.'), { kind: 'bad' }); return false; }
}
export function exportTxt(app) {
  if (!app.meta) return;
  const text = plainText(app.ed.page).replace(/\f/g, '\n\n').replace(/\u200B/g, '');
  download(fname(app) + '.txt', new Blob(['\uFEFF' + text], { type: 'text/plain;charset=utf-8' }));
  toast(t('Downloaded ' + fname(app) + '.txt. Formatting is not kept in text files.', 'تم تنزيل ' + fname(app) + '.txt. التنسيق لا يُحفظ في الملفات النصية.'), { ms: 3500 });
}
const E = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
// A standalone page: the document's own markup with the few rules that make it look the same. Pictures are embedded.
export async function exportHtml(app) {
  if (!app.meta) return;
  const ed = app.ed, s = ed.settings;
  ed.commit();
  const root = ed.page.cloneNode(true);
  for (const r of root.querySelectorAll('tr.pgsp')) r.remove();
  for (const i of root.querySelectorAll('img[data-id]')) {
    const e = ed.images.get(i.getAttribute('data-id'));
    if (!e) { i.remove(); continue; }
    const url = await new Promise(res => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = () => res(''); r.readAsDataURL(e.blob); });
    if (url) i.setAttribute('src', url);
    i.removeAttribute('data-id');
  }
  for (const p of root.querySelectorAll('[data-n]')) { const b = p.getAttribute('data-n'); p.removeAttribute('data-n'); if (b) p.insertAdjacentHTML('afterbegin', '<span class="n">' + E(b) + '</span> '); }
  const html = `<!doctype html><html lang="${s.lang === 'ar' ? 'ar' : 'en'}" dir="${s.dir}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${E(fname(app))}</title><style>body{max-width:42rem;margin:2rem auto;padding:0 1rem;font:${s.size}pt/${s.lineHeight} ${s.font}, Arial, sans-serif;color:#000;background:#fff}p{margin:0 0 ${s.spaceAfter}pt}table{border-collapse:collapse;width:100%}td{border:1px solid #999;padding:4px 8px;vertical-align:top}img{max-width:100%;height:auto}a{color:#0b5cad}hr.pb{border:0;border-top:1px dashed #bbb;margin:2rem 0}</style></head><body>${serialize(root).replace(/ data-(?:lid|lvl|nf)="[^"]*"/g, '')}</body></html>`;
  download(fname(app) + '.html', new Blob([html], { type: 'text/html;charset=utf-8' }));
  toast(t('Downloaded ' + fname(app) + '.html', 'تم تنزيل ' + fname(app) + '.html'), { ms: 2200 });
}
export async function makeCopy(app) {
  if (!app.meta) return;
  const ed = app.ed;
  ed.commit();
  const nodes = (() => { const d = document.createElement('div'); d.innerHTML = ed.serialize(); return [...d.childNodes]; })();
  const images = new Images();
  for (const id of ed.images.ids()) { const e = ed.images.get(id); images.put(id, e.blob, e.w, e.h); }
  const name = t('Copy of ', 'نسخة من ') + fname(app);
  if (await app.openFile({ nodes, settings: JSON.parse(JSON.stringify(ed.settings)), images, name, source: null })) toast(t('Made a copy.', 'تم إنشاء نسخة.'), { ms: 1800 });
}
