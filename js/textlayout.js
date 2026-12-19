// Text objects are laid out by the browser while the user sees and edits them.
// This module applies the shared text style and measures what the browser did:
// where each line broke, where it starts and ends, and where its baseline sits.
// The PDF export then paints exactly those lines, so the file matches the screen.

import { familyForText, cssStack, ensureStyleReady, detectDir } from './fonts.js';

export function effectiveDir(obj) {
  if (obj.dir === 'rtl' || obj.dir === 'ltr') return obj.dir;
  return detectDir(obj.text || '', 'ltr');
}

export function physicalAlign(obj) {
  const a = obj.align;
  if (a === 'left' || a === 'right' || a === 'center') return a;
  return effectiveDir(obj) === 'rtl' ? 'right' : 'left';
}

export function applyTextStyle(el, obj) {
  const s = el.style;
  s.fontFamily = cssStack(familyForText(obj.family, obj.text));
  s.fontSize = obj.size + 'px';
  s.fontWeight = obj.bold ? '700' : '400';
  s.fontStyle = obj.italic ? 'italic' : 'normal';
  s.lineHeight = (obj.size * obj.lineHeight) + 'px';
  s.color = obj.color;
  s.direction = effectiveDir(obj);
  s.textAlign = physicalAlign(obj);
  s.textDecoration = obj.underline ? 'underline' : 'none';
  s.whiteSpace = obj.autoWidth ? 'pre' : 'pre-wrap';
  s.overflowWrap = obj.autoWidth ? 'normal' : 'break-word';
  s.width = obj.autoWidth ? 'max-content' : obj.w + 'px';
  s.margin = '0';
  s.padding = '0';
  s.fontKerning = 'normal';
  s.fontVariantLigatures = 'normal';
  s.opacity = String(obj.opacity ?? 1);
}

let host = null;
function getHost() {
  if (!host) {
    host = document.createElement('div');
    host.setAttribute('aria-hidden', 'true');
    host.style.cssText = 'position:fixed;left:-20000px;top:0;visibility:hidden;pointer-events:none;contain:layout style;';
    document.body.appendChild(host);
  }
  return host;
}

const cache = new Map();
function keyOf(o) {
  return [o.text, o.family, o.size, o.bold, o.italic, o.lineHeight, o.autoWidth, o.autoWidth ? '' : Math.round(o.w * 100), effectiveDir(o), physicalAlign(o)].join('\u0001');
}

// Returns { lines: [{ text, x0, x1, baseline }], w, h, firstBaseline }.
// All numbers are in points, relative to the top-left of the text box.
export async function layoutText(obj, { fresh = false } = {}) {
  await ensureStyleReady(obj.family, obj.bold, obj.italic);
  const key = keyOf(obj);
  if (!fresh && cache.has(key)) return cache.get(key);
  const result = measure(obj);
  cache.set(key, result);
  if (cache.size > 400) cache.delete(cache.keys().next().value);
  return result;
}

// Synchronous variant for use while typing (fonts are already loaded then).
export function layoutTextSync(obj) {
  const key = keyOf(obj);
  if (cache.has(key)) return cache.get(key);
  const r = measure(obj);
  if (cache.size >= 400) cache.delete(cache.keys().next().value);
  cache.set(key, r);
  return r;
}

