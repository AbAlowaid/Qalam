// Opening and saving files. Everything happens in the browser.
import * as M from './model.js';
import { readPptx } from './pptx-read.js';
import { writePptx, PPTX } from './pptx-write.js';
import { renderSlide, fitAll } from './render.js';
import { t, isAr, num } from '../../sheets/js/i18n.js';
import { toast, dialog } from '../../sheets/js/ui-kit.js';
import { download, baseName, el } from '../../sheets/js/util.js';

const need = () => { if (!window.JSZip) throw new Error('JSZip missing'); return window.JSZip; };
export const ACCEPT = '.pptx,.ppsx,.potx,.txt,.text,.md,application/vnd.openxmlformats-officedocument.presentationml.presentation,text/plain';
const MAX_BYTES = 200e6;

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
  try { return new TextDecoder('windows-1256').decode(bytes); } catch { return new TextDecoder().decode(bytes); }
};

// What the file held that Minbar does not keep, said plainly right after opening.
function importNotice(name, notes) {
  const show = () => dialog({ icon: 'info', title: t('About this file', 'عن هذا الملف'), body: el('div', { class: 'consent' },
    el('p', { text: t('“' + name + '” opened. Some things in it are handled differently:', 'تم فتح «' + name + '». بعض ما فيه يُعامل بشكل مختلف:') }),
    el('ul', { class: 'consent-list' }, ...notes.map(n => el('li', { text: isAr() ? n.ar : n.en })))), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
  toast(t('Opened ' + name + '. ' + notes.length + (notes.length === 1 ? ' thing is handled differently.' : ' things are handled differently.'), 'تم فتح ' + name + '. ' + num(notes.length) + ' من العناصر تُعامل بشكل مختلف.'), { ms: 9000, action: { label: t('Details', 'التفاصيل'), run: show } });
}

// A plain outline becomes slides: a line at the left margin starts a slide, indented or bulleted lines are its points.
export function outlineToDeck(text, lang) {
  const deck = M.newDeck({ lang, theme: 'amber' });
  const strong = M.firstStrong(text);
  if (strong) deck.dir = strong;
  let cur = null;
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  const flush = () => { if (cur) deck.slides.push(cur.slide); cur = null; };
  for (const raw of lines) {
    if (!raw.trim()) continue;
    const m = /^(\s*)(#{1,6}\s+|[-*•–]\s+|\d+[.)]\s+)?(.*)$/.exec(raw.replace(/\t/g, '  '));
    const indent = m[1].length, marker = m[2] || '', body = m[3].trim();
    if (!body) continue;
    const isTitle = /^#/.test(marker) || (indent === 0 && !marker);
    if (isTitle || !cur) {
      flush();
      const s = M.newSlide(deck.slides.length === 0 && !cur ? 'title' : 'titleContent', deck);
      const title = s.objs.find(o => o.ph === 'title');
      if (title) title.tx.p = [M.para(body)];
      cur = { slide: s, n: 0 };
      if (!isTitle) { const b = s.objs.find(o => o.ph === 'body' || o.ph === 'sub'); if (b) b.tx.p = [M.para(body, b.tx.p[0] && b.tx.p[0].bu ? { bu: 'dot' } : {})]; cur.n = 1; }
      continue;
    }
    const s = cur.slide;
    if (s.layout === 'title') { s.layout = 'titleContent'; M.applyLayout(s, 'titleContent', deck); }
    const b = s.objs.find(o => o.ph === 'body');
    if (!b) continue;
    const p = M.para(body, { bu: 'dot', ...(indent >= 2 ? { lv: Math.min(4, Math.floor(indent / 2)) } : {}) });
    if (cur.n === 0) b.tx.p = [p]; else b.tx.p.push(p);
    cur.n++;
  }
  flush();
  if (!deck.slides.length) deck.slides.push(M.newSlide('title', deck));
  return deck;
}
export function deckToOutline(deck) {
  const out = [];
  deck.slides.forEach((s, i) => {
    const title = s.objs.find(o => o.ph === 'title' && M.hasText(o.tx));
    out.push(`# ${i + 1}. ${title ? M.textOf(title.tx).replace(/\n/g, ' ') : ''}`.trimEnd());
    for (const o of s.objs) {
      if (o === title || !o.tx || !M.hasText(o.tx)) continue;
      for (const p of o.tx.p) { const tx = M.paraText(p); if (tx.trim()) out.push('  '.repeat(p.lv || 0) + (p.bu ? '- ' : '') + tx); }
    }
    for (const o of s.objs) if (o.k === 'table') for (const row of o.rows) out.push('  | ' + row.map(c => c.p.map(M.paraText).join(' ')).join(' | '));
    if (s.notes) { out.push(''); for (const l of s.notes.split('\n')) out.push('  > ' + l); }
    out.push('');
  });
  return out.join('\n');
}

export async function importFile(app, file) {
  const ext = (/\.([a-z0-9]+)$/i.exec(file.name) || [, ''])[1].toLowerCase();
  const name = baseName(file.name);
  if (file.size > MAX_BYTES) { toast(t('This file is too large to open here.', 'هذا الملف أكبر من أن يُفتح هنا.'), { kind: 'bad', ms: 6000 }); return false; }
  if (ext === 'ppt' || ext === 'pps' || ext === 'key' || ext === 'odp') {
    toast(t('This format can\'t be opened here. Save it as PPTX first.', 'لا يمكن فتح هذه الصيغة هنا. احفظها بصيغة PPTX أولاً.'), { kind: 'bad', ms: 6500 });
    return false;
  }
  if (!['pptx', 'ppsx', 'potx', 'pptm', 'txt', 'text', 'md'].includes(ext)) { toast(t('Minbar opens PPTX, PPSX and text outline files.', 'يفتح منبر ملفات PPTX وPPSX والمخططات النصية.'), { kind: 'bad' }); return false; }
  const busy = toast(t('Opening ' + file.name + '…', 'جارٍ فتح ' + file.name + '…'), { ms: 90000 });
  try {
    await new Promise(r => setTimeout(r, 30));
    const bytes = new Uint8Array(await file.arrayBuffer());
    const images = new M.Images();
    const lang = isAr() ? 'ar' : 'en';
    let deck, notes = [];
    if (ext === 'txt' || ext === 'text' || ext === 'md') {
      deck = outlineToDeck(decode(bytes), lang);
      notes.push({ en: 'The text was turned into slides: lines at the left margin became slide titles and indented or bulleted lines became points.', ar: 'تحوّل النص إلى شرائح: صارت الأسطر عند الهامش عناوين، والأسطر المزاحة أو المنقّطة نقاطاً.' });
    } else {
      const out = await readPptx(bytes, need(), images, { lang });
      deck = out.deck; notes = out.notes;
    }
    busy.remove();
    const source = { name: file.name, size: file.size, modified: file.lastModified, format: ext.toUpperCase() };
    if (!await app.openFile({ deck, images, name, source })) return false;
    app.emit('shown');
    if (notes.length) importNotice(name, notes); else toast(t('Opened ' + name, 'تم فتح ' + name), { ms: 1800 });
    return true;
  } catch (err) {
    busy.remove();
    console.warn('Minbar could not open the file:', err && err.message);
    toast(t('Could not open this file. It may be damaged or password-protected.', 'تعذّر فتح هذا الملف. قد يكون تالفاً أو محمياً بكلمة مرور.'), { kind: 'bad', ms: 6000 });
    return false;
  }
}

const fname = app => (app.meta.name || t('Untitled presentation', 'عرض بلا عنوان'));
export async function officeFile(app) {
  const name = fname(app) + '.pptx';
  const ed = app.ed;
  const bytes = await writePptx(ed.serialize(), ed.images, need(), { title: app.meta.name });
  return new File([bytes], name, { type: PPTX });
}
export async function exportPptx(app) {
  if (!app.meta) return false;
  const ed = app.ed;
  ed.commit();
  const busy = toast(t('Preparing the file…', 'جارٍ تجهيز الملف…'), { ms: 60000 });
  try {
    const file = await officeFile(app);
    busy.remove();
    download(file.name, file);
    toast(t('Downloaded ' + fname(app) + '.pptx', 'تم تنزيل ' + fname(app) + '.pptx'), { ms: 2200 });
    return true;
  } catch (e) { busy.remove(); console.error(e); toast(t('Could not create the PowerPoint file.', 'تعذّر إنشاء ملف PowerPoint.'), { kind: 'bad' }); return false; }
}
export function exportOutline(app) {
  if (!app.meta) return;
  app.ed.commit();
  download(fname(app) + '.txt', new Blob(['\uFEFF' + deckToOutline(app.ed.deck)], { type: 'text/plain;charset=utf-8' }));
  toast(t('Downloaded ' + fname(app) + '.txt. Only the text is kept in an outline.', 'تم تنزيل ' + fname(app) + '.txt. يُحفظ النص فقط في المخطط.'), { ms: 3500 });
}
export async function makeCopy(app) {
  if (!app.meta) return;
  const ed = app.ed;
  ed.commit();
  const images = new M.Images();
  for (const id of ed.images.ids()) { const e = ed.images.get(id); images.put(id, e.blob, e.w, e.h); }
  const name = t('Copy of ', 'نسخة من ') + fname(app);
  if (await app.openFile({ deck: ed.serialize(), images, name, source: null })) toast(t('Made a copy.', 'تم إنشاء نسخة.'), { ms: 1800 });
}

// Print or save as PDF: every slide on its own page, at the slide's own size.
export function printDeck(app, { handouts = false } = {}) {
  const ed = app.ed, deck = ed.deck, [W, H] = deck.size;
  ed.commit();
  document.getElementById('printPage')?.remove();
  const style = el('style', { id: 'printPage', text: `@page { size: ${W}px ${H}px; margin: 0; } @media print { .print-deck .pp { width: ${W}px; height: ${H}px; } }` });
  const host = el('div', { class: 'print-deck', 'aria-hidden': 'true' });
  deck.slides.forEach((s, i) => {
    if (s.hide) return;
    const pp = el('div', { class: 'pp' });
    pp.append(renderSlide(s, deck, { images: ed.images, mode: 'print', index: i, total: deck.slides.length, lang: document.documentElement.lang }));
    host.append(pp);
  });
  void handouts;
  document.head.append(style); document.body.append(host);
  fitAll(host);
  const done = () => { host.remove(); style.remove(); removeEventListener('afterprint', done); };
  addEventListener('afterprint', done);
  requestAnimationFrame(() => requestAnimationFrame(() => { try { window.print(); } catch { done(); } }));
}
