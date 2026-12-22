// Headers and footers. They are small rich-text areas that repeat on every page (or differ on the first page).
// Stored as a few paragraphs of checked HTML; the page number and page count are the text tokens {page} and {pages}.
import { scrub } from './model.js';

const TOKEN = /\{(page|pages)\}/g;
export const HF_KEYS = ['header', 'footer', 'headerFirst', 'footerFirst'];
export const HF_DIST = 36; // points from the paper edge to the header or footer

// Plain text from older documents becomes one centred paragraph; anything else is checked paragraph by paragraph.
export function cleanHf(v) {
  if (typeof v !== 'string') return '';
  v = v.trim().slice(0, 6000);
  if (!v) return '';
  const tpl = document.createElement('template');
  const holder = tpl.content.ownerDocument.createElement('div');
  if (!v.includes('<')) {
    const p = document.createElement('p');
    p.setAttribute('dir', 'auto'); p.setAttribute('style', 'text-align:center');
    p.textContent = v.slice(0, 300);
    holder.append(p);
  } else {
    tpl.innerHTML = v;
    holder.append(tpl.content);
  }
  scrub(holder, null);
  for (const c of [...holder.children]) {
    if (c.localName === 'p') {
      for (const a of ['data-list', 'data-lvl', 'data-lid', 'data-nf', 'data-st']) c.removeAttribute(a);
      continue;
    }
    const p = document.createElement('p');
    p.setAttribute('dir', 'auto');
    p.textContent = c.textContent;
    c.replaceWith(p);
  }
  return holder.textContent.trim() ? holder.innerHTML : '';
}
export const hasHf = html => !!(html && html.trim());
// The HTML with the page number and count filled in for one page.
export function hfFragment(html, pageNo, pages) {
  const tpl = document.createElement('template');
  tpl.innerHTML = html;
  const walker = document.createTreeWalker(tpl.content, NodeFilter.SHOW_TEXT);
  const nodes = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) if (TOKEN.test(n.nodeValue)) nodes.push(n);
  TOKEN.lastIndex = 0;
  for (const n of nodes) n.nodeValue = n.nodeValue.replace(TOKEN, (m, k) => String(k === 'page' ? pageNo : pages));
  return tpl.content;
}
// Which HTML a page shows: the first page can have its own.
export function hfFor(settings, kind, pageIndex) {
  if (settings.hfFirst && pageIndex === 0) return settings[kind + 'First'] || '';
  return settings[kind] || '';
}
const measured = new Map();
// Height in CSS pixels the area needs at a given width.
export function hfHeight(html, widthPt, sizePt) {
  if (!hasHf(html)) return 0;
  const key = html + '|' + Math.round(widthPt) + '|' + sizePt;
  if (measured.has(key)) return measured.get(key);
  const m = document.createElement('div');
  m.className = 'pg-h';
  Object.assign(m.style, { visibility: 'hidden', position: 'absolute', left: '-9999px', top: '0', right: 'auto', width: widthPt + 'pt', fontSize: sizePt + 'pt' });
  m.append(hfFragment(html, 88, 88));
  document.body.append(m);
  const h = m.offsetHeight;
  m.remove();
  if (measured.size > 200) measured.clear();
  measured.set(key, h);
  return h;
}

// ---- editing ----
const CHIP = kind => { const s = document.createElement('span'); s.className = 'hf-f'; s.setAttribute('data-f', kind); s.setAttribute('contenteditable', 'false'); return s; };

export class HeaderFooter {
  constructor(ed) {
    this.ed = ed;
    this.zone = null; // 'header' or 'footer' while editing
    this.index = 0; // the page whose copy is being edited
    this.box = null;
    this.outside = e => this.pointer(e);
    ed.page.addEventListener('dblclick', e => this.dbl(e));
  }
  get active() { return !!this.zone; }
  key() { return this.zone + (this.ed.settings.hfFirst && this.index === 0 ? 'First' : ''); }

