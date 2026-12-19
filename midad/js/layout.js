// Page layout on screen: zoom, the paper, and where pages end.
// The document itself is one continuous flow. In print layout, blocks that would cross the end of a page are moved
// to the next one with a margin (or, inside a table, a spacer row), and those are marked so they never reach the saved copy.
// The sizes of the paper are real: pt, mm and cm in CSS, so zoom only scales the picture and never the document.
import { pageBox } from './model.js';
import { hfFor, hfHeight, hasHf, hfFragment, HF_DIST } from './headerfooter.js';
import { fontStack } from './fonts.js';

const PX = 96 / 72;
export const ZOOM_MIN = 0.25, ZOOM_MAX = 4;
const SCREEN_GAP = 22; // pixels between pages on screen

export class Layout {
  constructor(ed) {
    this.ed = ed;
    this.zoom = 1;
    this.mode = 'print'; // 'print' (paper) or 'web' (fit to the screen)
    this.pages = 1;
    this.raf = 0;
    this.pagRaf = 0;
    const c = ed.canvas;
    this.sizer = c.querySelector('.sizer');
    this.wrap = c.querySelector('.paper-wrap');
    this.layer = c.querySelector('.pgs');
    this.pad = 24;
    this.gap = SCREEN_GAP;
    this.ro = new ResizeObserver(() => this.schedule());
    this.ro.observe(c);
    this.ro.observe(ed.page);
    this.pinch();
  }
  get print() { return this.mode === 'print'; }
  box() { return pageBox(this.ed.settings); }
  // The page in the middle of what is on screen.
  pageAtView() {
    if (!this.print) return 0;
    const c = this.ed.canvas, stride = (this.box().h * PX + this.gap) * this.zoom;
    return Math.max(0, Math.min(this.pages - 1, Math.floor((c.scrollTop + c.clientHeight / 3 - this.pad) / stride)));
  }
  // The margins as the page really uses them: a tall header or footer pushes the text away from the edge, as in Word.
  eff() {
    const s = this.ed.settings, m = s.margins, box = this.box();
    const wPt = box.w - m[1] - m[3], size = s.hfSize || 10, k = 72 / 96;
    const h = key => Math.max(hfHeight(s[key], wPt, size), s.hfFirst ? hfHeight(s[key + 'First'], wPt, size) : 0) * k;
    const hh = h('header'), fh = h('footer');
    return {
      top: hh ? Math.max(m[0], Math.min(HF_DIST, m[0] / 2) + hh + 6) : m[0], right: m[1],
      bottom: fh ? Math.max(m[2], Math.min(HF_DIST, m[2] / 2) + fh + 6) : m[2], left: m[3],
    };
  }
  // Fill each page's header and footer. The one being edited is left out; its editing area is drawn instead.
  renderHf() {
    const s = this.ed.settings, kids = [...this.layer.children], pages = kids.length, hf = this.ed.hf;
    const size = s.hfSize || 10, font = fontStack(s.font);
    kids.forEach((pg, i) => {
      for (const n of pg.querySelectorAll('.pg-h, .pg-f')) n.remove();
      for (const kind of ['header', 'footer']) {
        const html = hfFor(s, kind, i);
        if (!hasHf(html) || (hf && hf.active && hf.zone === kind && hf.index === i)) continue;
        const d = document.createElement('div');
        d.className = kind === 'header' ? 'pg-h' : 'pg-f';
        d.style.left = s.margins[3] + 'pt'; d.style.right = s.margins[1] + 'pt'; d.style.fontSize = size + 'pt'; d.style.fontFamily = font;
        if (kind === 'header') d.style.top = Math.min(HF_DIST, s.margins[0] / 2) + 'pt'; else d.style.bottom = Math.min(HF_DIST, s.margins[2] / 2) + 'pt';
        d.append(hfFragment(html, i + 1, pages));
        pg.append(d);
      }
    });
  }
  schedule() { if (!this.raf) this.raf = requestAnimationFrame(() => { this.raf = 0; this.apply(); }); }
  schedulePaginate() { if (!this.pagRaf) this.pagRaf = requestAnimationFrame(() => { this.pagRaf = 0; if (!this.ed.composing) this.paginate(); }); }

