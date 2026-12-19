// Object model for everything the user adds to a page, plus how each kind is
// drawn on screen. The PDF export in export.js draws the same shapes from the
// same geometry helpers, so screen and file agree.
//
// All coordinates are points in the page's "base space" (origin top left, y down).
// Path and markup coordinates are relative to the object's own x, y.

import { uid } from './store.js';
import { applyTextStyle, layoutTextSync } from './textlayout.js';
import { t } from './i18n.js';
import { qrRuns } from './qr.js';

const SVG = 'http://www.w3.org/2000/svg';

export const DEFAULTS = {
  text: { family: 'arimo', size: 14, bold: false, italic: false, underline: false, color: '#000000', align: 'auto', dir: 'auto', lineHeight: 1.25, opacity: 1 },
  draw: { stroke: '#000000', width: 2.5, opacity: 1 },
  // A shape can hold text: the same style fields as a text box, centered by default.
  shape: { stroke: '#BF3B24', fill: null, width: 2, opacity: 1, text: '', family: 'arimo', size: 16, bold: false, italic: false, underline: false, color: '#000000', align: 'center', dir: 'auto', lineHeight: 1.25 },
  markup: { color: '#FFE45C', mode: 'highlight' },
  mark: { color: '#000000' },
  link: { url: '' },
};

export function makeText(o = {}) {
  return {
    id: uid(), type: 'text', x: 0, y: 0, w: 120, h: 20, rot: 0,
    text: '', autoWidth: true, ...DEFAULTS.text, ...o,
  };
}
export function makePath(o = {}) {
  return { id: uid(), type: 'path', kind: 'draw', x: 0, y: 0, w: 0, h: 0, rot: 0, pts: [], ...DEFAULTS.draw, ...o };
}
export function makeShape(o = {}) {
  return { id: uid(), type: 'shape', kind: 'rect', x: 0, y: 0, w: 100, h: 60, rot: 0, ...DEFAULTS.shape, ...o };
}
export function makeMarkup(o = {}) {
  return { id: uid(), type: 'markup', x: 0, y: 0, w: 0, h: 0, rot: 0, rects: [], ...DEFAULTS.markup, ...o };
}
export function makeQr(o = {}) {
  return { id: uid(), type: 'qr', url: '', n: 0, bits: '', color: '#000000', x: 0, y: 0, w: 110, h: 110, rot: 0, ...o };
}
export function makeLink(o = {}) {
  return { id: uid(), type: 'link', x: 0, y: 0, w: 100, h: 20, rot: 0, ...DEFAULTS.link, ...o };
}
export function makeSignature(o = {}) {
  return { id: uid(), type: 'signature', x: 0, y: 0, w: 120, h: 40, rot: 0,
    paths: [], filled: false, stroke: '#12233B', width: 1, opacity: 1, ...o };
}

// Convert normalized commands to page-local points, independent of resize.
export function signatureCommands(o) {
  return o.paths.map(([op, ...args]) => [op, ...args.map((v, i) => v * (i % 2 ? o.h : o.w))]);
}

export function makeImage(o = {}) {
  return { id: uid(), type: 'image', x: 0, y: 0, w: 100, h: 100, rot: 0, opacity: 1, asset: null, ...o };
}
export function makeMark(o = {}) {
  return { id: uid(), type: 'mark', kind: 'check', x: 0, y: 0, w: 22, h: 22, rot: 0, ...DEFAULTS.mark, ...o };
}

// Symbols that sit in the Shapes tool beside the drawn shapes (circle is kept for older marks).
// The colors every color row offers first: white, green, blue, red, black.
export const BASIC_COLORS = ['#FFFFFF', '#1E7B4F', '#1F4E9C', '#BF3B24', '#000000'];

export const SYMBOL_KINDS = ['check', 'cross', 'dot', 'dash', 'date'];
export const isSymbolKind = k => SYMBOL_KINDS.includes(k);

