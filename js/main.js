import { attachSwitcher } from './tool-switcher.js';
// Bootstrap: opening files, drag and drop, saving, and wiring the modules together.

import * as pdfjs from '../vendor/pdf.min.mjs';
import { state, resetDocument, initHistory, commit, uid, isDirty, markSaved, addAsset } from './store.js';
import { t, initLang, applyI18n } from './i18n.js';
import { hydrateIcons } from './icons.js';
import { initViewer, syncPages, viewer, select, setTool, setZoom, fitWidth, fitPage, scrollToPage, placeImageObject, placeObjectCentered, endEdit, flushNudge, hasPendingEdit } from './viewer.js';
import { initThumbs, renderThumbs, addBlankAfter } from './thumbs.js';
import { initContextMenu } from './ctxmenu.js';
import { cropDisplay, toBase } from './crop.js';
import { initCrop, resetCrop } from './cropui.js';
import { initDownload } from './download.js';
import { initTabs, adoptCurrent, detachCurrent, tabsEnabled, anyDirty } from './tabs.js';
import { initFind, openFind } from './find.js';
import { convertFile, kindOf } from './convert/index.js';
import { initUI, updateShell, toast, showMessage, confirmDialog } from './ui.js';
import { registerWorker, onLaunchFiles, lockPageZoom } from './pwa.js';
import { initSignDialog } from './sign.js';
import { exportPdf, pdfFileName } from './export.js';
import { ensureStyleReady } from './fonts.js';
import { makeText, makeQr, makeSignature } from './objects.js';
import { buildQr } from './qr.js';

pdfjs.GlobalWorkerOptions.workerSrc = new URL('../vendor/pdf.worker.min.mjs', import.meta.url).href;

const $ = id => document.getElementById(id);
const A4 = { w: 595.28, h: 841.89 };
// A desktop frame owns precisely one document. Its host owns tabs and file access.
const desktop = window.warraqDesktop;

// ---------------------------------------------------------------------------
// Reading files
// ---------------------------------------------------------------------------

const readBytes = file => file.arrayBuffer().then(b => new Uint8Array(b));

function isPdfBytes(b) {
  // "%PDF" may be preceded by a few junk bytes in real files
  const head = new TextDecoder('latin1').decode(b.subarray(0, 1024));
  return head.includes('%PDF-');
}

// Opens bytes with pdf.js and pdf-lib; returns null after telling the user what went wrong.
async function openPdf(bytes, name, { silent = false } = {}) {
  if (!isPdfBytes(bytes)) { toast(t('notPdf'), { error: true }); return null; }
  let source;
  try {
    source = await PDFLib.PDFDocument.load(bytes, { updateMetadata: false });
  } catch (e) {
    const msg = String((e && e.message) || e);
    if (silent) throw new Error(t(/encrypt/i.test(msg) ? 'encryptedBody' : 'loadFailBody'));
    if (/encrypt/i.test(msg)) await showMessage(t('encryptedTitle'), t('encryptedBody'));
    else { console.error(e); await showMessage(t('loadFailTitle'), t('loadFailBody')); }
    return null;
  }
  let pdf;
  try {
    const task = pdfjs.getDocument({ data: bytes.slice(), isEvalSupported: false });
    task.onPassword = () => { task.destroy(); };
    pdf = await task.promise;
  } catch (e) {
    if (silent) throw new Error(t('loadFailBody'));
    console.error(e);
    await showMessage(t('loadFailTitle'), t('loadFailBody'));
    return null;
  }
  let skia = false;
  try {
    const info = (await pdf.getMetadata()).info;
    skia = /skia/i.test([info?.Producer, info?.Creator].join(' '));
  } catch { /* Some files have no readable metadata. */ }
  const docId = uid('d');
  const pages = [];
  const originals = source.getPages();
  for (let i = 1; i <= pdf.numPages; i++) {
    const pg = await pdf.getPage(i);
    const vp = pg.getViewport({ scale: 1 });
    const fromSkia = skia || originals[i - 1]?.node.get(PDFLib.PDFName.of('WarraqSkia')) === PDFLib.PDFBool.True;
    pages.push({ id: uid('p'), docId, src: i - 1, fromSkia, rot: 0, w: vp.width, h: vp.height });
    if (i % 25 === 0) await new Promise(r => setTimeout(r)); // keep the page responsive on big files
  }
  return { docId, record: { id: docId, name, bytes, pdf, source }, pages };
}