function measure(obj) {
  const h = getHost();
  const text = obj.text || '';
  const size = obj.size;
  const L = size * obj.lineHeight;

  const el = document.createElement('div');
  applyTextStyle(el, { ...obj, opacity: 1 });
  el.style.position = 'absolute';
  el.style.left = '0';
  el.style.top = '0';
  el.textContent = text;
  h.appendChild(el);
  const box = el.getBoundingClientRect();
  const w = box.width;
  const hh = box.height;

  // Pass 1: find where lines break by walking the characters.
  const lines = [];
  let cur = null;
  const node = el.firstChild;
  if (node && text.length) {
    const range = document.createRange();
    for (let i = 0; i < text.length;) {
      const cp = text.codePointAt(i);
      const len = cp > 0xFFFF ? 2 : 1;
      const ch = text.substr(i, len);
      if (ch === '\n') { cur = null; i += len; if (i >= text.length) lines.push({ start: i, end: i, x0: 0, x1: 0, mid: 0, empty: true }); continue; }
      range.setStart(node, i);
      range.setEnd(node, i + len);
      const rects = range.getClientRects();
      const r = rects.length ? rects[0] : null;
      if (!r || (r.width === 0 && r.height === 0)) { if (cur) cur.end = i + len; i += len; continue; }
      const mid = (r.top + r.bottom) / 2 - box.top;
      if (!cur || mid > cur.mid + 0.6 * L) {
        cur = { start: i, end: i + len, x0: Infinity, x1: -Infinity, mid };
        lines.push(cur);
      }
      cur.end = i + len;
      if (!/\s/.test(ch)) {
        cur.x0 = Math.min(cur.x0, r.left - box.left);
        cur.x1 = Math.max(cur.x1, r.right - box.left);
      }
      i += len;
    }
  }
  for (const ln of lines) {
    if (!isFinite(ln.x0)) { ln.x0 = 0; ln.x1 = 0; }
    ln.text = text.slice(ln.start, ln.end).replace(/\n/g, '');
  }

  // Pass 2: put a zero-size marker at every line start; its bottom edge is the baseline.
  h.removeChild(el);
  const el2 = document.createElement('div');
  applyTextStyle(el2, { ...obj, opacity: 1 });
  el2.style.position = 'absolute';
  el2.style.left = '0';
  el2.style.top = '0';
  const markers = [];
  const mk = () => {
    const m = document.createElement('i');
    m.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline;';
    markers.push(m);
    return m;
  };
  if (!lines.length) {
    el2.appendChild(mk());
  } else {
    let pos = 0;
    lines.forEach((ln, k) => {
      if (ln.start > pos) el2.appendChild(document.createTextNode(text.slice(pos, ln.start)));
      el2.appendChild(mk());
      const stop = k + 1 < lines.length ? lines[k + 1].start : text.length;
      const from = Math.max(ln.start, pos);
      el2.appendChild(document.createTextNode(text.slice(from, stop)));
      pos = stop;
    });
  }
  h.appendChild(el2);
  const box2 = el2.getBoundingClientRect();
  const bases = markers.map(m => m.getBoundingClientRect().bottom - box2.top);
  h.removeChild(el2);

  const first = bases[0] ?? size * 0.9;
  // A marker that fits at the end of the previous line (right before a word that wraps) reports that
  // line's baseline, so a marker is only trusted when it sits a whole line below the one before it.
  // Otherwise the baseline follows from the line's measured position, offset like the first line's.
  const delta = lines.length ? first - lines[0].mid : 0;
  lines.forEach((ln, k) => {
    let b = bases[k];
    if (b === undefined || (k > 0 && !(b > lines[k - 1].baseline + 0.5 * L))) b = k === 0 ? first : (ln.mid !== undefined && !ln.empty ? ln.mid + delta : lines[k - 1].baseline + L);
    ln.baseline = b;
  });

  return { lines, w, h: hh, firstBaseline: first };
}

// Height of a text box for a style, from one layout pass (no per-character work).
// Used to flow many paragraphs quickly, for example when a Word file is converted.
const hcache = new Map();
export function measureHeight(obj) {
  const key = keyOf(obj);
  if (hcache.has(key)) return hcache.get(key);
  const h = getHost();
  const el = document.createElement('div');
  applyTextStyle(el, { ...obj, opacity: 1 });
  el.style.position = 'absolute'; el.style.left = '0'; el.style.top = '0';
  el.textContent = obj.text || '';
  h.appendChild(el);
  const r = el.getBoundingClientRect().height;
  h.removeChild(el);
  if (hcache.size > 3000) hcache.clear();
  hcache.set(key, r);
  return r;
}

// Distance from the top of a text box to its first baseline for a style.
export async function firstBaselineOf(obj) {
  const r = await layoutText({ ...obj, text: obj.text || '' });
  return r.firstBaseline;
}
