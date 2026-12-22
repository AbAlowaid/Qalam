// Opening, importing and exporting files. Everything happens in the browser.
import { Doc } from './engine/doc.js';
import './engine/doc-ops.js';
import { readXlsx } from './engine/xlsx-read.js';
import { writeXlsx } from './engine/xlsx-write.js';
import { decodeBytes, parseCsv, toCsv } from './engine/csv.js';
import { toJSON, fromJSON } from './engine/serialize.js';
import { MAXC, MAXR } from './engine/values.js';
import { t, isAr } from './i18n.js';
import { toast, dialog } from './ui-kit.js';
import { download, baseName, el } from './util.js';
import { deleteDoc, saveDoc, newId } from './store.js';

const need = () => { if (!window.JSZip) throw new Error('JSZip missing'); return window.JSZip; };
export const ACCEPT = '.xlsx,.xlsm,.ods,.csv,.tsv,.txt,.json,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet,application/vnd.oasis.opendocument.spreadsheet,text/csv';

export function pickAndOpen(app) {
  const inp = document.createElement('input'); inp.type = 'file'; inp.accept = ACCEPT; inp.multiple = false;
  inp.addEventListener('change', () => { const f = inp.files && inp.files[0]; if (f) importFile(app, f); });
  inp.click();
}

export function docFromMatrix(rows, name) {
  const doc = new Doc(); const sh = doc.wb.sheets[0]; if (name) sh.name = name.slice(0, 31) || 'Sheet1';
  const h = Math.min(rows.length, MAXR);
  for (let r = 0; r < h; r++) { const row = rows[r]; for (let c = 0; c < row.length && c < MAXC; c++) { const txt = row[c]; if (txt === '' || txt === undefined) continue; const p = /^0[0-9]+$|^[+-]?[0-9]{16,}$/.test(txt) ? { v: txt } : doc.parseInput(txt); const cell = {}; if (p.f !== undefined && txt[0] === '=') { cell.f = p.f; cell.v = null; } else cell.v = p.v !== undefined ? p.v : txt; if (p.nf) cell.s = doc.wb.styles.patch(0, { nf: p.nf }); sh.cells.set(r * MAXC + c, cell); if (r > sh.ext.r) sh.ext.r = r; if (c > sh.ext.c) sh.ext.c = c; } }
  doc.calc.rebuild(); doc.calc.recalc([], true); return doc;
}

// What the file held that Daftar does not keep, said plainly right after opening.
function importNotice(name, notes) {
  const list = () => dialog({ icon: 'info', title: t('About this file', 'عن هذا الملف'), body: el('div', { class: 'consent' }, el('p', { text: t('“' + name + '” opened. Some things in it are handled differently:', 'تم فتح «' + name + '». بعض ما فيه يُعامل بشكل مختلف:') }), el('ul', { class: 'consent-list' }, ...notes.map(n => el('li', { text: isAr() ? n.ar : n.en })))), buttons: [{ label: t('OK', 'حسناً'), primary: true }] });
  toast(t('Opened ' + name + '. ' + notes.length + (notes.length === 1 ? ' thing is handled differently.' : ' things are handled differently.'), 'تم فتح ' + name + '. ' + notes.length + ' من العناصر تُعامل بشكل مختلف.'), { ms: 9000, action: { label: t('Details', 'التفاصيل'), run: list } });
}

export async function importFile(app, file) {
  const ext = (/\.([a-z0-9]+)$/i.exec(file.name) || [, ''])[1].toLowerCase(); const name = baseName(file.name);
  const busy = toast(t('Opening ' + file.name + '…', 'جارٍ فتح ' + file.name + '…'), { ms: 60000 });
  try {
    await new Promise(r => setTimeout(r, 30));
    const bytes = new Uint8Array(await file.arrayBuffer()); let doc;
    if (ext === 'xlsx' || ext === 'xlsm') doc = await readXlsx(bytes, need());
    else if (ext === 'csv' || ext === 'tsv' || ext === 'txt') { const text = decodeBytes(bytes); const { rows } = parseCsv(text, ext === 'tsv' ? '\t' : undefined); doc = docFromMatrix(rows, name); await fitColumns(app, doc); }
    else if (ext === 'json') { doc = fromJSON(JSON.parse(decodeBytes(bytes)).data || JSON.parse(decodeBytes(bytes))); }
    else if (ext === 'ods') doc = await (await import('./engine/ods-read.js')).readOds(bytes, need());
    else if (ext === 'xls' || ext === 'numbers') { busy.remove(); toast(t('This older format can\'t be opened here. Save it as .xlsx or .csv first.', 'لا يمكن فتح هذه الصيغة القديمة هنا. احفظها بصيغة .xlsx أو .csv أولاً.'), { kind: 'bad', ms: 6000 }); return false; }
    else { busy.remove(); toast(t('Daftar opens .xlsx, .ods, .csv and .tsv files.', 'يفتح دفتر ملفات ‏.xlsx و‏.ods و‏.csv و‏.tsv.'), { kind: 'bad' }); return false; }
    busy.remove(); if (!await app.prepareSwitch()) return false;
    const source = { name: file.name, size: file.size, modified: file.lastModified, format: ext.toUpperCase() };
    app.loadDocument(doc, { id: newId(), name, source, created: Date.now() });
    app.meta.saved = false;
    app.persist();
    app.showEditor && app.showEditor();
    if (doc.importNotes && doc.importNotes.length) importNotice(name, doc.importNotes);
    else toast(t('Opened ' + name, 'تم فتح ' + name), { ms: 1800 });
    return true;
  } catch (err) {
    busy.remove(); console.error(err);
    toast(t('Could not open this file. It may be damaged or password-protected.', 'تعذّر فتح هذا الملف. قد يكون تالفاً أو محمياً بكلمة مرور.'), { kind: 'bad', ms: 6000 }); return false;
  }
}
async function fitColumns(app, doc) {
  const sh = doc.wb.sheets[0]; const ex = sh.extent(); const cv = document.createElement('canvas').getContext('2d'); cv.font = '400 14.7px "Warraq UI", system-ui, sans-serif';
  for (let c = 0; c <= Math.min(ex.c, 200); c++) { let w = 0; for (let r = 0; r <= Math.min(ex.r, 300); r++) { const cell = sh.getCell(r, c); if (!cell || cell.v === null) continue; const s = typeof cell.v === 'string' ? cell.v : doc.display(sh, r, c, { maxLen: 20 }).text; w = Math.max(w, cv.measureText(s).width + 16); } if (w) sh.colSize.set(c, Math.max(60, Math.min(360, Math.ceil(w)))); }
  void app;
}

