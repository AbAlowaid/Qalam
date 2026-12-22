// The stage: the current slide drawn large, with selection handles, snapping guides, direct text editing and zoom.
// Dragging changes the model directly and only touches the DOM; the gesture is one undo step, and Escape puts everything back.
import { renderSlide, objEl, fitAll, fitOne, readParas, renumber } from './render.js';
import * as M from './model.js';

const ZOOM_MIN = 0.1, ZOOM_MAX = 4;
const HANDLES = { nw: [0, 0, -1, -1], n: [0.5, 0, 0, -1], ne: [1, 0, 1, -1], w: [0, 0.5, -1, 0], e: [1, 0.5, 1, 0], sw: [0, 1, -1, 1], s: [0.5, 1, 0, 1], se: [1, 1, 1, 1] };
const CURSOR = { nw: 'nwse-resize', se: 'nwse-resize', ne: 'nesw-resize', sw: 'nesw-resize', n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize' };
const div = (cls, parent) => { const d = document.createElement('div'); d.className = cls; if (parent) parent.append(d); return d; };
const rotate = (x, y, deg) => { const a = deg * Math.PI / 180, c = Math.cos(a), s = Math.sin(a); return [x * c - y * s, x * s + y * c]; };
const rgbHex = css => { const m = /rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)(?:[ ,/]+([\d.]+))?/.exec(css || ''); if (!m || (m[4] !== undefined && +m[4] === 0)) return null; return M.rgbToHex(+m[1], +m[2], +m[3]); };
const weightOf = cs => { const w = parseInt(cs.fontWeight, 10); return Number.isFinite(w) ? w : (cs.fontWeight === 'bold' ? 700 : 400); };

