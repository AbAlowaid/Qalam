// The open document: its identity, where it came from, and when it was saved. No interface in here.
// Three things are kept apart on purpose: the source file's own details (name, size, modified time), when the person last
// edited here, and when a copy was last stored on this device. A save only counts for the edit it was made from.
import { Images, defaultSettings, PAGE_SIZES, countWords, plainText } from './model.js';
import { cleanFont } from './fonts.js';
import { cleanHf } from './headerfooter.js';
import { saveDoc, loadDoc, deleteDoc, newId } from './store.js';
import { TEMPLATES } from './templates.js';
import { debounce } from '../../sheets/js/util.js';

const num = (v, lo, hi, d) => { v = +v; return Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d; };
const txt = (v, n) => (typeof v === 'string' ? v.replace(/[\u0000-\u001F]/g, '').slice(0, n) : '');
// Header and footer settings. A document saved before headers could hold text turns plain text into paragraphs and the old
// "show page numbers" switch into a centred {page} line in the footer.
function hfSettings(s) {
  let footer = cleanHf(s.footer);
  if (s.pageNumbers && !/\{page\}/.test(footer)) footer += '<p dir="auto" style="text-align:center">{page}</p>';
  return {
    header: cleanHf(s.header), footer: cleanHf(footer), headerFirst: cleanHf(s.headerFirst), footerFirst: cleanHf(s.footerFirst),
    hfFirst: !!s.hfFirst, hfSize: num(s.hfSize, 6, 24, 10),
  };
}
// Settings come from storage or from a file, so every field is checked.
export function cleanSettings(raw, lang = 'en') {
  const d = defaultSettings(lang), s = raw && typeof raw === 'object' ? raw : {};
  const pg = s.page && typeof s.page === 'object' ? s.page : {};
  const m = Array.isArray(s.margins) ? s.margins : d.margins;
  return {
    dir: s.dir === 'rtl' || s.dir === 'ltr' ? s.dir : d.dir,
    size: num(s.size, 6, 96, d.size), font: cleanFont(s.font) || d.font,
    lineHeight: num(s.lineHeight, 0.8, 4, d.lineHeight), spaceAfter: num(s.spaceAfter, 0, 144, d.spaceAfter),
    page: { size: typeof pg.size === 'string' && PAGE_SIZES[pg.size] ? pg.size : (pg.size === 'Custom' ? 'Custom' : d.page.size), w: num(pg.w, 144, 3000, d.page.w), h: num(pg.h, 144, 3000, d.page.h), landscape: !!pg.landscape },
    margins: [0, 1, 2, 3].map(i => num(m[i], 0, 400, 72)),
    ...hfSettings(s), lang: s.lang === 'ar' ? 'ar' : 'en',
  };
}

export class App {
  constructor(ed) {
    this.ed = ed;
    this.meta = null;
    this.state = 'saved';
    this.token = 0; // a later open or switch cancels an earlier one that is still loading
    this.rev = 0;
    this.listeners = new Map();
    this.autosave = debounce(() => this.persist(), 700);
    ed.on('change', () => this.edited());
  }
  on(evt, fn) { let s = this.listeners.get(evt); if (!s) this.listeners.set(evt, s = new Set()); s.add(fn); return () => s.delete(fn); }
  emit(evt, a) { const s = this.listeners.get(evt); if (s) for (const f of [...s]) f(a); }
  get open() { return !!this.meta; }
  setState(s) { if (this.state !== s) { this.state = s; this.emit('savestate', s); } }
  edited() {
    if (!this.meta) return;
    this.rev++;
    this.meta.edited = Date.now();
    this.meta.pristine = false;
    this.setState('dirty');
    if (this.desktop) this.desktop.changed(this.meta.name);
    else this.autosave();
  }
  setName(name) {
    if (!this.meta) return;
    this.meta.name = txt(name, 120).trim();
    this.rev++;
    this.meta.edited = Date.now();
    this.meta.pristine = false;
    this.setState('dirty');
    this.emit('doc');
    if (this.desktop) this.desktop.changed(this.meta.name);
    else this.autosave();
  }

