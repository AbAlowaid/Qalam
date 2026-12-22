// The editor: the open deck, the current slide, the selection and the history. Every change goes through mutate(), so it is one
// undo step; a drag or a run of typing is grouped by the caller. The stage and the panels listen for events and draw.
import * as M from './model.js';

const MAX_HISTORY = 150, MAX_CHARS = 40e6;
const toast = () => {};
export class Editor {
  constructor() {
    this.deck = M.newDeck();
    this.images = new M.Images();
    this.cur = 0;
    this.sel = [];          // ids of the selected objects on the current slide
    this.slides = [0];      // indices of the selected slides in the panel
    this.listeners = new Map();
    this.stack = []; this.at = -1; this.dirty = false; this.hold = false; this.revision = 0;
    this.timer = 0; this.maxTimer = 0;
    this.editing = null;    // { id, r, c } while text is being typed into an object or a table cell
    this.clip = null;       // the last copied objects
    this.name = '';
    this.load(M.newDeck(), new M.Images());
  }
  on(evt, fn) { let s = this.listeners.get(evt); if (!s) this.listeners.set(evt, s = new Set()); s.add(fn); return () => s.delete(fn); }
  emit(evt, a) { const s = this.listeners.get(evt); if (s) for (const f of [...s]) f(a); }

  // ---- state -------------------------------------------------------------------------------------------------------------
  get slide() { return this.deck.slides[this.cur]; }
  get count() { return this.deck.slides.length; }
  obj(id) { const s = this.slide; return s ? s.objs.find(o => o.id === id) || null : null; }
  get selected() { const s = this.slide; return s ? s.objs.filter(o => this.sel.includes(o.id)) : []; }
  load(deck, images) {
    this.deck = deck;
    if (!this.deck.slides.length) this.deck.slides.push(M.newSlide('title', this.deck));
    if (images) { if (this.images !== images) this.images.clear(); this.images = images; }
    this.cur = 0; this.sel = []; this.slides = [0]; this.editing = null;
    clearTimeout(this.timer); clearTimeout(this.maxTimer); this.maxTimer = 0;
    this.stack = [{ deck: JSON.stringify(this.deck), cur: 0, sel: [] }]; this.at = 0; this.dirty = false;
    this.emit('load'); this.emit('slide'); this.emit('selection'); this.emit('history'); this.emit('render');
  }
  swapImages(images) { const old = this.images; this.images = images; if (old !== images) old.clear(); }
  serialize() { return JSON.parse(JSON.stringify(this.deck)); }

  // ---- history -----------------------------------------------------------------------------------------------------------
  snapshot() {
    const json = JSON.stringify(this.deck);
    const top = this.stack[this.at];
    if (top && top.deck === json) { top.cur = this.cur; top.sel = [...this.sel]; return false; }
    this.stack.length = this.at + 1;
    this.stack.push({ deck: json, cur: this.cur, sel: [...this.sel] });
    let chars = 0;
    for (let i = this.stack.length - 1; i >= 0; i--) { chars += this.stack[i].deck.length; if (chars > MAX_CHARS && i > 0) { this.stack.splice(0, i); break; } }
    if (this.stack.length > MAX_HISTORY) this.stack.splice(0, this.stack.length - MAX_HISTORY);
    this.at = this.stack.length - 1;
    return true;
  }
  // The deck changed. A command commits at once; a drag or typing passes now=false and is grouped.
  touch(now = true) {
    this.dirty = true; this.revision++;
    this.emit('change');
    clearTimeout(this.timer);
    if (now) return this.commit();
    this.timer = setTimeout(() => this.commit(), 600);
    if (!this.maxTimer) this.maxTimer = setTimeout(() => this.commit(), 4000);
  }
  commit() {
    if (this.hold) return false;
    clearTimeout(this.timer); clearTimeout(this.maxTimer); this.maxTimer = 0;
    if (!this.dirty) return false;
    this.dirty = false;
    const grew = this.snapshot();
    if (grew) this.emit('history');
    return grew;
  }
  // Several changes that undo as one step.
  group(fn) {
    this.commit();
    this.hold = true;
    let r;
    try { r = fn(); } finally { this.hold = false; }
    this.dirty = true;
    this.commit();
    return r;
  }
  get canUndo() { return this.dirty || this.at > 0; }
  get canRedo() { return !this.dirty && this.at < this.stack.length - 1; }
  go(i) {
    const e = this.stack[i];
    if (!e) return;
    this.at = i;
    this.deck = JSON.parse(e.deck);
    this.cur = Math.min(Math.max(0, e.cur), this.deck.slides.length - 1);
    const ids = new Set(this.slide.objs.map(o => o.id));
    this.sel = e.sel.filter(id => ids.has(id));
    this.slides = [this.cur]; this.editing = null;
    this.revision++;
    this.emit('change'); this.emit('history'); this.emit('slide'); this.emit('selection'); this.emit('render');
  }
  undo() { this.commit(); if (this.at > 0) this.go(this.at - 1); }
  redo() { this.commit(); if (this.at < this.stack.length - 1) this.go(this.at + 1); }
  // Run a change as one undo step and tell the views.
  mutate(fn, { group = false, render = true } = {}) {
    if (!group) this.commit();
    const r = fn();
    this.touch(!group);
    if (render) this.emit('render');
    return r;
  }

