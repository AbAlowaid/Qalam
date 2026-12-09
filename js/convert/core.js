// Shared pieces for turning other file types into editable pages: a paragraph model,
// flowing paragraphs into boxes, XML reading helpers, and picture handling.
// The result is made of the same objects the editor uses (text boxes, shapes, pictures),
// so every converted page can be edited like any other page.

import { makeText, makeShape, makeImage } from '../objects.js';
import { measureHeight, layoutText } from '../textlayout.js';
import { ensureStyleReady, matchPdfFont, detectDir } from '../fonts.js';
import { uid } from '../store.js';

export const NS = {
  w: 'http://schemas.openxmlformats.org/wordprocessingml/2006/main',
  r: 'http://schemas.openxmlformats.org/officeDocument/2006/relationships',
  a: 'http://schemas.openxmlformats.org/drawingml/2006/main',
  wp: 'http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing',
};

export function parseXml(str) {
  const doc = new DOMParser().parseFromString(str, 'application/xml');
  if (doc.getElementsByTagName('parsererror').length) throw new Error('XML');
  return doc.documentElement;
}
export const kids = (el, name) => (el ? [...el.children].filter(c => c.localName === name) : []);
export const kid = (el, name) => (el ? [...el.children].find(c => c.localName === name) || null : null);
export const path = (el, ...names) => { let c = el; for (const n of names) { c = kid(c, n); if (!c) return null; } return c; };
export const descendants = (el, name) => (el ? [...el.getElementsByTagNameNS('*', name)] : []);
// An attribute with or without a namespace prefix.
export const at = (el, name, ns) => {
  if (!el) return null;
  const v = ns ? el.getAttributeNS(ns, name) : null;
  return v !== null && v !== '' ? v : el.getAttribute(name);
};
export const num = (v, d = 0) => { const n = parseFloat(v); return Number.isFinite(n) ? n : d; };

export async function readZipText(zip, name) {
  const f = zip.file(name);
  return f ? f.async('string') : null;
}

// Relationship targets resolved against the part that owns them.
export async function readRels(zip, partPath) {
  const dir = partPath.slice(0, partPath.lastIndexOf('/') + 1);
  const file = `${dir}_rels/${partPath.slice(partPath.lastIndexOf('/') + 1)}.rels`;
  const txt = await readZipText(zip, file);
  const map = new Map();
  if (!txt) return map;
  for (const r of descendants(parseXml(txt), 'Relationship')) {
    let target = r.getAttribute('Target') || '';
    if (r.getAttribute('TargetMode') !== 'External') target = resolvePath(dir, target);
    map.set(r.getAttribute('Id'), { target, type: r.getAttribute('Type') || '', external: r.getAttribute('TargetMode') === 'External' });
  }
  return map;
}
export function resolvePath(dir, target) {
  if (target.startsWith('/')) return target.slice(1);
  const parts = (dir + target).split('/');
  const out = [];
  for (const p of parts) { if (p === '..') out.pop(); else if (p && p !== '.') out.push(p); }
  return out.join('/');
}

// ---- Pictures ---------------------------------------------------------------------

export function sniffMime(b) {
  if (b[0] === 0x89 && b[1] === 0x50) return 'image/png';
  if (b[0] === 0xFF && b[1] === 0xD8) return 'image/jpeg';
  return null;
}

// Ready-to-embed bytes for a picture file; other formats are redrawn as PNG when the browser can read them.
export async function toPicture(bytes, { crop = null } = {}) {
  let mime = sniffMime(bytes);
  if (mime && !crop) {
    const bmp = await createImageBitmap(new Blob([bytes], { type: mime })).catch(() => null);
    if (!bmp) return null;
    const r = { bytes, mime, w: bmp.width, h: bmp.height }; bmp.close && bmp.close(); return r;
  }
  const bmp = await createImageBitmap(new Blob([bytes], { type: mime || 'image/png' })).catch(() => null);
  if (!bmp) return null;
  const sx = crop ? crop.l * bmp.width : 0, sy = crop ? crop.t * bmp.height : 0;
  const sw = crop ? Math.max(1, bmp.width * (1 - crop.l - crop.r)) : bmp.width;
  const sh = crop ? Math.max(1, bmp.height * (1 - crop.t - crop.b)) : bmp.height;
  const k = Math.min(1, 4096 / Math.max(sw, sh));
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(sw * k)); c.height = Math.max(1, Math.round(sh * k));
  c.getContext('2d').drawImage(bmp, sx, sy, sw, sh, 0, 0, c.width, c.height);
  const blob = await new Promise(r => c.toBlob(r, 'image/png'));
  if (!blob) return null;
  return { bytes: new Uint8Array(await blob.arrayBuffer()), mime: 'image/png', w: c.width, h: c.height };
}