  // Apply the paper size, margins and zoom, then place the paper on the desk.
  apply() {
    const { ed } = this;
    const s = ed.settings, box = pageBox(s), c = ed.canvas;
    const cw = c.clientWidth;
    this.pad = cw < 560 ? 10 : 24;
    const sheetW = this.print ? box.w * PX : Math.max(240, (cw - 2 * this.pad) / this.zoom);
    const st = ed.page.style;
    st.width = this.print ? box.w + 'pt' : sheetW + 'px';
    st.minHeight = this.print ? Math.max(box.h * PX, this.minH || 0) + 'px' : '0';
    const m = this.eff();
    st.padding = this.print ? [m.top, m.right, m.bottom, m.left].map(v => v + 'pt').join(' ') : '24px 28px';
    this.wrap.style.transform = `scale(${this.zoom})`;
    const sizerW = Math.max(cw, sheetW * this.zoom + 2 * this.pad);
    const left = (sizerW - sheetW * this.zoom) / 2;
    this.wrap.style.left = left + 'px';
    this.wrap.style.top = this.pad + 'px';
    this.sizer.style.width = sizerW + 'px';
    this.sizer.style.height = ed.page.offsetHeight * this.zoom + 2 * this.pad + 'px';
    this.wrap.style.width = sheetW + 'px';
    this.left = left;
    this.sheetW = sheetW;
    ed.emit('zoom');
  }
  setMode(mode) {
    if (mode === this.mode) return;
    this.mode = mode;
    this.ed.page.classList.toggle('web', !this.print);
    if (!this.print) this.clear();
    this.apply();
    this.schedulePaginate();
  }
  setZoom(z, cx, cy) {
    z = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(z * 100) / 100));
    if (Math.abs(z - this.zoom) < 0.001) return;
    const c = this.ed.canvas, r = c.getBoundingClientRect();
    if (cx === undefined) { cx = r.left + r.width / 2; cy = r.top + r.height / 2; }
    // the point of the page under the cursor or fingers stays where it is
    const px = (c.scrollLeft + cx - r.left - this.left) / this.zoom;
    const py = (c.scrollTop + cy - r.top - this.pad) / this.zoom;
    this.zoom = z;
    this.apply();
    c.scrollLeft = px * z + this.left - (cx - r.left);
    c.scrollTop = py * z + this.pad - (cy - r.top);
  }
  fitWidth() {
    const { ed } = this;
    if (!this.print) return this.setZoom(1);
    const box = pageBox(ed.settings);
    this.setZoom((ed.canvas.clientWidth - 2 * (ed.canvas.clientWidth < 560 ? 10 : 24)) / (box.w * PX));
  }
  // Wheel with ctrl (a trackpad pinch), Safari gestures, and two fingers.
  pinch() {
    const c = this.ed.canvas;
    c.addEventListener('wheel', e => {
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      this.setZoom(this.zoom * Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.01)), e.clientX, e.clientY);
    }, { passive: false });
    let g0 = 1;
    c.addEventListener('gesturestart', e => { e.preventDefault(); g0 = this.zoom; });
    c.addEventListener('gesturechange', e => { e.preventDefault(); this.setZoom(g0 * e.scale, e.clientX, e.clientY); });
    c.addEventListener('gestureend', e => e.preventDefault());
    const pts = new Map();
    let d0 = 0, z0 = 1;
    const dist = () => { const [a, b] = [...pts.values()]; return Math.hypot(a.x - b.x, a.y - b.y); };
    const mid = () => { const [a, b] = [...pts.values()]; return [(a.x + b.x) / 2, (a.y + b.y) / 2]; };
    c.addEventListener('pointerdown', e => {
      if (e.pointerType !== 'touch') return;
      pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pts.size === 2) { d0 = dist(); z0 = this.zoom; }
    });
    c.addEventListener('pointermove', e => {
      if (!pts.has(e.pointerId)) return;
      pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pts.size === 2 && d0 > 10) { const [x, y] = mid(); this.setZoom(z0 * dist() / d0, x, y); }
    });
    const up = e => { pts.delete(e.pointerId); d0 = 0; };
    c.addEventListener('pointerup', up);
    c.addEventListener('pointercancel', up);
  }

  // For the printer: pages butt against each other, and the paper layout is used even when the screen shows a web layout.
  // Returns a function that puts the screen layout back.
  forPrint() {
    const was = this.mode;
    this.gap = 0; this.mode = 'print';
    this.ed.page.classList.remove('web');
    this.paginate();
    this.minH = Math.max(0, this.minH - 2); // a hair short, so rounding never adds a blank page
    this.apply();
    return () => { this.gap = SCREEN_GAP; this.mode = was; this.ed.page.classList.toggle('web', was !== 'print'); this.paginate(); };
  }
  // ---- pagination ----
  clear() {
    const page = this.ed.page;
    for (const el of page.querySelectorAll('[data-pg]')) { el.removeAttribute('data-pg'); el.style.removeProperty('--push'); if (!el.getAttribute('style')) el.removeAttribute('style'); }
    for (const sp of page.querySelectorAll('tr.pgsp')) sp.remove();
    this.layer.replaceChildren();
    page.classList.remove('paged');
    this.pages = 1;
    this.minH = 0;
  }
  paginate() {
    const { ed } = this;
    if (!this.print) { this.clear(); this.apply(); ed.emit('pages'); return; }
    this.clear();
    const s = ed.settings, box = pageBox(s);
    const eff = this.eff();
    const pagePx = box.h * PX, mt = eff.top * PX, mb = eff.bottom * PX;
    const contentH = Math.max(40, pagePx - mt - mb), stride = pagePx + this.gap;
    const page = ed.page;
    // measure the natural flow once
    const units = [];
    const kids = [...page.children];
    for (const b of kids) {
      if (b.localName === 'table') {
        const rows = [...b.rows];
        rows.forEach((tr, i) => units.push({ el: tr, table: b, row: i, top: b.offsetTop + tr.offsetTop, h: tr.offsetHeight }));
      } else units.push({ el: b, top: b.offsetTop, h: b.offsetHeight, heading: /^H[123]$/.test(b.tagName) || b.dataset.st === 'title', pb: b.localName === 'hr' });
    }
    let shift = 0, forceNext = false, prevBottom = mt;
    const pushes = [];
    units.forEach((u, i) => {
      const t = u.top + shift;
      const k = Math.max(0, Math.floor(t / stride));
      const limit = k * stride + mt + contentH;
      const nextStart = (k + 1) * stride + mt;
      let extra = 0;
      if (u.pb) { forceNext = true; return; }
      const hEff = u.h + (u.heading && units[i + 1] ? Math.min(units[i + 1].h, 56) : 0);
      if (forceNext) { extra = nextStart - t; }
      else if (t >= limit - 0.5) extra = nextStart - t;
      else if (t + hEff > limit + 0.5 && u.h <= contentH) extra = nextStart - t;
      forceNext = false;
      if (extra > 0.5) {
        pushes.push({ u, extra, gap: u.top - prevBottom });
        shift += extra;
      }
      prevBottom = u.top + u.h;
    });
    for (const { u, extra, gap } of pushes) {
      if (u.table && u.row > 0) {
        const sp = document.createElement('tr');
        sp.className = 'pgsp';
        sp.setAttribute('contenteditable', 'false');
        const td = document.createElement('td');
        td.colSpan = Math.max(1, [...u.el.cells].reduce((n, c) => n + c.colSpan, 0));
        td.style.height = extra + 'px';
        sp.append(td);
        u.el.before(sp);
      } else {
        const el = u.table || u.el;
        el.setAttribute('data-pg', '');
        el.style.setProperty('--push', Math.max(0, gap) + extra + 'px');
      }
    }
    const last = units.length ? units.at(-1) : null;
    const bottom = last ? last.top + last.h + shift : mt;
    this.pages = Math.max(1, Math.floor(Math.max(0, bottom - 1) / stride) + 1);
    this.minH = this.pages * stride - this.gap;
    const frag = document.createDocumentFragment();
    for (let i = 0; i < this.pages; i++) {
      const pg = document.createElement('div');
      pg.className = 'pg';
      pg.style.top = i * stride + 'px';
      pg.style.height = pagePx + 'px';
      frag.append(pg);
    }
    this.layer.replaceChildren(frag);
    this.renderHf();
    page.classList.add('paged');
    this.apply();
    ed.emit('pages');
  }
}