  // Which area of which page a point is in.
  zoneAt(x, y) {
    const ed = this.ed, L = ed.layout;
    if (!L.print) return null;
    const r = ed.page.getBoundingClientRect(), z = L.zoom || 1;
    const py = (y - r.top) / z;
    const m = L.eff(), box = L.box();
    const stride = box.h * 96 / 72 + L.gap;
    const k = Math.max(0, Math.floor(py / stride));
    if (k >= L.pages) return null;
    const off = py - k * stride, pageH = box.h * 96 / 72;
    if (off < 0 || off > pageH) return null;
    if (off < m.top * 96 / 72) return { zone: 'header', index: k };
    if (off > pageH - m.bottom * 96 / 72) return { zone: 'footer', index: k };
    return null;
  }
  dbl(e) {
    if (e.target !== this.ed.page || this.active) return;
    const z = this.zoneAt(e.clientX, e.clientY);
    if (z) { e.preventDefault(); this.enter(z.zone, z.index); }
  }
  // Open the header or footer of a page for editing. The text of the page itself is dimmed and cannot be edited meanwhile.
  enter(zone, index = 0) {
    const ed = this.ed, L = ed.layout;
    if (this.active) this.exit(false);
    if (!L.print) L.setMode('print');
    ed.commit();
    ed.deselectImage();
    this.zone = zone; this.index = Math.min(index, Math.max(0, L.pages - 1));
    const box = document.createElement('div');
    box.className = 'hf-edit hf-' + zone;
    box.setAttribute('contenteditable', 'true');
    box.setAttribute('role', 'textbox');
    box.setAttribute('aria-multiline', 'true');
    box.setAttribute('aria-label', zone === 'header' ? this.labels.header : this.labels.footer);
    box.spellcheck = ed.page.spellcheck;
    this.box = box;
    this.load();
    L.wrap.append(box);
    ed.page.setAttribute('contenteditable', 'false');
    ed.page.classList.add('hf-dim');
    document.documentElement.setAttribute('data-hf', zone);
    L.layer.dataset.hfEdit = zone + ':' + this.index;
    this.place();
    try { document.execCommand('defaultParagraphSeparator', false, 'p'); } catch { /* ignore */ }
    box.addEventListener('input', () => this.sync());
    box.addEventListener('keydown', e => this.key_(e));
    box.addEventListener('paste', e => this.paste(e));
    box.addEventListener('drop', e => e.preventDefault());
    document.addEventListener('pointerdown', this.outside, true);
    box.focus();
    const r = document.createRange(); r.selectNodeContents(box); r.collapse(false);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
    box.scrollIntoView({ block: 'nearest' });
    ed.emit('hf', zone);
  }
  labels = { header: 'Header', footer: 'Footer' };
  load() {
    const html = this.ed.settings[this.key()] || '';
    const tpl = document.createElement('template');
    tpl.innerHTML = html || `<p dir="${this.ed.settings.dir === 'rtl' ? 'rtl' : 'ltr'}"><br></p>`;
    // the tokens become chips that are edited as one piece
    const walker = document.createTreeWalker(tpl.content, NodeFilter.SHOW_TEXT);
    const nodes = [];
    for (let n = walker.nextNode(); n; n = walker.nextNode()) if (TOKEN.test(n.nodeValue)) nodes.push(n);
    TOKEN.lastIndex = 0;
    for (const n of nodes) {
      const frag = document.createDocumentFragment();
      let last = 0;
      n.nodeValue.replace(TOKEN, (m, k, at) => { frag.append(document.createTextNode(n.nodeValue.slice(last, at)), CHIP(k)); last = at + m.length; return m; });
      frag.append(document.createTextNode(n.nodeValue.slice(last)));
      n.replaceWith(frag);
    }
    this.box.replaceChildren(tpl.content);
  }
  // Where the editing area sits: over the header or footer of the page being edited.
  place() {
    const ed = this.ed, L = ed.layout, b = this.box;
    if (!b) return;
    const s = ed.settings, box = L.box(), m = L.eff();
    const stride = box.h * 96 / 72 + L.gap, top = this.index * stride;
    const pageH = box.h * 96 / 72;
    b.style.left = s.margins[3] + 'pt';
    b.style.width = (box.w - s.margins[1] - s.margins[3]) + 'pt';
    b.style.fontSize = (s.hfSize || 10) + 'pt';
    if (this.zone === 'header') { b.style.top = top + Math.min(HF_DIST, s.margins[0] / 2) * 96 / 72 + 'px'; b.style.bottom = ''; b.style.transform = ''; }
    else { b.style.top = top + pageH - Math.min(HF_DIST, s.margins[2] / 2) * 96 / 72 + 'px'; b.style.bottom = ''; b.style.transform = 'translateY(-100%)'; }
    void m;
  }
  // The checked HTML of what is typed, with chips turned back into tokens.
  read() {
    const c = this.box.cloneNode(true);
    for (const chip of c.querySelectorAll('.hf-f')) chip.replaceWith(document.createTextNode('{' + chip.getAttribute('data-f') + '}'));
    for (const d of c.querySelectorAll('div')) { const p = document.createElement('p'); p.append(...d.childNodes); d.replaceWith(p); }
    // loose text becomes a paragraph
    const loose = [...c.childNodes].filter(n => n.nodeType === 3 && n.nodeValue.trim());
    for (const n of loose) { const p = document.createElement('p'); n.replaceWith(p); p.append(n); }
    return cleanHf(c.innerHTML.replace(/&nbsp;/g, ' '));
  }
  sync() {
    const ed = this.ed;
    if (!this.box) return;
    const html = this.read();
    const k = this.key();
    if ((ed.settings[k] || '') === html) return;
    ed.settings = { ...ed.settings, [k]: html };
    ed.touch();
    ed.layout.renderHf();
    ed.layout.schedulePaginate();
    requestAnimationFrame(() => this.place());
  }
  key_(e) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); this.exit(true); return; }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && ['b', 'i', 'u'].includes(e.key.toLowerCase())) { e.preventDefault(); this.exec({ b: 'bold', i: 'italic', u: 'underline' }[e.key.toLowerCase()]); }
    if (mod && e.key.toLowerCase() === 's') { /* the page-wide save shortcut still works */ }
  }
  paste(e) {
    e.preventDefault();
    const text = (e.clipboardData && e.clipboardData.getData('text/plain')) || '';
    if (text) document.execCommand('insertText', false, text.replace(/\r/g, '').replace(/\n+/g, ' '));
  }
  pointer(e) {
    if (!this.active) return;
    const t = e.target;
    if (t.closest && (t.closest('.hf-edit, .hf-bar, .pop, .veil, .dialog, .toast-host'))) return;
    // a click on the page text goes back to the document; a click on the other header or footer area is left alone
    this.exit(true);
  }
  exit(focusBody = true) {
    if (!this.active) return;
    const ed = this.ed;
    this.sync();
    document.removeEventListener('pointerdown', this.outside, true);
    this.box.remove();
    this.box = null; this.zone = null;
    delete ed.layout.layer.dataset.hfEdit;
    document.documentElement.removeAttribute('data-hf');
    ed.page.setAttribute('contenteditable', 'true');
    ed.page.classList.remove('hf-dim');
    ed.layout.renderHf();
    ed.layout.schedulePaginate();
    ed.touch(true);
    ed.emit('hf', null);
    if (focusBody) ed.focus();
  }

  // ---- formatting for the bar ----
  exec(cmd) { if (!this.box) return; this.box.focus(); document.execCommand(cmd); this.sync(); }
  paragraphs() {
    const r = getSelection().rangeCount ? getSelection().getRangeAt(0) : null;
    const kids = [...this.box.children];
    if (!r || !this.box.contains(r.commonAncestorContainer)) return kids.slice(-1);
    const pick = kids.filter(p => r.intersectsNode(p));
    return pick.length ? pick : kids.slice(-1);
  }
  align(v) { for (const p of this.paragraphs()) p.style.textAlign = v; this.box.focus(); this.sync(); }
  dir(v) { for (const p of this.paragraphs()) p.setAttribute('dir', v); this.box.focus(); this.sync(); }
  insertField(kind) {
    if (!this.box) return;
    this.box.focus();
    const s = getSelection();
    let r = s.rangeCount ? s.getRangeAt(0) : null;
    if (!r || !this.box.contains(r.commonAncestorContainer)) { r = document.createRange(); r.selectNodeContents(this.box); r.collapse(false); }
    r.deleteContents();
    const chip = CHIP(kind);
    r.insertNode(chip);
    r.setStartAfter(chip); r.collapse(true);
    s.removeAllRanges(); s.addRange(r);
    this.sync();
  }
  setSize(pt) {
    const ed = this.ed;
    ed.settings = { ...ed.settings, hfSize: Math.max(6, Math.min(24, pt)) };
    ed.touch();
    ed.layout.renderHf(); ed.layout.schedulePaginate();
    this.place();
  }
  // Another header for the first page.
  setFirstPage(on) {
    const ed = this.ed;
    this.sync();
    const s = { ...ed.settings, hfFirst: !!on };
    if (on) { s.headerFirst = s.headerFirst || s.header; s.footerFirst = s.footerFirst || s.footer; }
    ed.settings = s;
    ed.touch(true);
    const z = this.zone, i = this.index;
    this.exit(false);
    this.enter(z, i);
  }
}