// Collects pictures while converting; objects refer to them as "@n" until the document exists.
export class Assets {
  constructor() { this.list = []; this.cache = new Map(); }
  async add(zip, filePath, opts = {}) {
    const key = filePath + (opts.crop ? JSON.stringify(opts.crop) : '');
    if (this.cache.has(key)) return this.cache.get(key);
    const f = zip.file(filePath);
    let id = null;
    if (f) {
      const pic = await toPicture(new Uint8Array(await f.async('uint8array')), opts);
      if (pic) { this.list.push(pic); id = '@' + (this.list.length - 1); }
    }
    this.cache.set(key, id);
    return id;
  }
  addBytes(bytes) {
    return toPicture(bytes).then(pic => { if (!pic) return null; this.list.push(pic); return '@' + (this.list.length - 1); });
  }
  size(id) { const p = this.list[Number(id.slice(1))]; return p ? { w: p.w, h: p.h } : { w: 1, h: 1 }; }
}

// ---- Paragraphs --------------------------------------------------------------------

// A paragraph, before it is placed:
//   text, fontName, size, bold, italic, underline, color, align (left|center|right), dir (ltr|rtl),
//   lineMul (line pitch as a multiple of the size), before, after (points), indL, indR (points, physical),
//   bullet: { text, at } (at = distance from the box edge facing the text start)
export const baseLineMul = text => (/[؀-ۿ]/.test(text) ? 1.38 : 1.2);

export async function resolveFont(p) {
  const text = p.text || '';
  const fm = matchPdfFont(p.fontName || '', { bold: p.bold, italic: p.italic }, text);
  p.family = fm.family; p.bold = p.bold || fm.bold; p.italic = p.italic || fm.italic;
  await ensureStyleReady(p.family, p.bold, p.italic);
}

export function textObjFor(p, x, y, w) {
  const dir = p.dir || detectDir(p.text, 'ltr');
  const o = makeText({
    text: p.text, family: p.family, size: Math.max(4, p.size), bold: !!p.bold, italic: !!p.italic, underline: !!p.underline,
    color: p.color || '#000000', align: p.align || (dir === 'rtl' ? 'right' : 'left'), dir, lineHeight: p.lineMul || 1.2,
    autoWidth: false, x, y, w: Math.max(8, w),
  });
  o.h = Math.max(measureHeight(o), o.size * o.lineHeight);
  return o;
}

// Place paragraphs one under another inside a box. Returns { objs, height }.
// Nothing is split here; callers that paginate use flowOne.
export async function flowParagraphs(paras, box, { startY = 0 } = {}) {
  const objs = [];
  let y = startY;
  for (const p of paras) {
    const r = await placePara(p, box.x, y, box.w);
    objs.push(...r.objs);
    y = r.bottom;
  }
  return { objs, height: y - startY };
}

// One paragraph at (x, y) in a column of width w. Returns the objects and where the next paragraph starts.
export async function placePara(p, x, y, w) {
  await resolveFont(p);
  const before = p.before || 0, after = p.after || 0;
  const px = x + (p.indL || 0), pw = w - (p.indL || 0) - (p.indR || 0);
  const objs = [];
  const top = y + before;
  if (!p.text.trim() && !p.bullet) {
    const h = p.size * (p.lineMul || 1.2);
    return { objs, top, height: h, bottom: top + h + after, empty: true };
  }
  const o = textObjFor(p, px, top, pw);
  objs.push(o);
  if (p.bullet) {
    // The marker sits in the hanging gap before the text starts (on the right for Arabic).
    const gap = Math.max(12, p.bullet.at || 18);
    const rtl = (p.dir || detectDir(p.text, 'ltr')) === 'rtl';
    objs.push(textObjFor({ ...p, text: p.bullet.text, align: rtl ? 'right' : 'left', dir: rtl ? 'rtl' : 'ltr' }, rtl ? px + pw : px - gap, top, gap));
  }
  return { objs, top, height: o.h, bottom: top + o.h + after, main: o };
}

// Split a placed text object so that at most `fit` points of height stay on this page.
// Returns [firstPart, rest|null].
export async function splitText(o, fit) {
  const lay = await layoutText(o, { fresh: true });
  const pitch = o.size * o.lineHeight;
  const n = lay.lines.length;
  const k = Math.floor(fit / pitch + 1e-6);
  if (n <= 1 || k >= n) return [o, null];
  if (k < 1) return [null, o];
  const cut = lay.lines[k].start;
  if (!(cut > 0)) return [o, null];
  const rest = { ...o, id: uid(), text: o.text.slice(cut).replace(/^\s+/, '') };
  o.text = o.text.slice(0, cut).replace(/\s+$/, '');
  o.h = k * pitch;
  rest.h = (n - k) * pitch;
  return [o, rest];
}

export function newPage(w, h) { return { id: null, w, h, objs: [] }; }

export function shapeRect(x, y, w, h, { fill = null, stroke = null, width = 0.75, kind = 'rect' } = {}) {
  return makeShape({ kind, x, y, w, h, fill, stroke, width: stroke ? width : 0, text: '' });
}
export function pictureObj(asset, x, y, w, h) {
  return makeImage({ asset, x, y, w, h });
}
export const hex = c => (c && /^[0-9a-f]{6}$/i.test(c) ? '#' + c.toUpperCase() : null);