  // ---- slides ------------------------------------------------------------------------------------------------------------
  select(ids, { keep = false } = {}) {
    const next = ids ? [...new Set(ids)] : [];
    const same = next.length === this.sel.length && next.every((id, i) => id === this.sel[i]);
    if (same && !keep) return;
    this.sel = next; this.emit('selection');
  }
  goSlide(i, { keepSel = false } = {}) {
    this.emit('beforeSlide');
    i = Math.min(Math.max(0, i), this.count - 1);
    this.commit();
    const changed = i !== this.cur;
    this.cur = i; this.slides = [i];
    if (!keepSel) this.sel = [];
    this.editing = null;
    if (changed || !keepSel) { this.emit('slide'); this.emit('selection'); this.emit('render'); }
  }
  selectSlides(list, primary) {
    const indices = [...new Set(list)].filter(i => Number.isInteger(i) && i >= 0 && i < this.count).sort((a, b) => a - b);
    if (!indices.length) indices.push(this.cur);
    if (!indices.includes(primary)) primary = indices.at(-1);
    if (primary !== this.cur) this.emit('beforeSlide');
    this.slides = indices;
    if (primary != null) { const was = this.cur; this.cur = primary; if (was !== primary) { this.sel = []; this.editing = null; this.emit('slide'); this.emit('selection'); this.emit('render'); } }
    this.emit('slides');
  }
  addSlide(layout = 'titleContent', at = this.cur + 1) {
    this.emit('beforeSlide');
    return this.mutate(() => {
      const s = M.newSlide(layout, this.deck);
      at = Math.min(Math.max(0, at), this.count);
      this.deck.slides.splice(at, 0, s);
      this.cur = at; this.slides = [at]; this.sel = [];
      this.emit('slide'); this.emit('selection');
      return s;
    });
  }
  duplicateSlides(indices = this.slides) {
    this.emit('beforeSlide');
    return this.mutate(() => {
      const idx = [...indices].sort((a, b) => a - b);
      const copies = idx.map(i => { const c = M.clone(this.deck.slides[i]); c.id = M.uid(); for (const o of c.objs) o.id = M.uid(); return c; });
      const at = idx[idx.length - 1] + 1;
      this.deck.slides.splice(at, 0, ...copies);
      this.cur = at; this.slides = copies.map((_, i) => at + i); this.sel = [];
      this.emit('slide'); this.emit('selection');
    });
  }
  deleteSlides(indices = this.slides) {
    this.emit('beforeSlide');
    return this.mutate(() => {
      const del = new Set(indices);
      const keep = this.deck.slides.filter((_, i) => !del.has(i));
      const first = Math.min(...indices);
      if (!keep.length) keep.push(M.newSlide('title', this.deck));
      this.deck.slides = keep;
      this.cur = Math.min(first, keep.length - 1); this.slides = [this.cur]; this.sel = []; this.editing = null;
      this.emit('slide'); this.emit('selection');
    });
  }
  // Move the selected slides so the first of them lands at index `to` (counted after they are taken out).
  moveSlides(indices, to) {
    this.emit('beforeSlide');
    return this.mutate(() => {
      const idx = [...indices].sort((a, b) => a - b);
      const moved = idx.map(i => this.deck.slides[i]);
      const rest = this.deck.slides.filter((_, i) => !idx.includes(i));
      to = Math.min(Math.max(0, to), rest.length);
      rest.splice(to, 0, ...moved);
      this.deck.slides = rest;
      this.slides = moved.map((_, i) => to + i); this.cur = to;
      this.sel = []; this.emit('selection');
      this.emit('slide');
    });
  }
  moveSlideBy(delta) {
    const idx = [...this.slides].sort((a, b) => a - b);
    const first = idx[0];
    const to = first + delta;
    if (to < 0 || to + idx.length > this.count) return;
    this.moveSlides(idx, to);
  }
  setSlides(patch, indices = this.slides) { return this.mutate(() => { for (const i of indices) { const s = this.deck.slides[i]; if (s) Object.assign(s, typeof patch === 'function' ? patch(s) : patch); } }); }
  setLayout(layout, indices = this.slides) { this.emit('beforeSlide'); return this.mutate(() => { for (const i of indices) M.applyLayout(this.deck.slides[i], layout, this.deck); this.sel = []; this.emit('selection'); }); }
  setNotes(text, index = this.cur) { const s = this.deck.slides[index]; if (!s || s.notes === text) return; s.notes = text.slice(0, 20000); this.touch(false); this.emit('notes'); }

