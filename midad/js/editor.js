// The editor: one contenteditable page, its history, and every command that changes the document.
// Native editing (typing, caret, selection, spelling) is left alone. Anything that changes structure is done here so it is
// a single undo step, and everything that arrives from outside is cleaned first (see model.js).
import { Images, makeBlock, finishBlock, scrub, load, serialize, renumber, convertHtml, textToBlocks, applyBlockAttrs, emptyTable, pageBreak, newListId, parseStyle, normColor, safeHref, sniffImage, defaultSettings, plainText, countWords, blockKind, foldArabic, QUOTE_INDENT, addText } from './model.js';
import { fontStack, cleanFont } from './fonts.js';
import { Layout } from './layout.js';
import { Pictures } from './pictures.js';
import { TableDrag } from './tableui.js';
import { HeaderFooter } from './headerfooter.js';
import * as T from './tables.js';

const BLOCK = new Set(['P', 'H1', 'H2', 'H3']);
const BLOCK_SEL = 'p,h1,h2,h3';
const MAX_HISTORY = 200, MAX_CHARS = 30e6;

const pathOf = (root, node) => {
  const p = [];
  for (let n = node; n !== root; n = n.parentNode) { if (!n || !n.parentNode) return null; p.unshift(Array.prototype.indexOf.call(n.parentNode.childNodes, n)); }
  return p;
};
const nodeAt = (root, path) => { let n = root; for (const i of path) { n = n && n.childNodes[i]; if (!n) return null; } return n; };
const lenOf = n => (n.nodeType === 3 ? n.nodeValue.length : n.childNodes.length);

export class Editor {
  constructor(canvas) {
    this.canvas = canvas;
    const mk = (tag, cls) => { const e = document.createElement(tag); if (cls) e.className = cls; return e; };
    const sizer = mk('div', 'sizer'), wrap = mk('div', 'paper-wrap'), pgs = mk('div', 'pgs');
    pgs.setAttribute('aria-hidden', 'true');
    const page = mk('article', 'sheet');
    page.contentEditable = 'true';
    page.setAttribute('role', 'textbox');
    page.setAttribute('aria-multiline', 'true');
    page.spellcheck = true;
    page.id = 'sheet';
    wrap.append(pgs, page);
    sizer.append(wrap);
    canvas.append(sizer);
    this.page = page;
    this.images = new Images();
    this.settings = defaultSettings('en');
    this.listeners = new Map();
    this.stack = []; this.at = -1; this.dirty = false; this.timer = 0; this.maxTimer = 0;
    this.revision = 0;
    this.composing = false;
    this.saved = null;
    this.layout = new Layout(this);
    this.found = [];
    this.bind();
  }
  on(evt, fn) { let s = this.listeners.get(evt); if (!s) this.listeners.set(evt, s = new Set()); s.add(fn); return () => s.delete(fn); }
  emit(evt, a) { const s = this.listeners.get(evt); if (s) for (const f of [...s]) f(a); }

  // ---- loading ----
  reset() { this.images.clear(); this.found = []; this.imgSel = null; this.hideHandles(); }
  // Nodes built by a reader or a template go through the same allowlist as saved markup.
  setContent(nodes, settings) {
    this.settings = settings;
    const holder = document.createElement('div');
    holder.append(...nodes);
    scrub(holder, this.images);
    this.page.replaceChildren(...holder.childNodes);
    this.settle(true);
  }
  setHTML(html, settings) {
    this.settings = settings;
    load(this.page, html, this.images);
    this.settle(true);
  }
  settle(resetHistory) {
    this.normalize();
    this.applySettings();
    renumber(this.page);
    if (resetHistory) { this.stack = []; this.at = -1; this.dirty = false; this.snapshot(); }
    this.layout.apply();
    this.layout.schedulePaginate();
    this.emit('load');
    this.emit('stats');
  }
  applySettings() {
    const s = this.settings, st = this.page.style;
    this.page.setAttribute('dir', s.dir);
    this.page.setAttribute('lang', s.lang || 'en');
    st.setProperty('--doc-font', fontStack(s.font) || fontStack('Arial'));
    st.setProperty('--doc-size', s.size + 'pt');
    st.setProperty('--doc-lh', String(s.lineHeight));
    st.setProperty('--doc-after', s.spaceAfter + 'pt');
    this.page.setAttribute('aria-label', this.label || 'Document');
  }
  serialize() { return serialize(this.page); }
  focus() {
    if (document.activeElement !== this.page) this.page.focus({ preventScroll: true });
    if (this.saved && !this.hasSelection()) this.restore(this.saved);
  }

  placeCaretAt(x, y) {
    const pos = document.caretPositionFromPoint ? document.caretPositionFromPoint(x, y) : null;
    let node = pos && pos.offsetNode, off = pos && pos.offset;
    if (!node && document.caretRangeFromPoint) { const r = document.caretRangeFromPoint(x, y); if (r) { node = r.startContainer; off = r.startOffset; } }
    if (node && this.page.contains(node)) { try { getSelection().collapse(node, off); } catch { /* ignore */ } }
  }
  // ---- selection ----
  hasSelection() { const s = getSelection(); return s.rangeCount && this.page.contains(s.anchorNode); }
  range() {
    const s = getSelection();
    if (!s.rangeCount) return null;
    const r = s.getRangeAt(0);
    return this.page.contains(r.commonAncestorContainer) ? r : null;
  }
  selSnap() {
    const s = getSelection();
    if (!s.rangeCount || !this.page.contains(s.anchorNode) || !this.page.contains(s.focusNode)) return null;
    const a = pathOf(this.page, s.anchorNode), f = pathOf(this.page, s.focusNode);
    return a && f ? { a, ao: s.anchorOffset, f, fo: s.focusOffset } : null;
  }
  restore(snap) {
    if (!snap) return;
    const a = nodeAt(this.page, snap.a), f = nodeAt(this.page, snap.f);
    if (!a || !f) return;
    try { getSelection().setBaseAndExtent(a, Math.min(snap.ao, lenOf(a)), f, Math.min(snap.fo, lenOf(f))); } catch { /* the node is gone */ }
  }
  blockOf(node) {
    for (let n = node && node.nodeType === 3 ? node.parentNode : node; n && n !== this.page; n = n.parentNode) {
      if (n.nodeType === 1 && BLOCK.has(n.tagName) ) return n;
      if (n.nodeType === 1 && n.localName === 'td') return n.querySelector(BLOCK_SEL);
    }
    return null;
  }
  // Blocks the selection touches. A selection that ends at the very start of a block does not include that block.
  blocks() {
    const r = this.range() || (this.saved && this.rangeFrom(this.saved));
    if (!r) return [];
    const all = [...this.page.querySelectorAll(BLOCK_SEL)].filter(b => r.intersectsNode(b));
    if (all.length > 1 && !r.collapsed) {
      const last = all.at(-1), probe = document.createRange();
      probe.selectNodeContents(last);
      probe.setEnd(r.endContainer, r.endOffset);
      if (probe.toString() === '' && !last.querySelector('img') && r.endContainer !== r.startContainer) all.pop();
    }
    return all;
  }
  rangeFrom(snap) {
    const a = nodeAt(this.page, snap.a), f = nodeAt(this.page, snap.f);
    if (!a || !f) return null;
    const r = document.createRange();
    try { r.setStart(a, Math.min(snap.ao, lenOf(a))); r.setEnd(f, Math.min(snap.fo, lenOf(f))); } catch { return null; }
    return r;
  }
  caretAtEnd(el) {
    const r = document.createRange();
    r.selectNodeContents(el); r.collapse(false);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  }
  caretAtStart(el) {
    const r = document.createRange();
    r.selectNodeContents(el); r.collapse(true);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  }
  cell() {
    const r = this.range() || (this.saved && this.rangeFrom(this.saved));
    const n = r && r.startContainer;
    const td = n && (n.nodeType === 3 ? n.parentNode : n).closest?.('td');
    return td && this.page.contains(td) ? td : null;
  }