export const MARK_PRIMS = {
  check: [{ t: 'poly', pts: [[0.14, 0.55], [0.4, 0.82], [0.88, 0.18]] }],
  cross: [{ t: 'poly', pts: [[0.16, 0.16], [0.84, 0.84]] }, { t: 'poly', pts: [[0.84, 0.16], [0.16, 0.84]] }],
  dot: [{ t: 'ellipse', fill: true }],
  circle: [{ t: 'ellipse' }],
  dash: [{ t: 'poly', pts: [[0.1, 0.5], [0.9, 0.5]] }],
};
export const markWidth = o => Math.max(1.4, Math.min(o.w, o.h) * 0.1);

// The three corners of a triangle shape's outline, pulled in so the stroke (mitred corners) ends
// exactly on the edge of the box. Pulled in about the incenter, which is exact for any triangle.
export function trianglePts(o) {
  const w = Math.max(o.w, 1), h = Math.max(o.h, 1);
  const hw = o.stroke && o.width ? o.width / 2 : 0;
  const V = [[w / 2, 0], [w, h], [0, h]];
  const a = w, b = Math.hypot(w / 2, h), c = b, per = a + b + c;
  const ix = (a * V[0][0] + b * V[1][0] + c * V[2][0]) / per, iy = (a * V[0][1] + b * V[1][1] + c * V[2][1]) / per;
  const r = (w * h) / per;
  const k = Math.max(0.04, (r - hw) / r);
  return V.map(p => [ix + (p[0] - ix) * k, iy + (p[1] - iy) * k]);
}

// ---- Geometry ---------------------------------------------------------------

export function rotPoint(px, py, cx, cy, deg) {
  const a = deg * Math.PI / 180, c = Math.cos(a), s = Math.sin(a);
  const dx = px - cx, dy = py - cy;
  return [cx + dx * c - dy * s, cy + dx * s + dy * c];
}

// Corners in page space (tl, tr, br, bl) of the rotated box.
export function corners(o) {
  const cx = o.x + o.w / 2, cy = o.y + o.h / 2;
  return [[o.x, o.y], [o.x + o.w, o.y], [o.x + o.w, o.y + o.h], [o.x, o.y + o.h]].map(p => rotPoint(p[0], p[1], cx, cy, o.rot || 0));
}

export function aabb(o) {
  const cs = corners(o);
  const xs = cs.map(c => c[0]), ys = cs.map(c => c[1]);
  const x0 = Math.min(...xs), y0 = Math.min(...ys);
  return { x: x0, y: y0, w: Math.max(...xs) - x0, h: Math.max(...ys) - y0 };
}

export function fitPathBounds(o) {
  if (!o.pts.length) return;
  const xs = o.pts.map(p => p[0]), ys = o.pts.map(p => p[1]);
  const x0 = Math.min(...xs), y0 = Math.min(...ys);
  o.pts = o.pts.map(p => [p[0] - x0, p[1] - y0]);
  o.x += x0; o.y += y0;
  o.w = Math.max(...xs) - x0; o.h = Math.max(...ys) - y0;
}

export function scaleGeometry(o, sx, sy) {
  if (o.type === 'path') o.pts = o.pts.map(p => [p[0] * sx, p[1] * sy]);
  if (o.type === 'markup') o.rects = o.rects.map(r => ({ x: r.x * sx, y: r.y * sy, w: r.w * sx, h: r.h * sy }));
  o.w *= sx; o.h *= sy;
}

