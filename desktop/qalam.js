// One live Qalam editor per desktop document. The editable recovery record is
// private to Warraq. PDF export flattens drawings, so it cannot serve as recovery.
import { state, on, initHistory, resetDocument, markSaved } from '../js/store.js';
import { viewer, setZoom, hasPendingEdit } from '../js/viewer.js';
import { registerCustomFont, registerEmbedded, FAMILIES, loadFontBytes } from '../js/fonts.js';
import { pdfFileName } from '../js/export.js';
import { kindOf } from '../js/convert/index.js';
import { t } from '../js/i18n.js';
import { updateShell } from '../js/ui.js';

const workspace = document.getElementById('workspace');
const check = condition => { if (!condition) throw new Error(t('loadFailBody')); };
const magic = 0x514c4d31; // QLM1, followed by a big-endian uint32 metadata length.
const maxMetadata = 64 * 1024 * 1024;
const binaries = new WeakMap();

// History contains only committed edits. Overlay a pending text edit without
// blurring the field, committing a drag preview, or breaking composition.
function content() {
  const revision = state.history[state.cursor];
  if (!hasPendingEdit()) return revision;
  const { obj, pv, shape } = viewer.editing;
  const items = revision.objects[pv.id].slice();
  const index = items.findIndex(o => o.id === obj.id);
  if (index < 0) items.push(structuredClone(obj));
  else if (!obj.text.trim() && !obj.replaces && !shape) items.splice(index, 1);
  else items[index] = structuredClone(obj);
  return { pages: revision.pages, objects: { ...revision.objects, [pv.id]: items } };
}

async function snapshot() {
  const { name, nameCustom, docs, assets } = state;
  const { pages, objects } = content();
  const parts = [];
  const add = bytes => {
    // Source PDFs, fonts and pictures are immutable outside history. Reuse
    // blobs across snapshots, keeping raw bytes out of the JSON header.
    if (!binaries.has(bytes)) binaries.set(bytes, new Blob([bytes]));
    return parts.push(binaries.get(bytes)) - 1;
  };
  const metadata = {
    name, nameCustom, pages, objects,
    view: { zoom: viewer.zoom, x: workspace.scrollLeft, y: workspace.scrollTop },
    sources: [], images: [], fonts: [],
  };
  const imageIds = new Set(), families = new Set();
  for (const p of pages) {
    for (const o of objects[p.id]) {
      if (o.asset) imageIds.add(o.asset);
      if (o.origAsset) imageIds.add(o.origAsset);
      if (o.family) families.add(o.family);
      if (o.replaces?.family) families.add(o.replaces.family);
    }
  }
  for (const id of new Set(pages.map(p => p.docId).filter(Boolean))) {
    const doc = docs.get(id);
    metadata.sources.push({ id, name: doc.name, part: add(doc.bytes) });
  }
  for (const id of imageIds) {
    const { bytes, mime, w, h } = assets.get(id);
    metadata.images.push({ id, mime, w, h, part: add(bytes) });
  }
  for (const id of families) {
    const f = FAMILIES[id];
    if (!f?.custom && !f?.embedded) continue;
    const files = {};
    for (const [cut, file] of Object.entries(f.files)) {
      if (cut === 'r' && f.embedded && Object.keys(f.files).length > 1) continue;
      files[cut] = add(await loadFontBytes(file));
    }
    metadata.fonts.push({ id, files, name: f.name, script: f.script, kind: f.kind, fallback: f.fallback });
  }
  metadata.sizes = parts.map(part => part.size);
  const json = new TextEncoder().encode(JSON.stringify(metadata, function (key, value) {
    if (key === 'url' && this.type === 'image') return undefined;
    return value;
  }));
  check(json.length <= maxMetadata);
  const prefix = new DataView(new ArrayBuffer(8));
  prefix.setUint32(0, magic);
  prefix.setUint32(4, json.length);
  return new Blob([prefix, json, ...parts], { type: 'application/x-warraq-qalam' });
}

async function recoverFonts(fonts, parts, objects) {
  const ids = new Map();
  for (const f of fonts) {
    const files = {};
    for (const [cut, part] of Object.entries(f.files)) {
      check(['r', 'b', 'i', 'bi'].includes(cut));
      files[cut] = await parts[part].arrayBuffer();
    }
    let id;
    if (f.fallback) {
      const cut = Object.keys(files)[0];
      const bytes = new Uint8Array(files[cut]);
      check(Object.hasOwn(FAMILIES, f.fallback) && !FAMILIES[f.fallback].embedded);
      id = await registerEmbedded(f.name, bytes, window.fontkit.create(bytes), {
        family: f.fallback, bold: cut.includes('b'), italic: cut.includes('i'),
      });
    } else {
      check(files.r);
      id = registerCustomFont({ name: f.name, script: f.script, kind: f.kind, files });
    }
    check(id);
    ids.set(f.id, id);
  }
  for (const items of Object.values(objects)) {
    for (const o of items) {
      if (ids.has(o.family)) o.family = ids.get(o.family);
      if (ids.has(o.replaces?.family)) o.replaces.family = ids.get(o.replaces.family);
    }
  }
}

