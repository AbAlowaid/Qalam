// The filmstrip: a thumbnail of every slide, to select, reorder and manage them. Thumbnails are redrawn only for slides that changed.
import { renderSlide, fitAll } from './render.js';
import * as M from './model.js';
import { t, isAr, num } from '../../sheets/js/i18n.js';
import { el } from '../../sheets/js/util.js';
import { icon } from './icons.js';

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export class Filmstrip {
  constructor(ed, host) {
    this.ed = ed; this.host = host;
    this.list = el('ol', { class: 'film-list', role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': t('Slides', 'الشرائح') });
    host.append(this.list);
    this.cache = new Map(); this.k = 0.2; this.drag = null; this.anchor = 0; this.onMenu = null; this.onAdd = null;
    this.timer = 0;
    new ResizeObserver(() => this.measure()).observe(host);
    ed.on('load', () => { this.anchor = 0; this.cache.clear(); this.render(); });
    ed.on('slide', () => this.sync());
    ed.on('slides', () => this.sync());
    ed.on('change', () => this.later());
    ed.on('history', () => this.later());
    this.bind();
  }
  later() { clearTimeout(this.timer); this.timer = setTimeout(() => this.render(), 160); }
  sig() { const d = this.ed.deck; return JSON.stringify([d.colors, d.dir, d.size, d.deco, d.head, d.body, d.footer, d.trans]); }
  measure() {
    const [W] = this.ed.deck.size;
    const frame = this.list.querySelector('.tframe');
    const w = frame ? frame.clientWidth : Math.max(60, this.host.clientWidth - 56);
    const k = w / W;
    if (Math.abs(k - this.k) > 0.002) { this.k = k; this.list.style.setProperty('--k', String(k)); }
  }
  render() {
    const ed = this.ed, deck = ed.deck, [W, H] = deck.size, sig0 = this.sig();
    if (sig0 !== this.sig0) { this.cache.clear(); this.sig0 = sig0; }
    const ids = new Set(deck.slides.map(s => s.id));
    for (const id of [...this.cache.keys()]) if (!ids.has(id)) this.cache.delete(id);
    const items = deck.slides.map((s, i) => {
      const sig = JSON.stringify(s) + ':' + i + ':' + deck.slides.length;
      let c = this.cache.get(s.id);
      if (!c) { c = { li: el('li', { class: 'thumb', role: 'option', tabindex: '-1' }), sig: '' }; this.cache.set(s.id, c); }
      if (c.sig !== sig) {
        c.sig = sig;
        const frame = el('div', { class: 'tframe' });
        frame.style.aspectRatio = W + ' / ' + H;
        const scale = el('div', { class: 'tscale' });
        scale.style.width = W + 'px'; scale.style.height = H + 'px';
        const slide = renderSlide(s, deck, { images: ed.images, mode: 'thumb', index: i, total: deck.slides.length, lang: document.documentElement.lang });
        scale.append(slide);
        frame.append(scale);
        const title = M.deckTitle({ slides: [s] });
        const n = el('span', { class: 'tnum', 'aria-hidden': 'true', text: isAr() ? num(i + 1) : String(i + 1) });
        c.li.replaceChildren(n, frame, s.hide ? el('span', { class: 'thide', title: t('Hidden slide', 'شريحة مخفية'), html: icon('eye', '', 14) }) : '');
        c.li.dataset.hidden = s.hide ? '1' : '';
        c.li.setAttribute('aria-label', t(`Slide ${i + 1}`, `الشريحة ${num(i + 1)}`) + (title ? ': ' + title : '') + (s.hide ? t(' (hidden)', ' (مخفية)') : ''));
        c.fit = () => fitAll(scale);
      }
      c.li.dataset.id = s.id; c.li.dataset.i = String(i);
      return c;
    });
    // Keep focus and pointer targets intact when a pending thumbnail refresh runs.
    const reordered = this.list.children.length !== items.length || items.some((c, i) => this.list.children[i] !== c.li);
    if (reordered) {
      const focused = this.list.contains(document.activeElement);
      this.list.replaceChildren(...items.map(c => c.li));
      if (focused) items[ed.cur]?.li.focus({ preventScroll: true });
    }
    this.measure();
    for (const c of items) if (c.fit) { c.fit(); c.fit = null; }
    this.sync(reordered, true);
  }
  sync(reveal = true, all = false) {
    const ed = this.ed, sel = new Set(ed.slides);
    // Navigation usually changes just two items. A delayed thumbnail update
    // must not reset a user's scroll while they're looking for another slide.
    const changed = all ? ed.deck.slides.keys() : new Set([...(this.active || []), ...sel]);
    for (const i of changed) {
      const li = this.list.children[i];
      if (!li) continue;
      const on = String(sel.has(i));
      if (li.getAttribute('aria-selected') !== on) li.setAttribute('aria-selected', on);
      li.classList.toggle('current', i === ed.cur);
      const index = i === ed.cur ? 0 : -1;
      if (li.tabIndex !== index) li.tabIndex = index;
    }
    this.active = sel;
    const cur = this.list.children[ed.cur];
    if (reveal && cur) { const r = cur.getBoundingClientRect(), h = this.host.getBoundingClientRect(); if (r.top < h.top || r.bottom > h.bottom) cur.scrollIntoView({ block: 'nearest', behavior: reduced() ? 'instant' : 'smooth' }); }
  }
  indexOf(target) {
    // The slide inside the list item also has class "thumb", but only the item owns the index.
    const li = target.closest?.('li.thumb[data-i]');
    if (li?.parentElement !== this.list) return -1;
    const i = Number(li.dataset.i);
    if (this.ed.deck.slides[i]?.id === li.dataset.id) return i;
    // The deck may already have changed order during the deferred refresh.
    return this.ed.deck.slides.findIndex(slide => slide.id === li.dataset.id);
  }
  bind() {
    const L = this.list, ed = this.ed;
    const finish = cancelled => {
      const d = this.drag;
      if (!d) return;
      clearTimeout(d.timer);
      this.drag = null;
      if (L.hasPointerCapture(d.id)) L.releasePointerCapture(d.id);
      if (!d.pending) this.endDrag(d, cancelled);
      if (cancelled && d.previous && ed.deck === d.deck && ed.deck.slides[d.previous.cur] === d.previous.slide) {
        const p = d.previous;
        this.anchor = p.anchor;
        if (ed.cur !== p.cur || ed.slides !== p.slides) {
          ed.selectSlides(p.slides, p.cur);
          ed.select(p.objects);
        }
      } else if (d.pending && !cancelled && d.touch) {
        const i = this.indexOf(d.item);
        if (i >= 0) { this.anchor = i; ed.goSlide(i); }
      }
    };
    L.addEventListener('pointerdown', e => {
      finish(true);
      if (e.button !== 0 || !e.isPrimary) return;
      const i = this.indexOf(e.target); if (i < 0) return;
      const d = this.drag = { i, item: e.target.closest('li.thumb'), x: e.clientX, y: e.clientY, id: e.pointerId, pending: true };
      d.deck = ed.deck;
      d.previous = { cur: ed.cur, slide: ed.slide, slides: ed.slides, objects: ed.sel, anchor: this.anchor };
      if (e.pointerType === 'touch') {
        // A swipe scrolls the list without changing the current slide.
        d.touch = true;
        d.timer = setTimeout(() => {
          if (this.indexOf(d.item) !== i) { finish(true); return; }
          if (!ed.slides.includes(i)) ed.goSlide(i);
          this.beginDrag();
        }, 380);
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (e.shiftKey) { const a = Math.min(this.anchor, i), b = Math.max(this.anchor, i); ed.selectSlides(Array.from({ length: b - a + 1 }, (_, n) => a + n), i); }
      else if (mod) { const s = new Set(ed.slides); if (s.has(i) && s.size > 1) s.delete(i); else s.add(i); this.anchor = i; ed.selectSlides([...s], i); }
      else { if (!ed.slides.includes(i)) ed.goSlide(i); else if (i !== ed.cur) ed.selectSlides(ed.slides, i); this.anchor = i; }
    });
    addEventListener('pointermove', e => {
      const d = this.drag; if (!d || d.id !== e.pointerId) return;
      if (!d.touch && !(e.buttons & 1)) { finish(true); return; }
      if (d.pending) {
        if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > (d.touch ? 12 : 5)) {
          if (d.touch) finish(true);
          else { this.beginDrag(); this.dragMove(e); }
        }
        return;
      }
      this.dragMove(e);
    });
    const up = e => { if (this.drag?.id === e.pointerId) finish(e.type === 'pointercancel'); };
    addEventListener('pointerup', up); addEventListener('pointercancel', up);
    L.addEventListener('lostpointercapture', e => {
      if (e.target === L && this.drag?.id === e.pointerId) finish(true);
    });
    addEventListener('blur', () => finish(true));
    addEventListener('keydown', e => {
      if (e.key !== 'Escape' || !this.drag) return;
      e.preventDefault();
      e.stopPropagation();
      finish(true);
    }, true);
    L.addEventListener('contextmenu', e => { const i = this.indexOf(e.target); if (i < 0) return; e.preventDefault(); if (!ed.slides.includes(i)) ed.goSlide(i); this.sync(); this.onMenu && this.onMenu(e, i); });
    L.addEventListener('keydown', e => this.key(e));
    L.addEventListener('dblclick', () => ed.emit('focusstage'));
    this.host.addEventListener('contextmenu', e => { if (e.target === this.host || e.target === this.list) { e.preventDefault(); this.onMenu && this.onMenu(e, -1); } });
  }
  beginDrag() {
    const d = this.drag; if (!d) return;
    d.pending = false;
    try { this.list.setPointerCapture(d.id); } catch { /* pointer already released */ }
    const li = d.item;
    d.ghost = el('div', { class: 'film-ghost', 'aria-hidden': 'true', text: String(this.ed.slides.length > 1 ? this.ed.slides.length : d.i + 1) });
    d.line = el('div', { class: 'film-drop', 'aria-hidden': 'true' });
    document.body.append(d.ghost); this.host.append(d.line);
    li.classList.add('dragging');
    this.host.classList.add('dragging');
    if (d.touch) navigator.vibrate && navigator.vibrate(8);
  }
  dragMove(e) {
    const d = this.drag; if (!d || !d.ghost) return;
    d.ghost.style.left = e.clientX + 12 + 'px'; d.ghost.style.top = e.clientY + 8 + 'px';
    const items = this.list.children, hostR = this.host.getBoundingClientRect();
    if (!items.length) return;
    // auto-scroll near the edges
    if (e.clientY < hostR.top + 36) this.host.scrollTop -= 14; else if (e.clientY > hostR.bottom - 36) this.host.scrollTop += 14;
    let to = 0, end = items.length;
    while (to < end) {
      const middle = (to + end) >>> 1, r = items[middle].getBoundingClientRect();
      if (e.clientY < r.top + r.height / 2) end = middle;
      else to = middle + 1;
    }
    d.to = to;
    const ref = items[Math.min(to, items.length - 1)].getBoundingClientRect();
    const y = (to >= items.length ? ref.bottom + 4 : ref.top - 4) - hostR.top + this.host.scrollTop;
    d.line.style.top = y + 'px';
  }
  endDrag(d, cancelled) {
    d.ghost && d.ghost.remove(); d.line && d.line.remove();
    this.host.classList.remove('dragging');
    d.item.classList.remove('dragging');
    if (cancelled || d.to == null || this.indexOf(d.item) !== d.i) return;
    const ed = this.ed, moving = ed.slides.includes(d.i) ? [...ed.slides] : [d.i];
    // the drop position counts slides that stay in place before it
    const before = moving.filter(i => i < d.to).length;
    const to = d.to - before;
    const same = moving.every((m, n) => m === to + n);
    if (!same) ed.moveSlides(moving, to);
  }
  key(e) {
    const ed = this.ed;
    if (e.target.closest('input, textarea')) return;
    const i = ed.cur, n = ed.count, k = e.key;
    const mod = e.ctrlKey || e.metaKey;
    if ((e.altKey || (mod && e.shiftKey)) && (k === 'ArrowUp' || k === 'ArrowDown')) { e.preventDefault(); ed.moveSlideBy(k === 'ArrowUp' ? -1 : 1); return; }
    if (k === 'ArrowDown' || k === 'ArrowUp' || k === 'ArrowRight' || k === 'ArrowLeft') {
      e.preventDefault();
      const next = Math.min(n - 1, Math.max(0, i + (k === 'ArrowUp' || k === 'ArrowLeft' ? -1 : 1)));
      if (e.shiftKey) { const a = Math.min(this.anchor, next), b = Math.max(this.anchor, next); ed.selectSlides(Array.from({ length: b - a + 1 }, (_, m) => a + m), next); }
      else { this.anchor = next; ed.goSlide(next); }
      const li = this.list.children[next]; li && li.focus({ preventScroll: true });
      return;
    }
    if (k === 'Home' || k === 'End') { e.preventDefault(); const to = k === 'Home' ? 0 : n - 1; this.anchor = to; ed.goSlide(to); this.list.children[to]?.focus({ preventScroll: true }); return; }
    if (k === 'Delete' || k === 'Backspace') { e.preventDefault(); ed.deleteSlides(); return; }
    if (k === 'Enter') { e.preventDefault(); ed.emit('focusstage'); return; }
    if (k === 'ContextMenu' || (e.shiftKey && k === 'F10')) { e.preventDefault(); const li = this.list.children[i]; if (!li) return; const r = li.getBoundingClientRect(); this.onMenu && this.onMenu({ clientX: r.left + 20, clientY: r.top + 20, preventDefault() {} }, i); }
  }
}
