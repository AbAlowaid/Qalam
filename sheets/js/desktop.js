// Only loaded in a desktop frame. Document bytes stay in the editor until the
// workspace asks for an export or a recovery snapshot. No filesystem IPC here.
import { t } from './i18n.js';
import { baseName } from './util.js';

const host = window.warraqDesktop;

export function configure(app, commands, primary) {
  app.desktop = host;
  const bind = (id, run, en, ar) => Object.assign(commands.get(id), { run }, en ? { en, ar } : {});
  bind('new', () => host.create());
  bind('open', () => host.pick());
  bind('home', () => host.home(), 'Warraq home', 'الصفحة الرئيسية لوَرَّاق');
  bind('copyDoc', () => host.duplicate(), 'Duplicate in a new tab', 'نسخ في لسان جديد');
  bind(primary, () => host.save(), 'Save', 'حفظ');
  commands.delete('install');
  commands.delete('deleteDoc');
  for (const [id, cmd] of commands) {
    if (!id.startsWith('download') || id === primary) continue;
    cmd.en = cmd.en.replace(/^Download/, 'Export');
    cmd.ar = cmd.ar.replace(/^تنزيل/, 'تصدير');
  }
}

export function topBar(brand, toolLabel, dl, state) {
  state.remove(); // The workspace tracks on-disk revisions independently of web autosave.
  brand.removeAttribute('href');
  brand.setAttribute('role', 'button');
  brand.tabIndex = 0;
  brand.addEventListener('click', e => {
    e.preventDefault();
    e.stopImmediatePropagation();
    host.home();
  }, true);
  brand.onkeydown = e => {
    if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); brand.click(); }
  };
  toolLabel.title = t('Warraq home', 'الصفحة الرئيسية لوَرَّاق');
  dl.querySelector('.dl-label').textContent = t('Save', 'حفظ');
  dl.firstChild.title = t('Save', 'حفظ') + ' (' + (/Mac/.test(navigator.platform) ? '⌘S' : 'Ctrl+S') + ')';
  dl.querySelector('.split-caret').setAttribute('aria-label', t('Save and export', 'حفظ وتصدير'));
}

// A little-endian metadata length, UTF-8 JSON and concatenated binary images.
// This avoids base64 expansion and keeps editable data outside lossy Office formats.
function pack(tool, record, parts) {
  const header = new Blob([JSON.stringify({ version: 1, tool, record, sizes: parts.map(p => p.size) })]);
  const prefix = new DataView(new ArrayBuffer(4));
  prefix.setUint32(0, header.size, true);
  return new Blob([prefix, header, ...parts], { type: 'application/octet-stream' });
}

async function unpack(tool, input) {
  const invalid = () => new Error(t('Invalid recovery data.', 'بيانات الاسترداد غير صالحة.'));
  const blob = new Blob([input]); // Blob may belong to the parent frame.
  if (blob.size < 4) throw invalid();
  const length = new DataView(await blob.slice(0, 4).arrayBuffer()).getUint32(0, true);
  let offset = 4 + length;
  if (offset > blob.size) throw invalid();
  const data = JSON.parse(await blob.slice(4, offset).text());
  if (data.version !== 1 || data.tool !== tool || !Array.isArray(data.sizes) || !data.record) throw invalid();
  const parts = data.sizes.map(size => {
    if (!Number.isSafeInteger(size) || size < 0 || size > blob.size - offset) throw invalid();
    const start = offset;
    offset += size;
    return blob.slice(start, offset);
  });
  if (offset !== blob.size) throw invalid();
  return { record: data.record, parts };
}

function workbook(app, { toJSON, fromJSON, newId }) {
  return {
    workbook() {
      app.grid.saveSel();
      return new Blob([JSON.stringify({app:'daftar',version:1,name:app.meta.name,data:toJSON(app.doc)})],{type:'application/json'});
    },
    commit() {
      if (!app.commitActive()) throw new Error(t('Correct the cell before saving.', 'صحّح الخلية قبل الحفظ.'));
    },
    snapshot() {
      app.grid.saveSel();
      const e = app.editor.edit;
      const draft = e && e.text !== e.orig ? { sheet: app.wb.sheets.indexOf(e.sheet), r: e.r, c: e.c, text: e.text } : null;
      const parts = [];
      const data = toJSON(app.doc, bytes => parts.push(new Blob([bytes])) - 1);
      return pack('sheets', { data, meta: app.meta, draft }, parts);
    },
    async restore({ data, meta, draft }, parts) {
      const images = await Promise.all(parts.map(async p => new Uint8Array(await p.arrayBuffer())));
      const doc = fromJSON(data, i => {
        if (!Number.isInteger(i) || !images[i]) throw new Error(t('Missing image.', 'صورة مفقودة.'));
        return images[i];
      });
      if (draft && doc.wb.sheets[draft.sheet]) doc.wb.active = draft.sheet;
      app.loadDocument(doc, { ...meta, id: newId() });
      app.showEditor(false);
      if (draft) app.startEdit(draft.r, draft.c, { text: draft.text });
    },
  };
}

function richDocument(tool, app, { stage, present }) {
  return {
    ...(present ? { present: current => present(current ? app.ed.cur : 0) } : {}),
    commit() {
      stage?.cancelGesture();
      stage?.sync();
      app.ed.commit();
    },
    snapshot() {
      if (stage?.g?.moved) throw new Error(t('Finish dragging first.', 'أكمل السحب أولاً.'));
      stage?.sync();
      const record = app.record();
      record.updated = app.meta.updated;
      const parts = record.images.map(i => i.blob);
      record.images = record.images.map(({ blob, ...image }) => ({ ...image, type: blob.type }));
      if (stage) record.current = app.ed.cur;
      return pack(tool, record, parts);
    },
    restore(record, parts) {
      if (record.images.length !== parts.length || (stage ? !record.deck?.slides?.length : typeof record.html !== 'string')) {
        throw new Error(t('Incomplete recovery data.', 'بيانات الاسترداد ناقصة.'));
      }
      record.images.forEach((image, i) => { image.blob = parts[i].slice(0, parts[i].size, image.type); });
      app.restoreRecord(record);
      app.showEditor(false, true);
      if (stage && Number.isInteger(record.current)) app.ed.goSlide(record.current);
    },
  };
}

export function register(tool, app, files, create, print, options = {}) {
  const adapter = tool === 'sheets' ? workbook(app, options) : richDocument(tool, app, options);
  const loaded = () => host.loaded(app.meta.name);
  // Minbar delays reading the editable DOM. Invalidate pending saves immediately.
  if (tool === 'minbar') app.ed.on('typing', () => host.changed(app.meta.name));
  host.register({
    ...adapter,
    async open(file) {
      if (!await files.importFile(app, file)) throw new Error(t('Could not open the file.', 'تعذّر فتح الملف.'));
      loaded();
    },
    async create(template = 'blank') {
      await create(template);
      loaded();
    },
    async restore(blob) {
      const { record, parts } = await unpack(tool, blob);
      await adapter.restore(record, parts);
      loaded();
    },
    save() { adapter.commit(); return files.officeFile(app); },
    saved(name) {
      if (name) app.meta.name = baseName(name);
      app.meta.updated = Date.now();
      if (tool === 'sheets') { app.meta.saved = true; app.setSaveState('saved'); }
      else app.setState('saved');
      app.emit('doc');
    },
    print() { adapter.commit(); return print(); },
  });
}
