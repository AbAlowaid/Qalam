// The document model. A Midad document is a flat list of blocks inside one editable element:
//   p, h1-h3, p[data-st=title|subtitle|quote], hr.pb (page break) and table.
// Lists are paragraphs with data-list / data-lvl / data-lid, so they map one to one onto Word's numbering.
// Everything that enters the document from outside (a file, the clipboard, a saved copy) goes through
// convertHtml() or scrub(): they keep a short list of tags, attributes and style properties and drop the rest.
import { cleanFont, fontStack, KNOWN } from './fonts.js';

export const PAGE_SIZES = { A4: [595.28, 841.89], A5: [419.53, 595.28], A3: [841.89, 1190.55], Letter: [612, 792], Legal: [612, 1008] };
export const MARGIN_PRESETS = { normal: [72, 72, 72, 72], narrow: [36, 36, 36, 36], wide: [72, 108, 72, 108], moderate: [72, 54, 72, 54] };
// Style multipliers relative to the document's body size. styles.xml in the .docx writer uses the same numbers.
export const STYLE_SCALE = { title: 2.1, subtitle: 1.25, h1: 1.7, h2: 1.35, h3: 1.15 };
export const STYLE_COLOR = { subtitle: '#595959', quote: '#404040' };
export const BOLD_STYLES = new Set(['h1', 'h2', 'h3', 'title']);
// Space before and after (points) the built-in styles use. styles.xml in the .docx writer matches.
export const KIND_SPACING = { h1: [16, 6], h2: [14, 5], h3: [12, 4], title: [0, 10], subtitle: [0, 10] };
export const QUOTE_INDENT = 28.35;

export function defaultSettings(lang = 'en') {
  const ar = lang === 'ar';
  return {
    dir: ar ? 'rtl' : 'ltr', size: ar ? 14 : 12, font: 'Arial', lineHeight: 1.5, spaceAfter: 8,
    page: { size: 'A4', w: PAGE_SIZES.A4[0], h: PAGE_SIZES.A4[1], landscape: false },
    margins: [72, 72, 72, 72], // top, right, bottom, left (points, physical like Word)
    header: '', footer: '', headerFirst: '', footerFirst: '', hfFirst: false, hfSize: 10, lang,
  };
}
export function pageBox(s) {
  const { w, h, landscape } = s.page;
  return landscape ? { w: Math.max(w, h), h: Math.min(w, h) } : { w: Math.min(w, h), h: Math.max(w, h) };
}

// ---- scripts and direction ----------------------------------------------------------------------------------------------------
const RTL = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF\u200F]/;
const LTR = /[A-Za-z\u00C0-\u02B8\u0370-\u03FF\u0400-\u052F\u1E00-\u1FFF]/;
export const isRtlChar = ch => RTL.test(ch);
export function firstStrong(text) {
  for (const ch of text) { if (RTL.test(ch)) return 'rtl'; if (LTR.test(ch)) return 'ltr'; }
  return null;
}
// Split text into runs of one script. Digits, spaces and punctuation stay with the run before them.
export function splitScripts(text, startRtl = false) {
  const out = [];
  let cur = null;
  for (const ch of text) {
    const rtl = RTL.test(ch) ? true : LTR.test(ch) ? false : null;
    if (!cur) { cur = { text: ch, rtl: rtl ?? startRtl }; continue; }
    if (rtl === null || rtl === cur.rtl) cur.text += ch;
    else if (/^[\s\p{P}\d]*$/u.test(cur.text) && !out.length) { cur.text += ch; cur.rtl = rtl; } // leading neutrals join the first strong run
    else { out.push(cur); cur = { text: ch, rtl }; }
  }
  if (cur) out.push(cur);
  return out;
}
// Arabic reading marks and decoration that searches should look past.
const MARKS = /[\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06ED\u0640]/;
export const isMark = ch => MARKS.test(ch);
const FOLD = { 'أ': 'ا', 'إ': 'ا', 'آ': 'ا', 'ٱ': 'ا', 'ى': 'ي', 'ی': 'ي', 'ک': 'ك' };
export function foldArabic(s) {
  let out = '';
  const map = [];
  let i = 0;
  for (const ch of s) {
    if (!MARKS.test(ch)) { out += FOLD[ch] || ch; for (let k = 0; k < ch.length; k++) map.push(i + k); }
    i += ch.length;
  }
  map.push(i);
  return { text: out, map };
}