  // ---- deck settings -----------------------------------------------------------------------------------------------------
  setTheme(id) { return this.mutate(() => { M.setTheme(this.deck, id); }); }
  setDeck(patch) { return this.mutate(() => { Object.assign(this.deck, patch); }); }
  setFooter(patch) { return this.mutate(() => { this.deck.footer = { ...this.deck.footer, ...patch }; }); }
  // Change the slide size; everything scales with the slide so the design keeps its proportions.
  setSize(key) {
    const sz = M.SIZES[key]; if (!sz) return;
    const [ow, oh] = this.deck.size;
    if (ow === sz[0] && oh === sz[1]) return;
    this.mutate(() => {
      const kx = sz[0] / ow, ky = sz[1] / oh, k = Math.min(kx, ky);
      for (const s of this.deck.slides) for (const o of s.objs) {
        o.x *= kx; o.y *= ky; o.w *= kx; o.h *= ky;
        if (o.k === 'table') { o.cw = o.cw.map(v => v * kx); o.rh = o.rh.map(v => v * ky); }
        if (o.tx && k !== 1) o.tx.z = Math.round(o.tx.z * k * 2) / 2;
      }
      this.deck.size = [...sz];
    });
  }
  // Switch the deck between left-to-right and right-to-left: the layout mirrors, so a title that sat on the left now sits on the right.
  setDirection(dir) {
    if (dir === this.deck.dir) return;
    this.mutate(() => {
      const W = this.deck.size[0];
      for (const s of this.deck.slides) for (const o of s.objs) {
        o.x = W - o.x - o.w;
        if (o.k === 'line') o.fx = !o.fx;
        if (o.rot) o.rot = (360 - o.rot) % 360;
        if (o.k === 'table') {
          for (const row of o.rows) {
            const spans = row.flatMap((cell, i) => !cell.merged && cell.cs > 1 ? [{ i, width: cell.cs }] : []);
            row.reverse();
            // A merged cell is anchored at its left edge in the physical grid.
            // After mirroring, move the anchor from the right edge to the left.
            for (const { i, width } of spans) {
              const right = row.length - 1 - i, left = right - width + 1;
              [row[left], row[right]] = [row[right], row[left]];
            }
          }
          o.cw.reverse();
          M.repairTable(o);
        }
      }
      this.deck.dir = dir;
    });
  }