  // ---- history ----
  // A snapshot is the document's markup, its page settings and where the caret was. Pictures are not in the markup, so
  // two hundred snapshots of a document with large pictures stay small.
  snapshot() {
    const entry = { html: this.serialize(), settings: JSON.stringify(this.settings), sel: this.selSnap() };
    const top = this.stack[this.at];
    if (top && top.html === entry.html && top.settings === entry.settings) { top.sel = entry.sel || top.sel; return false; }
    this.stack.length = this.at + 1;
    this.stack.push(entry);
    this.at = this.stack.length - 1;
    let chars = 0;
    for (let i = this.stack.length - 1; i >= 0; i--) { chars += this.stack[i].html.length; if (chars > MAX_CHARS && i > 0) { this.stack.splice(0, i); break; } }
    if (this.stack.length > MAX_HISTORY) this.stack.splice(0, this.stack.length - MAX_HISTORY);
    this.at = this.stack.length - 1;
    return true;
  }
  // The document changed. Typing is grouped; a command commits at once.
  touch(now = false) {
    this.dirty = true;
    this.revision++;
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
    try { fn(); } finally { this.hold = false; }
    this.dirty = true;
    return this.commit();
  }
  get canUndo() { return this.dirty || this.at > 0; }
  get canRedo() { return !this.dirty && this.at < this.stack.length - 1; }
  go(i) {
    const e = this.stack[i];
    if (!e) return;
    this.at = i;
    this.settings = JSON.parse(e.settings);
    load(this.page, e.html, this.images);
    this.normalize();
    this.applySettings();
    renumber(this.page);
    this.imgSel = null; this.hideHandles();
    this.layout.apply();
    this.layout.schedulePaginate();
    this.revision++;
    this.focus();
    this.restore(e.sel);
    this.emit('change'); this.emit('history'); this.emit('load'); this.emit('stats');
  }
  undo() { this.commit(); if (this.at > 0) this.go(this.at - 1); }
  redo() { this.commit(); if (this.at < this.stack.length - 1) this.go(this.at + 1); }

  // ---- structure the browser can leave behind ----
  normalize() {
    const page = this.page;
    let bad = false;
    const stray = c => c.nodeType === 3 ? !!c.nodeValue.trim() || true : !(c.nodeType === 1 && (BLOCK.has(c.tagName) || c.localName === 'table' || c.localName === 'hr'));
    for (const c of page.childNodes) if (stray(c)) { bad = true; break; }
    const last = page.lastElementChild;
    if (!last || last.localName === 'table' || last.localName === 'hr') bad = true;
    for (const td of page.querySelectorAll('td')) for (const c of td.childNodes) if (stray(c)) { bad = true; break; }
    if (!bad) return;
    const snap = this.selSnap();
    const wrapStray = host => {
      let run = null;
      for (const c of [...host.childNodes]) {
        if (c.nodeType === 8) { c.remove(); continue; }
        if (c.nodeType === 1 && (BLOCK.has(c.tagName) || c.localName === 'table' || c.localName === 'hr')) { run = null; continue; }
        if (c.nodeType === 1 && c.localName === 'div') { // the browser's own paragraph
          const p = document.createElement('p');
          for (const a of ['dir', 'style']) if (c.hasAttribute(a)) p.setAttribute(a, c.getAttribute(a));
          p.append(...c.childNodes);
          c.replaceWith(p);
          if (!p.firstChild) p.append(document.createElement('br'));
          run = null; continue;
        }
        if (c.nodeType === 3 && !c.nodeValue.trim() && !run) { c.remove(); continue; }
        if (!run) { run = document.createElement('p'); host.insertBefore(run, c); }
        run.append(c);
      }
    };
    wrapStray(page);
    for (const td of page.querySelectorAll('td')) { wrapStray(td); if (!td.firstChild) td.append(finishBlock(makeBlock('p'))); }
    const end = page.lastElementChild;
    if (!end || end.localName === 'table' || end.localName === 'hr') page.append(finishBlock(makeBlock('p', { dir: 'auto' })));
    scrubInlineOnly(page);
    this.restore(snap);
  }
  // After an edit: structure, list numbers, sizes the browser expressed as keywords.
  afterInput() {
    if (this.composing) return;
    this.normalize();
    this.dropPlaceholder();
    this.fixSizes();
    renumber(this.page);
    this.layout.schedulePaginate();
    this.emit('stats');
  }
  // The browser keeps a line-break placeholder after a picture or trailing text; it means nothing once the block has content.
  dropPlaceholder() {
    const r = this.range();
    const b = r && this.blockOf(r.startContainer);
    const last = b && b.lastChild;
    if (last && last.localName === 'br' && last.previousSibling && last.previousSibling.localName !== 'br') {
      const sel = this.selSnap();
      last.remove();
      this.restore(sel);
    }
  }
  fixSizes(pt = this.pendingSize) {
    const hit = this.page.querySelectorAll('[style*="xxx-large"]');
    if (!hit.length) return;
    for (const e of hit) { if (pt) e.style.fontSize = pt + 'pt'; else e.style.removeProperty('font-size'); }
    this.pendingSize = null;
  }