// ---- colours and lengths ------------------------------------------------------------------------------------------------------
const NAMED = { black: '000000', white: 'FFFFFF', red: 'FF0000', green: '008000', blue: '0000FF', yellow: 'FFFF00', orange: 'FFA500', purple: '800080', gray: '808080', grey: '808080', silver: 'C0C0C0', maroon: '800000', navy: '000080', teal: '008080', olive: '808000', lime: '00FF00', aqua: '00FFFF', cyan: '00FFFF', fuchsia: 'FF00FF', magenta: 'FF00FF', pink: 'FFC0CB', brown: 'A52A2A' };
export function normColor(v) {
  if (!v) return null;
  v = String(v).trim().toLowerCase();
  let m = /^#([0-9a-f]{6})$/.exec(v); if (m) return '#' + m[1].toUpperCase();
  m = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/.exec(v); if (m) return ('#' + m[1] + m[1] + m[2] + m[2] + m[3] + m[3]).toUpperCase();
  m = /^rgba?\(\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(v);
  if (m) {
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    if (a < 0.3) return null;
    return '#' + [m[1], m[2], m[3]].map(x => Math.min(255, +x).toString(16).padStart(2, '0')).join('').toUpperCase();
  }
  return NAMED[v] ? '#' + NAMED[v] : null;
}
export function luminance(hex) {
  const f = i => { const c = parseInt(hex.slice(i, i + 2), 16) / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  return 0.2126 * f(1) + 0.7152 * f(3) + 0.0722 * f(5);
}
export function toPt(v) {
  const m = /^(-?\d*\.?\d+)\s*(pt|px|cm|mm|in)?$/i.exec(String(v || '').trim());
  if (!m) return null;
  const n = parseFloat(m[1]);
  switch ((m[2] || '').toLowerCase()) { case 'pt': return n; case 'px': return n * 0.75; case 'cm': return n * 28.3465; case 'mm': return n * 2.83465; case 'in': return n * 72; default: return n === 0 ? 0 : null; }
}
const round = (n, d = 2) => Math.round(n * 10 ** d) / 10 ** d;
export function parseStyle(s) {
  const o = {};
  for (const part of String(s || '').split(';')) {
    const i = part.indexOf(':');
    if (i > 0) o[part.slice(0, i).trim().toLowerCase()] = part.slice(i + 1).trim();
  }
  return o;
}
export const safeHref = s => { const v = String(s || '').trim(); return /^(https?:\/\/|mailto:|tel:|#)/i.test(v) && v.length < 2000 ? v : ''; };
const clean = s => String(s).replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F\u200B\uFEFF]/g, '');

// ---- images -------------------------------------------------------------------------------------------------------------------
// Pictures live outside the markup (as Blobs), so history snapshots and saved copies stay small.
export class Images {
  constructor() { this.map = new Map(); this.n = 0; }
  add(blob, w = 0, h = 0) {
    const id = 'i' + (++this.n).toString(36) + Math.random().toString(36).slice(2, 5);
    this.map.set(id, { blob, type: blob.type, url: URL.createObjectURL(blob), w, h });
    return id;
  }
  put(id, blob, w = 0, h = 0) { this.map.set(id, { blob, type: blob.type, url: URL.createObjectURL(blob), w, h }); return id; }
  has(id) { return this.map.has(id); }
  url(id) { return this.map.get(id)?.url || ''; }
  get(id) { return this.map.get(id); }
  clear() { for (const v of this.map.values()) URL.revokeObjectURL(v.url); this.map.clear(); }
  ids() { return [...this.map.keys()]; }
}
export const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];
// Check the first bytes, not the name or the declared type.
export function sniffImage(bytes) {
  const b = bytes;
  if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4E && b[3] === 0x47) return 'image/png';
  if (b[0] === 0xFF && b[1] === 0xD8 && b[2] === 0xFF) return 'image/jpeg';
  if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x38) return 'image/gif';
  if (b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50) return 'image/webp';
  return null;
}
export function dataUrlToBlob(url) {
  const m = /^data:(image\/(?:png|jpeg|gif|webp));base64,([A-Za-z0-9+/=\s]+)$/i.exec(url);
  if (!m) return null;
  try {
    const bin = atob(m[2].replace(/\s/g, ''));
    const bytes = Uint8Array.from(bin, c => c.charCodeAt(0));
    const type = sniffImage(bytes);
    return type ? new Blob([bytes], { type }) : null;
  } catch { return null; }
}

// ---- building blocks ----------------------------------------------------------------------------------------------------------
const tagOf = kind => (kind === 'h1' || kind === 'h2' || kind === 'h3' ? kind : 'p');
export function blockKind(el) {
  const t = el.localName;
  if (t === 'h1' || t === 'h2' || t === 'h3') return t;
  const st = el.getAttribute('data-st');
  return st === 'title' || st === 'subtitle' || st === 'quote' ? st : 'p';
}
const LIST_KINDS = new Set(['bullet', 'number', 'number-ar']);
export const NUM_FORMATS = new Set(['decimal', 'lowerLetter', 'upperLetter', 'lowerRoman', 'upperRoman', 'arabicAlpha', 'arabicAbjad']);
let lidCounter = 0;
export const newListId = () => 'L' + (++lidCounter).toString(36) + Math.random().toString(36).slice(2, 5);

// a: { dir, align, lh, before, after, ind, indEnd, first, list: { kind, lvl, lid, nf } }
export function makeBlock(kind = 'p', a = {}) {
  const b = document.createElement(tagOf(kind));
  if (kind === 'title' || kind === 'subtitle' || kind === 'quote') b.setAttribute('data-st', kind);
  applyBlockAttrs(b, a.dir === undefined ? { ...a, dir: 'auto' } : a); // a paragraph follows its own text unless told otherwise
  return b;
}
export function applyBlockAttrs(b, a) {
  if (a.dir === 'rtl' || a.dir === 'ltr' || a.dir === 'auto') b.setAttribute('dir', a.dir);
  const st = [];
  if (a.align && /^(left|right|center|justify|start|end)$/.test(a.align)) st.push('text-align:' + a.align);
  if (a.lh > 0.5 && a.lh < 5) st.push('line-height:' + round(a.lh));
  if (a.before >= 0 && a.before <= 400) st.push('margin-top:' + round(a.before) + 'pt');
  if (a.after >= 0 && a.after <= 400) st.push('margin-bottom:' + round(a.after) + 'pt');
  if (a.ind > 0 && a.ind <= 600) st.push('margin-inline-start:' + round(a.ind) + 'pt');
  if (a.indEnd > 0 && a.indEnd <= 600) st.push('margin-inline-end:' + round(a.indEnd) + 'pt');
  if (a.first && Math.abs(a.first) <= 400) st.push('text-indent:' + round(a.first) + 'pt');
  if (st.length) b.setAttribute('style', st.join(';'));
  const l = a.list;
  if (l && LIST_KINDS.has(l.kind)) {
    b.setAttribute('data-list', l.kind);
    b.setAttribute('data-lvl', String(Math.max(0, Math.min(8, l.lvl | 0))));
    b.setAttribute('data-lid', /^[\w-]{1,16}$/.test(l.lid || '') ? l.lid : newListId());
    if (l.nf && NUM_FORMATS.has(l.nf)) b.setAttribute('data-nf', l.nf);
  }
}