function releaseDocument() {
  for (const d of state.docs.values()) { try { d.pdf.destroy(); } catch { /* already gone */ } }
  for (const a of state.assets.values()) { if (a.url) URL.revokeObjectURL(a.url); }
}

function releaseSnapshot(d) {
  for (const doc of d.docs.values()) { try { doc.pdf.destroy(); } catch { /* already gone */ } }
  for (const a of d.assets.values()) { if (a.url) URL.revokeObjectURL(a.url); }
}

async function guardUnsaved() {
  if (!state.pages.length || !isDirty()) return true;
  return confirmDialog(t('discardTitle'), t('discardBody'), t('discardOk'));
}

// Where a newly opened document goes. On a desktop the open document is set aside in its tab; on a
// phone or tablet it is replaced (after asking, when it has unsaved changes).
const multiTab = () => !desktop && tabsEnabled();
async function mayReplace() { return multiTab() || guardUnsaved(); }
function makeRoom() {
  if (!state.pages.length) return;
  if (multiTab()) detachCurrent(); else releaseDocument();
}

async function openFile(file) {
  if (!file) return;
  endEdit();
  if (!(await mayReplace())) return;
  toast(t('loading', { name: file.name }), { ms: 1500 });
  const bytes = await readBytes(file);
  const res = await openPdf(bytes, file.name, { silent: !!desktop });
  if (!res) return;
  select(null);
  setTool('select');
  makeRoom();
  resetDocument(file.name);
  state.docs.set(res.docId, res.record);
  state.pages = res.pages;
  for (const p of res.pages) state.objects[p.id] = [];
  initHistory();
  afterDocumentChange(true);
  documentReady();
}

// Any file the editor can open: PDFs directly, other formats by converting them to editable pages first.
async function openAny(file) {
  if (!file) return;
  const kind = kindOf(file);
  const e = (/\.([a-z0-9]+)$/i.exec(file.name) || [, ''])[1];
  if (kind === 'pdf') return openFile(file);
  if (!kind) { toast(t('notSupported'), { error: true }); return; }
  if (kind === 'legacy') { await showMessage(t('legacyTitle'), t('legacyBody', { ext: e })); return; }
  endEdit();
  if (!(await mayReplace())) return;
  const doneConverting = toast(t('converting', { name: file.name }), { ms: 20000 });
  let res;
  try { res = await convertFile(file); }
  catch (err) {
    doneConverting();
    if (desktop) throw new Error(t('convertFailBody'));
    console.error(err); await showMessage(t('convertFailTitle'), t('convertFailBody')); return;
  }
  select(null);
  setTool('select');
  makeRoom();
  resetDocument(res.name);
  const ids = res.assets.map(a => addAsset(a.bytes, a.mime, a.w, a.h));
  state.pages = res.pages.map(p => {
    const id = uid('p');
    for (const o of p.objs) if (o.type === 'image' && typeof o.asset === 'string' && o.asset[0] === '@') o.asset = ids[Number(o.asset.slice(1))];
    state.objects[id] = p.objs;
    return { id, docId: null, src: null, rot: 0, w: p.w, h: p.h };
  });
  initHistory();
  afterDocumentChange(true);
  documentReady();
  doneConverting();
  if (kind !== 'image' && kind !== 'text') toast(t('converted'), { ms: 6000 });
}