async function restore(blob, env) {
  check(blob.size >= 8 && !state.pages.length);
  const prefix = new DataView(await blob.slice(0, 8).arrayBuffer());
  const length = prefix.getUint32(4);
  check(prefix.getUint32(0) === magic && length <= maxMetadata && length + 8 <= blob.size);
  const meta = JSON.parse(await blob.slice(8, length + 8).text());
  const { pages, objects, view } = meta;
  check(typeof meta.name === 'string' && Array.isArray(pages) && pages.length);
  check([view.zoom, view.x, view.y].every(Number.isFinite));
  let offset = length + 8;
  const parts = meta.sizes.map(size => {
    check(Number.isSafeInteger(size) && size > 0 && offset + size <= blob.size);
    const start = offset;
    offset += size;
    return blob.slice(start, offset);
  });
  check(offset === blob.size);
  const docs = new Map(), assets = new Map();
  try {
    for (const src of meta.sources) {
      const bytes = new Uint8Array(await parts[src.part].arrayBuffer());
      const opened = await env.openPdf(bytes, src.name, { silent: true });
      check(opened);
      docs.set(src.id, { ...opened.record, id: src.id });
    }
    for (const img of meta.images) {
      check(['image/png', 'image/jpeg'].includes(img.mime));
      const bytes = new Uint8Array(await parts[img.part].arrayBuffer());
      const url = URL.createObjectURL(new Blob([bytes], { type: img.mime }));
      assets.set(img.id, { bytes, url, mime: img.mime, w: img.w, h: img.h });
    }
    for (const p of pages) {
      check(/^p[a-z0-9]+$/.test(p.id) && Array.isArray(objects[p.id]));
      check([p.w, p.h].every(n => Number.isFinite(n) && n > 0));
      if (p.docId) check(Number.isInteger(p.src) && p.src >= 0 && p.src < docs.get(p.docId)?.pdf.numPages);
      for (const o of objects[p.id]) if (o.type === 'image') check(assets.has(o.asset));
    }
    await recoverFonts(meta.fonts, parts, objects);
  } catch (error) {
    for (const d of docs.values()) d.pdf.destroy();
    for (const a of assets.values()) URL.revokeObjectURL(a.url);
    throw error;
  }
  resetDocument(meta.name);
  Object.assign(state, { docs, assets, pages, objects, nameCustom: !!meta.nameCustom });
  initHistory();
  state.savedCursor = -1;
  env.afterDocumentChange(false);
  setZoom(view.zoom);
  requestAnimationFrame(() => workspace.scrollTo(view.x, view.y));
}

export function connect(host, env) {
  let committing = false;
  let pending;
  on('change', () => { if (!committing) host.changed(state.name); });
  const edit = viewer.hooks.onEditText;
  viewer.hooks.onEditText = obj => { edit(obj); host.changed(state.name); };
  document.querySelector('.topbar .brand').addEventListener('click', e => {
    e.preventDefault();
    host.home();
  });
  host.register({
    async open(file) {
      check(!state.pages.length);
      if (!kindOf(file) || kindOf(file) === 'legacy') throw new Error(t('notSupported'));
      await env.openAny(file);
      check(state.pages.length);
    },
    create() { check(!state.pages.length); env.newBlank(); },
    snapshot,
    async restore(blob) {
      await restore(blob, env);
      host.loaded(state.name);
    },
    async save() {
      // Typing already notified the host. Committing the same text as one undo
      // step should not make the in-flight write appear to be a stale revision.
      committing = true;
      let edition;
      try { edition = env.currentEdition(); } finally { committing = false; }
      pending = edition.revision;
      const { bytes, warnings } = await env.buildPdf(edition);
      env.reportWarnings(warnings);
      return new File([bytes], pdfFileName(edition), { type: 'application/pdf' });
    },
    saved(name) {
      if (pending !== state.history[state.cursor] || hasPendingEdit()) return;
      if (name && /\.pdf$/i.test(name)) { state.name = name; state.nameCustom = true; }
      markSaved();
      updateShell();
    },
    print: env.printDoc,
  });
}
