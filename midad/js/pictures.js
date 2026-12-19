// Picture selection, resizing and moving. The frame and handles live outside the document, so they never reach a saved copy.
// Corners keep the proportions (hold Shift to stretch); the side handles stretch one way. A drag is one undo step and Escape cancels it.

const DIRS = ['nw', 'n', 'ne', 'w', 'e', 'sw', 's', 'se'];
const MIN = 16;

export class Pictures {
  constructor(ed) {
    this.ed = ed;
    this.img = null;
    this.raf = 0;
    this.last = '';
    this.box = el('div', 'pic-box'); this.box.hidden = true;
    for (const d of DIRS) {
      const h = el('div', 'ph ph-' + d);
      h.dataset.h = d;
      h.setAttribute('aria-hidden', 'true');
      h.addEventListener('pointerdown', e => this.resize(e, d));
      this.box.append(h);
    }
    this.bar = el('div', 'pic-bar'); this.bar.hidden = true;
    this.bar.setAttribute('role', 'toolbar');
    this.drop = el('div', 'pic-drop'); this.drop.hidden = true;
    ed.canvas.append(this.box, this.bar);
    document.body.append(this.drop);
    ed.canvas.addEventListener('scroll', () => this.update(), { passive: true });
    // Moving: press on a picture and drag it to a new place in the text.
    ed.page.addEventListener('pointerdown', e => this.press(e));
    ed.page.addEventListener('dragstart', e => { if (e.target.localName === 'img') e.preventDefault(); });
  }

  get zoom() { return this.ed.layout.zoom || 1; }

  select(img) {
    if (!img || !img.isConnected) return this.deselect();
    const was = this.img;
    this.img = img;
    this.ed.imgSel = img;
    const sel = getSelection();
    if (!(sel.rangeCount && sel.getRangeAt(0).intersectsNode(img) && this.ed.page.contains(sel.anchorNode))) {
      const r = document.createRange(); r.selectNode(img);
      sel.removeAllRanges(); sel.addRange(r);
    }
    img.classList.add('picked');
    this.last = '';
    this.update();
    this.box.hidden = false; this.bar.hidden = false;
    if (was !== img) this.ed.emit('picture', img);
    if (!this.raf) this.loop();
  }
  deselect() {
    if (!this.img && this.box.hidden) return;
    for (const i of this.ed.page.querySelectorAll('img.picked')) { i.classList.remove('picked'); if (!i.getAttribute('class')) i.removeAttribute('class'); }
    this.img = null;
    this.ed.imgSel = null;
    this.box.hidden = true; this.bar.hidden = true;
    cancelAnimationFrame(this.raf); this.raf = 0;
    this.ed.emit('picture', null);
  }
  // Keep the frame on the picture while the page re-flows, scrolls or zooms.
  loop() {
    this.raf = requestAnimationFrame(() => { this.raf = 0; if (!this.img) return; if (!this.img.isConnected) return this.deselect(); this.update(); this.loop(); });
  }
  update() {
    const img = this.img;
    if (!img || !img.isConnected) return;
    const c = this.ed.canvas, cr = c.getBoundingClientRect(), r = img.getBoundingClientRect();
    const key = [r.left, r.top, r.width, r.height, cr.left, cr.top, c.scrollLeft, c.scrollTop, this.bar.offsetWidth].map(n => Math.round(n)).join(',');
    if (key === this.last) return;
    this.last = key;
    const x = r.left - cr.left + c.scrollLeft, y = r.top - cr.top + c.scrollTop;
    Object.assign(this.box.style, { left: x + 'px', top: y + 'px', width: r.width + 'px', height: r.height + 'px' });
    // The bar sits above the picture, or below it when there is no room, and stays inside the visible canvas.
    const bw = this.bar.offsetWidth || 260, bh = this.bar.offsetHeight || 40;
    let by = y - bh - 10;
    if (by < c.scrollTop + 6) by = y + r.height + 10;
    if (by + bh > c.scrollTop + c.clientHeight - 4) by = Math.max(c.scrollTop + 6, c.scrollTop + c.clientHeight - bh - 8);
    let bx = x + r.width / 2 - bw / 2;
    bx = Math.max(c.scrollLeft + 8, Math.min(bx, c.scrollLeft + c.clientWidth - bw - 8));
    Object.assign(this.bar.style, { left: bx + 'px', top: by + 'px' });
  }