async function mergeFile(file) {
  if (!file) return;
  endEdit();
  const bytes = await readBytes(file);
  const res = await openPdf(bytes, file.name);
  if (!res) return;
  state.docs.set(res.docId, res.record);
  const first = state.pages.length;
  for (const p of res.pages) { state.pages.push(p); state.objects[p.id] = []; }
  commit({ structure: true });
  toast(t('pagesAddedFrom', { n: res.pages.length, name: file.name }), { ms: 3800 });
  requestAnimationFrame(() => scrollToPage(first, { smooth: true }));
}

// A converted Word, PowerPoint, Excel or text file added after the last page of the open document.
async function appendConverted(file) {
  endEdit();
  const done = toast(t('converting', { name: file.name }), { ms: 20000 });
  let res;
  try { res = await convertFile(file); }
  catch (err) { done(); console.error(err); await showMessage(t('convertFailTitle'), t('convertFailBody')); return; }
  const ids = res.assets.map(a => addAsset(a.bytes, a.mime, a.w, a.h));
  const first = state.pages.length;
  for (const p of res.pages) {
    const id = uid('p');
    for (const o of p.objs) if (o.type === 'image' && typeof o.asset === 'string' && o.asset[0] === '@') o.asset = ids[Number(o.asset.slice(1))];
    state.objects[id] = p.objs;
    state.pages.push({ id, docId: null, src: null, rot: 0, w: p.w, h: p.h });
  }
  commit({ structure: true });
  done();
  toast(t('pagesAddedFrom', { n: res.pages.length, name: file.name }), { ms: 3800 });
  requestAnimationFrame(() => scrollToPage(first, { smooth: true }));
}

// Files dropped on an open document: PDFs and converted files become new pages, pictures land on the page.
async function dropIntoDocument(files) {
  for (const f of files) {
    const kind = kindOf(f);
    if (f.type.startsWith('image/') || kind === 'image') await placeImageFile(f);
    else if (kind === 'pdf') await mergeFile(f);
    else if (kind === 'legacy') await showMessage(t('legacyTitle'), t('legacyBody', { ext: (/\.([a-z0-9]+)$/i.exec(f.name) || [, ''])[1] }));
    else if (kind) await appendConverted(f);
    else toast(t('notSupported'), { error: true });
  }
}

function newBlank() {
  endEdit(); flushNudge();
  setTool('select');
  makeRoom();
  select(null);
  resetDocument(t('blankName'));
  const p = { id: uid('p'), docId: null, src: null, rot: 0, ...A4 };
  state.pages = [p];
  state.objects[p.id] = [];
  initHistory();
  afterDocumentChange(true);
  documentReady();
}

function documentReady() {
  if (desktop) desktop.loaded(state.name);
  else adoptCurrent();
}

function afterDocumentChange(fit) {
  syncPages();
  renderThumbs();
  updateShell();
  ui.rail.setEnabled(state.pages.length > 0);
  if (fit) requestAnimationFrame(() => { fitWidth(); $('workspace').scrollTo(0, 0); });
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

// Read an EXIF orientation from a JPEG (1 when absent). Browsers rotate such
// photos on screen, but PDF embeds the raw bytes, so rotated ones are re-encoded.
function jpegOrientation(b) {
  if (b[0] !== 0xFF || b[1] !== 0xD8) return 1;
  let p = 2;
  while (p + 4 < b.length) {
    if (b[p] !== 0xFF) return 1;
    const marker = b[p + 1], len = (b[p + 2] << 8) | b[p + 3];
    if (marker === 0xE1 && b[p + 4] === 0x45 && b[p + 5] === 0x78) {
      const t0 = p + 10, le = b[t0] === 0x49;
      const u16 = o => (le ? b[o] | (b[o + 1] << 8) : (b[o] << 8) | b[o + 1]);
      const u32 = o => (le ? (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) : ((b[o] << 24) | (b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]));
      const ifd = t0 + u32(t0 + 4);
      const n = u16(ifd);
      for (let i = 0; i < n; i++) {
        const e = ifd + 2 + i * 12;
        if (u16(e) === 0x0112) return u16(e + 8);
      }
      return 1;
    }
    p += 2 + len;
  }
  return 1;
}

async function toAsset(file) {
  let bytes = await readBytes(file);
  let mime = file.type;
  const sniff = bytes[0] === 0x89 && bytes[1] === 0x50 ? 'image/png' : bytes[0] === 0xFF && bytes[1] === 0xD8 ? 'image/jpeg' : null;
  if (sniff) mime = sniff;
  const bmp = await createImageBitmap(new Blob([bytes], { type: mime || 'application/octet-stream' }));
  let w = bmp.width, h = bmp.height;
  const needsRecode = !(mime === 'image/png' || mime === 'image/jpeg') || (mime === 'image/jpeg' && jpegOrientation(bytes) > 1) || Math.max(w, h) > 4096;
  if (needsRecode) {
    const k = Math.min(1, 4096 / Math.max(w, h));
    const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k));
    const g = c.getContext('2d');
    if (mime === 'image/jpeg') { g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); }
    g.drawImage(bmp, 0, 0, c.width, c.height);
    const outMime = mime === 'image/jpeg' ? 'image/jpeg' : 'image/png';
    const blob = await new Promise(r => c.toBlob(r, outMime, 0.92));
    if (!blob) throw new Error('encode failed');
    bytes = await readBytes(blob); mime = outMime; w = c.width; h = c.height;
  }
  return registerAsset(bytes, mime, w, h);
}