// Inline state: { b, i, u, s, sup, sub, color, bg, font, size, href }
export function inlineKey(st) {
  return [st.href || '', st.font || '', st.size || '', st.color || '', st.bg || '', st.b === undefined ? '' : +st.b, st.i === undefined ? '' : +st.i, st.u ? 1 : 0, st.s ? 1 : 0, st.sup ? 1 : 0, st.sub ? 1 : 0].join('|');
}
function wrapInline(st) {
  let outer = null, inner = null;
  const push = el => { if (inner) inner.append(el); else outer = el; inner = el; };
  const href = safeHref(st.href);
  if (href) { const a = document.createElement('a'); a.setAttribute('href', href); push(a); }
  const css = [];
  if (st.font) css.push('font-family:' + fontStack(st.font));
  if (st.size) css.push('font-size:' + round(st.size, 1) + 'pt');
  const color = normColor(st.color); if (color) css.push('color:' + color);
  const bg = normColor(st.bg); if (bg) css.push('background-color:' + bg);
  if (st.b === false) css.push('font-weight:normal');
  if (st.i === false) css.push('font-style:normal');
  if (css.length) { const s = document.createElement('span'); s.setAttribute('style', css.join(';')); push(s); }
  if (st.b) push(document.createElement('b'));
  if (st.i) push(document.createElement('i'));
  if (st.u) push(document.createElement('u'));
  if (st.s) push(document.createElement('s'));
  if (st.sup) push(document.createElement('sup')); else if (st.sub) push(document.createElement('sub'));
  return { outer, inner };
}
export function addText(block, text, st = {}) {
  text = clean(text);
  if (!text) return;
  const key = inlineKey(st), last = block._run;
  if (last && last.key === key && last.host.isConnected !== false) {
    const tn = last.host.lastChild;
    if (tn && tn.nodeType === 3) tn.nodeValue += text; else last.host.append(document.createTextNode(text));
    return;
  }
  const { outer, inner } = wrapInline(st);
  if (!outer) {
    const tn = block.lastChild;
    if (tn && tn.nodeType === 3 && !last) tn.nodeValue += text; else block.append(document.createTextNode(text));
    block._run = { key, host: block };
    return;
  }
  inner.append(document.createTextNode(text));
  block.append(outer);
  block._run = { key, host: inner };
}
export function addBreak(block) { block.append(document.createElement('br')); block._run = null; }
export const WRAPS = new Set(['left', 'right', 'center']);
export function addImage(block, id, alt = '', width = 0, o = {}) {
  const img = document.createElement('img');
  img.setAttribute('data-id', id);
  if (alt) img.setAttribute('alt', clean(alt).slice(0, 500));
  if (width > 8 && width < 5000) img.setAttribute('width', String(Math.round(width)));
  if (o.height > 8 && o.height < 8000) img.setAttribute('height', String(Math.round(o.height)));
  if (WRAPS.has(o.wrap)) img.setAttribute('data-wrap', o.wrap);
  block.append(img);
  block._run = null;
  return img;
}
export function finishBlock(b) {
  delete b._run;
  if (!b.firstChild) b.append(document.createElement('br'));
  return b;
}
export function pageBreak() { const hr = document.createElement('hr'); hr.className = 'pb'; return hr; }
export function makeCell(span = {}) {
  const td = document.createElement('td');
  if (span.col > 1) td.setAttribute('colspan', String(Math.min(span.col, 50)));
  if (span.row > 1) td.setAttribute('rowspan', String(Math.min(span.row, 50)));
  const bg = normColor(span.bg); if (bg) td.setAttribute('style', 'background-color:' + bg);
  return td;
}
export function emptyTable(rows, cols, dir, headers = true) {
  const t = document.createElement('table');
  if (dir) t.setAttribute('dir', dir);
  if (headers) t.setAttribute('data-hdr', '1');
  const cg = document.createElement('colgroup');
  for (let c = 0; c < cols; c++) { const col = document.createElement('col'); col.setAttribute('style', 'width:' + round(100 / cols, 2) + '%'); cg.append(col); }
  const tb = document.createElement('tbody');
  for (let r = 0; r < rows; r++) {
    const tr = document.createElement('tr');
    for (let c = 0; c < cols; c++) { const td = makeCell(); td.append(finishBlock(makeBlock('p'))); tr.append(td); }
    tb.append(tr);
  }
  t.append(cg, tb);
  return t;
}

// ---- HTML in, document blocks out ---------------------------------------------------------------------------------------------
const DROP = new Set(['script', 'style', 'iframe', 'object', 'embed', 'svg', 'math', 'form', 'input', 'button', 'select', 'textarea', 'noscript', 'template', 'link', 'meta', 'title', 'head', 'audio', 'video', 'canvas', 'applet', 'base', 'frame', 'frameset', 'option', 'datalist']);
const CONTAINER = new Set(['div', 'section', 'article', 'main', 'header', 'footer', 'aside', 'nav', 'figure', 'figcaption', 'address', 'details', 'summary', 'center', 'fieldset', 'body', 'html', 'dd', 'dt', 'dl', 'caption', 'form']);
const FONT_KEYWORDS = { 'xx-small': 7, 'x-small': 8, small: 10, medium: 12, large: 14, 'x-large': 18, 'xx-large': 24, 'xxx-large': 32 };