  // ---- resizing ----
  natural(img) {
    const e = this.ed.images.get(img.getAttribute('data-id'));
    return e && e.w && e.h ? e.w / e.h : (img.naturalWidth && img.naturalHeight ? img.naturalWidth / img.naturalHeight : 0);
  }
  limit() { return Math.max(120, this.ed.textWidthPx()); }
  resize(e, dir) {
    const img = this.img;
    if (!img || e.button > 0) return;
    e.preventDefault(); e.stopPropagation();
    const ed = this.ed, z = this.zoom, h = e.currentTarget, id = e.pointerId;
    h.setPointerCapture(id);
    ed.commit();
    const r0 = img.getBoundingClientRect(), w0 = r0.width / z, h0 = r0.height / z;
    const x0 = e.clientX, y0 = e.clientY;
    const was = { w: img.getAttribute('width'), h: img.getAttribute('height') };
    const sx = dir.includes('e') ? 1 : dir.includes('w') ? -1 : 0, sy = dir.includes('s') ? 1 : dir.includes('n') ? -1 : 0;
    const corner = sx !== 0 && sy !== 0;
    let w = w0, hh = h0, raf = 0, free = e.shiftKey;
    const apply = () => { raf = 0; this.setSize(img, w, hh, true); };
    const move = ev => {
      free = ev.shiftKey;
      const dx = (ev.clientX - x0) / z, dy = (ev.clientY - y0) / z;
      if (corner && !free) {
        const s = Math.max(MIN / Math.min(w0, h0), 1 + (sx * dx / w0 + sy * dy / h0) / 2);
        w = w0 * s; hh = h0 * s;
      } else {
        w = sx ? w0 + sx * dx : w0; hh = sy ? h0 + sy * dy : h0;
      }
      w = Math.max(MIN, Math.min(this.limit(), w)); hh = Math.max(MIN, hh);
      if (corner && !free) hh = w * h0 / w0;
      if (!raf) raf = requestAnimationFrame(apply);
    };
    const finish = ok => {
      h.removeEventListener('pointermove', move); h.removeEventListener('pointerup', up); h.removeEventListener('pointercancel', cancel); document.removeEventListener('keydown', key, true);
      if (h.hasPointerCapture(id)) h.releasePointerCapture(id);
      if (raf) cancelAnimationFrame(raf);
      if (ok) { this.setSize(img, w, hh); ed.afterInput(); ed.touch(true); }
      else { was.w ? img.setAttribute('width', was.w) : img.removeAttribute('width'); was.h ? img.setAttribute('height', was.h) : img.removeAttribute('height'); }
      this.last = ''; this.update();
    };
    const up = () => finish(true), cancel = () => finish(false);
    const key = ev => { if (ev.key === 'Escape') { ev.stopPropagation(); ev.preventDefault(); finish(false); } };
    h.addEventListener('pointermove', move); h.addEventListener('pointerup', up); h.addEventListener('pointercancel', cancel);
    document.addEventListener('keydown', key, true);
  }
  // Both numbers are stored only when the picture is no longer in its own proportions.
  setSize(img, w, h, live = false) {
    img.setAttribute('width', String(Math.round(w)));
    const nat = this.natural(img);
    if (nat && Math.abs(w / h - nat) / nat < 0.015) img.removeAttribute('height');
    else img.setAttribute('height', String(Math.round(h)));
    if (live) this.update();
  }