  // ---- events ----
  bind() {
    const page = this.page;
    document.execCommand('defaultParagraphSeparator', false, 'p');
    page.addEventListener('beforeinput', e => this.beforeInput(e));
    page.addEventListener('input', () => { this.afterInput(); this.touch(); });
    page.addEventListener('keydown', e => this.keydown(e));
    page.addEventListener('paste', e => this.paste(e));
    page.addEventListener('dragstart', () => { this.internalDrag = true; });
    page.addEventListener('dragend', () => { this.internalDrag = false; });
    page.addEventListener('dragover', e => { if (!this.internalDrag) e.preventDefault(); });
    page.addEventListener('drop', e => this.drop(e));
    page.addEventListener('compositionstart', () => { this.composing = true; });
    page.addEventListener('compositionend', () => { this.composing = false; this.afterInput(); });
    page.addEventListener('click', e => this.click(e));
    page.addEventListener('focus', () => { this.emit('focus'); });
    document.addEventListener('selectionchange', () => {
      const r = this.range();
      if (r) this.saved = this.selSnap();
      if (!this.selRaf) this.selRaf = requestAnimationFrame(() => { this.selRaf = 0; if (this.imgSel && !this.stillOnImage()) { this.imgSel = null; this.hideHandles(); } this.markCells(); this.emit('selection'); });
    });
    this.pics = new Pictures(this);
    this.tdrag = new TableDrag(this);
    this.hf = new HeaderFooter(this);
  }
  beforeInput(e) {
    const t = e.inputType;
    if (t === 'historyUndo') { e.preventDefault(); this.undo(); return; }
    if (t === 'historyRedo') { e.preventDefault(); this.redo(); return; }
    if (t === 'insertParagraph') {
      const r = this.range();
      const b = r && r.collapsed && this.blockOf(r.startContainer);
      if (!b) return;
      const atEnd = () => { const p = document.createRange(); p.selectNodeContents(b); p.setStart(r.startContainer, r.startOffset); return p.toString() === '' && !p.cloneContents().querySelector('img'); };
      const empty = !b.textContent.replace(/\u200B/g, '') && !b.querySelector('img');
      if (b.hasAttribute('data-list') && empty) { // Enter on an empty list item ends the list
        e.preventDefault();
        const lvl = +b.getAttribute('data-lvl') || 0;
        if (lvl > 0) b.setAttribute('data-lvl', String(lvl - 1)); else this.clearList(b);
        renumber(this.page); this.touch(true); return;
      }
      const kind = blockKind(b);
      if (['h1', 'h2', 'h3', 'title', 'subtitle'].includes(kind) && atEnd() && !empty) { // the next paragraph is normal text
        e.preventDefault();
        const p = makeBlock('p', { dir: b.getAttribute('dir') || 'auto' });
        b.after(finishBlock(p));
        this.caretAtStart(p);
        this.touch(true);
      }
    }
  }
  keydown(e) {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Tab' && !mod && !e.altKey) {
      const td = this.cell(), r = this.range();
      const b = r && this.blockOf(r.startContainer);
      if (b && b.hasAttribute('data-list')) { e.preventDefault(); this.indent(e.shiftKey ? -1 : 1); return; }
      if (td) { e.preventDefault(); this.nextCell(td, e.shiftKey ? -1 : 1); return; }
    }
    if (e.key === 'Backspace' && !mod && !e.altKey) {
      const r = this.range();
      if (r && r.collapsed) {
        const b = this.blockOf(r.startContainer);
        if (b && b.hasAttribute('data-list')) {
          const p = document.createRange(); p.selectNodeContents(b); p.setEnd(r.startContainer, r.startOffset);
          if (p.toString() === '' && !p.cloneContents().querySelector('img')) {
            e.preventDefault();
            const lvl = +b.getAttribute('data-lvl') || 0;
            if (lvl > 0) b.setAttribute('data-lvl', String(lvl - 1)); else this.clearList(b);
            renumber(this.page); this.touch(true);
          }
        }
      }
    }
    if ((e.key === 'Delete' || e.key === 'Backspace') && this.imgSel && this.stillOnImage()) { /* the browser removes the selected picture */ }
    if (e.key === 'Escape' && this.imgSel) { this.imgSel = null; this.hideHandles(); }
  }
  click(e) {
    const img = e.target.closest && e.target.closest('img');
    if (img && this.page.contains(img)) {
      const r = document.createRange(); r.selectNode(img);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      this.pics.select(img);
      return;
    }
    this.imgSel = null; this.hideHandles();
    const a = e.target.closest && e.target.closest('a[href]');
    if (a && (e.ctrlKey || e.metaKey)) {
      const href = safeHref(a.getAttribute('href'));
      if (href && !href.startsWith('#')) window.open(href, '_blank', 'noopener,noreferrer');
    }
    this.emit('link', a && this.page.contains(a) ? a : null);
  }
  stillOnImage() {
    const r = this.range();
    return !!(r && this.imgSel && this.imgSel.isConnected && r.intersectsNode(this.imgSel));
  }

  // ---- paste and drop ----
  pasteOptions() { return { images: this.images, skipFont: this.settings.font, skipSize: this.settings.size, skipColor: true }; }
  swapImages(images) { const old = this.images; this.images = images; old.clear(); }
  paste(e) {
    e.preventDefault();
    const cd = e.clipboardData;
    if (!cd) return;
    const files = [...cd.files].filter(f => /^image\//.test(f.type));
    if (files.length && !cd.getData('text/html')) { for (const f of files) this.insertImage(f); return; }
    const html = cd.getData('text/html'), text = cd.getData('text/plain');
    if (this.plainNext || !html) { this.plainNext = false; if (text) this.insertBlocks(textToBlocks(text), { text: true }); return; }
    const blocks = convertHtml(html, this.pasteOptions());
    if (!blocks.length && text) { this.insertBlocks(textToBlocks(text), { text: true }); return; }
    this.insertBlocks(blocks);
  }
  drop(e) {
    if (this.internalDrag) { this.internalDrag = false; return; }
    e.preventDefault();
    const dt = e.dataTransfer;
    if (!dt) return;
    const pos = document.caretPositionFromPoint ? document.caretPositionFromPoint(e.clientX, e.clientY) : null;
    const node = pos ? pos.offsetNode : (document.caretRangeFromPoint ? document.caretRangeFromPoint(e.clientX, e.clientY)?.startContainer : null);
    const off = pos ? pos.offset : (document.caretRangeFromPoint ? document.caretRangeFromPoint(e.clientX, e.clientY)?.startOffset : 0);
    if (node && this.page.contains(node)) { try { getSelection().collapse(node, off); } catch { /* ignore */ } }
    const files = [...dt.files].filter(f => /^image\//.test(f.type));
    if (files.length) { for (const f of files) this.insertImage(f); return; }
    const html = dt.getData('text/html'), text = dt.getData('text/plain');
    if (html) this.insertBlocks(convertHtml(html, this.pasteOptions()));
    else if (text) this.insertBlocks(textToBlocks(text), { text: true });
  }
  // Split the block at the caret: [before, after]. Both keep the block's attributes.
  splitAtCaret() {
    let r = this.range();
    if (!r) { this.caretAtEnd(this.page.lastElementChild); r = this.range(); }
    if (!r.collapsed) { document.execCommand('delete'); r = this.range(); }
    const block = this.blockOf(r.startContainer) || this.page.lastElementChild;
    const tail = document.createRange();
    tail.selectNodeContents(block);
    if (block.contains(r.startContainer)) tail.setStart(r.startContainer, r.startOffset);
    const frag = tail.extractContents();
    const after = block.cloneNode(false);
    after.append(frag);
    block.after(after);
    for (const b of [block, after]) { if (!b.textContent && !b.querySelector('img,br')) b.append(document.createElement('br')); }
    return [block, after];
  }
  insertBlocks(blocks, opts = {}) {
    if (!blocks.length) return;
    this.commit();
    this.focus();
    let r = this.range();
    if (r && !r.collapsed) { document.execCommand('delete'); r = this.range(); }
    const inCell = !!this.cell();
    if (inCell) blocks = blocks.filter(b => b.localName !== 'table' && b.localName !== 'hr');
    if (!blocks.length) return;
    const sets = this.settings;
    const only = blocks.length === 1 ? blocks[0] : null;
    if (only && BLOCK.has(only.tagName) && (!only.hasAttribute('data-list') || opts.text)) {
      // one paragraph: its text joins the paragraph the caret is in
      const frag = document.createDocumentFragment();
      frag.append(...only.childNodes);
      if (!frag.firstChild) return;
      r = this.range() || r;
      if (r) { r.deleteContents(); r.insertNode(frag); r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
      for (const br of [...this.page.querySelectorAll('p > br:only-child')]) void br;
      this.afterInput(); this.touch(true);
      return;
    }
    const [before, after] = this.splitAtCaret();
    const emptyBefore = !before.textContent && !before.querySelector('img');
    const emptyAfter = !after.textContent && !after.querySelector('img');
    let anchor = before;
    const list = [...blocks];
    if (!emptyBefore && list[0] && BLOCK.has(list[0].tagName) && !list[0].hasAttribute('data-list')) {
      if (before.lastChild && before.lastChild.localName === 'br' && before.childNodes.length === 1) before.lastChild.remove();
      before.append(...list.shift().childNodes);
    }
    let tailBlock = null;
    if (!emptyAfter && list.length && BLOCK.has(list.at(-1).tagName) && !list.at(-1).hasAttribute('data-list')) tailBlock = list.pop();
    for (const b of list) { anchor.after(b); anchor = b; }
    if (tailBlock) { if (after.firstChild && after.firstChild.localName === 'br' && after.childNodes.length === 1) after.firstChild.remove(); after.prepend(...tailBlock.childNodes); }
    if (emptyBefore) before.remove();
    if (emptyAfter) {
      const lastIn = list.at(-1);
      if (lastIn && (lastIn.localName === 'table' || lastIn.localName === 'hr')) { /* keep a paragraph after it */ } else after.remove();
    }
    void sets;
    this.afterInput();
    // caret at the end of what was inserted
    const endEl = emptyAfter && list.length ? list.at(-1) : (tailBlock ? after : (list.at(-1) || before));
    const target = endEl.localName === 'table' ? (endEl.nextElementSibling || endEl) : endEl;
    if (BLOCK.has(target.tagName)) {
      const rr = document.createRange();
      if (tailBlock) { rr.setStart(after.firstChild || after, 0); rr.collapse(true); const s = getSelection(); s.removeAllRanges(); s.addRange(rr); } else this.caretAtEnd(target);
    }
    this.touch(true);
  }

  // ---- inline formatting ----
  exec(cmd, value = null, css = false) {
    this.commit();
    this.focus();
    document.execCommand('styleWithCSS', false, css);
    const ok = document.execCommand(cmd, false, value);
    this.afterInput();
    this.touch(true);
    return ok;
  }
  bold() { this.exec('bold'); }
  italic() { this.exec('italic'); }
  underline() { this.exec('underline'); }
  strike() { this.exec('strikeThrough'); }
  superscript() { this.exec('superscript'); }
  subscript() { this.exec('subscript'); }
  setColor(c) { this.exec('foreColor', normColor(c) || '#000000', true); }
  setHighlight(c) { this.exec('hiliteColor', normColor(c) || 'transparent', true); }
  setFont(name) { const stack = fontStack(name); if (stack) this.exec('fontName', stack, true); }
  setSize(pt) {
    pt = Math.min(400, Math.max(1, Math.round(pt * 2) / 2));
    this.commit();
    this.focus();
    this.pendingSize = pt;
    document.execCommand('styleWithCSS', false, true);
    document.execCommand('fontSize', false, '7');
    this.fixSizes(pt);
    this.afterInput();
    this.touch(true);
  }
  clearFormatting() {
    this.commit();
    this.focus();
    document.execCommand('removeFormat');
    const snap = this.selSnap();
    for (const b of this.blocks()) {
      const dir = b.getAttribute('dir'), list = ['data-list', 'data-lvl', 'data-lid', 'data-nf'].map(a => [a, b.getAttribute(a)]);
      const n = b.localName === 'p' && !b.hasAttribute('data-st') ? b : makeBlock('p');
      if (n !== b) { n.append(...b.childNodes); b.replaceWith(n); }
      for (const a of [...n.attributes]) n.removeAttribute(a.name);
      if (dir) n.setAttribute('dir', dir);
      for (const [a, v] of list) if (v) n.setAttribute(a, v);
    }
    for (const e of this.page.querySelectorAll('span[style]')) if (this.range()?.intersectsNode(e)) e.removeAttribute('style');
    this.restore(snap);
    this.afterInput();
    this.touch(true);
  }

  // ---- blocks ----
  mutate(fn, now = true) {
    this.commit();
    this.focus();
    const snap = this.selSnap();
    const bs = this.blocks();
    if (!bs.length) return;
    fn(bs);
    this.restore(snap);
    renumber(this.page);
    this.layout.schedulePaginate();
    this.emit('stats');
    this.touch(now);
  }
  setStyle(el, prop, value) {
    const css = parseStyle(el.getAttribute('style'));
    if (value === null || value === undefined) delete css[prop]; else css[prop] = value;
    const s = Object.entries(css).map(([k, v]) => k + ':' + v).join(';');
    if (s) el.setAttribute('style', s); else el.removeAttribute('style');
  }
  setKind(kind) {
    this.mutate(bs => {
      for (const b of bs) {
        if (blockKind(b) === kind) continue;
        const n = makeBlock(kind);
        for (const a of ['dir', 'style']) if (b.hasAttribute(a)) n.setAttribute(a, b.getAttribute(a));
        if (kind !== 'p') n.removeAttribute('style');
        if (kind === 'p' || kind === 'quote') for (const a of ['data-list', 'data-lvl', 'data-lid', 'data-nf']) if (b.hasAttribute(a)) n.setAttribute(a, b.getAttribute(a));
        n.append(...b.childNodes);
        b.replaceWith(n);
      }
    });
  }
  setAlign(v) { this.mutate(bs => { for (const b of bs) this.setStyle(b, 'text-align', v); }); }
  setDirection(dir) { this.mutate(bs => { for (const b of bs) b.setAttribute('dir', dir); }); }
  setLineHeight(v) { this.mutate(bs => { for (const b of bs) this.setStyle(b, 'line-height', v ? String(v) : null); }); }
  setSpace(side, pt) { this.mutate(bs => { for (const b of bs) this.setStyle(b, side === 'before' ? 'margin-top' : 'margin-bottom', pt === null ? null : pt + 'pt'); }); }
  indent(d) {
    this.mutate(bs => {
      for (const b of bs) {
        if (b.hasAttribute('data-list')) {
          const l = Math.max(0, Math.min(8, (+b.getAttribute('data-lvl') || 0) + d));
          b.setAttribute('data-lvl', String(l));
          if (b.getAttribute('data-nf')) b.removeAttribute('data-nf');
        } else {
          const cur = parseFloat(parseStyle(b.getAttribute('style'))['margin-inline-start']) || 0;
          const next = Math.max(0, Math.min(360, cur + d * 36));
          this.setStyle(b, 'margin-inline-start', next ? next + 'pt' : null);
        }
      }
    });
  }
  clearList(b) { for (const a of ['data-list', 'data-lvl', 'data-lid', 'data-nf', 'data-n']) b.removeAttribute(a); }
  // kind: 'bullet' | 'number' | 'number-ar'; nf: optional number format
  toggleList(kind, nf) {
    this.mutate(bs => {
      const same = bs.every(b => b.getAttribute('data-list') === kind && (b.getAttribute('data-nf') || '') === (nf || ''));
      if (same) { for (const b of bs) this.clearList(b); return; }
      const prev = bs[0].previousElementSibling;
      let lid = prev && prev.getAttribute('data-list') === kind ? prev.getAttribute('data-lid') : null;
      lid = lid || newListId();
      for (const b of bs) {
        if (BLOCK_SEL.indexOf(b.localName) < 0 || b.localName !== 'p') continue;
        b.setAttribute('data-list', kind);
        if (!b.hasAttribute('data-lvl')) b.setAttribute('data-lvl', '0');
        b.setAttribute('data-lid', lid);
        if (nf) b.setAttribute('data-nf', nf); else b.removeAttribute('data-nf');
      }
    });
  }
  setListFormat(nf) {
    this.mutate(bs => {
      const targets = new Set();
      for (const b of bs) if (b.hasAttribute('data-list')) { b.setAttribute('data-list', nf === 'bullet' ? 'bullet' : (b.getAttribute('data-list') === 'bullet' ? 'number' : b.getAttribute('data-list'))); targets.add(b); }
      for (const b of targets) { if (nf === 'bullet') b.removeAttribute('data-nf'); else b.setAttribute('data-nf', nf); }
    });
  }

  // ---- insert ----
  insertText(text) {
    this.commit();
    this.focus();
    document.execCommand('insertText', false, text);
    this.afterInput();
    this.touch(true);
  }
  insertLink(href, text) {
    const url = safeHref(href);
    if (!url) return false;
    this.commit();
    this.focus();
    const r = this.range();
    if (!r) return false;
    if (r.collapsed) {
      if (!text) return false;
      const a = document.createElement('a');
      a.setAttribute('href', url);
      a.textContent = text;
      r.insertNode(a);
      r.setStartAfter(a); r.collapse(true);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
    } else {
      const existing = this.linkAt();
      if (existing) existing.setAttribute('href', url); else document.execCommand('createLink', false, url);
    }
    for (const a of this.page.querySelectorAll('a[href]')) if (!safeHref(a.getAttribute('href'))) a.removeAttribute('href');
    this.afterInput();
    this.touch(true);
    return true;
  }
  linkAt() {
    const r = this.range();
    const n = r && (r.startContainer.nodeType === 3 ? r.startContainer.parentNode : r.startContainer);
    const a = n && n.closest && n.closest('a[href]');
    return a && this.page.contains(a) ? a : null;
  }
  removeLink() {
    this.commit();
    this.focus();
    const a = this.linkAt();
    if (a && (this.range()?.collapsed)) { const r = document.createRange(); r.selectNodeContents(a); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
    document.execCommand('unlink');
    this.afterInput();
    this.touch(true);
  }
  pageBreak() {
    this.commit();
    this.focus();
    const [before, after] = this.splitAtCaret();
    before.after(pageBreak());
    this.caretAtStart(after);
    this.afterInput();
    this.touch(true);
  }
  insertTable(rows, cols) {
    if (this.cell()) return false;
    this.commit();
    this.focus();
    const r = this.range();
    let block = r && this.blockOf(r.startContainer);
    if (!block) block = this.page.lastElementChild;
    const table = emptyTable(rows, cols, this.settings.dir === 'rtl' ? 'rtl' : 'ltr');
    const empty = !block.textContent && !block.querySelector('img');
    let following = block.nextElementSibling;
    if (empty) block.replaceWith(table); else block.after(table);
    following = table.nextElementSibling;
    if (!following || following.localName === 'table') table.after(finishBlock(makeBlock('p', { dir: 'auto' })));
    this.caretAtStart(table.querySelector('p'));
    this.afterInput();
    this.touch(true);
    return true;
  }
  // The cells the selection covers: the rectangle between the cell it starts in and the cell it ends in.
  selCells() {
    const td = this.cell();
    if (!td) return [];
    const t = td.closest('table');
    const r = this.range() || (this.saved && this.rangeFrom(this.saved));
    const cellOf = n => { const e = n && (n.nodeType === 3 ? n.parentNode : n); const c = e && e.closest && e.closest('td'); return c && c.closest('table') === t ? c : null; };
    const a = r && cellOf(r.startContainer), b = r && cellOf(r.endContainer);
    T.gridOf(t);
    return a && b && a !== b ? T.cellsBetween(t, a, b) : [td];
  }
  markCells() {
    for (const c of this.page.querySelectorAll('td.csel')) { c.classList.remove('csel'); if (!c.getAttribute('class')) c.removeAttribute('class'); }
    const r = this.range();
    if (!r || r.collapsed) return;
    const cells = this.selCells();
    if (cells.length > 1) for (const c of cells) c.classList.add('csel');
  }
  nextCell(td, d) {
    const cells = [...td.closest('table').querySelectorAll('td')].filter(c => !c.closest('tr.pgsp'));
    const i = cells.indexOf(td) + d;
    if (i >= cells.length) { this.tableOp('rowBelow'); return; }
    if (i < 0) return;
    this.caretAtStart(cells[i].querySelector(BLOCK_SEL) || cells[i]);
  }
  // op: rowAbove rowBelow colBefore colAfter delRow delCol delTable header borders equalize dir shade:<color|none>
  tableOp(op, arg) {
    const td = this.cell();
    if (!td) return false;
    this.commit();
    this.layout.clear();
    const t = td.closest('table');
    T.gridOf(t);
    let focus = td;
    switch (op) {
      case 'rowAbove': focus = T.insertRow(t, td, false); break;
      case 'rowBelow': focus = T.insertRow(t, td, true); break;
      case 'colBefore': focus = T.insertCol(t, td, false); break;
      case 'colAfter': focus = T.insertCol(t, td, true); break;
      case 'delRow': { const n = T.deleteRow(t, td); if (n === false) return this.tableOp('delTable'); focus = n.cells[0]; break; }
      case 'delCol': { const n = T.deleteCol(t, td); if (n === false) return this.tableOp('delTable'); focus = n; break; }
      case 'delTable': { const next = t.nextElementSibling || t.previousElementSibling; t.remove(); if (!this.page.firstElementChild) this.page.append(finishBlock(makeBlock('p', { dir: 'auto' }))); focus = null; if (next) this.caretAtStart(next.querySelector?.(BLOCK_SEL) || next); break; }
      case 'header': if (t.hasAttribute('data-hdr')) t.removeAttribute('data-hdr'); else t.setAttribute('data-hdr', '1'); break;
      case 'borders': if (t.getAttribute('data-borders') === 'none') t.removeAttribute('data-borders'); else t.setAttribute('data-borders', 'none'); break;
      case 'equalize': T.equalize(t); break;
      case 'merge': { const m = T.mergeCells(t, this.selCells()); if (!m) return false; focus = m; break; }
      case 'split': { if (!T.splitCell(t, td)) return false; break; }
      case 'valign': for (const c of this.selCells()) this.setStyle(c, 'vertical-align', arg === 'top' ? null : arg); break;
      case 'dir': t.setAttribute('dir', arg); break;
      case 'shade': {
        for (const c of this.selCells()) this.setStyle(c, 'background-color', arg === 'none' ? null : normColor(arg));
        break;
      }
      default: return false;
    }
    if (focus) this.caretAtStart(focus.querySelector?.(BLOCK_SEL) || focus);
    this.afterInput();
    this.touch(true);
    return true;
  }
  // ---- pictures ----
  // Reads a picture file: the type is checked from its bytes, and a photo far bigger than any page is scaled down.
  async prepareImage(file) {
    const buf = new Uint8Array(await file.arrayBuffer());
    const type = sniffImage(buf);
    if (!type) return null;
    let blob = new Blob([buf], { type });
    let w = 0, h = 0;
    try {
      const bmp = await createImageBitmap(blob);
      w = bmp.width; h = bmp.height;
      if (w > 1800) {
        const k = 1800 / w, c = document.createElement('canvas');
        c.width = 1800; c.height = Math.round(h * k);
        c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height);
        const out = await new Promise(res => c.toBlob(res, type === 'image/jpeg' ? 'image/jpeg' : 'image/png', 0.9));
        if (out) { blob = out; w = c.width; h = c.height; }
      }
      bmp.close();
    } catch { return null; }
    return { blob, w, h };
  }
  async replaceImageFile(img, file) {
    const p = await this.prepareImage(file);
    if (!p) return false;
    this.replaceImage(img, p.blob, p.w, p.h);
    return true;
  }
  async insertImage(file) {
    const p = await this.prepareImage(file);
    if (!p) return false;
    const { blob, w, h } = p;
    const id = this.images.add(blob, w, h);
    const img = document.createElement('img');
    img.setAttribute('data-id', id);
    img.setAttribute('src', this.images.url(id));
    img.setAttribute('alt', '');
    const box = this.textWidthPx();
    img.setAttribute('width', String(Math.round(Math.min(w, box, 480 * 1.0))));
    this.commit();
    this.focus();
    let r = this.range();
    if (!r) { this.caretAtEnd(this.page.lastElementChild); r = this.range(); }
    if (!r.collapsed) { r.deleteContents(); }
    r.insertNode(img);
    const sel = document.createRange(); sel.selectNode(img);
    const s = getSelection(); s.removeAllRanges(); s.addRange(sel);
    this.afterInput();
    this.touch(true);
    this.pics.select(img); // the new picture is selected, with its handles
    return true;
  }
  textWidthPx() { const s = this.settings, w = this.layout.print ? (Math.min(s.page.w, s.page.h) === s.page.w && !s.page.landscape ? s.page.w : Math.max(s.page.w, s.page.h)) : 600; return (w - s.margins[1] - s.margins[3]) * 96 / 72; }
  selectedImage() {
    if (this.imgSel && this.imgSel.isConnected && this.stillOnImage()) return this.imgSel;
    const r = this.range();
    if (!r || r.collapsed) return null;
    const imgs = [...this.page.querySelectorAll('img')].filter(i => r.intersectsNode(i));
    return imgs.length === 1 && !r.toString().trim() ? imgs[0] : null;
  }
  // The frame, handles and dragging live in pictures.js.
  showHandles() { if (this.pics && this.imgSel) this.pics.select(this.imgSel); }
  hideHandles() { if (this.pics) this.pics.deselect(); }
  replaceImage(img, blob, w, h) {
    this.commit();
    const old = img.getAttribute('data-id');
    const id = this.images.add(blob, w, h);
    img.setAttribute('data-id', id);
    img.setAttribute('src', this.images.url(id));
    img.removeAttribute('height');
    this.afterInput(); this.touch(true);
    this.pics.last = ''; this.pics.update();
    return old;
  }
  // patch: { alt, width, height, wrap: 'inline'|'left'|'right'|'center' }
  setImage(img, patch) {
    this.commit();
    const { alt, width, height, wrap } = patch;
    if (alt !== undefined) img.setAttribute('alt', String(alt).slice(0, 500));
    if (width > 8 && width < 5000) img.setAttribute('width', String(Math.round(width)));
    if (height === null) img.removeAttribute('height'); else if (height > 8 && height < 8000) img.setAttribute('height', String(Math.round(height)));
    if (wrap !== undefined) { if (wrap && wrap !== 'inline') img.setAttribute('data-wrap', wrap); else img.removeAttribute('data-wrap'); }
    this.afterInput();
    this.touch(true);
    if (this.pics) { this.pics.select(img); this.pics.last = ''; this.pics.update(); }
  }
  // Back to the picture's own size (or the column, if that is narrower).
  resetImage(img) {
    const e = this.images.get(img.getAttribute('data-id'));
    const w = e && e.w ? Math.min(e.w, this.textWidthPx()) : null;
    this.setImage(img, { width: w || 320, height: null });
  }
  removeImage(img) {
    this.commit();
    const b = img.closest(BLOCK_SEL);
    img.remove();
    this.deselectImage();
    if (b && !b.firstChild) b.append(document.createElement('br'));
    this.afterInput(); this.touch(true);
  }
  deselectImage() { this.imgSel = null; this.hideHandles(); }

  // ---- page settings ----
  setSettings(patch) {
    this.commit();
    this.settings = { ...this.settings, ...patch, page: { ...this.settings.page, ...(patch.page || {}) } };
    this.applySettings();
    this.layout.apply();
    this.layout.schedulePaginate();
    this.touch(true);
  }

  // ---- state for the toolbar ----
  formatState() {
    const r = this.range() || (this.saved && this.rangeFrom(this.saved));
    const s = { bold: false, italic: false, underline: false, strike: false, sup: false, sub: false, font: this.settings.font, size: this.settings.size, color: '#000000', bg: null, kind: 'p', dir: this.settings.dir, align: 'start', list: null, link: null, cell: false, image: false };
    if (!r) return s;
    const n = r.startContainer.nodeType === 3 ? r.startContainer.parentElement : r.startContainer;
    const el = n && n.nodeType === 1 && this.page.contains(n) ? n : null;
    if (!el) return s;
    const cs = getComputedStyle(el);
    s.bold = parseInt(cs.fontWeight) >= 600;
    s.italic = cs.fontStyle === 'italic' || cs.fontStyle === 'oblique';
    s.size = Math.round(parseFloat(cs.fontSize) * 0.75 * 2) / 2;
    s.font = cleanFont(cs.fontFamily.split(',')[0]) || s.font;
    s.color = normColor(cs.color) || s.color;
    for (let e = el; e && e !== this.page; e = e.parentElement) {
      const t = e.localName, st = e.style;
      if (t === 'u' || /underline/.test(st.textDecorationLine || st.textDecoration || '')) s.underline = true;
      if (t === 's' || t === 'strike' || /line-through/.test(st.textDecorationLine || st.textDecoration || '')) s.strike = true;
      if (t === 'sup' || st.verticalAlign === 'super') s.sup = true;
      if (t === 'sub' || st.verticalAlign === 'sub') s.sub = true;
      if (t === 'a' && e.hasAttribute('href') && !s.link) s.link = e;
      if (!s.bg && st.backgroundColor) s.bg = normColor(st.backgroundColor);
    }
    const b = this.blockOf(el);
    if (b) {
      s.kind = blockKind(b);
      const bcs = getComputedStyle(b);
      s.dir = bcs.direction;
      const ta = bcs.textAlign;
      s.align = ta === 'center' || ta === 'justify' ? ta : (ta === 'left' || (ta === 'start' && s.dir === 'ltr') || (ta === 'end' && s.dir === 'rtl')) ? 'left' : 'right';
      s.list = b.getAttribute('data-list');
      s.lh = parseFloat(parseStyle(b.getAttribute('style'))['line-height']) || this.settings.lineHeight;
    }
    const tdc = el.closest('td');
    s.cell = !!tdc;
    if (tdc) {
      s.cells = this.selCells().length;
      s.merged = (parseInt(tdc.getAttribute('colspan')) || 1) > 1 || (parseInt(tdc.getAttribute('rowspan')) || 1) > 1;
      s.valign = parseStyle(tdc.getAttribute('style'))['vertical-align'] || 'top';
    }
    const pic = this.selectedImage();
    s.image = !!pic;
    s.wrap = pic ? (pic.getAttribute('data-wrap') || 'inline') : null;
    return s;
  }
  stats() {
    const text = plainText(this.page);
    const words = countWords(text);
    const chars = [...text.replace(/[\n\f]/g, '')].length;
    return { words, chars, noSpace: [...text.replace(/\s/g, '')].length, pages: this.layout.pages, paragraphs: this.page.querySelectorAll(BLOCK_SEL).length };
  }
  // The first line of text, for the list of recent documents.
  preview() { return plainText(this.page).replace(/\s+/g, ' ').trim().slice(0, 140); }

  // ---- find and replace ----
  find(query, { matchCase = false, whole = false, marks = true } = {}) {
    const out = [];
    if (!query) { this.found = out; this.paintFind(-1); return out; }
    const q = marks ? foldArabic(matchCase ? query : query.toLowerCase()).text : (matchCase ? query : query.toLowerCase());
    for (const b of this.page.querySelectorAll(BLOCK_SEL)) {
      const nodes = [];
      let full = '';
      const walker = document.createTreeWalker(b, NodeFilter.SHOW_TEXT);
      for (let n = walker.nextNode(); n; n = walker.nextNode()) { nodes.push({ n, start: full.length }); full += n.nodeValue; }
      if (!full) continue;
      const hay = matchCase ? full : full.toLowerCase();
      const f = marks ? foldArabic(hay) : { text: hay, map: [...hay].map((_, i) => i).concat(hay.length) };
      // fold keeps length one to one except for removed marks, so work in folded space and map back
      let from = 0;
      for (;;) {
        const i = f.text.indexOf(q, from);
        if (i < 0) break;
        from = i + Math.max(1, q.length);
        const a = f.map[i], z = f.map[i + q.length] ?? full.length;
        if (whole) {
          const before = full[a - 1], after = full[z];
          if ((before && /[\p{L}\p{N}]/u.test(before)) || (after && /[\p{L}\p{N}]/u.test(after))) continue;
        }
        const at = off => { for (let k = nodes.length - 1; k >= 0; k--) if (off >= nodes[k].start) return [nodes[k].n, off - nodes[k].start]; return [nodes[0].n, 0]; };
        const range = document.createRange();
        const [sn, so] = at(a), [en, eo] = at(z > a ? z - 1 : z);
        range.setStart(sn, so);
        range.setEnd(en, z > a ? eo + 1 : eo);
        out.push(range);
      }
    }
    this.found = out;
    this.paintFind(-1);
    return out;
  }
  paintFind(current) {
    if (!('highlights' in CSS) || typeof Highlight === 'undefined') return;
    CSS.highlights.delete('find'); CSS.highlights.delete('find-now');
    if (!this.found.length) return;
    CSS.highlights.set('find', new Highlight(...this.found));
    if (current >= 0 && this.found[current]) CSS.highlights.set('find-now', new Highlight(this.found[current]));
  }
  goToMatch(i) {
    const r = this.found[i];
    if (!r) return;
    this.paintFind(i);
    const rect = r.getBoundingClientRect(), c = this.canvas.getBoundingClientRect();
    if (rect.top < c.top + 40 || rect.bottom > c.bottom - 40) this.canvas.scrollTop += rect.top - c.top - c.height / 3;
    getSelection().removeAllRanges();
  }
  replaceMatch(i, text) {
    const r = this.found[i];
    if (!r) return false;
    this.focus();
    const s = getSelection();
    s.removeAllRanges(); s.addRange(r.cloneRange());
    document.execCommand('insertText', false, text);
    return true;
  }
  replaceAll(query, text, opts) {
    this.commit();
    const ms = this.find(query, opts);
    for (let i = ms.length - 1; i >= 0; i--) this.replaceMatch(i, text);
    this.afterInput();
    this.touch(true);
    this.found = [];
    this.paintFind(-1);
    return ms.length;
  }
  clearFind() { this.found = []; this.paintFind(-1); }

  // ---- text tools ----
  // Digits in the selection (or, with none selected, the whole document) written with Arabic-Indic or Western numerals.
  // UPPER, lower, Title Case or Sentence case on the selection (or the whole document when nothing is selected).
  changeCase(mode) {
    this.commit();
    this.focus();
    const up = s => s.toLocaleUpperCase(), low = s => s.toLocaleLowerCase();
    const r = this.range(), whole = !r || r.collapsed;
    const walker = document.createTreeWalker(this.page, NodeFilter.SHOW_TEXT);
    let prev = '', n = 0, afterStop = true;
    const isLetter = ch => /\p{L}|\p{N}/u.test(ch);
    for (let t = walker.nextNode(); t; t = walker.nextNode()) {
      if (!whole && !r.intersectsNode(t)) continue;
      const a = !whole && t === r.startContainer ? r.startOffset : 0, z = !whole && t === r.endContainer ? r.endOffset : t.nodeValue.length;
      const mid = t.nodeValue.slice(a, z);
      let out = '';
      if (mode === 'upper') out = up(mid);
      else if (mode === 'lower') out = low(mid);
      else for (const ch of mid) {
        if (mode === 'title') out += isLetter(prev) || prev === "'" ? low(ch) : up(ch);
        else { // sentence
          if (isLetter(ch)) { out += afterStop ? up(ch) : low(ch); afterStop = false; } else { out += ch; if (/[.!?؟]/.test(ch)) afterStop = true; }
        }
        prev = ch;
      }
      if (out !== mid) { t.nodeValue = t.nodeValue.slice(0, a) + out + t.nodeValue.slice(z); n++; }
    }
    if (n) { this.afterInput(); this.touch(true); }
    return n;
  }
  convertDigits(toArabic) {
    this.commit();
    this.focus();
    const west = '0123456789', east = '٠١٢٣٤٥٦٧٨٩', persian = '۰۱۲۳۴۵۶۷۸۹';
    const conv = s => (toArabic ? s.replace(/[0-9]/g, d => east[+d]) : s.replace(/[٠-٩]/g, d => west[east.indexOf(d)]).replace(/[۰-۹]/g, d => west[persian.indexOf(d)]));
    const r = this.range();
    const walker = document.createTreeWalker(this.page, NodeFilter.SHOW_TEXT);
    const whole = !r || r.collapsed;
    let n = 0;
    for (let t = walker.nextNode(); t; t = walker.nextNode()) {
      if (!whole && !r.intersectsNode(t)) continue;
      const a = !whole && t === r.startContainer ? r.startOffset : 0, z = !whole && t === r.endContainer ? r.endOffset : t.nodeValue.length;
      const mid = t.nodeValue.slice(a, z), out = conv(mid);
      if (out !== mid) { t.nodeValue = t.nodeValue.slice(0, a) + out + t.nodeValue.slice(z); n++; }
    }
    if (n) { this.afterInput(); this.touch(true); }
    return n;
  }
}

// The browser can leave inline elements this editor does not use. Reduce them to what the model allows without
// rebuilding the paragraphs (which would move the caret).
function scrubInlineOnly(page) {
  for (const f of page.querySelectorAll('font')) {
    const span = document.createElement('span');
    const css = [];
    const c = normColor(f.getAttribute('color')); if (c) css.push('color:' + c);
    const face = cleanFont(f.getAttribute('face')); if (face) css.push('font-family:' + fontStack(face));
    if (css.length) span.setAttribute('style', css.join(';'));
    span.append(...f.childNodes);
    f.replaceWith(span);
  }
}
void applyBlockAttrs; void scrub; void QUOTE_INDENT; void addText;