  // ---- objects -----------------------------------------------------------------------------------------------------------
  add(o, { select = true } = {}) {
    return this.mutate(() => { this.slide.objs.push(o); if (select) { this.sel = [o.id]; this.emit('selection'); } return o; });
  }
  remove(ids = this.sel) {
    const set = new Set(ids);
    if (!set.size) return;
    this.mutate(() => { this.slide.objs = this.slide.objs.filter(o => !set.has(o.id)); this.sel = this.sel.filter(id => !set.has(id)); this.editing = null; this.emit('selection'); });
  }
  patch(ids, patch, opts) {
    const set = new Set(ids); if (!set.size) return;
    this.mutate(() => { for (const o of this.slide.objs) if (set.has(o.id)) { if (typeof patch === 'function') patch(o); else Object.assign(o, patch); } }, opts);
  }
  // Move and resize without a history step of their own; the caller commits when the gesture ends.
  nudge(dx, dy) {
    this.mutate(() => { for (const o of this.selected) { if (o.lock) continue; o.x += dx; o.y += dy; } }, { group: true });
  }
  order(how) {
    const set = new Set(this.sel); if (!set.size) return;
    this.mutate(() => {
      const objs = this.slide.objs, picked = objs.filter(o => set.has(o.id)), rest = objs.filter(o => !set.has(o.id));
      if (how === 'front') this.slide.objs = [...rest, ...picked];
      else if (how === 'back') this.slide.objs = [...picked, ...rest];
      else {
        const arr = [...objs];
        if (how === 'forward') { for (let i = arr.length - 2; i >= 0; i--) if (set.has(arr[i].id) && !set.has(arr[i + 1].id)) [arr[i], arr[i + 1]] = [arr[i + 1], arr[i]]; }
        else { for (let i = 1; i < arr.length; i++) if (set.has(arr[i].id) && !set.has(arr[i - 1].id)) [arr[i], arr[i - 1]] = [arr[i - 1], arr[i]]; }
        this.slide.objs = arr;
      }
    });
  }
  boxOf(o) {
    if (!o.rot) return { x: o.x, y: o.y, w: o.w, h: o.h };
    const cx = o.x + o.w / 2, cy = o.y + o.h / 2, a = o.rot * Math.PI / 180, c = Math.cos(a), s = Math.sin(a);
    const hw = (Math.abs(o.w * c) + Math.abs(o.h * s)) / 2, hh = (Math.abs(o.w * s) + Math.abs(o.h * c)) / 2;
    return { x: cx - hw, y: cy - hh, w: hw * 2, h: hh * 2 };
  }
  bounds(objs) {
    if (!objs.length) return null;
    const bs = objs.map(o => this.boxOf(o));
    const x1 = Math.min(...bs.map(b => b.x)), y1 = Math.min(...bs.map(b => b.y)), x2 = Math.max(...bs.map(b => b.x + b.w)), y2 = Math.max(...bs.map(b => b.y + b.h));
    return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
  }
  // Align to the slide when one object is chosen, to the group's own edges when several are.
  align(how) {
    const objs = this.selected.filter(o => !o.lock); if (!objs.length) return;
    const [W, H] = this.deck.size;
    const area = objs.length === 1 ? { x: 0, y: 0, w: W, h: H } : this.bounds(objs);
    this.mutate(() => {
      for (const o of objs) {
        const b = this.boxOf(o); let dx = 0, dy = 0;
        if (how === 'left') dx = area.x - b.x; else if (how === 'right') dx = area.x + area.w - (b.x + b.w); else if (how === 'center') dx = area.x + area.w / 2 - (b.x + b.w / 2);
        else if (how === 'top') dy = area.y - b.y; else if (how === 'bottom') dy = area.y + area.h - (b.y + b.h); else if (how === 'middle') dy = area.y + area.h / 2 - (b.y + b.h / 2);
        o.x += dx; o.y += dy;
      }
    });
  }
  distribute(axis) {
    const objs = this.selected.filter(o => !o.lock); if (objs.length < 3) return;
    const key = axis === 'h' ? 'x' : 'y', len = axis === 'h' ? 'w' : 'h';
    const sorted = objs.map(o => ({ o, b: this.boxOf(o) })).sort((a, b) => a.b[key] - b.b[key]);
    const first = sorted[0].b, last = sorted[sorted.length - 1].b;
    const total = last[key] + last[len] - first[key], sum = sorted.reduce((n, s) => n + s.b[len], 0), gap = (total - sum) / (sorted.length - 1);
    this.mutate(() => { let pos = first[key]; for (const s of sorted) { const d = pos - s.b[key]; s.o[key] += d; pos += s.b[len] + gap; } });
  }
  duplicate(ids = this.sel) {
    const src = this.slide.objs.filter(o => ids.includes(o.id)); if (!src.length) return;
    this.mutate(() => {
      const copies = src.map(o => { const c = M.clone(o); c.id = M.uid(); c.x += 16; c.y += 16; delete c.ph; return c; });
      this.slide.objs.push(...copies);
      this.sel = copies.map(c => c.id); this.emit('selection');
    });
  }
  // The internal clipboard keeps pictures too, so they paste into another deck.
  copy(ids = this.sel) {
    const src = this.slide.objs.filter(o => ids.includes(o.id)); if (!src.length) return null;
    const pics = new Map();
    for (const o of src) if (o.k === 'image') { const e = this.images.get(o.img); if (e) pics.set(o.img, { blob: e.blob, w: e.w, h: e.h }); }
    this.clip = { objs: M.clone(src), pics, at: Date.now() };
    return this.clip;
  }
  paste(clip = this.clip, { offset = 16 } = {}) {
    if (!clip || !clip.objs.length) return false;
    this.mutate(() => {
      const ids = [];
      for (const o of clip.objs) {
        const c = M.cleanObj(M.clone(o)); if (!c) continue;
        c.id = M.uid(); c.x += offset; c.y += offset; delete c.ph;
        if (c.k === 'image') {
          const p = clip.pics.get(c.img);
          if (p && !this.images.get(c.img)) this.images.put(c.img, p.blob, p.w, p.h);
          else if (!this.images.get(c.img)) continue;
        }
        this.slide.objs.push(c); ids.push(c.id);
      }
      this.sel = ids; this.emit('selection');
    });
    clip.objs = clip.objs.map(o => ({ ...o, x: o.x + offset, y: o.y + offset }));
    return true;
  }
  selectAll() { this.select(this.slide.objs.filter(o => !o.lock).map(o => o.id)); }
  cycle(delta) {
    const objs = this.slide.objs.filter(o => !o.lock); if (!objs.length) return;
    const i = this.sel.length ? objs.findIndex(o => o.id === this.sel[0]) : -1;
    const next = objs[(i + delta + objs.length) % objs.length];
    this.select([next.id]);
  }