function fontSizePt(v, base) {
  v = String(v || '').trim().toLowerCase();
  if (FONT_KEYWORDS[v]) return FONT_KEYWORDS[v];
  const em = /^(\d*\.?\d+)(em|rem)$/.exec(v);
  if (em) return base ? Math.min(400, Math.max(1, parseFloat(em[1]) * base)) : null;
  const pc = /^(\d*\.?\d+)%$/.exec(v);
  if (pc) return base ? parseFloat(pc[1]) * base / 100 : null;
  const pt = toPt(v);
  return pt && pt >= 1 && pt <= 400 ? round(pt, 1) : null;
}
function applyInlineStyle(st, css, opts, el) {
  const next = { ...st };
  const tag = el && el.localName;
  if (css['font-weight']) { const w = css['font-weight'].toLowerCase(); next.b = w === 'bold' || w === 'bolder' || /^[6-9]00$/.test(w); }
  if (css['font-style']) next.i = /italic|oblique/i.test(css['font-style']);
  const deco = (css['text-decoration-line'] || css['text-decoration'] || '').toLowerCase();
  if (deco) { next.u = deco.includes('underline') ? true : deco.includes('none') && tag !== 'a' ? false : next.u; next.s = deco.includes('line-through') ? true : deco.includes('none') ? false : next.s; }
  const va = (css['vertical-align'] || '').toLowerCase();
  if (va === 'super') { next.sup = true; next.sub = false; } else if (va === 'sub') { next.sub = true; next.sup = false; } else if (va === 'baseline') { next.sup = next.sub = false; }
  const color = normColor(css.color);
  if (color && !(opts.skipColor && color === '#000000') && !(luminance(color) > 0.93 && !css['background-color'])) next.color = color;
  const bg = normColor(css['background-color'] || (/^(#|rgb)/i.test(css.background || '') ? css.background.split(' ')[0] : ''));
  if (bg && bg !== '#FFFFFF') next.bg = bg;
  if (css['font-family']) { const f = cleanFont(css['font-family']); if (f && f !== opts.skipFont && (opts.keepFonts || KNOWN.has(f))) next.font = f; }
  if (css['font-size']) { const pt = fontSizePt(css['font-size'], opts.base); if (pt && !(opts.skipSize && Math.abs(pt - opts.skipSize) < 0.3)) next.size = pt; }
  return next;
}
function applyTag(st, el, opts) {
  const t = el.localName;
  let next = st;
  if (t === 'b' || t === 'strong') next = { ...next, b: true };
  else if (t === 'i' || t === 'em' || t === 'cite' || t === 'dfn' || t === 'var') next = { ...next, i: true };
  else if (t === 'u' || t === 'ins') next = { ...next, u: true };
  else if (t === 's' || t === 'strike' || t === 'del') next = { ...next, s: true };
  else if (t === 'sup') next = { ...next, sup: true, sub: false };
  else if (t === 'sub') next = { ...next, sub: true, sup: false };
  else if (t === 'a') { const h = safeHref(el.getAttribute('href')); if (h) next = { ...next, href: h }; }
  else if (t === 'code' || t === 'kbd' || t === 'samp' || t === 'tt') next = { ...next, font: 'Courier New' };
  else if (t === 'mark') next = { ...next, bg: '#FFF2A8' };
  else if (t === 'font') {
    const c = normColor(el.getAttribute('color')); if (c) next = { ...next, color: c };
    const f = cleanFont(el.getAttribute('face')); if (f && (opts.keepFonts || KNOWN.has(f))) next = { ...next, font: f };
  }
  const style = el.getAttribute('style');
  if (style) next = applyInlineStyle(next, parseStyle(style), opts, el);
  return next;
}
function blockAttrsOf(el, inherit, opts) {
  const a = { ...inherit };
  const dir = (el.getAttribute('dir') || '').toLowerCase();
  if (dir === 'rtl' || dir === 'ltr' || dir === 'auto') a.dir = dir;
  const al = (el.getAttribute('align') || '').toLowerCase();
  if (/^(left|right|center|justify)$/.test(al)) a.align = al;
  const css = parseStyle(el.getAttribute('style'));
  const ta = (css['text-align'] || '').toLowerCase();
  if (/^(left|right|center|justify|start|end)$/.test(ta)) a.align = ta;
  if (css['line-height']) {
    const m = /^(\d*\.?\d+)(%?)$/.exec(css['line-height'].trim());
    if (m) { const lh = m[2] ? parseFloat(m[1]) / 100 : parseFloat(m[1]); if (lh >= 0.8 && lh <= 4) a.lh = lh; }
  }
  if (!opts.noSpacing) {
    const mt = toPt(css['margin-top']); if (mt !== null && mt >= 0 && mt <= 200) a.before = mt;
    const mb = toPt(css['margin-bottom']); if (mb !== null && mb >= 0 && mb <= 200) a.after = mb;
  }
  const ms = toPt(css['margin-inline-start'] ?? (a.dir === 'rtl' ? css['margin-right'] : css['margin-left']) ?? css['padding-inline-start']);
  if (ms !== null && ms > 0 && ms <= 400) a.ind = ms;
  const ti = toPt(css['text-indent']); if (ti !== null && Math.abs(ti) <= 200) a.first = ti;
  return a;
}

// Turn an HTML string into blocks. keepFonts: trust font names (a Word file); otherwise only known names pass.
export function convertHtml(html, opts = {}) {
  // Template contents stay inert, even when a pasted image points at a remote URL.
  const tpl = document.createElement('template');
  tpl.innerHTML = String(html).slice(0, 8e6);
  const ctx = { out: [], cur: null, attrs: {}, opts, kind: 'p', pre: false, list: null, depth: 0, images: opts.images };
  const open = () => {
    if (ctx.cur) return ctx.cur;
    ctx.cur = makeBlock(ctx.kind, { ...ctx.attrs, list: ctx.list });
    return ctx.cur;
  };
  const flush = (force = false) => {
    const b = ctx.cur;
    ctx.cur = null;
    if (!b) return;
    if (!force && !b.firstChild) return;
    if (b.lastChild && b.lastChild.nodeType === 3 && !ctx.pre) b.lastChild.nodeValue = b.lastChild.nodeValue.replace(/\s+$/, '');
    if (b.lastChild && b.lastChild.nodeType === 3 && !b.lastChild.nodeValue) b.lastChild.remove();
    ctx.out.push(finishBlock(b));
  };
  const text = (value, st) => {
    let v = clean(value);
    if (!ctx.pre) {
      v = v.replace(/[ \t\r\n\f]+/g, ' ');
      if (!ctx.cur || !ctx.cur.firstChild) v = v.replace(/^ /, '');
      else if (ctx.cur._lastSpace) v = v.replace(/^ /, '');
    }
    if (!v) return;
    addText(open(), v, st);
    ctx.cur._lastSpace = v.endsWith(' ');
  };
  const walk = (node, st) => {
    if (node.nodeType === 3) return text(node.nodeValue, st);
    if (node.nodeType !== 1) return;
    const t = node.localName;
    if (DROP.has(t)) return;
    if (t === 'br') { if (ctx.cur) addBreak(ctx.cur); else flush(), ctx.out.push(finishBlock(makeBlock(ctx.kind, { ...ctx.attrs, list: ctx.list }))); return; }
    if (t === 'img') return image(node);
    if (t === 'hr') { flush(); return; }
    if (t === 'table') { flush(); const tb = table(node); if (tb) ctx.out.push(tb); return; }
    if (t === 'ul' || t === 'ol') return list(node, st);
    if (/^h[1-6]$/.test(t) || t === 'p' || t === 'li' || t === 'blockquote' || t === 'pre' || CONTAINER.has(t)) return blockEl(node, st);
    walkChildren(node, applyTag(st, node, opts));
  };
  const walkChildren = (node, st) => { for (const c of node.childNodes) walk(c, st); };
  const blockEl = (node, st) => {
    flush();
    const t = node.localName;
    const saved = { attrs: ctx.attrs, kind: ctx.kind, pre: ctx.pre };
    ctx.attrs = blockAttrsOf(node, ctx.attrs, opts);
    if (/^h[1-6]$/.test(t)) ctx.kind = +t[1] > 3 ? 'h3' : t;
    else if (t === 'blockquote') ctx.kind = 'quote';
    const ds = node.getAttribute('data-st');
    if (t === 'p' && (ds === 'title' || ds === 'subtitle' || ds === 'quote')) ctx.kind = ds;
    const dl = node.getAttribute('data-list');
    const savedList = ctx.list;
    if (t === 'p' && LIST_KINDS.has(dl)) ctx.list = { kind: dl, lvl: Math.min(8, Math.max(0, parseInt(node.getAttribute('data-lvl')) || 0)), lid: node.getAttribute('data-lid'), nf: node.getAttribute('data-nf') };
    if (t === 'pre') { ctx.pre = true; st = { ...st, font: 'Courier New' }; }
    walkChildren(node, applyTag(st, node, opts));
    flush(t === 'p' && !node.firstChild);
    ctx.attrs = saved.attrs; ctx.kind = saved.kind; ctx.pre = saved.pre; ctx.list = savedList;
  };
  const list = (node, st) => {
    flush();
    const outer = ctx.list;
    const kind = node.localName === 'ol' ? 'number' : 'bullet';
    const lid = newListId();
    const lvl = outer ? Math.min(8, outer.lvl + 1) : 0;
    for (const li of node.children) {
      if (li.localName !== 'li') continue;
      flush();
      ctx.list = { kind, lvl, lid };
      const saved = ctx.attrs;
      ctx.attrs = blockAttrsOf(li, ctx.attrs, opts);
      delete ctx.attrs.ind; delete ctx.attrs.first;
      walkChildren(li, applyTag(st, li, opts));
      flush();
      ctx.attrs = saved;
    }
    ctx.list = outer;
  };
  const image = node => {
    const src = node.getAttribute('src') || '';
    let id = node.getAttribute('data-id');
    if (!(id && ctx.images && ctx.images.has(id))) {
      id = null;
      const blob = dataUrlToBlob(src);
      if (blob && ctx.images) id = ctx.images.add(blob);
    }
    const alt = node.getAttribute('alt') || '';
    if (!id) { if (alt) text(alt, {}); return; }
    const w = parseFloat(node.getAttribute('width')) || toPt(parseStyle(node.getAttribute('style')).width) * 4 / 3 || 0;
    addImage(open(), id, alt, w);
  };
  const table = node => {
    const rows = [...node.querySelectorAll('tr')].filter(r => r.closest('table') === node);
    if (!rows.length) return null;
    const tb = document.createElement('table');
    const dir = (node.getAttribute('dir') || '').toLowerCase();
    if (dir === 'rtl' || dir === 'ltr') tb.setAttribute('dir', dir);
    const body = document.createElement('tbody');
    let cols = 0;
    for (const r of rows) {
      const tr = document.createElement('tr');
      let n = 0;
      for (const c of r.children) {
        if (c.localName !== 'td' && c.localName !== 'th') continue;
        const css = parseStyle(c.getAttribute('style'));
        const td = makeCell({ col: parseInt(c.getAttribute('colspan')) || 1, row: parseInt(c.getAttribute('rowspan')) || 1, bg: css['background-color'] || css.background || c.getAttribute('bgcolor') });
        const sub = convertCell(c, opts);
        td.append(...sub);
        tr.append(td);
        n += parseInt(td.getAttribute('colspan')) || 1;
      }
      if (tr.children.length) { body.append(tr); cols = Math.max(cols, n); }
    }
    if (!body.children.length) return null;
    const cg = document.createElement('colgroup');
    for (let i = 0; i < cols; i++) { const col = document.createElement('col'); col.setAttribute('style', 'width:' + round(100 / cols) + '%'); cg.append(col); }
    tb.append(cg, body);
    if (rows[0].querySelector('th')) tb.setAttribute('data-hdr', '1');
    return tb;
  };
  walkChildren(tpl.content, {});
  flush();
  return ctx.out;
}
// A table cell holds blocks, never another table.
function convertCell(cell, opts) {
  const inner = cell.cloneNode(true);
  for (const t of inner.querySelectorAll('table')) {
    const flat = document.createElement('div');
    for (const r of t.querySelectorAll('tr')) { const p = document.createElement('p'); p.textContent = [...r.children].map(c => c.textContent.trim()).join(' '); flat.append(p); }
    t.replaceWith(flat);
  }
  const blocks = convertHtml('<div>' + inner.innerHTML + '</div>', { ...opts, images: opts.images });
  if (!blocks.length) blocks.push(finishBlock(makeBlock('p')));
  return blocks.filter(b => b.localName !== 'table');
}
export function textToBlocks(text, dir) {
  const out = [];
  for (const line of String(text).replace(/\r\n?/g, '\n').split('\n')) {
    const b = makeBlock('p', dir ? { dir } : {});
    const parts = clean(line).split('\t');
    parts.forEach((part, i) => { if (i) addText(b, '\t'); addText(b, part); });
    out.push(finishBlock(b));
  }
  return out;
}

// ---- in-place cleaning ------------------------------------------------------------------------------------------------------
// Used for markup that came from this editor (history, saved copies). Structure is kept; anything outside the
// allowed set is removed, and every attribute is checked.
const INLINE_OK = new Set(['b', 'strong', 'i', 'em', 'u', 's', 'strike', 'sub', 'sup', 'span', 'a', 'br', 'img', 'font']);
const BLOCK_TAGS = new Set(['p', 'h1', 'h2', 'h3']);
function cleanStyle(css, kind) {
  const out = [];
  const g = k => css[k];
  if (kind === 'block') {
    const ta = (g('text-align') || '').toLowerCase(); if (/^(left|right|center|justify|start|end)$/.test(ta)) out.push('text-align:' + ta);
    const lh = /^(\d*\.?\d+)(%?)$/.exec((g('line-height') || '').trim()); if (lh) { const v = lh[2] ? lh[1] / 100 : +lh[1]; if (v >= 0.5 && v < 5) out.push('line-height:' + round(v)); }
    for (const [k, max] of [['margin-top', 400], ['margin-bottom', 400], ['margin-inline-start', 600], ['margin-inline-end', 600]]) { const v = toPt(g(k)); if (v !== null && v >= 0 && v <= max) out.push(k + ':' + round(v) + 'pt'); }
    const ti = toPt(g('text-indent')); if (ti !== null && Math.abs(ti) <= 400) out.push('text-indent:' + round(ti) + 'pt');
  } else if (kind === 'cell') {
    const bg = normColor(g('background-color')); if (bg) out.push('background-color:' + bg);
    const va = (g('vertical-align') || '').toLowerCase(); if (/^(top|middle|bottom)$/.test(va)) out.push('vertical-align:' + va);
  } else if (kind === 'col') {
    const w = /^(\d*\.?\d+)%$/.exec((g('width') || '').trim()); if (w && +w[1] > 0 && +w[1] <= 100) out.push('width:' + round(+w[1]) + '%');
  } else {
    if (g('font-family')) { const f = cleanFont(g('font-family')); if (f) out.push('font-family:' + fontStack(f)); }
    if (g('font-size')) { const pt = fontSizePt(g('font-size')); if (pt && !FONT_KEYWORDS[g('font-size').toLowerCase()]) out.push('font-size:' + round(pt, 1) + 'pt'); }
    const c = normColor(g('color')); if (c) out.push('color:' + c);
    const bg = normColor(g('background-color')); if (bg) out.push('background-color:' + bg);
    if (g('font-weight')) { const w = g('font-weight').toLowerCase(); out.push('font-weight:' + (w === 'bold' || w === 'bolder' || /^[6-9]00$/.test(w) ? 'bold' : 'normal')); }
    if (g('font-style')) out.push('font-style:' + (/italic|oblique/i.test(g('font-style')) ? 'italic' : 'normal'));
    const deco = (g('text-decoration-line') || g('text-decoration') || '').toLowerCase();
    const dec = []; if (deco.includes('underline')) dec.push('underline'); if (deco.includes('line-through')) dec.push('line-through');
    if (dec.length) out.push('text-decoration:' + dec.join(' '));
    const va = (g('vertical-align') || '').toLowerCase(); if (va === 'super' || va === 'sub') out.push('vertical-align:' + va);
  }
  return out.join(';');
}
function setAttrs(el, allowed) {
  for (const a of [...el.attributes]) if (!Object.hasOwn(allowed, a.name) || !allowed[a.name](a.value, el)) el.removeAttribute(a.name);
}
const dirOk = v => /^(rtl|ltr|auto)$/.test(v);
const BLOCK_ATTRS = {
  dir: dirOk,
  style: (v, el) => { const s = cleanStyle(parseStyle(v), 'block'); if (s) { el.setAttribute('style', s); return true; } return false; },
  'data-st': (v, el) => el.localName === 'p' && /^(title|subtitle|quote)$/.test(v),
  'data-list': v => LIST_KINDS.has(v),
  'data-lvl': v => /^[0-8]$/.test(v),
  'data-lid': v => /^[\w-]{1,16}$/.test(v),
  'data-nf': v => NUM_FORMATS.has(v),
  'data-n': () => true,
};
function scrubInline(parent, images) {
  for (const n of [...parent.childNodes]) {
    if (n.nodeType === 3) { const c = clean(n.nodeValue); if (c !== n.nodeValue) n.nodeValue = c; continue; }
    if (n.nodeType !== 1) { n.remove(); continue; }
    const t = n.localName;
    if (DROP.has(t)) { n.remove(); continue; }
    if (!INLINE_OK.has(t)) { scrubInline(n, images); unwrap(n); continue; }
    if (t === 'font') {
      const span = n.ownerDocument.createElement('span');
      const css = [];
      const c = normColor(n.getAttribute('color')); if (c) css.push('color:' + c);
      const f = cleanFont(n.getAttribute('face')); if (f) css.push('font-family:' + f);
      if (css.length) span.setAttribute('style', css.join(';'));
      span.append(...n.childNodes); n.replaceWith(span); scrubInline(span, images); setAttrs(span, { style: styleInline }); continue;
    }
    if (t === 'br') { setAttrs(n, {}); continue; }
    if (t === 'img') {
      const id = n.getAttribute('data-id');
      if (!id || !images || !images.has(id)) { n.remove(); continue; }
      const w = parseFloat(n.getAttribute('width')), hh = parseFloat(n.getAttribute('height')), wrap = n.getAttribute('data-wrap');
      setAttrs(n, { 'data-id': () => true, alt: () => true });
      n.setAttribute('src', images.url(id));
      if (w > 8 && w < 5000) n.setAttribute('width', String(Math.round(w)));
      if (hh > 8 && hh < 8000 && w > 8) n.setAttribute('height', String(Math.round(hh)));
      if (WRAPS.has(wrap)) n.setAttribute('data-wrap', wrap);
      if (n.hasAttribute('alt')) n.setAttribute('alt', clean(n.getAttribute('alt')).slice(0, 500));
      continue;
    }
    if (t === 'a') {
      const h = safeHref(n.getAttribute('href'));
      if (!h) { scrubInline(n, images); unwrap(n); continue; }
      setAttrs(n, { href: () => true }); n.setAttribute('href', h); scrubInline(n, images); continue;
    }
    if (t === 'span') setAttrs(n, { style: styleInline }); else setAttrs(n, {});
    scrubInline(n, images);
  }
}
const styleInline = (v, el) => { const s = cleanStyle(parseStyle(v), 'inline'); if (s) { el.setAttribute('style', s); return true; } return false; };
function unwrap(el) {
  const frag = el.ownerDocument.createDocumentFragment();
  while (el.firstChild) frag.append(el.firstChild);
  el.replaceWith(frag);
}
function scrubBlock(b, images) {
  setAttrs(b, BLOCK_ATTRS);
  b.removeAttribute('data-n');
  scrubInline(b, images);
  // a block never holds another block
  for (const inner of [...b.querySelectorAll('p,div,h1,h2,h3,table,ul,ol,li,blockquote')]) if (inner.parentNode) unwrap(inner);
  if (!b.firstChild) b.append(document.createElement('br'));
}
// Make a container's children a clean list of blocks.
function scrubContainer(root, images, cell) {
  let run = null; // loose inline content collected into a paragraph
  const made = [];
  const nodes = [...root.childNodes];
  while (nodes.length) {
    const n = nodes.shift();
    if (n.nodeType === 8) { n.remove(); continue; }
    const t = n.nodeType === 1 ? n.localName : '';
    if (t && DROP.has(t)) { n.remove(); continue; }
    if (t && BLOCK_TAGS.has(t)) { scrubBlock(n, images); run = null; continue; }
    if (t === 'table') {
      if (cell) { // no nested tables
        const p = document.createElement('p'); p.textContent = n.textContent.replace(/\s+/g, ' ').trim(); n.replaceWith(p); scrubBlock(p, images);
      } else scrubTable(n, images);
      run = null; continue;
    }
    if (t === 'hr') { if (n.classList.contains('pb') && !cell) setAttrs(n, { class: v => v === 'pb' }); else n.remove(); run = null; continue; }
    if (t === 'div' || t === 'blockquote' || t === 'section' || t === 'li' || t === 'article') {
      const kids = [...n.childNodes];
      n.replaceWith(...kids); nodes.unshift(...kids); run = null; continue;
    }
    if (t === 'ul' || t === 'ol') { const blocks = convertHtml(n.outerHTML, { images }); n.replaceWith(...blocks); run = null; continue; }
    if (n.nodeType === 3 && !n.nodeValue.trim() && !run) { n.remove(); continue; }
    if (!run) { run = root.ownerDocument.createElement('p'); root.insertBefore(run, n); made.push(run); }
    run.append(n);
  }
  for (const p of made) scrubBlock(p, images);
}
function scrubTable(t, images) {
  setAttrs(t, { dir: dirOk, 'data-hdr': v => v === '1', 'data-borders': v => v === 'none' });
  const rows = [...t.querySelectorAll('tr')].filter(r => r.closest('table') === t);
  const tb = document.createElement('tbody');
  let cols = 0;
  for (const r of rows) {
    setAttrs(r, {});
    let n = 0;
    for (const c of [...r.children]) {
      if (c.localName !== 'td' && c.localName !== 'th') { c.remove(); continue; }
      let td = c;
      if (c.localName === 'th') { td = c.ownerDocument.createElement('td'); td.append(...c.childNodes); td.setAttribute('style', c.getAttribute('style') || ''); c.replaceWith(td); }
      const span = k => Math.max(1, Math.min(50, parseInt(td.getAttribute(k)) || 1));
      const cs = span('colspan'), rs = span('rowspan');
      setAttrs(td, { style: (v, el) => { const s = cleanStyle(parseStyle(v), 'cell'); if (s) { el.setAttribute('style', s); return true; } return false; } });
      if (cs > 1) td.setAttribute('colspan', String(cs)); if (rs > 1) td.setAttribute('rowspan', String(rs));
      scrubContainer(td, images, true);
      if (!td.firstChild) td.append(finishBlock(makeBlock('p')));
      n += cs;
    }
    cols = Math.max(cols, n);
    if (r.children.length) tb.append(r);
  }
  const old = t.querySelector(':scope > colgroup');
  const cg = document.createElement('colgroup');
  const widths = old ? [...old.children].map(c => /^(\d*\.?\d+)%$/.exec((parseStyle(c.getAttribute('style')).width || '').trim())).map(m => (m ? +m[1] : 0)) : [];
  for (let i = 0; i < cols; i++) { const col = document.createElement('col'); col.setAttribute('style', 'width:' + round(widths[i] > 0 ? widths[i] : 100 / cols) + '%'); cg.append(col); }
  t.replaceChildren(cg, tb);
  if (!tb.children.length) t.remove();
}
export function scrub(root, images) {
  scrubContainer(root, images, false);
  if (!root.firstChild) root.append(finishBlock(makeBlock('p')));
}

// ---- reading the document back --------------------------------------------------------------------------------------------
const STRIP_SRC = / src="blob:[^"]*"/g;
// Serialized form: no derived attributes (list numbers, pagination) and no object URLs.
export function serialize(root) {
  return root.innerHTML
    .replace(/<tr class="pgsp"[^>]*>.*?<\/tr>/g, '')
    .replace(/ class="picked"/g, '')
    .replace(/ class="csel"/g, '')
    .replace(/ class=""/g, '')
    .replace(STRIP_SRC, '')
    .replace(/ data-n="[^"]*"/g, '')
    .replace(/ data-pg="[^"]*"/g, '')
    .replace(/ style="([^"]*)"/g, (m, s) => {
      const v = s.replace(/--push:\s*[^;"]*;?/g, '').trim();
      return v ? ` style="${v}"` : '';
    });
}
// Load markup produced by serialize() into the editor root.
export function load(root, html, images) {
  const tpl = document.createElement('template');
  tpl.innerHTML = html;
  const frag = tpl.content;
  const holder = frag.ownerDocument.createElement('div');
  holder.append(frag);
  scrub(holder, images);
  root.replaceChildren(...holder.childNodes);
}

const SEG = typeof Intl !== 'undefined' && Intl.Segmenter ? new Intl.Segmenter(undefined, { granularity: 'word' }) : null;
export function countWords(text) {
  if (!text.trim()) return 0;
  if (SEG) { let n = 0; for (const s of SEG.segment(text)) if (s.isWordLike) n++; return n; }
  return text.trim().split(/\s+/).length;
}
export function plainText(root) {
  const out = [];
  const visit = el => {
    for (const c of el.children) {
      if (c.localName === 'table') { for (const r of [...c.rows].filter(x => !x.classList.contains('pgsp'))) out.push([...r.cells].map(td => plainText(td).replace(/\n/g, ' ')).join('\t')); }
      else if (c.localName === 'hr') out.push('\f');
      else if (BLOCK_TAGS.has(c.localName)) out.push(c.textContent.replace(/\u200B/g, ''));
      else visit(c);
    }
  };
  visit(root);
  return out.join('\n');
}

// ---- numbering ---------------------------------------------------------------------------------------------------------------
const AR_ALPHA = 'أبتثجحخدذرزسشصضطظعغفقكلمنهوي'.split('');
const AR_ABJAD = ['أ', 'ب', 'ج', 'د', 'هـ', 'و', 'ز', 'ح', 'ط', 'ي', 'ك', 'ل', 'م', 'ن', 'س', 'ع', 'ف', 'ص', 'ق', 'ر', 'ش', 'ت', 'ث', 'خ', 'ذ', 'ض', 'ظ', 'غ'];
const letters = (n, set) => set[(n - 1) % set.length].repeat(Math.floor((n - 1) / set.length) + 1);
function roman(n) {
  const map = [[1000, 'm'], [900, 'cm'], [500, 'd'], [400, 'cd'], [100, 'c'], [90, 'xc'], [50, 'l'], [40, 'xl'], [10, 'x'], [9, 'ix'], [5, 'v'], [4, 'iv'], [1, 'i']];
  let s = '';
  for (const [v, r] of map) while (n >= v) { s += r; n -= v; }
  return s;
}
export function formatNumber(nf, n) {
  switch (nf) {
    case 'lowerLetter': return letters(n, 'abcdefghijklmnopqrstuvwxyz'.split(''));
    case 'upperLetter': return letters(n, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split(''));
    case 'lowerRoman': return roman(n);
    case 'upperRoman': return roman(n).toUpperCase();
    case 'arabicAlpha': return letters(n, AR_ALPHA);
    case 'arabicAbjad': return letters(n, AR_ABJAD);
    default: return String(n);
  }
}
// The format a list uses at a level unless the paragraph says otherwise.
export function levelFormat(kind, lvl) {
  if (kind === 'number-ar') return ['arabicAlpha', 'decimal', 'lowerRoman'][lvl % 3];
  return ['decimal', 'lowerLetter', 'lowerRoman'][lvl % 3];
}
export const BULLETS = ['•', '◦', '▪'];
export function paragraphFormat(p) {
  const kind = p.getAttribute('data-list');
  if (!kind || kind === 'bullet') return null;
  return p.getAttribute('data-nf') || levelFormat(kind, +p.getAttribute('data-lvl') || 0);
}
// Set the visible marker on each list paragraph. Only attributes change, never the text.
export function renumber(root) {
  const counters = new Map();
  for (const p of root.querySelectorAll('p[data-list]')) {
    const lid = p.getAttribute('data-lid') || 'L', lvl = +p.getAttribute('data-lvl') || 0;
    let c = counters.get(lid);
    if (!c) counters.set(lid, c = []);
    c.length = lvl + 1;
    c[lvl] = (c[lvl] || 0) + 1;
    const nf = paragraphFormat(p);
    const mark = nf ? formatNumber(nf, c[lvl]) + '.' : BULLETS[lvl % 3];
    if (p.getAttribute('data-n') !== mark) p.setAttribute('data-n', mark);
  }
}

// The formatting a run inherits from an inline element, for readers such as the .docx writer.
export const inlineState = (el, st) => applyTag(st, el, { keepFonts: true });
export const roundTo = round;
