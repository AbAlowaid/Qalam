// Presenting: full screen, keyboard and touch, speaker notes, a laser pointer, a pen, a timer and slide transitions.
// The arrow keys follow the reading direction of the deck: in a right-to-left deck the left arrow goes forward.
import { renderSlide, fitAll } from './render.js';
import * as M from './model.js';
import { t, isAr, num } from '../../sheets/js/i18n.js';
import { icon } from './icons.js';
import { el } from '../../sheets/js/util.js';

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const fmtTime = s => { const m = Math.floor(s / 60), r = s % 60; return (isAr() ? num(m) : String(m)).padStart(isAr() ? 1 : 2, isAr() ? '٠' : '0') + ':' + (isAr() ? num(r).padStart(2, '٠') : String(r).padStart(2, '0')); };

export class Presenter {
  constructor(ed) {
    this.ed = ed; this.root = null; this.on = false;
    this.index = 0; this.timer = 0; this.started = 0; this.hudTimer = 0;
    this.tool = null; this.ink = new Map(); this.stroke = null; this.digits = ''; this.black = null;
    this.busy = false;
    this.listeners = new Set();
  }
  onExit(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  get deck() { return this.ed.deck; }
  get rtl() { return this.deck.dir === 'rtl'; }
  visible(i) { const s = this.deck.slides[i]; return !!s && !s.hide; }
  nextIndex(from, step) { let i = from + step; while (i >= 0 && i < this.deck.slides.length && !this.visible(i)) i += step; return i >= 0 && i < this.deck.slides.length ? i : -1; }

  start(index = 0) {
    if (this.on) return;
    this.on = true; this.prevFocus = document.activeElement;
    this.index = Math.min(Math.max(0, index), this.deck.slides.length - 1);
    this.started = Date.now(); this.ink.clear(); this.tool = null; this.black = null;
    const r = this.root = el('div', { class: 'present', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('Presentation', 'العرض التقديمي'), tabindex: '-1', dir: this.rtl ? 'rtl' : 'ltr' });
    r.dataset.cursor = 'auto';
    this.stageEl = el('div', { class: 'pstage' });
    this.ink2 = el('canvas', { class: 'pink', 'aria-hidden': 'true' });
    this.laser = el('div', { class: 'plaser', 'aria-hidden': 'true', hidden: true });
    this.blackEl = el('div', { class: 'pblack', hidden: true });
    this.live = el('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' });
    this.notesEl = el('div', { class: 'pnotes', hidden: true, 'aria-label': t('Speaker notes', 'ملاحظات المتحدث') });
    this.hud = this.buildHud();
    r.append(this.stageEl, this.ink2, this.laser, this.blackEl, this.notesEl, this.hud, this.live);
    document.body.append(r);
    document.documentElement.classList.add('presenting');
    this.bind();
    this.layout();
    this.show(this.index, 0, true);
    r.focus({ preventScroll: true });
    this.timer = setInterval(() => this.tick(), 1000);
    this.wake();
    if (window.warraqDesktop?.presenting) { window.warraqDesktop.presenting(true); return; }
    const fs = r.requestFullscreen || r.webkitRequestFullscreen;
    if (fs) { try { const p = fs.call(r); if (p && p.catch) p.catch(() => {}); } catch { /* fullscreen refused; the overlay still fills the window */ } }
  }
  stop() {
    if (!this.on) return;
    this.on = false;
    window.warraqDesktop?.presenting?.(false);
    clearInterval(this.timer); clearTimeout(this.hudTimer);
    this.unbind();
    const r = this.root; this.root = null;
    if (document.fullscreenElement === r) { try { document.exitFullscreen(); } catch { /* ignore */ } }
    r.remove();
    document.documentElement.classList.remove('presenting');
    for (const f of this.listeners) f(this.index);
    const pf = this.prevFocus; this.prevFocus = null;
    if (pf && pf.isConnected) pf.focus({ preventScroll: true });
  }