const registerAsset = addAsset;

async function placeImageFile(file) {
  try {
    const id = await toAsset(file);
    const a = state.assets.get(id);
    placeImageObject(id, a.w * 0.75, a.h * 0.75);
    toast(t('imagePlaced'), { ms: 1800 });
  } catch (e) { console.error(e); toast(t('imageFail'), { error: true }); }
}

// ---------------------------------------------------------------------------
// Saving
// ---------------------------------------------------------------------------

// Print: the same file that would be downloaded, handed to the browser's print dialog.
let printing = false;
// Page numbers are ordinary text objects (so they can be moved, restyled or removed). Running it
// again replaces the earlier numbers instead of stacking new ones.
const pageNumberObjects = () => Object.values(state.objects).flat().filter(o => o.pageNum);

function pageNumberState() {
  const o = pageNumberObjects()[0];
  if (!o) return null;
  const pn = typeof o.pageNum === 'object' ? o.pageNum : {};
  return { digits: pn.digits || 'latn', pos: pn.pos || 'bc', fmt: pn.fmt || 'plain', color: o.color || '#000000', size: o.size || 10 };
}

function removePageNumbers({ quiet = false } = {}) {
  if (!pageNumberObjects().length) { if (!quiet) toast(t('pn.none')); return false; }
  for (const id of Object.keys(state.objects)) state.objects[id] = state.objects[id].filter(o => !o.pageNum);
  if (!quiet) { commit({ all: true }); toast(t('pn.removed'), { ms: 4000 }); }
  return true;
}

function addPageNumbers(opts = {}) {
  if (!state.pages.length) return;
  endEdit();
  const { digits = 'latn', pos = 'bc', fmt = 'plain', color = '#000000', size = 10 } = opts;
  removePageNumbers({ quiet: true });
  const total = state.pages.length;
  const boxW = 90, boxH = Math.round(size * 1.25 * 10) / 10, side = 36, edge = pos[0] === 't' ? 24 : 16;
  const top = pos[0] === 't', col = pos[1];
  state.pages.forEach((p, i) => {
    let label = fmt === 'of' ? `${i + 1} / ${total}` : String(i + 1);
    if (digits === 'arab') label = label.replace(/\d/g, d => '\u0660\u0661\u0662\u0663\u0664\u0665\u0666\u0667\u0668\u0669'[d]);
    // Place the box in what the user sees (rotation and crop included), then turn it back into the page's own space.
    const cd = cropDisplay(p);
    const cx = col === 'l' ? cd.ox + side + boxW / 2 : col === 'r' ? cd.ox + cd.w - side - boxW / 2 : cd.ox + cd.w / 2;
    const cy = top ? cd.oy + edge + boxH / 2 : cd.oy + cd.h - edge - boxH / 2;
    const [bx, by] = toBase(p, cx, cy);
    const o = makeText({ text: label, size, color, align: col === 'l' ? 'left' : col === 'r' ? 'right' : 'center', dir: 'ltr', autoWidth: false, w: boxW, h: boxH, x: bx - boxW / 2, y: by - boxH / 2, family: digits === 'arab' ? 'notosansar' : 'arimo' });
    o.rot = ((360 - (p.rot || 0)) % 360); // upright on a rotated page
    o.pageNum = { digits, pos, fmt };
    (state.objects[p.id] = state.objects[p.id] || []).push(o);
  });
  commit({ all: true });
  toast(t('pageNumbersDone'), { ms: 4500 });
}