// Freehand points -> cubic Bezier segments through midpoints (smooth, cheap, same in SVG and PDF).
export function smoothSegments(pts) {
  if (pts.length < 2) return { start: pts[0] || [0, 0], segs: [] };
  if (pts.length === 2) return { start: pts[0], segs: [{ c1: pts[0], c2: pts[1], p: pts[1] }] };
  const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const segs = [];
  let p0 = pts[0];
  for (let i = 1; i < pts.length - 1; i++) {
    const ctrl = pts[i], end = mid(pts[i], pts[i + 1]);
    segs.push({
      c1: [p0[0] + 2 / 3 * (ctrl[0] - p0[0]), p0[1] + 2 / 3 * (ctrl[1] - p0[1])],
      c2: [end[0] + 2 / 3 * (ctrl[0] - end[0]), end[1] + 2 / 3 * (ctrl[1] - end[1])],
      p: end,
    });
    p0 = end;
  }
  const last = pts[pts.length - 1];
  segs.push({ c1: p0, c2: last, p: last });
  return { start: pts[0], segs };
}

export function arrowHead(p1, p2, width) {
  const ang = Math.atan2(p2[1] - p1[1], p2[0] - p1[0]);
  const len = Math.max(9, width * 4.5);
  const spread = 0.46;
  const a = [p2[0] - len * Math.cos(ang - spread), p2[1] - len * Math.sin(ang - spread)];
  const b = [p2[0] - len * Math.cos(ang + spread), p2[1] - len * Math.sin(ang + spread)];
  return [p2, a, b];
}

const n2 = v => Math.round(v * 100) / 100;

function pathData(o) {
  if (o.kind === 'draw') {
    const { start, segs } = smoothSegments(o.pts);
    if (!start) return '';
    let d = `M${n2(start[0])} ${n2(start[1])}`;
    if (!segs.length) d += ` L${n2(start[0] + 0.01)} ${n2(start[1])}`;
    for (const s of segs) d += ` C${n2(s.c1[0])} ${n2(s.c1[1])} ${n2(s.c2[0])} ${n2(s.c2[1])} ${n2(s.p[0])} ${n2(s.p[1])}`;
    return d;
  }
  const [a, b] = o.pts;
  return `M${n2(a[0])} ${n2(a[1])} L${n2(b[0])} ${n2(b[1])}`;
}

// ---- DOM ----------------------------------------------------------------------

function svgEl(name, attrs = {}) {
  const e = document.createElementNS(SVG, name);
  for (const k of Object.keys(attrs)) e.setAttribute(k, attrs[k]);
  return e;
}

export function createObjectEl(obj) {
  const el = document.createElement('div');
  el.className = `obj t-${obj.type}`;
  el.dataset.id = obj.id;
  el.tabIndex = 0;
  el.setAttribute('role', 'group');
  if (obj.type === 'text') {
    const box = document.createElement('div');
    box.className = 'txt';
    el.appendChild(box);
  }
  updateObjectEl(el, obj);
  return el;
}

export function updateObjectEl(el, obj, { editing = false } = {}) {
  el.dataset.id = obj.id;
  const s = el.style;
  s.left = obj.x + 'px';
  s.top = obj.y + 'px';
  s.transform = obj.rot ? `rotate(${obj.rot}deg)` : '';
  el.classList.toggle('editing', editing);
  el.setAttribute('aria-label', obj.type === 'text' && obj.text ? obj.text.slice(0, 60) : t('obj.' + obj.type));

  switch (obj.type) {
    case 'text': {
      const box = el.firstChild;
      applyTextStyle(box, obj);
      box.style.opacity = '1';
      s.opacity = String(obj.opacity ?? 1);
      s.width = obj.autoWidth ? 'max-content' : obj.w + 'px';
      s.minHeight = '';
      if (!editing) {
        if (box.textContent !== obj.text) box.textContent = obj.text;
        box.removeAttribute('contenteditable');
      }
      el.classList.toggle('is-empty', !obj.text);
      el.classList.toggle('has-link', !!obj.link);
      if (obj.link) el.title = obj.link; else el.removeAttribute('title');
      box.dataset.ph = obj.text ? '' : (el.dataset.ph || '');
      break;
    }
    case 'image': {
      s.width = obj.w + 'px'; s.height = obj.h + 'px'; s.opacity = String(obj.opacity ?? 1);
      let img = el.firstChild;
      if (!img) { img = document.createElement('img'); img.alt = ''; img.draggable = false; el.appendChild(img); }
      const url = obj.url;
      if (url && img.getAttribute('src') !== url) img.src = url;
      break;
    }
    case 'link':
      s.width = obj.w + 'px'; s.height = obj.h + 'px';
      el.title = obj.url;
      break;
    case 'signature': case 'path': case 'shape': case 'markup': case 'mark': case 'qr': {
      s.width = Math.max(obj.w, 0) + 'px'; s.height = Math.max(obj.h, 0) + 'px';
      s.opacity = String(obj.opacity ?? 1);
      s.minWidth = obj.type === 'path' ? '10px' : ''; s.minHeight = obj.type === 'path' ? '10px' : '';
      let svg = el.firstChild;
      if (!svg) { svg = svgEl('svg'); el.appendChild(svg); }
      svg.setAttribute('width', Math.max(obj.w, 1)); svg.setAttribute('height', Math.max(obj.h, 1));
      svg.replaceChildren();
      drawSvg(svg, obj);
      if (obj.type === 'shape') updateShapeText(el, obj, editing);
      break;
    }
    default: break;
  }
}