  // ---- adding things -----------------------------------------------------------------------------------------------------
  center(w, h) { const [W, H] = this.deck.size; return { x: Math.round((W - w) / 2), y: Math.round((H - h) / 2) }; }
  insertText(at) {
    const w = 360, h = 56, p = at || this.center(w, h);
    const o = M.textBox(p.x, p.y, w, h, [M.para('', { dir: 'auto' })], { tx: { z: 28, va: 't' } });
    return this.add(o);
  }
  insertShape(shape, at) {
    const w = shape === 'rect' || shape === 'round' ? 240 : 180, h = shape === 'rect' || shape === 'round' ? 140 : 180, p = at || this.center(w, h);
    const o = M.shapeObj(shape, p.x, p.y, w, h, { adj: M.SHAPES[shape].adj });
    if (o.adj == null) delete o.adj;
    return this.add(o);
  }
  insertLine(kind = 'line') {
    const w = 260, h = 0, p = this.center(w, 2);
    const o = M.lineObj(p.x, p.y + 1, w, h, kind === 'arrow' ? { tl: 'arrow' } : kind === 'double' ? { hd: 'arrow', tl: 'arrow' } : {});
    return this.add(o);
  }
  insertTable(rows, cols) {
    const [W] = this.deck.size, w = Math.min(W - 120, cols * 140), h = rows * 44, p = this.center(w, h);
    return this.add(M.tableObj(rows, cols, p.x, p.y, w, h));
  }
  insertChart(chart) {
    const [W, H] = this.deck.size;
    const w = Math.min(W * 0.8, 480), h = Math.min(H * 0.8, 300);
    const p = this.center(w, h);
    const object = M.chartObj(chart, p.x, p.y, w, h);
    return object.chart ? this.add(object) : null;
  }
  async prepareImage(file) {
    const type = (file.type || '').toLowerCase();
    if (!/^image\/(png|jpeg|gif|webp|svg\+xml|bmp|avif)$/.test(type)) throw new Error('type');
    if (file.size > 40e6) throw new Error('size');
    const url = URL.createObjectURL(file);
    try {
      const img = await new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('decode')); i.src = url; });
      let w = img.naturalWidth || 300, h = img.naturalHeight || 200;
      const MAX = 2400;
      if (type === 'image/svg+xml' || type === 'image/bmp' || type === 'image/avif' || Math.max(w, h) > MAX || file.size > 6e6) {
        const k = Math.min(1, MAX / Math.max(w, h));
        if (type === 'image/svg+xml' && (!img.naturalWidth || !img.naturalHeight)) { w = 800; h = 600; }
        const cw = Math.max(1, Math.round(w * k)), ch = Math.max(1, Math.round(h * k));
        const c = document.createElement('canvas'); c.width = cw; c.height = ch;
        c.getContext('2d').drawImage(img, 0, 0, cw, ch);
        const jpeg = type === 'image/jpeg' || (type !== 'image/png' && type !== 'image/svg+xml' && file.size > 2e6);
        const blob = await new Promise(res => c.toBlob(res, jpeg ? 'image/jpeg' : 'image/png', 0.9));
        if (!blob) throw new Error('encode');
        return { blob, w: cw, h: ch };
      }
      return { blob: file, w, h };
    } finally { URL.revokeObjectURL(url); }
  }
  async insertImage(file, at) {
    const { blob, w, h } = await this.prepareImage(file);
    const id = 'i' + M.uid();
    this.images.put(id, blob, w, h);
    const [W, H] = this.deck.size;
    const k = Math.min(1, (W * 0.6) / w, (H * 0.7) / h), dw = Math.round(w * k), dh = Math.round(h * k), p = at || this.center(dw, dh);
    const o = M.imageObj(id, p.x, p.y, dw, dh, { alt: '' });
    // an empty picture placeholder takes the picture and keeps its frame
    const ph = this.selected.find(s => s.ph === 'pic') || (this.sel.length === 0 ? this.slide.objs.find(s => s.ph === 'pic') : null);
    if (ph && !at) {
      o.x = ph.x; o.y = ph.y; o.w = ph.w; o.h = ph.h; o.crop = coverCrop(w, h, ph.w, ph.h);
      return this.mutate(() => { const i = this.slide.objs.indexOf(ph); this.slide.objs.splice(i, 1, o); this.sel = [o.id]; this.emit('selection'); return o; });
    }
    return this.add(o);
  }
  // Replace the picture an image object shows, keeping its frame.
  async replaceImage(o, file) {
    const { blob, w, h } = await this.prepareImage(file);
    const id = 'i' + M.uid();
    this.images.put(id, blob, w, h);
    this.patch([o.id], x => { x.img = id; x.crop = coverCrop(w, h, x.w, x.h); });
  }
  fitImage(o, mode) {
    const e = this.images.get(o.img); if (!e) return;
    this.patch([o.id], x => {
      if (mode === 'fill') x.crop = coverCrop(e.w, e.h, x.w, x.h);
      else if (mode === 'fit') { x.crop = null; const k = Math.min(x.w / e.w, x.h / e.h); const nw = e.w * k, nh = e.h * k; x.x += (x.w - nw) / 2; x.y += (x.h - nh) / 2; x.w = nw; x.h = nh; }
      else if (mode === 'original') { x.crop = null; const cx = x.x + x.w / 2, cy = x.y + x.h / 2; const [W, H] = this.deck.size; const k = Math.min(1, (W * 0.9) / e.w, (H * 0.9) / e.h); x.w = e.w * k; x.h = e.h * k; x.x = cx - x.w / 2; x.y = cy - x.h / 2; }
    });
  }

  // ---- formatting the text of whole objects ------------------------------------------------------------------------------
  // Text containers of an object: its own text, or every cell of a table.
  targets(o) {
    if (o.k === 'table') return o.rows.flat().filter(c => !c.merged).map(c => ({ cell: c, p: c.p }));
    return o.tx ? [{ tx: o.tx, p: o.tx.p }] : [];
  }
  // patch: character keys b i u s c z f h a, or paragraph keys al dir bu lv ls sb sa
  format(patch, ids = this.sel) {
    const objs = this.slide.objs.filter(o => ids.includes(o.id)); if (!objs.length) return;
    const CH = ['b', 'i', 'u', 's', 'c', 'z', 'f', 'h', 'a'], PA = ['al', 'dir', 'bu', 'lv', 'ls', 'sb', 'sa'];
    this.mutate(() => {
      for (const o of objs) {
        for (const t of this.targets(o)) {
          for (const k of CH) if (k in patch) {
            const v = patch[k];
            // size, colour, font, bold and italic live on the object so empty text keeps them; the rest on each run
            if (o.k !== 'table' && (k === 'z' || k === 'c' || k === 'f' || k === 'b' || k === 'i')) t.tx[k] = k === 'b' || k === 'i' ? !!v : v;
            else if (o.k === 'table' && ['z', 'c', 'f', 'b', 'i'].includes(k)) {
              // Explicit cell formatting must override the automatic header style as well.
              const value = k === 'b' || k === 'i' ? !!v : v;
              (t.cell.style ||= {})[k] = value;
              if (k !== 'i') o.tx[k] = value;
            }
            for (const p of t.p) for (const r of p.r) { if (k === 'z' || k === 'c' || k === 'f' || k === 'b' || k === 'i') delete r[k]; else if (v) r[k] = v; else delete r[k]; }
          }
          for (const k of PA) if (k in patch) for (const p of t.p) { const v = patch[k]; if (v == null || v === '' || v === 0 && k !== 'lv') delete p[k]; else p[k] = v; }
        }
      }
    });
  }
  // The look of the text in the selection, for the toolbar.
  formatState() {
    const o = this.selected[0];
    const s = { b: false, i: false, u: false, s: false, c: null, z: null, f: '', h: null, al: 'start', dir: 'auto', bu: null, lv: 0, a: null };
    if (!o) return s;
    const tx = o.k === 'table' ? M.tableCellStyle(o, o.rows[0][0], 0) : o.tx;
    if (!tx) return s;
    const p0 = o.k === 'table' ? (o.rows[0][0].p[0] || { r: [] }) : (tx.p[0] || { r: [] });
    const r0 = p0.r[0] || {};
    s.b = r0.b != null ? r0.b : !!tx.b; s.i = r0.i != null ? r0.i : !!tx.i; s.u = !!r0.u; s.s = !!r0.s;
    s.c = r0.c || tx.c; s.z = r0.z || tx.z; s.f = r0.f || tx.f || '@body'; s.h = r0.h || null; s.a = r0.a || null;
    s.al = p0.al || 'start'; s.dir = p0.dir || 'auto'; s.bu = p0.bu || null; s.lv = p0.lv || 0;
    return s;
  }
  stats() { return { slides: this.count, words: M.words(this.deck) }; }
}
export function coverCrop(iw, ih, fw, fh) {
  const ir = iw / ih, fr = fw / fh;
  if (Math.abs(ir - fr) < 0.01) return null;
  if (ir > fr) { const k = (1 - fr / ir) / 2; return { l: k, r: k, t: 0, b: 0 }; }
  const k = (1 - ir / fr) / 2; return { l: 0, r: 0, t: k, b: k };
}
void toast;