  // ---- moving ----
  press(e) {
    const img = e.target.closest && e.target.closest('img');
    if (!img || !this.ed.page.contains(img) || e.button > 0) return;
    const touch = e.pointerType === 'touch';
    // The first touch only selects, so scrolling with a finger over a picture still works; the next drag moves it.
    if (touch && this.img !== img) return;
    if (this.img !== img) {
      const r = document.createRange(); r.selectNode(img);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      this.select(img);
    }
    const x0 = e.clientX, y0 = e.clientY, id = e.pointerId;
    let drag = null;
    const start = () => {
      const ed = this.ed;
      const b = img.getBoundingClientRect();
      const ghost = img.cloneNode(false);
      ghost.removeAttribute('data-id'); ghost.className = 'pic-ghost'; ghost.removeAttribute('data-wrap');
      ghost.style.width = Math.min(b.width, 240) + 'px'; ghost.style.height = 'auto';
      document.body.append(ghost);
      drag = { ghost, target: null, wrap: img.getAttribute('data-wrap') };
      this.drop.hidden = false;
      img.style.opacity = '.4';
      ed.page.setPointerCapture?.(id);
    };
    const place = ev => {
      if (!drag) return;
      drag.ghost.style.left = ev.clientX + 12 + 'px'; drag.ghost.style.top = ev.clientY + 12 + 'px';
      const at = pointToRange(ev.clientX, ev.clientY);
      const ok = at && this.ed.page.contains(at.startContainer) && !img.contains(at.startContainer) && !at.startContainer.closest?.('.pgsp') && !(at.startContainer.parentElement && at.startContainer.parentElement.closest('tr.pgsp'));
      drag.target = ok ? at : null;
      if (!ok) { this.drop.hidden = true; return; }
      const rr = at.getClientRects()[0] || (at.startContainer.nodeType === 1 ? at.startContainer.getBoundingClientRect() : at.startContainer.parentElement.getBoundingClientRect());
      Object.assign(this.drop.style, { left: rr.left + 'px', top: rr.top + 'px', height: Math.max(14, rr.height || 18) + 'px' });
      this.drop.hidden = false;
      // Near the top or bottom edge the page scrolls along.
      const c = this.ed.canvas.getBoundingClientRect();
      drag.scroll = ev.clientY < c.top + 40 ? -14 : ev.clientY > c.bottom - 40 ? 14 : 0;
      drag.x = ev.clientX;
      if (drag.scroll && !drag.raf) { const tick = () => { drag.raf = 0; if (drag.scroll) { this.ed.canvas.scrollTop += drag.scroll; drag.raf = requestAnimationFrame(tick); } }; drag.raf = requestAnimationFrame(tick); }
    };
    const move = ev => {
      if (ev.pointerId !== id) return;
      if (!drag) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < 5) return;
        start();
      }
      ev.preventDefault();
      place(ev);
    };
    const end = (ev, ok) => {
      removeEventListener('pointermove', move, true); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', cancel, true); removeEventListener('keydown', key, true);
      if (!drag) return;
      const d = drag; drag = null;
      d.scroll = 0; if (d.raf) cancelAnimationFrame(d.raf);
      d.ghost.remove(); this.drop.hidden = true; img.style.opacity = '';
      if (!img.getAttribute('style')) img.removeAttribute('style');
      if (ok && d.target) this.moveTo(img, d.target, d.wrap && (d.x !== undefined) ? this.sideAt(d.x) : null);
      this.last = ''; this.update();
    };
    const up = ev => { if (ev.pointerId === id) end(ev, true); }, cancel = ev => { if (ev.pointerId === id) end(ev, false); };
    const key = ev => { if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); end(ev, false); } };
    addEventListener('pointermove', move, true); addEventListener('pointerup', up, true); addEventListener('pointercancel', cancel, true); addEventListener('keydown', key, true);
  }
  // A picture that floats goes to the side of the column where it is dropped.
  sideAt(x) {
    const r = this.ed.page.getBoundingClientRect();
    return x < r.left + r.width / 2 ? 'left' : 'right';
  }
  moveTo(img, range, side) {
    const ed = this.ed;
    ed.commit();
    const marker = document.createComment('');
    img.replaceWith(marker);
    let r = range;
    try { r.insertNode(img); } catch { marker.replaceWith(img); return; }
    marker.remove();
    if (side) img.setAttribute('data-wrap', side);
    const sel = document.createRange(); sel.selectNode(img);
    const s = getSelection(); s.removeAllRanges(); s.addRange(sel);
    ed.afterInput();
    ed.touch(true);
    this.select(img);
  }
}

function el(tag, cls) { const e = document.createElement(tag); e.className = cls; return e; }
function pointToRange(x, y) {
  if (document.caretPositionFromPoint) {
    const p = document.caretPositionFromPoint(x, y);
    if (!p) return null;
    const r = document.createRange(); try { r.setStart(p.offsetNode, p.offset); } catch { return null; } r.collapse(true); return r;
  }
  return document.caretRangeFromPoint ? document.caretRangeFromPoint(x, y) : null;
}