// A history entry is immutable. Reuse it instead of cloning images or letting an
// edit, undo or tab switch change the document while fonts and pages are read.
function currentEdition() {
  endEdit(); flushNudge();
  const revision = state.history[state.cursor];
  return { ...revision, revision, docs: state.docs, assets: state.assets, name: state.name, nameCustom: state.nameCustom };
}

async function buildPdf(edition, options) {
  await Promise.all(Object.values(edition.objects).flat().filter(o => o.type === 'text' || o.type === 'shape').map(o => ensureStyleReady(o.family, o.bold, o.italic)));
  return exportPdf(options, edition);
}

function reportWarnings(warnings) {
  if (warnings.badChars.size) toast(t('badChars', { chars: [...warnings.badChars].slice(0, 12).join(' ') }), { error: true });
  if (warnings.covered) toast(t('coverNote'), { ms: 7000 });
}

async function printDoc() {
  if (printing || !state.pages.length) return;
  printing = true;
  toast(t('saving'), { ms: 1500 });
  let url = null;
  try {
    const { bytes } = await buildPdf(currentEdition());
    url = URL.createObjectURL(new Blob([bytes], { type: 'application/pdf' }));
    toast(t('print.actual'), { ms: 6000 });
    if (!desktop && matchMedia('(pointer: coarse)').matches) {
      // Phone and tablet browsers print from their own PDF viewer.
      const w = window.open(url, '_blank');
      if (!w) toast(t('printFail'), { error: true });
    } else {
      const fr = document.createElement('iframe');
      fr.setAttribute('aria-hidden', 'true');
      fr.style.cssText = 'position:fixed;right:0;bottom:0;width:1px;height:1px;border:0;opacity:0;pointer-events:none;';
      fr.addEventListener('load', () => {
        try { fr.contentWindow.focus(); fr.contentWindow.print(); }
        catch { window.open(url, '_blank'); toast(t('printFail'), { error: true }); }
      }, { once: true });
      fr.src = url;
      document.body.appendChild(fr);
      setTimeout(() => fr.remove(), 120000);
    }
  } catch (e) {
    console.error(e);
    await showMessage(t('exportFailTitle'), t('exportFailBody'));
  } finally {
    printing = false;
    if (url) setTimeout(() => URL.revokeObjectURL(url), 180000);
  }
}
window.addEventListener('qalam:print', printDoc);