  // ---- the slide -----------------------------------------------------------------------------------------------------------------
  layer(i) {
    const [W, H] = this.deck.size;
    const wrap = el('div', { class: 'player' });
    wrap.style.width = W + 'px'; wrap.style.height = H + 'px';
    const s = renderSlide(this.deck.slides[i], this.deck, { images: this.ed.images, mode: 'view', index: i, total: this.deck.slides.length, lang: document.documentElement.lang });
    wrap.append(s);
    return wrap;
  }
  layout() {
    const [W, H] = this.deck.size, vw = this.root.clientWidth, vh = this.root.clientHeight;
    const k = Math.min(vw / W, vh / H);
    this.k = k;
    Object.assign(this.stageEl.style, { width: W * k + 'px', height: H * k + 'px', left: (vw - W * k) / 2 + 'px', top: (vh - H * k) / 2 + 'px' });
    this.stageEl.style.setProperty('--k', String(k));
    const c = this.ink2, dpr = devicePixelRatio || 1;
    Object.assign(c.style, { left: this.stageEl.style.left, top: this.stageEl.style.top, width: W * k + 'px', height: H * k + 'px' });
    c.width = Math.round(W * k * dpr); c.height = Math.round(H * k * dpr);
    this.redraw();
  }
  show(i, dir = 1, first = false) {
    const prev = this.cur;
    const next = this.layer(i);
    this.stageEl.append(next);
    fitAll(next);
    this.cur = next;
    const s = this.deck.slides[i];
    const kind = first ? 'none' : (dir > 0 ? (s.trans || this.deck.trans) : (this.deck.slides[this.index].trans || this.deck.trans));
    this.index = i;
    const done = () => { for (const n of [...this.stageEl.children]) if (n !== next) n.remove(); this.busy = false; };
    if (!prev || kind === 'none' || reduced()) { done(); } else { this.busy = true; this.transition(kind, prev, next, dir).then(done, done); }
    this.redraw();
    this.updateHud();
    const title = M.deckTitle({ slides: [s] });
    this.live.textContent = t(`Slide ${i + 1} of ${this.deck.slides.length}`, `الشريحة ${num(i + 1)} من ${num(this.deck.slides.length)}`) + (title ? ': ' + title : '');
    this.notesEl.replaceChildren(el('p', { dir: 'auto', text: s.notes || t('No notes for this slide.', 'لا ملاحظات لهذه الشريحة.') }));
  }
  transition(kind, from, to, dir) {
    const [W] = this.deck.size, sgn = (this.rtl ? -1 : 1) * dir, ms = 450, ease = 'cubic-bezier(.2,.7,.2,1)';
    const opt = { duration: ms, easing: ease, fill: 'both' };
    const both = [];
    const anim = (n, kf, o = opt) => both.push(n.animate(kf, o).finished);
    to.style.zIndex = '2'; from.style.zIndex = '1';
    switch (kind) {
      case 'fade': anim(to, [{ opacity: 0 }, { opacity: 1 }]); break;
      case 'push': anim(from, [{ transform: 'translateX(0)' }, { transform: `translateX(${-sgn * W}px)` }]); anim(to, [{ transform: `translateX(${sgn * W}px)` }, { transform: 'translateX(0)' }]); break;
      case 'cover': anim(to, [{ transform: `translateX(${sgn * W}px)` }, { transform: 'translateX(0)' }]); break;
      case 'wipe': anim(to, [{ clipPath: sgn > 0 ? 'inset(0 0 0 100%)' : 'inset(0 100% 0 0)' }, { clipPath: 'inset(0 0 0 0)' }]); break;
      case 'zoom': anim(to, [{ opacity: 0, transform: 'scale(.82)' }, { opacity: 1, transform: 'scale(1)' }]); break;
      default: return Promise.resolve();
    }
    return Promise.all(both);
  }
  go(delta) {
    if (this.busy && !reduced()) { /* a quick second press jumps on */ }
    const to = this.nextIndex(this.index, delta);
    if (to < 0) { if (delta > 0) this.finish(); return; }
    this.black = null; this.blackEl.hidden = true;
    this.show(to, delta);
  }
  jump(i) { i = Math.min(Math.max(0, i), this.deck.slides.length - 1); if (i === this.index) return; this.show(i, i > this.index ? 1 : -1); }
  // Past the last slide: a quiet end screen, the way other presenters do it.
  finish() {
    this.blackEl.hidden = false; this.blackEl.dataset.end = '1';
    this.blackEl.textContent = t('End of the presentation. Press any key to leave.', 'انتهى العرض. اضغط أي مفتاح للخروج.');
    this.black = 'end';
  }