  // ---- opening ----
  begin() { this.autosave.cancel(); return ++this.token; }
  // Starting to replace the open document. A later request cancels an earlier one that is still saving or loading; returns 0 when this one lost.
  async enter() {
    const my = ++this.token;
    if (!await this.prepareSwitch()) return 0;
    if (my !== this.token) return 0;
    this.autosave.cancel();
    return my;
  }
  show(nodes, settings, meta) {
    const ed = this.ed;
    this.meta = { id: meta.id || newId(), name: meta.name || '', created: meta.created || Date.now(), updated: meta.updated || 0, edited: meta.edited || null, source: meta.source || null, pristine: !!meta.pristine };
    this.rev++;
    ed.label = this.meta.name;
    ed.setContent(nodes, settings);
    this.setState('saved');
    this.emit('doc'); this.emit('open');
  }
  async newDoc(tplId = 'blank', lang = 'en') {
    const my = await this.enter();
    if (!my) return false;
    const tp = TEMPLATES.find(x => x.id === tplId) || TEMPLATES[0];
    const built = tp.build(lang === 'ar');
    this.ed.swapImages(new Images());
    this.show(built.blocks, built.settings, { name: tp.id === 'blank' ? '' : (lang === 'ar' ? tp.ar : tp.en), pristine: tp.id === 'blank' });
    this.setState('dirty');
    return this.persist();
  }
  async openStored(id) {
    if (this.meta && this.meta.id === id) { this.token++; return true; } // asking for the open document cancels an earlier open that is still loading
    const my = await this.enter();
    if (!my) return false;
    if (this.meta && this.meta.id === id) return true;
    const rec = await loadDoc(id);
    if (my !== this.token || !rec || typeof rec.html !== 'string') return false;
    return this.restoreRecord(rec);
  }
  restoreRecord(rec) {
    const images = new Images();
    for (const i of Array.isArray(rec.images) ? rec.images : []) {
      if (i && typeof i.id === 'string' && i.blob instanceof Blob && /^image\/(png|jpeg|gif|webp)$/.test(i.blob.type)) images.put(i.id, i.blob, +i.w || 0, +i.h || 0);
    }
    this.ed.swapImages(images);
    const settings = cleanSettings(rec.settings, document.documentElement.lang);
    this.ed.label = txt(rec.name, 120);
    this.ed.setHTML(rec.html, settings);
    this.meta = { id: rec.id, name: txt(rec.name, 120), created: rec.created || Date.now(), updated: rec.updated || 0, edited: rec.edited || null, source: rec.source && typeof rec.source === 'object' ? { name: txt(rec.source.name, 200), size: +rec.source.size || 0, modified: +rec.source.modified || 0, format: txt(rec.source.format, 12) } : null, pristine: false };
    this.rev++;
    this.setState('saved');
    this.emit('doc'); this.emit('open');
    return true;
  }
  // A file the person opened. The nodes and images come from a reader; nothing is stored until it is shown.
  async openFile({ nodes, settings, images, name, source }) {
    if (!await this.enter()) return false;
    this.ed.swapImages(images || new Images());
    this.show(nodes, cleanSettings(settings, document.documentElement.lang), { name, source });
    this.setState('dirty');
    return this.persist();
  }

  // ---- saving ----
  record() {
    const m = this.meta, ed = this.ed;
    const html = ed.serialize();
    const used = new Set([...html.matchAll(/ data-id="([^"]+)"/g)].map(x => x[1]));
    const images = [];
    for (const id of used) { const e = ed.images.get(id); if (e) images.push({ id, blob: e.blob, w: e.w, h: e.h }); }
    const text = plainText(ed.page);
    return { id: m.id, name: m.name, created: m.created, updated: Date.now(), edited: m.edited, source: m.source, html, settings: ed.settings, images, words: countWords(text), preview: text.replace(/\s+/g, ' ').trim().slice(0, 140) };
  }
  async persist() {
    const m = this.meta;
    if (!m || this.desktop) return true;
    this.autosave.cancel();
    const rev = this.rev;
    this.ed.commit();
    this.setState('saving');
    const rec = this.record();
    const ok = await saveDoc(rec);
    // The write covers only what was serialized above. If the person kept typing, a later save is still due.
    if (this.meta !== m) return ok;
    if (ok) m.updated = rec.updated;
    if (rev !== this.rev) { this.setState('dirty'); if (ok) this.autosave(); return ok; }
    this.setState(ok ? 'saved' : 'error');
    this.emit('doc');
    return ok;
  }
  // Called before another document replaces this one, or the page is left.
  async prepareSwitch() {
    if (!this.meta) return true;
    this.ed.commit();
    if (this.meta.pristine && !plainText(this.ed.page).trim() && !this.ed.page.querySelector('img,table,hr')) {
      await deleteDoc(this.meta.id);
      this.meta = null; this.setState('saved');
      return true;
    }
    if (this.state === 'saved') return true;
    return this.persist();
  }
  async close() {
    if (!await this.prepareSwitch()) return false;
    this.begin();
    this.meta = null;
    this.emit('close');
    return true;
  }
  async remove() {
    if (!this.meta) return true;
    const id = this.meta.id;
    if (!await deleteDoc(id)) return false;
    this.autosave.cancel();
    this.meta = null; this.setState('saved'); this.begin();
    this.emit('close');
    return true;
  }
}