let saving = false;
const safeName = n => n.replace(/[\\/:*?"<>|\u0000-\u001f]/g, '').trim();
const fmtSize = b => (b < 1048576 ? `${Math.max(1, Math.round(b / 1024))} KB` : `${(b / 1048576).toFixed(1)} MB`);

function saveBlob(blob, name) {
  if (desktop) return desktop.export(blob, name);
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = name;
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
  return true;
}

// The saved pages drawn as pictures: one file for one page, a zip for several.
async function saveImages(bytes, format, dpi, base) {
  const task = pdfjs.getDocument({ data: bytes.slice(), isEvalSupported: false });
  const pdf = await task.promise;
  const mime = format === 'jpg' ? 'image/jpeg' : 'image/png', ext = format === 'jpg' ? 'jpg' : 'png';
  const files = [];
  try {
    for (let i = 1; i <= pdf.numPages; i++) {
      if (pdf.numPages > 1) toast(t('dl.preparing', { n: i, of: pdf.numPages }), { ms: 1200 });
      const pg = await pdf.getPage(i);
      let scale = dpi / 72;
      const vp0 = pg.getViewport({ scale });
      if (vp0.width * vp0.height > 36e6) scale *= Math.sqrt(36e6 / (vp0.width * vp0.height));
      const vp = pg.getViewport({ scale });
      const c = document.createElement('canvas');
      c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
      await pg.render({ canvasContext: c.getContext('2d'), viewport: vp, background: '#ffffff' }).promise;
      const blob = await new Promise(r => c.toBlob(r, mime, 0.92));
      if (!blob) throw new Error('encode failed');
      files.push(blob);
      c.width = c.height = 1;
    }
  } finally { pdf.destroy(); }
  if (files.length === 1) return await saveBlob(files[0], `${base}.${ext}`) && `${base}.${ext}`;
  const zip = new window.JSZip();
  const pad = String(files.length).length;
  files.forEach((b, i) => zip.file(`${base}-${String(i + 1).padStart(Math.max(2, pad), '0')}.${ext}`, b));
  const out = await zip.generateAsync({ type: 'blob' });
  return await saveBlob(out, `${base}-images.zip`) && `${base}-images.zip`;
}

// opts: { format: 'pdf' | 'png' | 'jpg', pages: [indices] (default all), level: 'balanced' | 'strong', name, dpi }
async function download(opts = {}) {
  if (saving || !state.pages.length) return;
  if (desktop && !Object.keys(opts).length) return desktop.save();
  const edition = currentEdition();
  saving = true;
  const format = opts.format || 'pdf';
  const btns = [$('downloadBtn'), $('dlMenuBtn')];
  btns.forEach(b => { b.disabled = true; });
  $('downloadBtn').setAttribute('aria-busy', 'true');
  toast(t('saving'), { ms: 1500 });
  try {
    const { bytes, warnings } = await buildPdf(edition, { pages: opts.pages, level: opts.level });
    const whole = !opts.pages || opts.pages.every((n, i) => n === i) && opts.pages.length === edition.pages.length;
    let name;
    if (format === 'pdf') {
      const typed = opts.name ? safeName(opts.name).replace(/\.pdf$/i, '') : '';
      name = typed ? `${typed}.pdf` : pdfFileName(edition);
      if (!await saveBlob(new Blob([bytes], { type: 'application/pdf' }), name)) return;
      if (!desktop && whole && edition.revision === state.history[state.cursor] && !hasPendingEdit()) { markSaved(); updateShell(); }
      const c = warnings.compressed;
      toast(c && c.count ? t('dl.savedSmall', { name, size: fmtSize(bytes.length), saved: fmtSize(c.before - c.after) }) : t('dl.savedSize', { name, size: fmtSize(bytes.length) }), { ms: 5200 });
    } else {
      const base = (opts.name ? safeName(opts.name).replace(/\.(png|jpe?g|zip)$/i, '') : '') || pdfFileName(edition).replace(/\.pdf$/i, '');
      name = await saveImages(bytes, format, opts.dpi || 150, base);
      if (!name) return;
      toast(t('saved', { name }));
    }
    reportWarnings(warnings);
  } catch (e) {
    console.error(e);
    await showMessage(t('exportFailTitle'), t('exportFailBody'));
  } finally {
    saving = false;
    $('downloadBtn').removeAttribute('aria-busy');
    btns.forEach(b => { b.disabled = !state.pages.length; });
  }
}

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

initLang();
hydrateIcons();
applyI18n();

const openSign = initSignDialog(({ signature, bytes, w, h }) => {
  if (signature) {
    const p = state.pages[viewer.currentPage] || state.pages[0];
    if (!p) return;
    const k = Math.min(0.28, p.w * 0.5 / signature.w, p.h * 0.4 / signature.h);
    placeObjectCentered(o => makeSignature({ ...signature, ...o, width: signature.width * k }), signature.w * k, signature.h * k);
    return;
  }
  const id = registerAsset(bytes, 'image/png', w, h);
  placeImageObject(id, w * 0.28, h * 0.28);
}, toast);

const ui = initUI({
  renamed: name => desktop?.changed(name),
  pickFile: () => desktop ? desktop.pick() : $('fileInput').click(),
  pickMerge: () => $('mergeInput').click(),
  pickImage: () => $('imageInput').click(),
  openSign,
  find: () => openFind(),
  print: printDoc,
  addQr: url => {
    if (!state.pages.length) return;
    try {
      const { n, bits } = buildQr(url);
      placeObjectCentered(o => makeQr({ ...o, url, n, bits }), 110, 110);
      toast(t('link.qrPlaced'), { ms: 1800 });
    } catch (e) { console.error(e); toast(t('link.qrFail'), { error: true }); }
  },
  newBlank: async () => { if (await mayReplace()) newBlank(); },
  pageNumbers: addPageNumbers,
  removePageNumbers: () => removePageNumbers(),
  pageNumberState,
  addBlank: () => { const p = addBlankAfter(viewer.currentPage); scrollToPage(state.pages.indexOf(p)); },
  download: () => download({}),
});

initViewer($('workspace'), $('pages'));
ensureStyleReady(viewer.textStyle.family, viewer.textStyle.bold, viewer.textStyle.italic); // warm the default text font, so the first text box is instant
viewer.hooks.onPasteImage = placeImageFile;
initThumbs($('thumbList'));
const openCrop = initCrop();
window.addEventListener('qalam:crop', e => openCrop(e.detail.id));
initContextMenu({ pickImage: () => $('imageInput').click(), removePageNumbers: () => removePageNumbers(), cropPage: id => openCrop(id), uncropPage: resetCrop });
initFind();
initDownload(download);
if (!desktop) initTabs({
  getView: () => ({ zoom: viewer.zoom, sx: $('workspace').scrollLeft, sy: $('workspace').scrollTop }),
  beforeSwitch: () => { endEdit(); flushNudge(); select(null); },
  afterSwitch: view => {
    syncPages(); renderThumbs(); updateShell();
    ui.rail.setEnabled(state.pages.length > 0);
    if (view) { setZoom(view.zoom); requestAnimationFrame(() => $('workspace').scrollTo(view.sx, view.sy)); }
  },
  confirmDiscard: name => confirmDialog(t('tab.discardTitle'), t('tab.discardBody', { name: (name || '').replace(/\.pdf$/i, '') }), t('discardOk')),
  release: releaseSnapshot,
  clearAll: () => { select(null); resetDocument(''); syncPages(); renderThumbs(); updateShell(); ui.rail.setEnabled(false); },
  newTabFile: () => $('fileInput').click(),
  newTabBlank: newBlank,
});
updateShell();

$('emptySample').addEventListener('click', async () => {
  const btn = $('emptySample');
  btn.disabled = true;
  try {
    const response = await fetch(new URL('../assets/field-notes.pdf', import.meta.url));
    if (!response.ok) throw new Error('sample');
    if (!state.pages.length) await openFile(new File([await response.blob()], 'AlUla.pdf', { type: 'application/pdf' }));
  } catch { toast(t('loadFailTitle'), { error: true }); }
  finally { btn.disabled = false; }
});

$('fileInput').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; openAny(f); });
$('mergeInput').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; mergeFile(f); });
$('imageInput').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; if (f) placeImageFile(f); });

