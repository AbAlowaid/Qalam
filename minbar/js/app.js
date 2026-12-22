// The open presentation: its identity, where it came from, and when it was saved. No interface in here.
// Three things are kept apart on purpose: the source file's own details (name, size, modified time), when the person last
// edited here, and when a copy was last stored on this device. A save only counts for the edit it was made from.
import * as M from './model.js';
import { saveDeck, loadDeck, deleteDeck, newId } from './store.js';
import { TEMPLATES, templateById } from './templates.js';
import { debounce } from '../../sheets/js/util.js';

const txt = (v, n) => (typeof v === 'string' ? v.replace(/[\u0000-\u001F]/g, '').slice(0, n) : '');

export class App {
  constructor(ed) {
    this.ed = ed;
    this.meta = null;
    this.state = 'saved';
    this.token = 0; // a later open or switch cancels an earlier one that is still loading
    this.rev = 0;
    this.listeners = new Map();
    this.autosave = debounce(() => this.persist(), 800);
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
  begin() { this.autosave.cancel(); return ++this.token; }
  // Starting to replace the open presentation. A later request cancels an earlier one that is still saving or loading; returns 0 when this one lost.
  async enter() {
    const my = ++this.token;
    if (!await this.prepareSwitch()) return 0;
    if (my !== this.token) return 0;
    this.autosave.cancel();
    return my;
  }
  show(deck, images, meta) {
    this.meta = { id: meta.id || newId(), name: meta.name || '', created: meta.created || Date.now(), updated: meta.updated || 0, edited: meta.edited || null, source: meta.source || null, pristine: !!meta.pristine };
    this.rev++;
    this.ed.load(deck, images);
    this.ed.name = this.meta.name;
    this.setState('saved');
    this.emit('doc'); this.emit('open');
  }
  async newDeck(tplId = 'blank', lang = 'en') {
    const my = await this.enter();
    if (!my) return false;
    const tp = templateById(tplId);
    const deck = tp.build(lang === 'ar');
    this.show(deck, new M.Images(), { name: tp.id === 'blank' ? '' : (lang === 'ar' ? tp.ar : tp.en), pristine: tp.id === 'blank' });
    this.setState('dirty');
    return this.persist();
  }
  async openStored(id) {
    if (this.meta && this.meta.id === id) { this.token++; return true; } // asking for the open presentation cancels an earlier open that is still loading
    const my = await this.enter();
    if (!my) return false;
    if (this.meta && this.meta.id === id) return true;
    const rec = await loadDeck(id);
    if (my !== this.token || !rec || !rec.deck) return false;
    return this.restoreRecord(rec);
  }
  restoreRecord(rec) {
    const images = new M.Images();
    for (const i of Array.isArray(rec.images) ? rec.images : []) {
      if (i && typeof i.id === 'string' && i.blob instanceof Blob && /^image\/(png|jpeg|gif|webp|svg\+xml|bmp|avif)$/.test(i.blob.type)) images.put(i.id, i.blob, +i.w || 0, +i.h || 0);
    }
    const deck = M.cleanDeck(rec.deck, document.documentElement.lang);
    for (const s of deck.slides) s.objs = s.objs.filter(o => o.k !== 'image' || images.get(o.img));
    this.meta = { id: rec.id, name: txt(rec.name, 120), created: rec.created || Date.now(), updated: rec.updated || 0, edited: rec.edited || null, source: rec.source && typeof rec.source === 'object' ? { name: txt(rec.source.name, 200), size: +rec.source.size || 0, modified: +rec.source.modified || 0, format: txt(rec.source.format, 12) } : null, pristine: false };
    this.rev++;
    this.ed.load(deck, images);
    this.ed.name = this.meta.name;
    this.setState('saved');
    this.emit('doc'); this.emit('open');
    return true;
  }
  // A file the person opened. The deck and images come from a reader; nothing is stored until it is shown.
  async openFile({ deck, images, name, source }) {
    if (!await this.enter()) return false;
    this.show(M.cleanDeck(deck, document.documentElement.lang), images || new M.Images(), { name, source });
    this.setState('dirty');
    return this.persist();
  }

  // ---- saving ----
  record() {
    const m = this.meta, ed = this.ed;
    const deck = ed.serialize();
    const images = [];
    for (const id of M.usedImages(deck)) { const e = ed.images.get(id); if (e) images.push({ id, blob: e.blob, w: e.w, h: e.h }); }
    return { id: m.id, name: m.name, created: m.created, updated: Date.now(), edited: m.edited, source: m.source, deck, images, slides: deck.slides.length, words: M.words(deck), dir: deck.dir, preview: M.deckTitle(deck) };
  }
  async persist() {
    const m = this.meta;
    if (!m || this.desktop) return true;
    this.autosave.cancel();
    const rev = this.rev;
    this.ed.commit();
    this.setState('saving');
    const rec = this.record();
    const ok = await saveDeck(rec);
    // The write covers only what was serialized above. If the person kept working, a later save is still due.
    if (this.meta !== m) return ok;
    if (ok) m.updated = rec.updated;
    if (rev !== this.rev) { this.setState('dirty'); if (ok) this.autosave(); return ok; }
    this.setState(ok ? 'saved' : 'error');
    this.emit('doc');
    return ok;
  }
  // An empty presentation nobody touched is not worth keeping.
  isEmpty() {
    const d = this.ed.deck;
    return d.slides.length <= 1 && d.slides.every(s => !s.notes && s.objs.every(o => (o.k === 'text' || o.k === 'shape') && !M.hasText(o.tx)));
  }
  // Called before another presentation replaces this one, or the page is left.
  async prepareSwitch() {
    if (!this.meta) return true;
    this.ed.commit();
    if (this.meta.pristine && this.isEmpty()) {
      await deleteDeck(this.meta.id);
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
    if (!await deleteDeck(id)) return false;
    this.autosave.cancel();
    this.meta = null; this.setState('saved'); this.begin();
    this.emit('close');
    return true;
  }
}
export { TEMPLATES };