  // ---- controls ------------------------------------------------------------------------------------------------------------------
  buildHud() {
    const btn = (id, label, ic, fn) => { const b = el('button', { class: 'ph-btn', type: 'button', 'data-act': id, 'aria-label': label, title: label, html: icon(ic, '', 20) }); b.addEventListener('click', e => { e.stopPropagation(); fn(); this.root && this.root.focus({ preventScroll: true }); }); b.addEventListener('pointerdown', e => e.stopPropagation()); return b; };
    const rtl = this.rtl;
    this.counter = el('span', { class: 'ph-count', 'aria-hidden': 'true' });
    this.clock = el('span', { class: 'ph-clock', 'aria-hidden': 'true' });
    const prev = btn('prev', t('Previous slide', 'الشريحة السابقة'), rtl ? 'chevR' : 'chevL', () => this.go(-1));
    const next = btn('next', t('Next slide', 'الشريحة التالية'), rtl ? 'chevL' : 'chevR', () => this.go(1));
    this.btns = {
      laser: btn('laser', t('Laser pointer (L)', 'مؤشر ليزر (L)'), 'laser', () => this.setTool('laser')),
      pen: btn('pen', t('Pen (P)', 'قلم (P)'), 'pen', () => this.setTool('pen')),
      notes: btn('notes', t('Speaker notes (N)', 'ملاحظات المتحدث (N)'), 'notes', () => this.toggleNotes()),
      black: btn('black', t('Black screen (B)', 'شاشة سوداء (B)'), 'blackout', () => this.toggleBlack()),
    };
    const exit = btn('exit', t('End presentation (Esc)', 'إنهاء العرض (Esc)'), 'close', () => this.stop());
    const h = el('div', { class: 'phud', role: 'toolbar', 'aria-label': t('Presentation controls', 'عناصر التحكم في العرض') }, prev, this.counter, next, el('span', { class: 'ph-sep' }), this.btns.laser, this.btns.pen, this.btns.notes, this.btns.black, this.clock, exit);
    h.addEventListener('pointerdown', e => e.stopPropagation());
    return h;
  }
  updateHud() {
    this.counter.textContent = isAr() ? `${num(this.index + 1)} / ${num(this.deck.slides.length)}` : `${this.index + 1} / ${this.deck.slides.length}`;
    this.btns.laser.setAttribute('aria-pressed', String(this.tool === 'laser')); this.btns.pen.setAttribute('aria-pressed', String(this.tool === 'pen'));
    this.btns.notes.setAttribute('aria-pressed', String(!this.notesEl.hidden)); this.btns.black.setAttribute('aria-pressed', String(this.black === 'black'));
    const p = this.hud.querySelector('[data-act=prev]'), n = this.hud.querySelector('[data-act=next]');
    p.disabled = this.nextIndex(this.index, -1) < 0; n.disabled = false;
    this.tick();
  }
  tick() { if (this.clock) this.clock.textContent = fmtTime(Math.floor((Date.now() - this.started) / 1000)); }
  setTool(tool) {
    this.tool = this.tool === tool ? null : tool;
    this.root.dataset.tool = this.tool || '';
    this.laser.hidden = this.tool !== 'laser';
    this.root.dataset.cursor = this.tool === 'laser' ? 'none' : 'auto';
    this.updateHud();
  }
  toggleNotes() { this.notesEl.hidden = !this.notesEl.hidden; this.root.classList.toggle('with-notes', !this.notesEl.hidden); this.updateHud(); }
  toggleBlack(kind = 'black') {
    if (this.black === kind) { this.black = null; this.blackEl.hidden = true; }
    else { this.black = kind; this.blackEl.hidden = false; this.blackEl.dataset.end = ''; this.blackEl.textContent = ''; this.blackEl.dataset.kind = kind; }
    this.updateHud();
  }
  wake() {
    this.root.classList.add('awake'); this.root.dataset.cursor = this.tool === 'laser' ? 'none' : 'auto';
    clearTimeout(this.hudTimer);
    this.hudTimer = setTimeout(() => { if (!this.root) return; if (this.hud.contains(document.activeElement) && document.activeElement.matches(':focus-visible')) return; this.root.classList.remove('awake'); if (this.tool !== 'pen') this.root.dataset.cursor = 'none'; }, 2800);
  }

  // ---- ink ---------------------------------------------------------------------------------------------------------------------
  redraw() {
    const c = this.ink2, g = c.getContext('2d'), k = this.k * (devicePixelRatio || 1);
    g.clearRect(0, 0, c.width, c.height);
    g.lineCap = 'round'; g.lineJoin = 'round'; g.strokeStyle = '#E5484D'; g.lineWidth = 4 * k;
    for (const st of this.ink.get(this.index) || []) { g.beginPath(); st.forEach(([x, y], i) => (i ? g.lineTo(x * k, y * k) : g.moveTo(x * k, y * k))); if (st.length === 1) g.lineTo(st[0][0] * k + 0.1, st[0][1] * k); g.stroke(); }
  }
  pt(e) { const r = this.stageEl.getBoundingClientRect(); return [(e.clientX - r.left) / this.k, (e.clientY - r.top) / this.k]; }