// Drag and drop anywhere on the page. The window softens and a card says what the drop will do. With a
// document open on a desktop there are two cards: add the file's pages here, or open it in its own tab.
let dragDepth = 0, twoZones = false, hotZone = 1;
const hasFiles = e => e.dataTransfer && [...e.dataTransfer.types].includes('Files');
function describeDrop(e) {
  const kinds = [...(e.dataTransfer.items || [])].filter(i => i.kind === 'file').map(i => i.type || '');
  const onlyImages = kinds.length > 0 && kinds.every(k => k.startsWith('image/'));
  let title = t('dropHere'), sub = t('dropOpenSub');
  twoZones = false;
  if (state.pages.length) {
    if (onlyImages) { title = t('dropImage'); sub = t('dropImageSub'); }
    else { title = t('dropAdd'); sub = t('dropAddSub'); twoZones = multiTab(); }
  }
  $('dropTitle').textContent = title; $('dropSub').textContent = sub;
  $('dropCard2').hidden = !twoZones;
  $('dropCards').classList.toggle('two', twoZones);
  setHot(1);
}
function setHot(z) {
  hotZone = z;
  $('dropCard1').classList.toggle('hot', twoZones && z === 1);
  $('dropCard2').classList.toggle('hot', twoZones && z === 2);
}
function zoneAt(x) {
  const r1 = $('dropCard1').getBoundingClientRect(), r2 = $('dropCard2').getBoundingClientRect();
  return Math.abs(x - (r1.left + r1.width / 2)) <= Math.abs(x - (r2.left + r2.width / 2)) ? 1 : 2;
}
const showVeil = on => { $('dropVeil').classList.toggle('on', on); };
window.addEventListener('dragenter', e => { if (!hasFiles(e)) return; if (!dragDepth) describeDrop(e); dragDepth++; showVeil(true); });
window.addEventListener('dragleave', e => { if (!hasFiles(e)) return; dragDepth = Math.max(0, dragDepth - 1); if (!dragDepth) showVeil(false); });
window.addEventListener('dragover', e => {
  if (!hasFiles(e)) return;
  e.preventDefault(); e.dataTransfer.dropEffect = 'copy';
  if (twoZones) { const z = zoneAt(e.clientX); if (z !== hotZone) setHot(z); }
});
window.addEventListener('drop', e => {
  if (!hasFiles(e)) return;
  e.preventDefault();
  dragDepth = 0; showVeil(false);
  const files = [...e.dataTransfer.files];
  if (!files.length) return;
  if (!state.pages.length) { openAny(files[0]); return; }
  if (twoZones && zoneAt(e.clientX) === 2) { files.reduce((p, f) => p.then(() => openAny(f)), Promise.resolve()); return; }
  dropIntoDocument(files);
});
window.addEventListener('dragend', () => { dragDepth = 0; showVeil(false); });