// ---- Text inside a shape ---------------------------------------------------------

// The box the text lives in: the shape's inner area (an ellipse's inscribed rectangle).
export function shapeInner(o) {
  if (o.kind === 'ellipse') {
    const ix = o.w * 0.146 + o.width * 0.6, iy = o.h * 0.146 + o.width * 0.6;
    return { x: ix, y: iy, w: Math.max(8, o.w - ix * 2), h: Math.max(8, o.h - iy * 2) };
  }
  if (o.kind === 'triangle') {
    const pad = (o.width || 0) * 0.6 + 2;
    return { x: o.w * 0.27 + pad, y: o.h * 0.4 + pad, w: Math.max(8, o.w * 0.46 - pad * 2), h: Math.max(8, o.h * 0.52 - pad * 2) };
  }
  const pad = (o.width || 0) + 4;
  return { x: pad, y: pad, w: Math.max(8, o.w - pad * 2), h: Math.max(8, o.h - pad * 2) };
}

// A text-box description of the shape's text, so layout and export reuse the text engine.
export function shapeTextObj(o) {
  const inner = shapeInner(o);
  return {
    text: o.text || '', family: o.family, size: o.size, bold: o.bold, italic: o.italic, underline: o.underline,
    color: o.color, align: o.align, dir: o.dir, lineHeight: o.lineHeight, opacity: 1, autoWidth: false, w: inner.w,
  };
}

function updateShapeText(el, o, editing) {
  let wrap = el.querySelector(':scope > .shape-text');
  if (!o.text && !editing) { if (wrap) wrap.remove(); return; }
  const inner = shapeInner(o);
  if (!wrap) {
    wrap = document.createElement('div');
    wrap.className = 'shape-text';
    const box = document.createElement('div');
    box.className = 'txt';
    wrap.appendChild(box);
    el.appendChild(wrap);
  }
  wrap.style.cssText = `left:${inner.x}px;top:${inner.y}px;width:${inner.w}px;height:${inner.h}px;`;
  const box = wrap.firstChild;
  applyTextStyle(box, shapeTextObj(o));
  box.style.opacity = '1';
  if (!editing && box.textContent !== o.text) box.textContent = o.text;
}