export class Stage {
  constructor(ed, host) {
    this.ed = ed; this.host = host;
    this.sizer = div('sizer', host); this.wrap = div('paper-wrap', this.sizer);
    this.overlay = div('overlay', this.wrap);
    this.bar = null;          // a small action bar above the selection, supplied by the page
    this.slideEl = null;
    this.zoom = 1; this.fit = true; this.left = 0; this.top = 0; this.pad = 24;
    this.g = null;            // the gesture in progress
    this.edit = null;         // { id, r, c, box, tx, fit, dirty }
    this.guides = [];
    this.pointers = new Map();
    this.onContext = null; this.onEditChange = null;
    this.raf = 0;
    host.setAttribute('tabindex', '-1');
    this.bind();
    new ResizeObserver(() => { if (this.fit) this.fitNow(); else this.apply(); }).observe(host);
    // Finish while IDs and text still belong to the old slide. The new
    // slide may reuse the same object IDs, or contain no text at all.
    ed.on('beforeSlide', () => {
      this.cancelGesture();
      if (this.edit) this.endEdit(true, false);
    });
    ed.on('render', () => this.render());
    ed.on('selection', () => { this.drawSelection(); });
    ed.on('slide', () => { if (this.fit) this.fitNow(); });
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => this.refit());
    if (document.fonts) document.fonts.addEventListener && document.fonts.addEventListener('loadingdone', () => this.refit());
  }
  get deck() { return this.ed.deck; }
  get scale() { return this.zoom; }

  // ---- layout and zoom ---------------------------------------------------------------------------------------------------
  apply() {
    const [W, H] = this.deck.size, c = this.host, z = this.zoom;
    this.pad = c.clientWidth < 560 ? 10 : 24;
    const sw = W * z, sh = H * z;
    const w = Math.max(c.clientWidth, sw + 2 * this.pad), h = Math.max(c.clientHeight, sh + 2 * this.pad);
    this.sizer.style.width = w + 'px'; this.sizer.style.height = h + 'px';
    this.left = (w - sw) / 2; this.top = (h - sh) / 2;
    Object.assign(this.wrap.style, { width: W + 'px', height: H + 'px', left: this.left + 'px', top: this.top + 'px', transform: `scale(${z})` });
    this.overlay.style.setProperty('--inv', String(1 / z));
    this.drawSelection();
    this.ed.emit('zoom');
  }
  fitZoom() {
    const [W, H] = this.deck.size, c = this.host, pad = c.clientWidth < 560 ? 10 : 24;
    const barRoom = c.clientWidth < 560 ? 44 : 0; // room for the action bar below the slide on a phone
    return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.min((c.clientWidth - 2 * pad) / W, (c.clientHeight - 2 * pad - barRoom) / H)));
  }
  fitNow() { this.fit = true; this.zoom = Math.round(this.fitZoom() * 1000) / 1000; this.apply(); }
  refit() { if (this.fit) this.fitNow(); this.fitText(); }
  setZoom(z, cx, cy) {
    z = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(z * 100) / 100));
    if (Math.abs(z - this.zoom) < 0.001) return;
    const c = this.host, r = c.getBoundingClientRect();
    if (cx === undefined) { cx = r.left + r.width / 2; cy = r.top + r.height / 2; }
    const px = (c.scrollLeft + cx - r.left - this.left) / this.zoom, py = (c.scrollTop + cy - r.top - this.top) / this.zoom;
    this.fit = false; this.zoom = z; this.apply();
    c.scrollLeft = px * z + this.left - (cx - r.left); c.scrollTop = py * z + this.top - (cy - r.top);
  }
  toSlide(cx, cy) {
    const r = this.slideEl ? this.slideEl.getBoundingClientRect() : this.wrap.getBoundingClientRect();
    return [(cx - r.left) / this.zoom, (cy - r.top) / this.zoom];
  }

  // ---- drawing -----------------------------------------------------------------------------------------------------------
  ctx() { return { images: this.ed.images, mode: 'edit', editing: this.edit && this.edit.id, index: this.ed.cur, total: this.ed.count, lang: document.documentElement.lang }; }
  render() {
    if (this.edit) this.endEdit(true, false);
    const slide = this.ed.slide; if (!slide) return;
    const next = renderSlide(slide, this.deck, this.ctx());
    if (this.slideEl) this.slideEl.replaceWith(next); else this.wrap.insertBefore(next, this.overlay);
    this.slideEl = next;
    next.setAttribute('role', 'group');
    next.setAttribute('aria-label', document.documentElement.lang === 'ar' ? 'الشريحة ' + (this.ed.cur + 1) : 'Slide ' + (this.ed.cur + 1));
    this.apply();
    fitAll(next);
    this.drawSelection();
  }
  fitText() { if (this.slideEl) fitAll(this.slideEl); }
  schedule() { if (this.raf) return; this.raf = requestAnimationFrame(() => { this.raf = 0; this.drawSelection(); }); }
  elOf(id) { return this.slideEl ? this.slideEl.querySelector(`.ob[data-id="${CSS.escape(id)}"]`) : null; }
  // Redraw one object after a size change (its outline and text depend on it).
  refreshObj(o) {
    const old = this.elOf(o.id); if (!old) return;
    const el = objEl(o, this.deck, this.ctx());
    old.replaceWith(el);
    for (const tx of el.querySelectorAll('.tx[data-fit]')) fitOne(tx);
  }
  drawSelection() {
    const ov = this.overlay;
    for (const n of [...ov.children]) if (!n.classList.contains('keep')) n.remove();
    this.guides = [];
    const objs = this.ed.selected;
    // a selected object takes the finger for dragging; the others leave it to scrolling
    if (this.slideEl) { const ids = new Set(objs.map(o => o.id)); for (const n of this.slideEl.querySelectorAll('.ob')) n.classList.toggle('picked', ids.has(n.dataset.id)); }
    if (!objs.length || this.g?.kind === 'marquee') { this.placeBar(); return; }
    const editing = !!this.edit;
    const single = objs.length === 1 ? objs[0] : null;
    if (single && single.k === 'line') {
      const pts = M.linePoints(single).map((p, i) => [...p, 'p' + (i + 1)]);
      for (const [x, y, k] of pts) { const h = div('h pt', ov); h.dataset.h = k; h.style.left = x + 'px'; h.style.top = y + 'px'; h.style.cursor = 'crosshair'; h.setAttribute('aria-hidden', 'true'); }
      this.placeBar(); return;
    }
    if (single) {
      const b = div('sel', ov);
      Object.assign(b.style, { left: single.x + 'px', top: single.y + 'px', width: single.w + 'px', height: single.h + 'px', transform: single.rot ? `rotate(${single.rot}deg)` : '' });
      if (editing) b.classList.add('editing');
      if (!editing && !single.lock) {
        for (const k in HANDLES) { const h = div('h', b); h.dataset.h = k; h.style.left = HANDLES[k][0] * 100 + '%'; h.style.top = HANDLES[k][1] * 100 + '%'; h.style.cursor = CURSOR[k]; h.setAttribute('aria-hidden', 'true'); }
        const r = div('h rot', b); r.dataset.h = 'rot'; r.style.cursor = 'grab'; r.setAttribute('aria-hidden', 'true');
      }
      if (single.lock) b.classList.add('locked');
    } else {
      for (const o of objs) { const b = div('sel thin', ov); Object.assign(b.style, { left: o.x + 'px', top: o.y + 'px', width: o.w + 'px', height: o.h + 'px', transform: o.rot ? `rotate(${o.rot}deg)` : '' }); }
      const bb = this.ed.bounds(objs), g = div('sel group', ov);
      Object.assign(g.style, { left: bb.x + 'px', top: bb.y + 'px', width: bb.w + 'px', height: bb.h + 'px' });
      for (const k in HANDLES) { const h = div('h', g); h.dataset.h = k; h.style.left = HANDLES[k][0] * 100 + '%'; h.style.top = HANDLES[k][1] * 100 + '%'; h.style.cursor = CURSOR[k]; h.setAttribute('aria-hidden', 'true'); }
    }
    this.placeBar();
  }
  // The action bar sits above the selection, or below when there is no room above.
  placeBar() {
    const bar = this.bar; if (!bar) return;
    const objs = this.ed.selected;
    if (!objs.length || this.edit || (this.g && this.g.moved)) { bar.hidden = true; return; }
    const bb = this.ed.bounds(objs), z = this.zoom;
    bar.hidden = false;
    const bw = bar.offsetWidth || 160, bh = bar.offsetHeight || 40;
    // above the selection and clear of the rotate handle; below it when there is no room above
    const hostBottom = this.host.scrollTop + this.host.clientHeight, canRotate = objs.length === 1 && !objs[0].lock && objs[0].k !== 'line';
    let x = this.left + (bb.x + bb.w / 2) * z - bw / 2, y = this.top + bb.y * z - bh - (canRotate ? 44 : 14);
    if (y < this.host.scrollTop + 4) y = this.top + (bb.y + bb.h) * z + 16;
    y = Math.max(this.host.scrollTop + 4, Math.min(y, hostBottom - bh - 4));
    x = Math.max(this.host.scrollLeft + 4, Math.min(x, this.host.scrollLeft + this.host.clientWidth - bw - 4));
    bar.style.left = x + 'px'; bar.style.top = y + 'px';
    if (bar.parentNode !== this.sizer) this.sizer.append(bar);
  }

  // ---- text editing ------------------------------------------------------------------------------------------------------
  boxFor(id, r, c) {
    const ob = this.elOf(id); if (!ob) return null;
    if (r != null) { const td = ob.querySelector(`td[data-r="${r}"][data-c="${c}"]`); return td && td.querySelector('.txi'); }
    return ob.querySelector('.txi');
  }
  target(id, r, c) {
    const o = this.ed.obj(id); if (!o) return null;
    if (o.k === 'table') { const cell = o.rows[r] && o.rows[r][c]; return cell ? { o, p: cell, tx: o.tx, table: true } : null; }
    return o.tx ? { o, p: o.tx, tx: o.tx } : null;
  }
  startEdit(id, { r = null, c = null, at = 'end', x, y } = {}) {
    const ed = this.ed;
    const o = ed.obj(id); if (!o || o.lock) return false;
    if (!(o.k === 'text' || o.k === 'shape' || o.k === 'table')) return false;
    if (o.ph === 'pic') return false;
    if (o.k === 'table' && r == null) { r = 0; c = 0; }
    if (this.edit) this.endEdit(true);
    ed.commit();
    ed.select([id]);
    ed.editing = { id, r, c };
    // redraw the object without its hint, then attach the editor to the paragraphs
    this.refreshObj(o);
    const box = this.boxFor(id, r, c);
    if (!box) { ed.editing = null; return false; }
    const ob = this.elOf(id);
    const txEl = box.closest('.tx') || null;
    const fit = txEl ? parseFloat(getComputedStyle(txEl).getPropertyValue('--fit')) || 1 : 1;
    if (txEl) { txEl.removeAttribute('data-fit'); const h = txEl.querySelector('.hint'); if (h) h.remove(); }
    ob.classList.add('editing'); ob.removeAttribute('data-empty');
    box.contentEditable = 'true'; box.spellcheck = true;
    box.setAttribute('role', 'textbox'); box.setAttribute('aria-multiline', 'true');
    box.setAttribute('aria-label', document.documentElement.lang === 'ar' ? 'نص العنصر' : 'Object text');
    box.style.setProperty('--fit', String(fit));
    this.edit = { id, r, c, box, fit, dirty: false, timer: 0 };
    try { document.execCommand('defaultParagraphSeparator', false, 'p'); document.execCommand('styleWithCSS', false, true); } catch { /* ignore */ }
    box.addEventListener('input', this.onInput = () => this.input());
    box.addEventListener('keydown', this.onKey = e => this.editKey(e));
    box.addEventListener('paste', this.onPaste = e => this.paste(e));
    box.addEventListener('drop', e => e.preventDefault());
    box.addEventListener('focus', () => this.onEditChange && this.onEditChange());
    box.focus({ preventScroll: true });
    const s = getSelection(), rg = document.createRange();
    let placed = false;
    if (at === 'point' && x != null) {
      const caret = document.caretPositionFromPoint ? document.caretPositionFromPoint(x, y) : null;
      const range = caret ? (() => { const q = document.createRange(); q.setStart(caret.offsetNode, caret.offset); q.collapse(true); return q; })() : (document.caretRangeFromPoint ? document.caretRangeFromPoint(x, y) : null);
      if (range && box.contains(range.startContainer)) { s.removeAllRanges(); s.addRange(range); placed = true; }
    }
    if (!placed) { rg.selectNodeContents(box); if (at !== 'all') rg.collapse(false); s.removeAllRanges(); s.addRange(rg); }
    ed.emit('editing'); this.drawSelection();
    if (this.onEditChange) this.onEditChange();
    return true;
  }
  input() {
    const e = this.edit; if (!e) return;
    e.dirty = true;
    this.ed.emit('typing');
    renumber(e.box, this.deck.dir);
    // stray empty paragraph markers stay; model sync is debounced so autosave sees typing without redrawing
    clearTimeout(e.timer);
    e.timer = setTimeout(() => this.sync(), 500);
    if (this.onEditChange) this.onEditChange();
  }
  // Read the typed text back into the model without redrawing.
  readEdit() {
    const e = this.edit; if (!e) return null;
    const cs = getComputedStyle(e.box);
    const base = { color: cs.color, weight: weightOf(cs), italic: cs.fontStyle !== 'normal', size: parseFloat(cs.fontSize), family: (cs.fontFamily.split(',')[0] || '').replace(/["'\s]/g, '').toLowerCase() };
    const fit = e.fit || 1;
    const readStyle = el => {
      const st = {};
      const c = getComputedStyle(el);
      const w = weightOf(c) >= 600;
      if (w !== base.weight >= 600) st.b = w;
      const it = c.fontStyle !== 'normal';
      if (it !== base.italic) st.i = it;
      let u = false, s = false, hl = null, link = null;
      for (let n = el; n && n !== e.box; n = n.parentElement) {
        const cc = getComputedStyle(n), d = cc.textDecorationLine || '';
        if (/underline/.test(d)) u = true;
        if (/line-through/.test(d)) s = true;
        if (!hl) { const bg = rgbHex(cc.backgroundColor); if (bg) hl = bg; }
        if (n.localName === 'a' && n.hasAttribute('href') && !link) link = n.getAttribute('href');
      }
      if (u) st.u = true; if (s) st.s = true; if (hl) st.h = hl; if (link) st.a = link;
      if (c.color !== base.color) { const hx = rgbHex(c.color); if (hx) st.c = hx; }
      const z = Math.round(parseFloat(c.fontSize) / fit * 10) / 10;
      if (Math.abs(parseFloat(c.fontSize) - base.size) > 0.4) st.z = z;
      const fam = (c.fontFamily.split(',')[0] || '').replace(/["'\s]/g, '').toLowerCase();
      if (fam && fam !== base.family) { const raw = (c.fontFamily.split(',')[0] || '').replace(/["']/g, '').trim(); st.f = M.cleanFont(raw); if (!st.f) delete st.f; }
      return st;
    };
    return readParas(e.box, null, this.deck, readStyle);
  }
  sync() {
    const e = this.edit; if (!e || !e.dirty) return;
    clearTimeout(e.timer);
    const paras = this.readEdit(); if (!paras) return;
    const t = this.target(e.id, e.r, e.c); if (!t) return;
    t.p.p = M.cleanText({ p: paras }).p;
    // the object's own size, colour and font are kept; only the paragraphs changed
    this.ed.touch(false);
    e.dirty = false;
  }
  endEdit(commit = true, redraw = true) {
    const e = this.edit; if (!e) return;
    if (commit) this.sync(); else clearTimeout(e.timer);
    const ob = this.elOf(e.id);
    e.box.removeEventListener('input', this.onInput); e.box.removeEventListener('keydown', this.onKey); e.box.removeEventListener('paste', this.onPaste);
    if (ob) ob.classList.remove('editing');
    this.edit = null; this.ed.editing = null;
    this.ed.commit();
    this.ed.emit('editing');
    if (this.onEditChange) this.onEditChange();
    if (!redraw) return;
    // redraw (hints, shrink-to-fit, numbering) from the model
    const slide = this.ed.slide;
    if (slide) { const next = renderSlide(slide, this.deck, this.ctx()); this.slideEl.replaceWith(next); this.slideEl = next; fitAll(next); }
    this.drawSelection();
  }
  editKey(e) {
    const ed = this.ed;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); const id = this.edit.id; this.endEdit(true); ed.select([id]); this.host.focus({ preventScroll: true }); return; }
    if (e.key === 'Tab') {
      const ed2 = this.edit, sel = getSelection(), p = sel.anchorNode && (sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement).closest('p');
      if (ed2.r != null) { // in a table: Tab moves between cells and adds a row at the end
        e.preventDefault();
        const o = ed.obj(ed2.id); if (!o) return;
        const rows = o.rows.length, cols = o.rows[0].length;
        let r = ed2.r, c = ed2.c + (e.shiftKey ? -1 : 1);
        if (c >= cols) { c = 0; r++; } else if (c < 0) { c = cols - 1; r--; }
        const id = ed2.id;
        this.endEdit(true);
        if (r >= rows) this.addRow(o, rows);
        if (r < 0) return this.startEdit(id, { r: 0, c: 0, at: 'all' });
        this.startEdit(id, { r, c, at: 'all' });
        return;
      }
      if (p && p.hasAttribute('data-bu')) {
        e.preventDefault();
        const lv = Math.max(0, Math.min(6, (+p.getAttribute('data-lv') || 0) + (e.shiftKey ? -1 : 1)));
        p.setAttribute('data-lv', String(lv)); this.input();
        return;
      }
    }
  }
  addRow(o, at) {
    const ed = this.ed;
    ed.mutate(() => {
      const cols = o.rows[0].length;
      o.rows.splice(at, 0, Array.from({ length: cols }, () => ({ p: [{ r: [] }], fill: null, cs: 1, rs: 1 })));
      o.rh.splice(at, 0, o.rh[o.rh.length - 1] || 40); o.h = o.rh.reduce((a, b) => a + b, 0);
    });
  }
  paste(e) {
    e.preventDefault();
    const text = (e.clipboardData && e.clipboardData.getData('text/plain')) || '';
    if (text) document.execCommand('insertText', false, text.replace(/\r\n?/g, '\n'));
  }
  // The look of the text at the caret, for the toolbar.
  editState() {
    const e = this.edit; if (!e) return null;
    const s = getSelection();
    let n = s.anchorNode && (s.anchorNode.nodeType === 1 ? s.anchorNode : s.anchorNode.parentElement);
    if (!n || !e.box.contains(n)) n = e.box;
    const c = getComputedStyle(n), fit = e.fit || 1;
    let u = false, st = false, link = null;
    for (let x = n; x && x !== e.box.parentElement; x = x.parentElement) { const d = getComputedStyle(x).textDecorationLine || ''; if (/underline/.test(d)) u = true; if (/line-through/.test(d)) st = true; if (x.localName === 'a' && x.getAttribute('href')) link = x.getAttribute('href'); }
    const p = n.closest && n.closest('p');
    const pcs = p ? getComputedStyle(p) : null;
    return {
      b: weightOf(c) >= 600, i: c.fontStyle !== 'normal', u, s: st, c: rgbHex(c.color), z: Math.round(parseFloat(c.fontSize) / fit * 10) / 10,
      f: (c.fontFamily.split(',')[0] || '').replace(/["']/g, '').trim(), a: link,
      al: p ? (p.style.textAlign === 'left' ? 'left' : p.style.textAlign === 'right' ? 'right' : p.style.textAlign || 'start') : 'start',
      dir: p ? p.getAttribute('dir') || 'auto' : 'auto', bu: p ? p.getAttribute('data-bu') : null, lv: p ? +p.getAttribute('data-lv') || 0 : 0, rtl: pcs ? pcs.direction === 'rtl' : this.deck.dir === 'rtl',
    };
  }
  // Character commands while typing.
  // What was typed before a formatting command is its own undo step.
  flush() { const e = this.edit; if (!e) return; this.sync(); this.ed.commit(); }
  exec(cmd, value = null) {
    const e = this.edit; if (!e) return false;
    this.flush();
    e.box.focus({ preventScroll: true });
    document.execCommand('styleWithCSS', false, true);
    const ok = document.execCommand(cmd, false, value);
    this.input();
    return ok;
  }
  setSize(pt) {
    const e = this.edit; if (!e) return;
    this.flush();
    pt = Math.min(400, Math.max(1, Math.round(pt * 2) / 2));
    e.box.focus({ preventScroll: true });
    document.execCommand('styleWithCSS', false, false);
    document.execCommand('fontSize', false, '7');
    for (const f of e.box.querySelectorAll('font[size="7"]')) {
      const span = document.createElement('span');
      span.style.fontSize = `calc(${pt}px * var(--fit, 1))`;
      while (f.firstChild) span.append(f.firstChild);
      f.replaceWith(span);
    }
    for (const sp of e.box.querySelectorAll('span[style*="font-size"]')) if (/xxx-large|-webkit-xxx-large/.test(sp.style.fontSize)) sp.style.fontSize = `calc(${pt}px * var(--fit, 1))`;
    document.execCommand('styleWithCSS', false, true);
    this.input();
  }
  setColor(c) { this.exec('foreColor', M.resolveColor(c, this.deck.colors)); }
  setHighlight(c) { this.exec('hiliteColor', c ? M.resolveColor(c, this.deck.colors) : 'transparent'); }
  setFont(name) { const stack = M.fontStack(name === '@head' ? this.deck.head : name === '@body' ? this.deck.body : name); if (stack) this.exec('fontName', stack); }
  // Paragraph commands apply to every paragraph the selection touches.
  paragraphs() {
    const e = this.edit; if (!e) return [];
    const s = getSelection(); if (!s.rangeCount) return [];
    const r = s.getRangeAt(0);
    const ps = [...e.box.children].filter(p => p.localName === 'p' && r.intersectsNode(p));
    return ps.length ? ps : [...e.box.children].slice(-1);
  }
  paraSet(fn) { this.flush(); for (const p of this.paragraphs()) fn(p); renumber(this.edit.box, this.deck.dir); this.input(); }
  setLink(href) {
    const e = this.edit; if (!e) return;
    this.flush();
    e.box.focus({ preventScroll: true });
    if (href) document.execCommand('createLink', false, href); else document.execCommand('unlink');
    this.input();
  }

  // ---- pointer gestures --------------------------------------------------------------------------------------------------
  bind() {
    const h = this.host;
    h.addEventListener('pointerdown', e => this.down(e));
    h.addEventListener('pointermove', e => this.move(e));
    // Native text selection can finish outside the canvas without pointer capture.
    window.addEventListener('pointerup', e => this.up(e), true);
    window.addEventListener('pointercancel', e => this.up(e, true), true);
    h.addEventListener('lostpointercapture', e => {
      if (e.target === h && this.g?.id === e.pointerId) this.up(e, true);
    });
    window.addEventListener('blur', () => {
      this.pointers.clear();
      this.cancelGesture();
    });
    h.addEventListener('dblclick', e => this.dbl(e));
    h.addEventListener('contextmenu', e => this.context(e));
    h.addEventListener('wheel', e => {
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      this.setZoom(this.zoom * Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.002)), e.clientX, e.clientY);
    }, { passive: false });
    let g0 = 1;
    h.addEventListener('gesturestart', e => { e.preventDefault(); g0 = this.zoom; });
    h.addEventListener('gesturechange', e => { e.preventDefault(); this.setZoom(g0 * e.scale, e.clientX, e.clientY); });
    h.addEventListener('gestureend', e => e.preventDefault());
    h.addEventListener('scroll', () => this.placeBar(), { passive: true });
    h.addEventListener('dragstart', e => e.preventDefault());
  }
  objAt(e) { const t = e.target.closest && e.target.closest('.ob'); return t ? this.ed.obj(t.dataset.id) : null; }
  down(e) {
    if (e.button !== 0 || e.target.closest?.('.obj-bar')) return;
    if (this.g?.id === e.pointerId) this.cancelGesture();
    if (e.isPrimary && !this.g) this.pointers.clear();
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (e.pointerType === 'touch' && this.pointers.size === 2) { this.startPinch(); return; }
    if (this.pointers.size > 1) return;
    const t = e.target;
    const ed = this.ed;
    // a click outside the text being typed ends editing
    if (this.edit) {
      if (this.edit.box.contains(t) || (t.closest && t.closest('.ob.editing'))) return;
      this.endEdit(true);
    }
    const handle = t.closest && t.closest('.h');
    if (handle) { this.startHandle(e, handle.dataset.h); return; }
    const o = this.objAt(e);
    if (!o) {
      if (t.closest && t.closest('.slide') || t === this.sizer || t === this.host || t === this.wrap) this.startMarquee(e);
      return;
    }
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    const was = ed.sel.includes(o.id);
    if (o.lock) { if (!additive) ed.select([]); return; }
    if (e.pointerType === 'touch' && !was && !additive) {
      // Leave an unselected object available for scrolling and pinch zoom.
      this.g = { kind: 'tap', id: e.pointerId, x0: e.clientX, y0: e.clientY, objId: o.id };
      return;
    }
    // tables resize by their inner borders when they are already selected
    if (o.k === 'table' && was && ed.sel.length === 1 && this.startTableDrag(e, o)) return;
    const previous = [...ed.sel];
    if (additive) { ed.select(was ? ed.sel.filter(id => id !== o.id) : [...ed.sel, o.id]); if (was) return; }
    else if (!was) ed.select([o.id]);
    // an empty placeholder starts typing at the first click, as in PowerPoint
    this.startMove(e, o, { click: !additive && was && ed.sel.length > 1 });
    this.g.previous = previous;
  }
  // Pointer capture retargets the click events to the canvas, so find what is under the pointer by position.
  pointTarget(e) {
    for (const n of document.elementsFromPoint(e.clientX, e.clientY)) { if (n.closest && n.closest('.obj-bar, .h') && this.host.contains(n)) return n; if (this.slideEl && this.slideEl.contains(n)) return n; }
    return e.target;
  }
  dbl(e) {
    const hit = this.pointTarget(e);
    if (hit.closest('.h, .obj-bar')) return;
    const ob = hit.closest && hit.closest('.ob');
    const o = ob ? this.ed.obj(ob.dataset.id) : null;
    if (!o) return;
    if (o.k === 'table') { const td = hit.closest('td'); if (td) this.startEdit(o.id, { r: +td.dataset.r, c: +td.dataset.c, at: 'point', x: e.clientX, y: e.clientY }); return; }
    if (o.k === 'image') { this.ed.emit('dblimage', o); return; }
    if (o.k === 'chart') { this.ed.emit('dblchart', o); return; }
    this.startEdit(o.id, { at: 'point', x: e.clientX, y: e.clientY });
  }
  context(e) {
    if (this.edit && this.edit.box.contains(e.target)) { this.ed.emit('context', { e, text: true }); return; }
    const o = this.objAt(e);
    if (o && !this.ed.sel.includes(o.id)) this.ed.select([o.id]);
    if (!o && !(e.target.closest && e.target.closest('.slide'))) return;
    e.preventDefault();
    this.ed.emit('context', { e, id: o && o.id, text: false });
  }
  startPinch() {
    if (this.g) this.cancelGesture(true);
    const [a, b] = [...this.pointers.values()];
    this.g = { kind: 'pinch', d0: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)), z0: this.zoom };
  }
  capture(e) { try { this.host.setPointerCapture(e.pointerId); } catch { /* ignore */ } }
  startMove(e, o, { click }) {
    this.capture(e);
    const ed = this.ed;
    ed.commit();
    const objs = ed.selected.filter(x => !x.lock);
    this.g = { kind: 'move', id: e.pointerId, x0: e.clientX, y0: e.clientY, moved: false, click, objId: o.id, orig: objs.map(x => ({ id: x.id, x: x.x, y: x.y })), bb: ed.bounds(objs), touch: e.pointerType === 'touch', shift: false };
  }
  startMarquee(e) {
    this.capture(e);
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    const [x, y] = this.toSlide(e.clientX, e.clientY);
    this.g = { kind: 'marquee', id: e.pointerId, x0: x, y0: y, cx0: e.clientX, cy0: e.clientY, base: additive ? [...this.ed.sel] : [], moved: false, box: null };
  }
  startHandle(e, key) {
    this.capture(e);
    const ed = this.ed, objs = ed.selected;
    ed.commit();
    const g = { kind: key === 'rot' ? 'rotate' : key === 'p1' || key === 'p2' ? 'line' : 'resize', id: e.pointerId, key, moved: false, objs: objs.map(o => M.clone(o)), ids: objs.map(o => o.id), bb: ed.bounds(objs), x0: e.clientX, y0: e.clientY };
    this.g = g;
    e.preventDefault();
  }
  // Column and row borders of a selected table.
  startTableDrag(e, o) {
    const ob = this.elOf(o.id); if (!ob) return false;
    const tb = ob.querySelector('table'); if (!tb) return false;
    const z = this.zoom, tol = 6 / z, r = tb.getBoundingClientRect();
    const lx = (e.clientX - r.left) / z, ly = (e.clientY - r.top) / z;
    let acc = 0;
    for (let i = 0; i < o.cw.length - 1; i++) { acc += o.cw[i]; if (Math.abs(lx - acc) < tol) { this.capture(e); this.ed.commit(); this.g = { kind: 'col', id: e.pointerId, i, x0: e.clientX, w0: o.cw.slice(), oid: o.id, moved: false }; return true; } }
    acc = 0;
    for (let i = 0; i < o.rh.length; i++) { acc += o.rh[i]; if (Math.abs(ly - acc) < tol && i < o.rh.length) { this.capture(e); this.ed.commit(); this.g = { kind: 'row', id: e.pointerId, i, y0: e.clientY, h0: o.rh.slice(), oid: o.id, moved: false }; return true; } }
    return false;
  }
  move(e) {
    if (e.pointerType !== 'touch' && !(e.buttons & 1) && this.pointers.has(e.pointerId)) {
      this.up(e, true);
      return;
    }
    if (this.pointers.has(e.pointerId)) this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const g = this.g;
    if (!g) { this.hover(e); return; }
    if (g.kind === 'pinch') {
      if (this.pointers.size >= 2) { const [a, b] = [...this.pointers.values()]; this.setZoom(g.z0 * Math.hypot(a.x - b.x, a.y - b.y) / g.d0, (a.x + b.x) / 2, (a.y + b.y) / 2); }
      return;
    }
    if (g.id !== e.pointerId) return;
    if (g.kind === 'tap') {
      if (Math.hypot(e.clientX - g.x0, e.clientY - g.y0) > 10) g.moved = true;
      return;
    }
    g.last = e;
    if (!g.pending) { g.pending = true; requestAnimationFrame(() => { g.pending = false; if (this.g === g && g.last) this.apply2(g, g.last); }); }
  }
  hover(e) {
    const o = this.ed.sel.length === 1 ? this.ed.obj(this.ed.sel[0]) : null;
    if (!o || o.k !== 'table' || e.pointerType === 'touch') { if (this.host.dataset.cursor) { this.host.style.cursor = ''; delete this.host.dataset.cursor; } return; }
    const ob = this.elOf(o.id); const tb = ob && ob.querySelector('table'); if (!tb) return;
    const z = this.zoom, tol = 6 / z, r = tb.getBoundingClientRect(), lx = (e.clientX - r.left) / z, ly = (e.clientY - r.top) / z;
    let cur = '', acc = 0;
    if (lx >= 0 && lx <= o.w && ly >= 0 && ly <= o.h) {
      for (let i = 0; i < o.cw.length - 1; i++) { acc += o.cw[i]; if (Math.abs(lx - acc) < tol) cur = 'col-resize'; }
      acc = 0; for (let i = 0; i < o.rh.length; i++) { acc += o.rh[i]; if (Math.abs(ly - acc) < tol) cur = 'row-resize'; }
    }
    if (cur) { this.host.style.cursor = cur; this.host.dataset.cursor = cur; } else if (this.host.dataset.cursor) { this.host.style.cursor = ''; delete this.host.dataset.cursor; }
  }
  apply2(g, e) {
    const ed = this.ed, z = this.zoom;
    if (!g.moved && ['resize', 'rotate', 'line', 'col', 'row'].includes(g.kind)
        && Math.hypot(e.clientX - (g.x0 ?? e.clientX), e.clientY - (g.y0 ?? e.clientY)) < 2) return;
    if (g.kind === 'move') {
      const dxs = e.clientX - g.x0, dys = e.clientY - g.y0;
      if (!g.moved && Math.hypot(dxs, dys) < (g.touch ? 6 : 3)) return;
      if (!g.moved) { g.moved = true; this.placeBar(); }
      let dx = dxs / z, dy = dys / z;
      if (e.shiftKey) { if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0; }
      this.clearGuides();
      if (!e.altKey && g.bb) { const s = this.snap(g, dx, dy); dx = s.dx; dy = s.dy; }
      for (const s of g.orig) { const o = ed.obj(s.id); if (!o) continue; o.x = s.x + dx; o.y = s.y + dy; const el = this.elOf(o.id); if (el) { el.style.left = o.x + 'px'; el.style.top = o.y + 'px'; } }
      this.updateSelBoxes();
    } else if (g.kind === 'resize') this.doResize(g, e);
    else if (g.kind === 'rotate') this.doRotate(g, e);
    else if (g.kind === 'line') this.doLine(g, e);
    else if (g.kind === 'marquee') this.doMarquee(g, e);
    else if (g.kind === 'col' || g.kind === 'row') this.doTable(g, e);
  }
  updateSelBoxes() {
    const ed = this.ed;
    const boxes = [...this.overlay.querySelectorAll('.sel:not(.group)')];
    const objs = ed.selected;
    boxes.forEach((b, i) => { const o = objs[i]; if (o) { b.style.left = o.x + 'px'; b.style.top = o.y + 'px'; b.style.width = o.w + 'px'; b.style.height = o.h + 'px'; b.style.transform = o.rot ? `rotate(${o.rot}deg)` : ''; } });
    const grp = this.overlay.querySelector('.sel.group');
    if (grp) { const bb = ed.bounds(objs); Object.assign(grp.style, { left: bb.x + 'px', top: bb.y + 'px', width: bb.w + 'px', height: bb.h + 'px' }); }
    for (const h of this.overlay.querySelectorAll('.h.pt')) {
      if (!objs[0]) continue;
      const [x, y] = M.linePoints(objs[0])[h.dataset.h === 'p1' ? 0 : 1];
      h.style.left = x + 'px'; h.style.top = y + 'px';
    }
  }
  // ---- snapping
  clearGuides() { for (const n of this.overlay.querySelectorAll('.guide')) n.remove(); }
  guide(axis, pos) { const d = div('guide g' + axis, this.overlay); if (axis === 'v') d.style.left = pos + 'px'; else d.style.top = pos + 'px'; }
  snap(g, dx, dy) {
    const [W, H] = this.deck.size, tol = 6 / this.zoom;
    const moving = new Set(g.orig.map(s => s.id));
    const xs = [0, W / 2, W], ys = [0, H / 2, H];
    for (const o of this.ed.slide.objs) {
      if (moving.has(o.id)) continue;
      const b = this.ed.boxOf(o);
      xs.push(b.x, b.x + b.w / 2, b.x + b.w); ys.push(b.y, b.y + b.h / 2, b.y + b.h);
    }
    const mine = (b0, len, d) => [b0 + d, b0 + len / 2 + d, b0 + len + d];
    const best = (cands, lines) => { let r = null; for (const c of cands) for (const l of lines) { const dd = l - c; if (Math.abs(dd) <= tol && (!r || Math.abs(dd) < Math.abs(r.d))) r = { d: dd, at: l }; } return r; };
    const sx = best(mine(g.bb.x, g.bb.w, dx), xs), sy = best(mine(g.bb.y, g.bb.h, dy), ys);
    if (sx) { dx += sx.d; this.guide('v', sx.at); }
    if (sy) { dy += sy.d; this.guide('h', sy.at); }
    return { dx, dy };
  }
  doResize(g, e) {
    const ed = this.ed, z = this.zoom, k = HANDLES[g.key];
    if (!k) return;
    g.moved = true; this.placeBar();
    const ddx = (e.clientX - g.x0) / z, ddy = (e.clientY - g.y0) / z;
    if (g.objs.length === 1) {
      const o0 = g.objs[0], o = ed.obj(o0.id); if (!o) return;
      const [ldx, ldy] = rotate(ddx, ddy, -o0.rot);
      let nw = o0.w + k[2] * ldx, nh = o0.h + k[3] * ldy;
      const lock = (o0.k === 'image' && !e.shiftKey && k[2] !== 0 && k[3] !== 0) || (e.shiftKey && o0.k !== 'image' && k[2] !== 0 && k[3] !== 0);
      if (lock) { const ratio = o0.w / o0.h; if (Math.abs(nw - o0.w) / o0.w > Math.abs(nh - o0.h) / o0.h) nh = nw / ratio; else nw = nh * ratio; }
      nw = Math.max(8, nw); nh = Math.max(8, nh);
      if (o0.k === 'line') return;
      if (k[2] === 0) nw = o0.w; if (k[3] === 0) nh = o0.h;
      const cx = k[2] * (nw - o0.w) / 2, cy = k[3] * (nh - o0.h) / 2;
      const [wx, wy] = rotate(cx, cy, o0.rot);
      const ncx = o0.x + o0.w / 2 + wx, ncy = o0.y + o0.h / 2 + wy;
      o.w = nw; o.h = nh; o.x = ncx - nw / 2; o.y = ncy - nh / 2;
      if (o.k === 'table') { const sx = nw / o0.w, sy = nh / o0.h; o.cw = o0.cw.map(v => v * sx); o.rh = o0.rh.map(v => v * sy); }
      this.refreshObj(o);
    } else {
      const bb = g.bb;
      let sx = 1, sy = 1;
      const nw = Math.max(16, bb.w + k[2] * ddx), nh = Math.max(16, bb.h + k[3] * ddy);
      if (k[2] !== 0) sx = nw / bb.w; if (k[3] !== 0) sy = nh / bb.h;
      if (e.shiftKey && k[2] !== 0 && k[3] !== 0) { const s = Math.max(sx, sy); sx = sy = s; }
      // the side opposite the handle stays put
      const ax = k[2] > 0 ? bb.x : k[2] < 0 ? bb.x + bb.w : bb.x, ay = k[3] > 0 ? bb.y : k[3] < 0 ? bb.y + bb.h : bb.y;
      for (const o0 of g.objs) {
        const o = ed.obj(o0.id); if (!o) continue;
        o.x = ax + (o0.x - ax) * sx; o.y = ay + (o0.y - ay) * sy; o.w = Math.max(4, o0.w * sx); o.h = Math.max(4, o0.h * sy);
        if (o.k === 'table') { o.cw = o0.cw.map(v => v * sx); o.rh = o0.rh.map(v => v * sy); }
        if (o.tx && o0.tx && (sx !== 1 || sy !== 1)) o.tx.z = Math.max(1, Math.round(o0.tx.z * Math.min(sx, sy) * 2) / 2);
        this.refreshObj(o);
      }
    }
    this.updateSelBoxes();
  }
  doRotate(g, e) {
    const o0 = g.objs[0], o = this.ed.obj(o0.id); if (!o) return;
    g.moved = true; this.placeBar();
    const [px, py] = this.toSlide(e.clientX, e.clientY);
    const cx = o0.x + o0.w / 2, cy = o0.y + o0.h / 2;
    let deg = Math.atan2(py - cy, px - cx) * 180 / Math.PI + 90;
    if (e.shiftKey) deg = Math.round(deg / 15) * 15;
    deg = ((Math.round(deg * 10) / 10 % 360) + 360) % 360;
    if (e.shiftKey || Math.min(deg % 90, 90 - deg % 90) < 1.5) deg = Math.round(deg / 90) * 90 % 360 === deg ? deg : (Math.min(deg % 90, 90 - deg % 90) < 1.5 ? Math.round(deg / 90) * 90 % 360 : deg);
    o.rot = deg;
    const el = this.elOf(o.id); if (el) el.style.transform = deg ? `rotate(${deg}deg)` : '';
    this.updateSelBoxes();
  }
  doLine(g, e) {
    const o0 = g.objs[0], o = this.ed.obj(o0.id); if (!o) return;
    g.moved = true; this.placeBar();
    let [px, py] = this.toSlide(e.clientX, e.clientY);
    const fixed = M.linePoints(o0)[g.key === 'p1' ? 1 : 0];
    if (e.shiftKey) { const dx = px - fixed[0], dy = py - fixed[1], len = Math.hypot(dx, dy), a = Math.round(Math.atan2(dy, dx) / (Math.PI / 12)) * (Math.PI / 12); px = fixed[0] + Math.cos(a) * len; py = fixed[1] + Math.sin(a) * len; }
    const p1 = g.key === 'p1' ? [px, py] : fixed, p2 = g.key === 'p1' ? fixed : [px, py];
    o.x = Math.min(p1[0], p2[0]); o.y = Math.min(p1[1], p2[1]); o.w = Math.abs(p1[0] - p2[0]); o.h = Math.abs(p1[1] - p2[1]); o.fx = p1[0] > p2[0]; o.fy = p1[1] > p2[1]; o.rot = 0;
    this.refreshObj(o); this.updateSelBoxes();
  }
  doMarquee(g, e) {
    if (!g.moved && Math.hypot(e.clientX - g.cx0, e.clientY - g.cy0) < 4) return;
    if (!g.moved) { g.moved = true; this.drawSelection(); }
    const [x, y] = this.toSlide(e.clientX, e.clientY);
    const x1 = Math.min(g.x0, x), y1 = Math.min(g.y0, y), x2 = Math.max(g.x0, x), y2 = Math.max(g.y0, y);
    if (!g.box?.isConnected) g.box = div('marq', this.overlay);
    Object.assign(g.box.style, { left: x1 + 'px', top: y1 + 'px', width: x2 - x1 + 'px', height: y2 - y1 + 'px' });
    g.rect = { x1, y1, x2, y2 };
  }
  doTable(g, e) {
    const o = this.ed.obj(g.oid); if (!o) return;
    g.moved = true;
    const z = this.zoom;
    if (g.kind === 'col') {
      const total = g.w0[g.i] + g.w0[g.i + 1], min = Math.min(16, total / 2);
      const a = Math.min(total - min, Math.max(min, g.w0[g.i] + (e.clientX - g.x0) / z));
      o.cw = g.w0.slice(); o.cw[g.i] = a; o.cw[g.i + 1] = total - a;
    }
    else { const d = (e.clientY - g.y0) / z; o.rh = g.h0.slice(); o.rh[g.i] = Math.max(16, g.h0[g.i] + d); o.h = o.rh.reduce((a, b) => a + b, 0); }
    o.w = o.cw.reduce((a, b) => a + b, 0);
    this.refreshObj(o); this.updateSelBoxes();
  }
  up(e, cancelled = false) {
    this.pointers.delete(e.pointerId);
    const g = this.g;
    if (!g) return;
    if (g.kind === 'pinch') { if (this.pointers.size < 2) this.g = null; return; }
    if (g.id !== e.pointerId) return;
    if (cancelled) { this.cancelGesture(); return; }
    if (g.kind === 'tap') {
      this.g = null;
      if (g.moved || !this.ed.obj(g.objId) || Math.hypot(e.clientX - g.x0, e.clientY - g.y0) > 10) return;
      this.ed.select([g.objId]);
    }
    if (g.kind === 'marquee') this.doMarquee(g, e);
    else if (g.last) this.apply2(g, e);
    this.g = null;
    try { this.host.releasePointerCapture(e.pointerId); } catch { /* ignore */ }
    this.clearGuides();
    const ed = this.ed;
    if (g.kind === 'marquee') {
      const ids = [...g.base];
      if (g.rect) {
        const { x1, y1, x2, y2 } = g.rect;
        for (const o of ed.slide.objs) {
          if (o.lock) continue;
          const b = ed.boxOf(o);
          if (b.x >= x1 && b.x + b.w <= x2 && b.y >= y1 && b.y + b.h <= y2) ids.push(o.id);
        }
      }
      ed.select(ids, { keep: true });
      return;
    }
    if (g.moved) {
      ed.touch(true);
      ed.emit('render');
      return;
    }
    if (g.kind === 'move' || g.kind === 'tap') {
      // a plain click on one of several selected objects narrows to it; a click on an empty placeholder starts typing
      const o = ed.obj(g.objId);
      if (g.click) ed.select([g.objId]);
      else if (o && o.ph && o.ph !== 'pic' && (o.k === 'text') && !M.hasText(o.tx) && ed.sel.length === 1) this.startEdit(o.id, { at: 'end' });
      else if (o && o.ph === 'pic') ed.emit('pickpicture', o);
      this.drawSelection();
    }
  }
  revert(g) {
    const ed = this.ed;
    if (g.kind === 'move') for (const s of g.orig) { const o = ed.obj(s.id); if (o) { o.x = s.x; o.y = s.y; } }
    else if (g.objs) for (const o0 of g.objs) { const i = ed.slide.objs.findIndex(o => o.id === o0.id); if (i >= 0) ed.slide.objs[i] = M.clone(o0); }
    else if (g.kind === 'col') { const o = ed.obj(g.oid); if (o) { o.cw = g.w0; o.w = o.cw.reduce((a, b) => a + b, 0); } }
    else if (g.kind === 'row') { const o = ed.obj(g.oid); if (o) { o.rh = g.h0; o.h = o.rh.reduce((a, b) => a + b, 0); } }
    this.ed.emit('render');
  }
  cancelGesture(preservePointers = false) {
    const g = this.g;
    if (!g) return false;
    this.g = null;
    if (!preservePointers) this.pointers.clear();
    if (g.id != null && this.host.hasPointerCapture(g.id)) this.host.releasePointerCapture(g.id);
    if (g.previous) this.ed.select(g.previous);
    this.clearGuides();
    if (g.moved && g.kind !== 'marquee' && g.kind !== 'tap') this.revert(g);
    else this.drawSelection();
    return true;
  }
  get busy() { return !!this.g || !!this.edit; }
}