const fname = app => (app.meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان'));
export async function officeFile(app) {
  const name = fname(app) + '.xlsx';
  const bytes = await writeXlsx(app.doc, need());
  return new File([bytes], name, { type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet' });
}
export async function exportXlsx(app) {
  if (!app.commitActive()) return;
  try { const file = await officeFile(app); download(file.name, file); toast(t('Downloaded ' + fname(app) + '.xlsx', 'تم تنزيل ' + fname(app) + '.xlsx'), { ms: 2200 }); }
  catch (e) { console.error(e); toast(t('Could not create the Excel file.', 'تعذّر إنشاء ملف Excel.'), { kind: 'bad' }); }
}
export function exportCsv(app, delim) {
  if (!app.commitActive()) return; const text = toCsv(app.doc, app.sheet, { delimiter: delim, formatted: true });
  download(fname(app) + (delim === '\t' ? '.tsv' : '.csv'), new Blob([text], { type: 'text/csv;charset=utf-8' })); if (!app.desktop) toast(t('Downloaded this sheet.', 'تم تنزيل هذه الورقة.'), { ms: 2200 });
}
export function exportBackup(app) { if (!app.commitActive()) return; app.grid.saveSel(); download(fname(app) + '.daftar.json', new Blob([JSON.stringify({ app: 'daftar', version: 1, name: fname(app), data: toJSON(app.doc) })], { type: 'application/json' })); }
export async function makeCopy(app) {
  if (!await app.prepareSwitch()) return; const id = newId(); app.grid.saveSel();
  const rec = { id, name: t('Copy of ', 'نسخة من ') + fname(app), created: Date.now(), updated: Date.now(), sheets: app.wb.sheets.length, cells: 0, data: toJSON(app.doc) };
  if (!await saveDoc(rec)) return toast(t('Could not save the copy.', 'تعذّر حفظ النسخة.'), { kind: 'bad' });
  await app.openStoredAndShow(id); toast(t('Made a copy.', 'تم إنشاء نسخة.'), { ms: 1800 });
}
export async function deleteCurrent(app) { if (!app.commitActive()) return;
  if (!await deleteDoc(app.meta.id)) return toast(t('Could not delete.', 'تعذّر الحذف.'), { kind: 'bad' });
  app.meta.saved = true;
  app.goHome(); }

export function pickPicture(app) {
  const inp = document.createElement('input'); inp.type = 'file'; inp.accept = 'image/*';
  inp.addEventListener('change', async () => { const f = inp.files && inp.files[0]; if (f) await addPicture(app, f); }); inp.click();
}
export async function addPicture(app, file) {
  if (!/^image\//.test(file.type)) { toast(t('That isn\'t a picture.', 'هذا ليس صورة.'), { kind: 'bad' }); return; }
  const data = new Uint8Array(await file.arrayBuffer()); const url = URL.createObjectURL(file);
  const img = new Image(); await new Promise(r => { img.onload = r; img.onerror = r; img.src = url; }); URL.revokeObjectURL(url);
  let w = img.naturalWidth || 320, h = img.naturalHeight || 240; const k = Math.min(1, 480 / w, 360 / h); w = Math.round(w * k); h = Math.round(h * k);
  app.objects.add('image', { id: 'im' + Math.random().toString(36).slice(2, 8), anchor: app.objects.defaultAnchor(w, h), w, h, data, mime: file.type });
}