function drawSvg(svg, o) {
  if (o.type === 'qr') {
    svg.setAttribute('viewBox', `0 0 ${o.n} ${o.n}`);
    svg.setAttribute('preserveAspectRatio', 'none');
    svg.appendChild(svgEl('rect', { x: 0, y: 0, width: o.n, height: o.n, fill: '#FFFFFF' }));
    svg.appendChild(svgEl('path', { d: qrRuns(o).map(([x, y, l]) => `M${x} ${y}h${l}v1h-${l}z`).join(''), fill: o.color, 'shape-rendering': 'crispEdges' }));
    return;
  }
  if (o.type === 'signature') {
    const d = signatureCommands(o).map(([op, ...args]) => op + args.map(n2).join(' ')).join(' ');
    svg.appendChild(svgEl('path', {
      d, fill: o.filled ? o.stroke : 'none', stroke: o.width > 0 ? o.stroke : 'none',
      'stroke-width': o.width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round',
    }));
  } else if (o.type === 'path') {
    const d = pathData(o);
    svg.appendChild(svgEl('path', { d, fill: 'none', stroke: o.stroke, 'stroke-width': o.width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }));
    if (o.kind === 'arrow' && o.pts.length === 2) {
      const h = arrowHead(o.pts[0], o.pts[1], o.width);
      svg.appendChild(svgEl('polygon', { points: h.map(p => `${n2(p[0])},${n2(p[1])}`).join(' '), fill: o.stroke, stroke: o.stroke, 'stroke-width': 1, 'stroke-linejoin': 'round' }));
    }
  } else if (o.type === 'shape') {
    const sw = o.width, hw = sw / 2;
    const common = { fill: o.fill || 'none', stroke: o.stroke || 'none', 'stroke-width': o.stroke ? sw : 0 };
    if (o.kind === 'ellipse') svg.appendChild(svgEl('ellipse', { cx: o.w / 2, cy: o.h / 2, rx: Math.max(0.5, o.w / 2 - hw), ry: Math.max(0.5, o.h / 2 - hw), ...common }));
    else if (o.kind === 'triangle') svg.appendChild(svgEl('polygon', { points: trianglePts(o).map(p => `${n2(p[0])},${n2(p[1])}`).join(' '), 'stroke-linejoin': 'miter', ...common }));
    else svg.appendChild(svgEl('rect', { x: hw, y: hw, width: Math.max(0.5, o.w - sw), height: Math.max(0.5, o.h - sw), ...common }));
  } else if (o.type === 'markup') {
    for (const r of o.rects) {
      if (o.mode === 'highlight') {
        const e = svgEl('rect', { x: r.x, y: r.y, width: r.w, height: r.h, fill: o.color });
        e.style.mixBlendMode = 'multiply';
        e.setAttribute('opacity', '0.55');
        svg.appendChild(e);
      } else {
        const th = Math.max(1, r.h * 0.07);
        const y = o.mode === 'underline' ? r.y + r.h - th * 1.4 : r.y + r.h * 0.55;
        svg.appendChild(svgEl('rect', { x: r.x, y, width: r.w, height: th, fill: o.color }));
      }
    }
  } else if (o.type === 'mark') {
    const sw = markWidth(o);
    for (const p of MARK_PRIMS[o.kind] || []) {
      if (p.t === 'poly') {
        svg.appendChild(svgEl('polyline', { points: p.pts.map(q => `${n2(q[0] * o.w)},${n2(q[1] * o.h)}`).join(' '), fill: 'none', stroke: o.color, 'stroke-width': sw, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }));
      } else {
        svg.appendChild(svgEl('ellipse', { cx: o.w / 2, cy: o.h / 2, rx: Math.max(0.5, o.w / 2 - (p.fill ? 0 : sw / 2)), ry: Math.max(0.5, o.h / 2 - (p.fill ? 0 : sw / 2)), fill: p.fill ? o.color : 'none', stroke: p.fill ? 'none' : o.color, 'stroke-width': sw }));
      }
    }
  }
}

// Keep the stored size of a text object in step with what the browser laid out.
export function syncTextSize(obj) {
  const r = layoutTextSync(obj);
  obj.h = Math.max(r.h, obj.size * obj.lineHeight);
  if (obj.autoWidth) obj.w = Math.max(r.w, 2);
  return r;
}