  // ---- events ------------------------------------------------------------------------------------------------------------------
  bind() {
    const ac = this.ac = new AbortController(), o = { signal: ac.signal };
    const r = this.root;
    addEventListener('keydown', e => this.key(e), { signal: ac.signal, capture: true });
    addEventListener('resize', () => this.layout(), o);
    document.addEventListener('fullscreenchange', () => { if (this.on && !document.fullscreenElement && this.fsSeen) this.stop(); if (document.fullscreenElement) this.fsSeen = true; }, o);
    r.addEventListener('pointermove', e => { this.wake(); if (this.tool === 'laser') { const [x, y] = this.pt(e); this.laser.style.transform = `translate(${x * this.k}px, ${y * this.k}px)`; Object.assign(this.laser.style, { left: this.stageEl.style.left, top: this.stageEl.style.top }); } if (this.stroke) { this.stroke.push(this.pt(e)); this.redraw(); } }, o);
    r.addEventListener('pointerdown', e => {
      if (e.button > 0) return;
      this.wake();
      if (this.tool === 'pen') { this.stroke = [this.pt(e)]; const l = this.ink.get(this.index) || []; l.push(this.stroke); this.ink.set(this.index, l); r.setPointerCapture(e.pointerId); this.redraw(); return; }
      this.down = { x: e.clientX, y: e.clientY, t: Date.now(), id: e.pointerId, touch: e.pointerType === 'touch' };
    }, o);
    r.addEventListener('pointerup', e => {
      if (this.stroke) { this.stroke = null; return; }
      const d = this.down; this.down = null;
      if (!d || d.id !== e.pointerId || this.tool === 'laser' && false) return;
      const dx = e.clientX - d.x, dy = e.clientY - d.y;
      if (Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.4) { this.go((dx < 0) !== this.rtl ? 1 : -1); return; }
      if (Math.abs(dx) < 10 && Math.abs(dy) < 10) {
        if (this.black === 'end') return this.stop();
        // a tap on the starting third goes back; anywhere else goes forward
        const third = r.clientWidth / 3, fromStart = this.rtl ? e.clientX > r.clientWidth - third : e.clientX < third;
        if (d.touch && fromStart) this.go(-1); else this.go(1);
      }
    }, o);
    r.addEventListener('pointercancel', () => { this.stroke = null; this.down = null; }, o);
    r.addEventListener('contextmenu', e => { e.preventDefault(); this.go(-1); }, o);
    r.addEventListener('wheel', e => { if (Math.abs(e.deltaY) < 12 || this.wheelLock) return; this.wheelLock = true; setTimeout(() => { this.wheelLock = false; }, 350); this.go(e.deltaY > 0 ? 1 : -1); }, { passive: true, signal: ac.signal });
  }
  unbind() { if (this.ac) this.ac.abort(); this.ac = null; this.fsSeen = false; }
  key(e) {
    if (!this.on) return;
    if (e.isComposing) return;
    e.stopPropagation();
    const k = e.key, rtl = this.rtl;
    const swallow = () => { e.preventDefault(); };
    if (this.black === 'end') { swallow(); if (k === 'ArrowLeft' || k === 'ArrowUp' || k === 'PageUp' || k === 'Backspace') { this.black = null; this.blackEl.hidden = true; this.show(this.index, -1); } else this.stop(); return; }
    this.wake();
    if (k === 'Escape') { swallow(); if (this.tool) this.setTool(this.tool); else this.stop(); return; }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (/^[0-9]$/.test(k)) { this.digits = (this.digits + k).slice(-4); clearTimeout(this.dTimer); this.dTimer = setTimeout(() => { this.digits = ''; }, 1500); swallow(); return; }
    if (k === 'Enter' && this.digits) { swallow(); this.jump(parseInt(this.digits, 10) - 1); this.digits = ''; return; }
    switch (k) {
      case 'ArrowRight': swallow(); this.go(rtl ? -1 : 1); break;
      case 'ArrowLeft': swallow(); this.go(rtl ? 1 : -1); break;
      case 'ArrowDown': case 'PageDown': case ' ': case 'Enter': swallow(); this.go(1); break;
      case 'ArrowUp': case 'PageUp': case 'Backspace': swallow(); this.go(-1); break;
      case 'Home': swallow(); this.jump(0); break;
      case 'End': swallow(); this.jump(this.deck.slides.length - 1); break;
      case 'b': case 'B': case '.': swallow(); this.toggleBlack('black'); break;
      case 'w': case 'W': case ',': swallow(); this.toggleBlack('white'); break;
      case 'l': case 'L': swallow(); this.setTool('laser'); break;
      case 'p': case 'P': swallow(); this.setTool('pen'); break;
      case 'e': case 'E': swallow(); this.ink.delete(this.index); this.redraw(); break;
      case 'n': case 'N': swallow(); this.toggleNotes(); break;
      case 'f': case 'F': swallow(); if (document.fullscreenElement) document.exitFullscreen(); else if (this.root.requestFullscreen) this.root.requestFullscreen().catch(() => {}); break;
      case 'Tab': if (!this.root.contains(document.activeElement)) { swallow(); this.hud.querySelector('button').focus(); } break;
      default: break;
    }
  }
}