if (!desktop) window.addEventListener('beforeunload', e => {
  if (hasPendingEdit() || (state.pages.length && isDirty()) || anyDirty()) { e.preventDefault(); e.returnValue = t('leaveWarn'); }
});

// Re-render page content when the language changes (placeholder text, labels)
import('./i18n.js').then(m => m.onLang(() => { syncPages(); renderThumbs(); }));

// Installed-app behavior
lockPageZoom();
if (!desktop) {
  registerWorker();
  onLaunchFiles(f => openAny(f));
}
// A file handed over from the Warraq home page (installed app, "open with")
if (!desktop && new URLSearchParams(location.search).get('handoff')) import('../sheets/js/store.js').then(async s => { const h = await s.takeHandoff(); if (h && h.blob) { history.replaceState(null, '', location.pathname); openAny(new File([h.blob], h.name || 'file.pdf')); } }).catch(() => {});
document.documentElement.classList.remove('boot');

// Test hook: lets automated checks open a PDF without the file dialog.
window.__qalam = { addPageNumbers, removePageNumbers, mergeFile, printDoc, openFile, openAny, state, viewer, exportPdf, newBlank, commit, makeText, fitWidth, fitPage, select };

if (desktop) {
  const { connect } = await import('../desktop/qalam.js');
  connect(desktop, { newBlank, openAny, openPdf, buildPdf, reportWarnings, printDoc, afterDocumentChange, currentEdition });
} else attachSwitcher(document.querySelector('.topbar .tool-label'), 'pdf');
