// The page view: renders pages, hosts the objects, and runs every tool.
// Coordinates: pointer positions are converted into each page's base space
// (points, origin top left of the page as displayed at its natural rotation).

import { formatStamp, stampDir, todayISO } from './datefmt.js';
import * as pdfjs from '../vendor/pdf.min.mjs';
import { state, on, commit, uid, objectsOf, findObject, undo, redo, canUndo, canRedo, addAsset } from './store.js';
import { removeBackground } from './bgremove.js';
import { t } from './i18n.js';
import {
  makeText, makePath, makeShape, makeMarkup, makeLink, makeMark, makeImage, DEFAULTS, isSymbolKind, BASIC_COLORS,
  createObjectEl, updateObjectEl, scaleGeometry, fitPathBounds, corners, aabb, rotPoint, syncTextSize, shapeInner, shapeTextObj,
} from './objects.js';
import { layoutTextSync, effectiveDir, physicalAlign } from './textlayout.js';
import { reviewText } from './review.js';
import { detectDir, ensureStyleReady, normalizeExtracted } from './fonts.js';
import { fontResources, matchSourceFont, recoverGlyphs, restoreMarkedText } from './sourcefonts.js';
import { buildBlocks } from './textblocks.js';
import { cropRect, cropDisplay, toBase } from './crop.js';
import { EditHistory, historyDirection, sameContent } from './edit-history.js';
import { analyzePage } from './pdfops.js';

const SVGNS = 'http://www.w3.org/2000/svg';
const MIN_Z = 0.25, MAX_Z = 4;

export const viewer = {
  zoom: 1,
  tool: 'select',
  opts: {
    draw: { ...DEFAULTS.draw },
    shape: { kind: 'rect', ...DEFAULTS.shape },
    markup: { ...DEFAULTS.markup },
    mark: { color: '#17262E' },
    date: { iso: null, cal: 'gregory', fmt: 'dmy', lang: null, digits: 'latn' },
    link: { url: '' },
  },
  textStyle: { ...DEFAULTS.text },
  sel: null,             // primary item: { pageId, id } or { pageId, block }
  multi: [],             // every selected item when two or more are selected
  multiMode: false,      // taps add to the selection (for touch screens)
  pinching: false,       // two fingers are zooming
  selAll: null,          // progress of repeated Ctrl+A
  pnAll: false,          // a page number was double-clicked: dragging it moves every page number together
  editing: null,
  pageViews: new Map(),
  currentPage: 0,
  hooks: {},             // onSelect, onTool, onZoom, onPage, onEditing, onStatus
};

let workspace, pagesEl, observer;
const dpr = () => Math.min(window.devicePixelRatio || 1, 2.5);

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

export function initViewer(ws, pagesContainer) {
  workspace = ws;
  pagesEl = pagesContainer;
  observer = new IntersectionObserver(entries => {
    for (const en of entries) {
      const pv = viewer.pageViews.get(en.target.dataset.id);
      if (!pv) continue;
      pv.visible = en.isIntersecting;
      if (en.isIntersecting) renderPage(pv); else releasePage(pv);
    }
  }, { root: workspace, rootMargin: '120% 0px 120% 0px' });

  let scrollTimer = 0;
  workspace.addEventListener('scroll', () => {
    cancelAnimationFrame(scrollTimer);
    scrollTimer = requestAnimationFrame(updateCurrentPage);
  }, { passive: true });

  workspace.addEventListener('wheel', e => {
    stopMomentum();
    if (!e.ctrlKey) return;
    e.preventDefault();
    // A wheel notch is about 15%, a trackpad pinch is proportional; either one glides to its target.
    const lineScale = e.deltaMode === 1 ? 16 : 1;
    const d = Math.max(-80, Math.min(80, e.deltaY * lineScale));
    const base = zoomAnim.raf ? zoomAnim.target : viewer.zoom;
    setZoom(base * Math.exp(-d * 0.0026), { clientX: e.clientX, clientY: e.clientY }, { smooth: true });
  }, { passive: false });

  // Mobile keyboards shrink the visual viewport without resizing the
  // layout. Scroll the document just enough to keep the caret above them.
  let caretFrame;
  function revealCaret() {
    if (!viewer.editing || !window.visualViewport || !matchMedia('(pointer: coarse)').matches) return;
    cancelAnimationFrame(caretFrame);
    caretFrame = requestAnimationFrame(() => {
      const sel = window.getSelection();
      if (!sel.rangeCount || !sel.isCollapsed || !viewer.editing?.txt.contains(sel.anchorNode)) return;
      const caret = sel.getRangeAt(0).getBoundingClientRect();
      if (!caret.height) return;
      const box = ws.getBoundingClientRect(), vp = window.visualViewport;
      const bottom = Math.min(box.bottom, vp.offsetTop + vp.height) - 16;
      const top = Math.max(box.top, vp.offsetTop) + 16;
      if (caret.bottom > bottom) ws.scrollTop += caret.bottom - bottom;
      else if (caret.top < top) ws.scrollTop += caret.top - top;
    });
  }
  window.visualViewport?.addEventListener('resize', revealCaret);
  document.addEventListener('selectionchange', revealCaret);
  initPinch(ws);
  initPan(ws);
  window.addEventListener('keydown', onKeyDown);
  document.addEventListener('pointerdown', e => {
    flushNudge();
    formatGesture = null;
    // Clicking outside the page (toolbars aside) finishes text editing.
    if (viewer.editing && !viewer.editing.el.contains(e.target) && !e.target.closest('.contextbar, .menu.pop, #undoBtn, #redoBtn')) endEdit();
  }, true);

  on('change', scope => {
    if (scope.structure || scope.all) syncPages();
    else if (scope.pageIds) scope.pageIds.forEach(id => { const pv = viewer.pageViews.get(id); if (pv) renderObjects(pv); });
    refreshSelection();
  });
}

// Two fingers on the workspace zoom the document (the browser's own pinch would zoom the whole app).
function initPinch(ws) {
  let start = null;
  const dist = t => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
  ws.addEventListener('touchstart', e => {
    if (e.touches.length === 2) {
      viewer.pinching = true;
      start = { d: dist(e.touches), z: viewer.zoom };
    }
  }, { passive: true });
  ws.addEventListener('touchmove', e => {
    if (e.touches.length !== 2 || !start) return;
    e.preventDefault();
    const cx = (e.touches[0].clientX + e.touches[1].clientX) / 2, cy = (e.touches[0].clientY + e.touches[1].clientY) / 2;
    setZoom(start.z * dist(e.touches) / start.d, { clientX: cx, clientY: cy });
  }, { passive: false });
  const end = e => { if (e.touches.length < 2) { start = null; setTimeout(() => { viewer.pinching = false; }, 120); } };
  ws.addEventListener('touchend', end, { passive: true });
  ws.addEventListener('touchcancel', end, { passive: true });
}

function hook(name, ...a) { const fn = viewer.hooks[name]; if (fn) fn(...a); }
const dim = p => { const c = cropDisplay(p); return { w: c.w, h: c.h }; }; // the visible part of the page, as displayed

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

export function syncPages() {
  const wanted = state.pages.map(p => p.id);
  for (const [id, pv] of viewer.pageViews) {
    if (!wanted.includes(id)) {
      observer.unobserve(pv.slot);
      if (pv.renderTask) { try { pv.renderTask.cancel(); } catch { /* done */ } }
      pv.slot.remove();
      viewer.pageViews.delete(id);
    }
  }
  const frag = document.createDocumentFragment();
  const arrive = viewer.pageViews.size > 0; // pages added to an open document rise into place
  state.pages.forEach((p, i) => {
    let pv = viewer.pageViews.get(p.id);
    if (!pv) {
      pv = createPageView(p); viewer.pageViews.set(p.id, pv); observer.observe(pv.slot);
      if (arrive) { pv.slot.classList.add('page-new'); pv.slot.addEventListener('animationend', () => pv.slot.classList.remove('page-new'), { once: true }); }
    }
    pv.index = i;
    pv.page = p;
    layoutPage(pv);
    renderObjects(pv);
    frag.appendChild(pv.slot);
  });
  pagesEl.replaceChildren(frag);
  if (viewer.sel && !viewer.pageViews.has(viewer.sel.pageId)) select(null);
  updateCurrentPage();
}

function createPageView(p) {
  const slot = document.createElement('div');
  slot.className = 'page-slot';
  slot.dataset.id = p.id;
  const frame = document.createElement('div');
  frame.className = 'page-frame';
  const rotEl = document.createElement('div');
  rotEl.className = 'page-rot';
  const canvas = document.createElement('canvas');
  canvas.className = 'page-canvas';
  const overlay = document.createElement('div');
  overlay.className = 'page-overlay';
  const coverLayer = document.createElement('div');
  const objLayer = document.createElement('div');
  const hoverLayer = document.createElement('div');
  const uiLayer = document.createElement('div');
  const findLayer = document.createElement('div');
  for (const l of [coverLayer, objLayer, hoverLayer, findLayer, uiLayer]) { l.style.cssText = 'position:absolute;inset:0;pointer-events:none;'; }
  objLayer.style.pointerEvents = 'none';
  overlay.append(coverLayer, objLayer, hoverLayer, findLayer, uiLayer);
  rotEl.append(canvas, overlay);
  frame.append(rotEl);
  slot.append(frame);
  const pv = { id: p.id, page: p, slot, frame, rotEl, canvas, overlay, coverLayer, objLayer, hoverLayer, findLayer, uiLayer, rendered: false, renderKey: '', blocks: null, an: null, loadingText: null, objEls: new Map(), index: 0 };
  overlay.addEventListener('pointerdown', e => onPointerDown(e, pv));
  overlay.addEventListener('pointermove', e => onHover(e, pv));
  overlay.addEventListener('pointerleave', () => clearHover(pv));
  overlay.addEventListener('dblclick', e => onDblClick(e, pv));
  // Tabbing onto an object selects it, so the keyboard reaches everything the pointer does.
  objLayer.addEventListener('focusin', e => {
    const el = e.target.closest && e.target.closest('.obj');
    if (!el || viewer.tool !== 'select') return;
    if (viewer.sel && viewer.sel.id === el.dataset.id) return;
    select({ pageId: pv.id, id: el.dataset.id });
  });
  return pv;
}

export function layoutPage(pv) {
  const p = pv.page;
  const d = dim(p);
  const z = viewer.zoom;
  pv.frame.style.width = d.w * z + 'px';
  pv.frame.style.height = d.h * z + 'px';
  const r = p.rot || 0;
  let tr;
  if (r === 0) tr = `scale(${z})`;
  else if (r === 90) tr = `translate(${p.h * z}px, 0) rotate(90deg) scale(${z})`;
  else if (r === 180) tr = `translate(${p.w * z}px, ${p.h * z}px) rotate(180deg) scale(${z})`;
  else tr = `translate(0, ${p.w * z}px) rotate(270deg) scale(${z})`;
  // A cropped page slides the hidden margin out of the frame and clips what is left over.
  const cd = cropDisplay(p);
  if (p.crop) tr = `translate(${-cd.ox * z}px, ${-cd.oy * z}px) ${tr}`;
  pv.frame.classList.toggle('cropped', !!p.crop);
  pv.rotEl.style.width = p.w + 'px';
  pv.rotEl.style.height = p.h + 'px';
  pv.rotEl.style.transform = tr;
  pv.overlay.style.setProperty('--z', z);
  pv.canvas.style.width = p.w + 'px';
  pv.canvas.style.height = p.h + 'px';
  pv.overlay.className = `page-overlay tool-${overlayTool()}`;
}

// Dropping a symbol is a tap, so the page can still be scrolled with a finger.
function overlayTool() { return viewer.tool === 'shape' && isSymbolKind(viewer.opts.shape.kind) ? 'mark' : viewer.tool; }

async function getPdfPage(pv) {
  const p = pv.page;
  if (!p.docId) return null;
  const doc = state.docs.get(p.docId);
  return doc ? doc.pdf.getPage(p.src + 1) : null;
}

async function renderPage(pv) {
  const p = pv.page;
  const z = viewer.zoom;
  let scale = z * dpr();
  const maxPx = 16e6;
  if (p.w * p.h * scale * scale > maxPx) scale = Math.sqrt(maxPx / (p.w * p.h));
  const key = `${p.docId}:${p.src}:${scale.toFixed(3)}`;
  if (pv.rendered && pv.renderKey === key) return;
  pv.renderKey = key;
  if (pv.renderTask) { try { pv.renderTask.cancel(); } catch { /* ignore */ } pv.renderTask = null; }
  const pg = await getPdfPage(pv);
  if (!pg) { pv.rendered = true; pv.canvas.classList.add('ready'); return; }
  if (pv.renderKey !== key) return;
  const vp = pg.getViewport({ scale });
  // Draw to an offscreen canvas first so zooming never flashes an empty page.
  const buf = document.createElement('canvas');
  buf.width = Math.ceil(vp.width); buf.height = Math.ceil(vp.height);
  const task = pg.render({ canvasContext: buf.getContext('2d'), viewport: vp });
  pv.renderTask = task;
  try { await task.promise; } catch (e) { if (e && e.name === 'RenderingCancelledException') return; console.error(e); return; }
  if (pv.renderKey !== key) return;
  pv.canvas.width = buf.width; pv.canvas.height = buf.height;
  pv.canvas.getContext('2d', { willReadFrequently: true }).drawImage(buf, 0, 0);
  pv.canvasScale = scale;
  pv.canvas.classList.add('ready');
  pv.rendered = true;
  pv.renderTask = null;
  hook('onPageRendered', pv);
  if (objectsOf(pv.id).some(o => o.replaces && o.replaces.uniform === false)) renderObjects(pv);
  loadPageText(pv);
}

function releasePage(pv) {
  if (!pv.rendered) return;
  if (pv.renderTask) { try { pv.renderTask.cancel(); } catch { /* ignore */ } pv.renderTask = null; }
  pv.canvas.width = 1; pv.canvas.height = 1;
  pv.rendered = false;
  pv.renderKey = '';
}

// Text blocks and operator info are loaded once per page.
// Chrome's PDF writer draws a right-to-left line left to right, one run of glyphs at a time, with joined
// letter forms. The reader then (a) joins neighbouring runs into one item in drawing order and (b) turns
// a joined ligature glyph into its letters backwards, so a word such as "حبر" comes back as "حرب".
// The page's operators list the glyphs that went into each item, so the item is rebuilt in reading
// order. Only documents made by that writer are touched, and only items whose letters are exactly
// those of their runs (the fix reorders, it never adds or drops a letter).
function repairRuns(pv, pg, tc, an) {
  const runs = an.shows.filter(s => s.vis);
  if (!runs.length || !pv.page.fromSkia) return;
  const vt = pg.getViewport({ scale: 1 }).transform;
  // Reading order of text drawn left to right: letters run backwards, but a number keeps its digit order.
  const NUM = /([\u0660-\u0669\u06F0-\u06F9]+(?:[\u066B\u066C.,][\u0660-\u0669\u06F0-\u06F9]+)*)/;
  const reading = drawn => normalizeExtracted(drawn.split(NUM).filter(Boolean).reverse()
    .map(part => (NUM.test(part) && part.replace(NUM, '') === '' ? part : [...part].reverse().join(''))).join(''));
  const sortKey = str => [...str.replace(/\s/g, '')].sort().join('');
  for (const it of tc.items) {
    if (!it.str || it.str.length < 2 || !/[\u0600-\u06FF\uFB50-\uFEFF]/.test(it.str)) continue;
    const ox = vt[0] * it.transform[4] + vt[2] * it.transform[5] + vt[4], oy = vt[1] * it.transform[4] + vt[3] * it.transform[5] + vt[5];
    const w = Math.abs(it.width * Math.hypot(vt[0], vt[1]));
    const x0 = Math.min(ox, ox + (vt[0] * it.transform[0] >= 0 ? w : -w)), x1 = Math.max(ox, ox + (vt[0] * it.transform[0] >= 0 ? w : -w));
    const inside = runs.filter(s => Math.abs(s.origin.y - oy) < 2 && s.bbox.x0 >= x0 - 1.5 && s.bbox.x1 <= x1 + 1.5);
    if (!inside.length) continue;
    inside.sort((a, b) => a.index - b.index);
    // the runs are drawn left to right, so a run that sits further left was drawn earlier
    if (!inside.every((s, i) => i === 0 || s.bbox.x0 >= inside[i - 1].bbox.x0 - 0.5)) continue;
    const fixed = reading(inside.map(s => s.vis.join('')).join(''));
    const now = normalizeExtracted(it.str);
    if (fixed === now || sortKey(fixed) !== sortKey(now)) continue;
    it.str = fixed;
  }
}

export function loadPageText(pv) {
  if (pv.loadingText) return pv.loadingText;
  pv.loadingText = (async () => {
    const pg = await getPdfPage(pv);
    if (!pg) { pv.blocks = []; return; }
    try {
      const [tc, an] = await Promise.all([pg.getTextContent(), analyzePage(pg, pdfjs)]);
      repairRuns(pv, pg, tc, an);
      const vt = pg.getViewport({ scale: 1 }).transform;
      const fonts = {};
      for (const k of Object.keys(tc.styles)) {
        let fo = null;
        try { fo = pg.commonObjs.has(k) ? pg.commonObjs.get(k) : null; } catch { fo = null; }
        fonts[k] = fo ? { name: fo.name, bold: fo.bold || fo.black, italic: fo.italic, serif: fo.isSerifFont, mono: fo.isMonospace } : null;
      }
      const doc = state.docs.get(pv.page.docId);
      const sourcePage = doc?.source?.getPages()[pv.page.src];
      const resources = fontResources(sourcePage);
      await recoverGlyphs(tc, an, fonts, resources, pv.page.fromSkia);
      an.glyphRuns.clear();
      restoreMarkedText(sourcePage, tc, an);
      pv.an = an;
      const blocks = buildBlocks(tc, vt, fn => fonts[fn]);
      // Fill color per block from the first text operator inside it.
      for (const b of blocks) {
        const r = b.regions[0];
        const hit = an.shows.find(s => s.color && (s.bbox.x0 + s.bbox.x1) / 2 >= r.x - 1 && (s.bbox.x0 + s.bbox.x1) / 2 <= r.x + r.w + 1 && (s.bbox.y0 + s.bbox.y1) / 2 >= r.y - 1 && (s.bbox.y0 + s.bbox.y1) / 2 <= r.y + r.h + 1);
        b.color = hit ? hit.color : null;
        // Letters the file draws but cannot name: more glyphs on the line than characters we got back.
        // Editing such a block would silently drop them, so it is treated like unreadable text.
        if (!b.corrupt && !b.verified) {
          let glyphs = 0;
          for (const s of an.shows) {
            if (!s.letters) continue;
            const cx = (s.bbox.x0 + s.bbox.x1) / 2, cy = (s.bbox.y0 + s.bbox.y1) / 2;
            if (b.regions.some(g => cx >= g.x - 1 && cx <= g.x + g.w + 1 && cy >= g.y - 1 && cy <= g.y + g.h + 1)) glyphs += s.letters;
          }
          const chars = [...b.text.replace(/\s/g, '')].length;
          if (glyphs - chars >= 2 && glyphs - chars >= 0.08 * glyphs) b.corrupt = true;
        }
        if (!b.corrupt) await matchSourceFont(b, resources);
      }
      pv.blocks = blocks;
    } catch (e) { console.error('text extraction failed', e); pv.blocks = []; }
  })();
  return pv.loadingText;
}

// On a gradient or photo a flat patch would show, so the preview fills the hole by
// blending the rows just above and just below the text, which is exact for linear gradients.
function inpaintPatch(pv, r) {
  const sc = pv.canvasScale || 1;
  const c = pv.canvas;
  if (!pv.rendered || c.width < 4) return null;
  const x = Math.max(0, Math.floor(r.x * sc)), w = Math.max(1, Math.min(c.width - x, Math.ceil(r.w * sc)));
  const yTop = Math.floor(r.y * sc), yBot = Math.ceil((r.y + r.h) * sc);
  const above = Math.max(0, yTop - 2), below = Math.min(c.height - 1, yBot + 1);
  const h = Math.max(1, yBot - yTop);
  let a, b;
  try {
    const g = c.getContext('2d', { willReadFrequently: true });
    a = g.getImageData(x, above, w, 1).data;
    b = g.getImageData(x, below, w, 1).data;
  } catch { return null; }
  const out = document.createElement('canvas');
  out.width = w; out.height = h;
  const og = out.getContext('2d');
  const img = og.createImageData(w, h);
  for (let j = 0; j < h; j++) {
    const k = h === 1 ? 0.5 : j / (h - 1);
    for (let i = 0; i < w * 4; i++) img.data[j * w * 4 + i] = a[i] + (b[i] - a[i]) * k;
  }
  og.putImageData(img, 0, 0);
  return out;
}

// ---------------------------------------------------------------------------
// Objects on a page
// ---------------------------------------------------------------------------

export function renderObjects(pv) {
  const objs = objectsOf(pv.id);
  const seen = new Set();
  // native-text covers (preview of edited original text)
  pv.coverLayer.replaceChildren();
  for (const o of objs) {
    if (o.type === 'text' && o.replaces) {
      for (const r of o.replaces.regions) {
        const patch = o.replaces.uniform === false ? inpaintPatch(pv, r) : null;
        const d = patch || document.createElement('div');
        d.className = 'native-cover';
        d.style.cssText = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;` + (patch ? '' : `background:${o.replaces.bg || '#fff'};`);
        pv.coverLayer.appendChild(d);
      }
    }
  }
  let cursor = pv.objLayer.firstChild;
  for (const o of objs) {
    seen.add(o.id);
    if (o.type === 'image') o.url = (state.assets.get(o.asset) || {}).url;
    let el = pv.objEls.get(o.id);
    if (!el) {
      el = createObjectEl(o);
      el.style.pointerEvents = 'auto';
      pv.objEls.set(o.id, el);
    } else {
      updateObjectEl(el, o, { editing: viewer.editing && viewer.editing.obj.id === o.id });
    }
    if (o.type === 'text') el.dataset.ph = t('emptyText');
    // Moving a focused contenteditable to a fragment loses the caret.
    if (el !== cursor) pv.objLayer.insertBefore(el, cursor);
    cursor = el.nextSibling;
  }
  for (const [id, el] of pv.objEls) if (!seen.has(id)) { el.remove(); pv.objEls.delete(id); }

}

function refreshObject(pv, obj) {
  const el = pv.objEls.get(obj.id);
  if (el) updateObjectEl(el, obj, { editing: viewer.editing && viewer.editing.obj === obj });
  if (obj.type === 'text' && obj.replaces) renderObjects(pv);
  updateSelBox();
}

// ---------------------------------------------------------------------------
// Coordinates
// ---------------------------------------------------------------------------

export function clientToBase(pv, cx, cy) {
  const r = pv.frame.getBoundingClientRect();
  const z = viewer.zoom;
  const p = pv.page;
  const cd = p.crop ? cropDisplay(p) : { ox: 0, oy: 0 };
  const [x, y] = toBase(p, (cx - r.left) / z + cd.ox, (cy - r.top) / z + cd.oy);
  return { x, y };
}

function pageFromPoint(cx, cy) {
  for (const pv of viewer.pageViews.values()) {
    const r = pv.frame.getBoundingClientRect();
    if (cx >= r.left && cx <= r.right && cy >= r.top && cy <= r.bottom) return pv;
  }
  return null;
}

// ---------------------------------------------------------------------------
// Zoom and scrolling
// ---------------------------------------------------------------------------

// The point of the document under the pointer, as a fraction of the page it is over. Zooming keeps
// that fraction under the pointer, so the page grows around the cursor instead of drifting away from it.
function anchorAt(cx, cy) {
  let best = null, bd = Infinity;
  for (const pv of viewer.pageViews.values()) {
    const r = pv.frame.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    const d = cy < r.top ? r.top - cy : cy > r.bottom ? cy - r.bottom : 0;
    if (d < bd) { bd = d; best = { pv, r }; if (d === 0) break; }
  }
  if (!best) return null;
  return { pv: best.pv, fx: (cx - best.r.left) / best.r.width, fy: (cy - best.r.top) / best.r.height, cx, cy };
}

const zoomAnim = { raf: 0, target: 1, anchor: null };

function applyZoom(z, anchor) {
  const ws = workspace;
  viewer.zoom = z;
  for (const pv of viewer.pageViews.values()) layoutPage(pv);
  if (anchor) {
    const r = anchor.pv.frame.getBoundingClientRect();
    ws.scrollLeft += r.left + anchor.fx * r.width - anchor.cx;
    ws.scrollTop += r.top + anchor.fy * r.height - anchor.cy;
  }
  clearTimeout(setZoom.t);
  setZoom.t = setTimeout(() => { for (const pv of viewer.pageViews.values()) if (pv.visible) renderPage(pv); }, 120);
  updateSelBox();
  hook('onZoom', z);
}

function stepZoom() {
  zoomAnim.raf = 0;
  const cur = viewer.zoom, tgt = zoomAnim.target;
  let next = Math.exp(Math.log(cur) + (Math.log(tgt) - Math.log(cur)) * 0.3);
  if (Math.abs(next - tgt) / tgt < 0.003) next = tgt;
  applyZoom(next, zoomAnim.anchor);
  if (next !== tgt) zoomAnim.raf = requestAnimationFrame(stepZoom);
}

// anchor: { clientX, clientY } of the point that stays put (the middle of the view when omitted).
// smooth: glide to the new zoom instead of jumping (buttons, keys, the wheel).
export function setZoom(z, anchor, { smooth = false } = {}) {
  z = Math.max(MIN_Z, Math.min(MAX_Z, z));
  const ws = workspace;
  const rect = ws.getBoundingClientRect();
  const a = anchorAt(anchor ? anchor.clientX : rect.left + ws.clientLeft + ws.clientWidth / 2, anchor ? anchor.clientY : rect.top + ws.clientHeight / 2);
  if (!smooth) {
    if (zoomAnim.raf) { cancelAnimationFrame(zoomAnim.raf); zoomAnim.raf = 0; }
    if (Math.abs(z - viewer.zoom) < 0.0005) return;
    applyZoom(z, a);
    return;
  }
  zoomAnim.target = z; zoomAnim.anchor = a;
  if (Math.abs(z - viewer.zoom) < 0.0005 && !zoomAnim.raf) return;
  if (!zoomAnim.raf) zoomAnim.raf = requestAnimationFrame(stepZoom);
}

export function zoomBy(f) { setZoom((zoomAnim.raf ? zoomAnim.target : viewer.zoom) * f, null, { smooth: true }); }

// ---- Moving around the page ---------------------------------------------------------------
// Hold Shift and drag anywhere (over text and objects too), drag with the middle button, or drag the
// grey desk around the pages. A quick flick keeps gliding for a moment. Shift is the only pan key,
// so it no longer also constrains drags or extends a selection (Ctrl does that).
let momentum = 0;
function stopMomentum() { if (momentum) { cancelAnimationFrame(momentum); momentum = 0; } }

function initPan(ws) {
  let shift = false;
  const sync = () => ws.classList.toggle('pan-ready', !viewer.editing && shift);
  window.addEventListener('keydown', e => { if (e.key === 'Shift' && !e.repeat) { shift = true; sync(); } });
  window.addEventListener('keyup', e => { if (e.key === 'Shift') { shift = false; sync(); } });
  window.addEventListener('blur', () => { shift = false; sync(); });
  viewer.hooks.onPanSync = sync;

  ws.addEventListener('pointerdown', e => {
    if (e.pointerType === 'touch' || !state.pages.length) return;
    const middle = e.button === 1;
    if (e.button !== 0 && !middle) return;
    stopMomentum();
    // the scrollbars are not the page: leave them to the browser
    const r = ws.getBoundingClientRect();
    const x = e.clientX - r.left - ws.clientLeft, y = e.clientY - r.top - ws.clientTop;
    if (x < 0 || y < 0 || x >= ws.clientWidth || y >= ws.clientHeight) return;
    if (viewer.editing && viewer.editing.el.contains(e.target)) return;
    let want = middle || viewer.tool === 'pan' || (e.shiftKey && !e.ctrlKey && !e.metaKey && !e.target.closest('.h, .rot-handle'));
    if (!want && !e.target.closest('.page-frame')) want = true; // the desk around the pages
    if (!want) return;
    e.preventDefault(); e.stopPropagation();
    startPan(e);
  }, true);
}

function startPan(e) {
  const ws = workspace;
  let lx = e.clientX, ly = e.clientY, lt = performance.now(), vx = 0, vy = 0;
  ws.classList.add('panning');
  dragging = true;
  for (const pv of viewer.pageViews.values()) clearHover(pv);
  const move = ev => {
    const dx = ev.clientX - lx, dy = ev.clientY - ly, now = performance.now(), dt = Math.max(1, now - lt);
    ws.scrollLeft -= dx; ws.scrollTop -= dy;
    vx = vx * 0.5 + (dx / dt) * 0.5; vy = vy * 0.5 + (dy / dt) * 0.5;
    lx = ev.clientX; ly = ev.clientY; lt = now;
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    ws.classList.remove('panning');
    dragging = false;
    if (performance.now() - lt > 70 || Math.hypot(vx, vy) < 0.2) return;
    let last = performance.now();
    const glide = now => {
      const dt = Math.min(48, now - last); last = now;
      ws.scrollLeft -= vx * dt; ws.scrollTop -= vy * dt;
      const k = Math.pow(0.0035, dt / 1000);
      vx *= k; vy *= k;
      momentum = Math.hypot(vx, vy) > 0.02 ? requestAnimationFrame(glide) : 0;
    };
    momentum = requestAnimationFrame(glide);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

export function fitWidth(opts) {
  if (!state.pages.length) return;
  const maxW = Math.max(...state.pages.map(p => dim(p).w));
  const avail = workspace.clientWidth - (window.innerWidth <= 860 ? 24 : 56);
  setZoom(Math.min(2, avail / maxW), null, opts);
}
export function fitPage(opts) {
  if (!state.pages.length) return;
  const p = state.pages[Math.max(0, viewer.currentPage)];
  const d = dim(p);
  const aw = workspace.clientWidth - 40, ah = workspace.clientHeight - 40;
  setZoom(Math.min(aw / d.w, ah / d.h, 2), null, opts);
}

export function scrollToPage(i, { smooth = false } = {}) {
  const p = state.pages[i];
  if (!p) return;
  const pv = viewer.pageViews.get(p.id);
  if (pv) workspace.scrollTo({ top: pv.slot.offsetTop - 12, behavior: smooth && !matchMedia('(prefers-reduced-motion: reduce)').matches ? 'smooth' : 'auto' });
}

function updateCurrentPage() {
  const rect = workspace.getBoundingClientRect();
  const mid = rect.top + rect.height * 0.4;
  let best = 0, bestD = Infinity;
  state.pages.forEach((p, i) => {
    const pv = viewer.pageViews.get(p.id);
    if (!pv) return;
    const r = pv.frame.getBoundingClientRect();
    const d = mid < r.top ? r.top - mid : mid > r.bottom ? mid - r.bottom : 0;
    if (d < bestD) { bestD = d; best = i; }
  });
  viewer.currentPage = best;
  hook('onPage', best);
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

export function setTool(name) {
  if (viewer.editing) endEdit();
  viewer.tool = name;
  for (const pv of viewer.pageViews.values()) pv.overlay.className = `page-overlay tool-${overlayTool()}`;
  if (name !== 'select') select(null);
  hook('onTool', name);
  hook('onStatus', t('hint.' + name) || '');
}

export function setToolOpts(tool, patch) {
  Object.assign(viewer.opts[tool], patch);
  if (tool === 'shape') for (const pv of viewer.pageViews.values()) pv.overlay.className = `page-overlay tool-${overlayTool()}`;
}

// ---------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------

// A selection is one item or several. An item is { pageId, id } for an object the user
// made, or { pageId, block } for a piece of the document's own text.
const isEditable = el => !!(el && el.closest && el.closest('input:not([type=range]):not([type=checkbox]):not([type=radio]):not([type=color]):not([type=button]), textarea, [contenteditable="true"], [contenteditable="plaintext-only"]'));

export function selectionItems() {
  const raw = viewer.multi.length >= 2 ? viewer.multi : (viewer.sel ? [viewer.sel] : []);
  const out = [];
  for (const it of raw) {
    if (it.id) { const f = findObject(it.id); if (f) out.push({ pageId: f.pageId, obj: f.obj }); }
    else if (it.block) {
      const pv = viewer.pageViews.get(it.pageId);
      if (pv && !isReplaced(pv, it.block)) out.push({ pageId: it.pageId, block: it.block });
    }
  }
  return out;
}
export const selectionCount = () => selectionItems().length;

// The single selected object (null when nothing, a block, or several things are selected).
export function getSelection() {
  if (viewer.multi.length >= 2) return null;
  if (!viewer.sel || !viewer.sel.id) return null;
  const f = findObject(viewer.sel.id);
  return f ? { obj: f.obj, pageId: f.pageId } : null;
}

function announce() {
  updateSelBox();
  hook('onSelect', getSelection(), viewer.sel && viewer.sel.block && viewer.multi.length < 2 ? viewer.sel : null);
}

export function select(sel) {
  if (viewer.editing && (!sel || sel.id !== viewer.editing.obj.id)) endEdit();
  const keepAll = viewer.pnAll && sel && sel.id && !!(objectsOf(sel.pageId).find(o => o.id === sel.id) || {}).pageNum;
  viewer.pnAll = keepAll;
  // choosing a page number tells how to move all of them (once per choice, not on every re-select)
  if (sel && sel.id && !keepAll && !(viewer.sel && viewer.sel.id === sel.id) && (objectsOf(sel.pageId).find(o => o.id === sel.id) || {}).pageNum) hook('onToast', t('pn.selectHint'));
  viewer.sel = sel;
  viewer.multi = [];
  viewer.selAll = null;
  announce();
  if (sel && sel.id && !viewer.editing) focusObject(sel);
  if (!sel) { const a = document.activeElement; if (a && a.classList && a.classList.contains('obj')) a.blur(); } // no stray focus ring on what was just deselected
}

// Select several items at once (raw items as stored in viewer.multi).
export function selectMany(items) {
  if (viewer.editing) endEdit();
  if (!items.length) { select(null); return; }
  if (items.length === 1) { select(items[0]); return; }
  viewer.multi = items.slice();
  viewer.sel = items[items.length - 1];
  announce();
  if (document.activeElement && document.activeElement !== document.body && !isEditable(document.activeElement) && document.activeElement.closest && document.activeElement.closest('.rail, .thumbs')) document.activeElement.blur();
}

const rawOf = it => (it.obj ? { pageId: it.pageId, id: it.obj.id } : { pageId: it.pageId, block: it.block });
const sameRaw = (a, b) => a.pageId === b.pageId && (a.id ? a.id === b.id : a.block === b.block);

export function toggleInSelection(raw) {
  const cur = selectionItems().map(rawOf);
  const i = cur.findIndex(c => sameRaw(c, raw));
  if (i >= 0) cur.splice(i, 1); else cur.push(raw);
  selectMany(cur);
}

// Keep the keyboard on the selected object so Delete, arrows and Enter reach it.
function focusObject(sel) {
  const pv = viewer.pageViews.get(sel.pageId);
  const el = pv && pv.objEls.get(sel.id);
  const a = document.activeElement;
  if (!el || (a && isEditable(a)) || (a && a.closest && a.closest('select, dialog'))) return;
  try { el.focus({ preventScroll: true }); } catch { /* not focusable yet */ }
}

export function refreshSelection() {
  if (viewer.multi.length >= 2) {
    const alive = selectionItems().map(rawOf);
    viewer.multi = alive.length >= 2 ? alive : [];
    if (alive.length < 2) viewer.sel = alive[0] || null;
    else if (!alive.some(a => viewer.sel && sameRaw(a, viewer.sel))) viewer.sel = alive[alive.length - 1];
  } else if (viewer.sel && viewer.sel.id && !findObject(viewer.sel.id)) { viewer.sel = null; }
  announce();
}

function clearSelBoxes() { for (const pv of viewer.pageViews.values()) pv.uiLayer.replaceChildren(); }

// The box around several selected items that sit on one page; its corners resize them all together.
function groupBox() {
  if (viewer.multi.length < 2) return null;
  const items = selectionItems();
  if (items.length < 2 || items.some(i => i.pageId !== items[0].pageId)) return null;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const it of items) {
    const bb = it.obj ? aabb(it.obj) : { x: it.block.x, y: it.block.y, w: it.block.w, h: it.block.h };
    x0 = Math.min(x0, bb.x); y0 = Math.min(y0, bb.y); x1 = Math.max(x1, bb.x + bb.w); y1 = Math.max(y1, bb.y + bb.h);
  }
  return { pageId: items[0].pageId, x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

// Dragging a corner of the group box scales every selected item about the opposite corner:
// positions, sizes, text size and line widths all grow by the same factor, so the layout holds its shape.
async function startGroupScale(e, pv, handle) {
  e.preventDefault(); e.stopPropagation();
  let released = false;
  const mark = () => { released = true; };
  window.addEventListener('pointerup', mark, { once: true });
  if (selectionItems().some(i => i.block) && !(await materializeSelection()).length) { window.removeEventListener('pointerup', mark); return; }
  window.removeEventListener('pointerup', mark);
  if (released) return;
  const items = selectionItems().filter(i => i.obj && i.pageId === pv.id);
  const gb = groupBox();
  if (items.length < 2 || !gb) return;
  const h = handle.dataset.h;
  const hx = h.includes('e') ? 1 : -1, hy = h.includes('s') ? 1 : -1;
  const anchor = { x: hx === 1 ? gb.x : gb.x + gb.w, y: hy === 1 ? gb.y : gb.y + gb.h };
  const startPt = clientToBase(pv, e.clientX, e.clientY);
  const snaps = items.map(({ obj: o }) => ({
    o, w: o.w, h: o.h, size: o.size, width: o.width, auto: o.autoWidth,
    pts: o.pts && o.pts.map(p => p.slice()), rects: o.rects && o.rects.map(r => ({ ...r })),
    c: { x: o.x + o.w / 2, y: o.y + o.h / 2 },
  }));
  let changed = false;
  drag(e, ev => {
    const pt = clientToBase(pv, ev.clientX, ev.clientY);
    let k = Math.max((gb.w + hx * (pt.x - startPt.x)) / gb.w, (gb.h + hy * (pt.y - startPt.y)) / gb.h);
    k = Math.max(0.08, k);
    for (const g of snaps) {
      const o = g.o;
      o.w = g.w * k; o.h = g.h * k;
      if (g.pts) o.pts = g.pts.map(p => [p[0] * k, p[1] * k]);
      if (g.rects) o.rects = g.rects.map(r => ({ x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }));
      if ((o.type === 'path' || o.type === 'shape' || o.type === 'signature') && g.width != null) o.width = Math.max((o.type === 'shape' || o.type === 'signature') && g.width === 0 ? 0 : 0.5, Math.round(g.width * k * 10) / 10);
      if (o.type === 'text' || (o.type === 'shape' && o.text)) o.size = Math.max(4, Math.round(g.size * k * 10) / 10);
      if (o.type === 'text') { if (!g.auto) o.w = g.w * k; syncTextSize(o); }
      o.x = anchor.x + (g.c.x - anchor.x) * k - o.w / 2;
      o.y = anchor.y + (g.c.y - anchor.y) * k - o.h / 2;
      const el = pv.objEls.get(o.id);
      if (el) updateObjectEl(el, o);
    }
    changed = true;
    updateSelBox();
  }, () => { if (changed) { commit({ pageIds: [pv.id] }); refreshSelection(); } });
}

function handleDefs(obj) {
  if (obj.type === 'path' && (obj.kind === 'line' || obj.kind === 'arrow')) return null;
  if (obj.type === 'text') return ['w', 'e', 'nw', 'ne', 'sw', 'se', 'rot'];
  return ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w', 'rot'];
}

export function updateSelBox() {
  clearSelBoxes();
  if (!viewer.sel) return;
  if (viewer.multi.length >= 2) {
    for (const it of selectionItems()) {
      const pv = viewer.pageViews.get(it.pageId);
      if (!pv) continue;
      const box = document.createElement('div');
      box.className = 'sel multi';
      if (it.block) {
        const b = it.block;
        box.style.cssText = `left:${b.x - 1}px;top:${b.y - 1}px;width:${b.w + 2}px;height:${b.h + 2}px;`;
      } else {
        const o = it.obj;
        box.style.cssText = `left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px;transform:rotate(${o.rot || 0}deg);`;
      }
      pv.uiLayer.appendChild(box);
    }
    const gb = groupBox();
    const gpv = gb && viewer.pageViews.get(gb.pageId);
    if (gpv && !viewer.editing) {
      const box = document.createElement('div');
      box.className = 'sel group';
      box.style.cssText = `left:${gb.x}px;top:${gb.y}px;width:${gb.w}px;height:${gb.h}px;`;
      for (const [k, [px, py]] of Object.entries({ nw: [0, 0], ne: [100, 0], se: [100, 100], sw: [0, 100] })) {
        const h = document.createElement('div');
        h.className = 'h'; h.dataset.h = k; h.dataset.g = '1';
        h.style.left = px + '%'; h.style.top = py + '%';
        box.appendChild(h);
      }
      gpv.uiLayer.appendChild(box);
    }
    return;
  }
  const pv = viewer.pageViews.get(viewer.sel.pageId);
  if (!pv) return;
  if (viewer.sel.block) {
    const b = viewer.sel.block;
    const box = document.createElement('div');
    box.className = 'sel';
    box.style.cssText = `left:${b.x - 1}px;top:${b.y - 1}px;width:${b.w + 2}px;height:${b.h + 2}px;`;
    pv.uiLayer.appendChild(box);
    return;
  }
  const f = findObject(viewer.sel.id);
  if (!f) return;
  const o = f.obj;
  const box = document.createElement('div');
  box.className = 'sel';
  box.style.cssText = `left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px;transform:rotate(${o.rot || 0}deg);`;
  if (viewer.editing) { pv.uiLayer.appendChild(box); return; }
  const defs = handleDefs(o);
  if (defs === null) {
    // line/arrow: two endpoint handles in page space
    box.style.outline = 'none';
    o.pts.forEach((p, i) => {
      const h = document.createElement('div');
      h.className = 'h'; h.dataset.h = 'p'; h.dataset.i = i;
      h.style.left = p[0] + 'px'; h.style.top = p[1] + 'px';
      box.appendChild(h);
    });
  } else {
    const pos = { nw: [0, 0], n: [50, 0], ne: [100, 0], e: [100, 50], se: [100, 100], s: [50, 100], sw: [0, 100], w: [0, 50] };
    for (const k of defs) {
      if (k === 'rot') continue;
      const h = document.createElement('div');
      h.className = 'h'; h.dataset.h = k;
      h.style.left = pos[k][0] + '%'; h.style.top = pos[k][1] + '%';
      box.appendChild(h);
    }
    if (defs.includes('rot')) {
      const gap = 22 / viewer.zoom;
      const stem = document.createElement('div');
      stem.className = 'rot-stem';
      stem.style.cssText = `left:50%;top:${-gap}px;height:${gap}px;`;
      const h = document.createElement('div');
      h.className = 'h'; h.dataset.h = 'rot';
      h.style.left = '50%'; h.style.top = -gap + 'px';
      box.append(stem, h);
    }
  }
  pv.uiLayer.appendChild(box);
}

// ---------------------------------------------------------------------------
// Pointer handling
// ---------------------------------------------------------------------------

function clearHover(pv) { pv.hoverLayer.replaceChildren(); pv.hoverBlock = null; }

function blockKey(b) { return `${Math.round(b.x)}:${Math.round(b.baseline)}:${b.text.length}`; }

export function isBlockReplaced(pv, b) { return isReplaced(pv, b); }
function isReplaced(pv, b) {
  const k = blockKey(b);
  return objectsOf(pv.id).some(o => o.replaces && o.replaces.key === k);
}

export function blockAt(pv, pt) {
  if (!pv.blocks) return null;
  const pad = 1.5;
  let best = null;
  for (const b of pv.blocks) {
    for (const r of b.regions) {
      if (pt.x >= r.x - pad && pt.x <= r.x + r.w + pad && pt.y >= r.y - pad && pt.y <= r.y + r.h + pad) { best = b; break; }
    }
    if (best) break;
  }
  if (best && isReplaced(pv, best)) return null;
  return best;
}

function onHover(e, pv) {
  if (viewer.editing || dragging) return;
  if (viewer.tool !== 'select' && viewer.tool !== 'text') { clearHover(pv); return; }
  if (e.target.closest('.obj') || e.target.closest('.h')) { clearHover(pv); return; }
  if (!pv.blocks) { loadPageText(pv); return; }
  const pt = clientToBase(pv, e.clientX, e.clientY);
  const b = blockAt(pv, pt);
  if (b === pv.hoverBlock) return;
  pv.hoverBlock = b;
  pv.hoverLayer.replaceChildren();
  if (b) {
    prepareBlock(b);
    for (const r of b.regions) {
      const d = document.createElement('div');
      d.className = 'native-hover';
      d.style.cssText = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;`;
      pv.hoverLayer.appendChild(d);
    }
  }
}

let dragging = false;

// Ctrl, Cmd or Shift while clicking adds to the selection; so does the multi-select switch on touch screens.
const additive = e => e.ctrlKey || e.metaKey || viewer.multiMode;

export function setMultiMode(on) {
  viewer.multiMode = !!on;
  hook('onMode', viewer.multiMode);
}

// Drag a rectangle on empty page space to select everything it touches.
function startMarquee(e, pv) {
  const add = additive(e);
  const start = clientToBase(pv, e.clientX, e.clientY);
  const base = add ? selectionItems().map(rawOf) : [];
  let box = null, moved = false;
  if (!pv.blocks) loadPageText(pv);
  drag(e, ev => {
    const pt = clientToBase(pv, ev.clientX, ev.clientY);
    if (!moved && Math.hypot(pt.x - start.x, pt.y - start.y) * viewer.zoom < 4) return;
    moved = true;
    if (!box) { box = document.createElement('div'); box.className = 'marquee'; pv.uiLayer.appendChild(box); }
    const x = Math.min(start.x, pt.x), y = Math.min(start.y, pt.y);
    box.style.cssText = `left:${x}px;top:${y}px;width:${Math.abs(pt.x - start.x)}px;height:${Math.abs(pt.y - start.y)}px;`;
  }, ev => {
    if (box) box.remove();
    if (!moved) { if (!add) select(null); return; }
    const pt = clientToBase(pv, ev.clientX, ev.clientY);
    const r = { x: Math.min(start.x, pt.x), y: Math.min(start.y, pt.y), w: Math.abs(pt.x - start.x), h: Math.abs(pt.y - start.y) };
    const hit = (x, y, w, h) => x < r.x + r.w && x + w > r.x && y < r.y + r.h && y + h > r.y;
    const found = [];
    for (const o of objectsOf(pv.id)) { const bb = aabb(o); if (hit(bb.x, bb.y, bb.w, bb.h)) found.push({ pageId: pv.id, id: o.id }); }
    for (const b of pv.blocks || []) if (!isReplaced(pv, b) && !b.corrupt && hit(b.x, b.y, b.w, b.h)) found.push({ pageId: pv.id, block: b });
    const merged = base.slice();
    for (const f of found) if (!merged.some(m => sameRaw(m, f))) merged.push(f);
    selectMany(merged);
  });
}

// On touch screens a finger that starts on empty page or on the document's own text may be
// scrolling the page, so taps are acted on when the finger lifts without having moved.
function deferTap(e, pv) {
  const x0 = e.clientX, y0 = e.clientY, t0 = performance.now();
  let moved = false;
  const clean = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', clean); };
  const move = ev => { if (Math.hypot(ev.clientX - x0, ev.clientY - y0) > 8) moved = true; };
  const up = ev => {
    clean();
    if (moved || viewer.pinching || performance.now() - t0 > 700) return;
    onPointerDown(ev, pv, true);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', clean);
}

function onPointerDown(e, pv, fromTap = false) {
  if (viewer.tool === 'pan') return; // the Move tool only moves the view: nothing is selected, placed or dragged
  if (e.pointerType === 'mouse' && e.button !== 0) return;
  if (viewer.editing && viewer.editing.el.contains(e.target)) return; // caret placement
  if (e.pointerType === 'touch' && !fromTap && !e.target.closest('.h, .obj') && ['select', 'text'].includes(overlayTool())) { deferTap(e, pv); return; }
  const pt = clientToBase(pv, e.clientX, e.clientY);
  const handle = e.target.closest('.h');
  if (handle) { startHandleDrag(e, pv, handle); return; }
  const objEl = e.target.closest('.obj');
  const tool = viewer.tool;

  if (tool === 'select') {
    if (objEl) {
      const obj = objectsOf(pv.id).find(o => o.id === objEl.dataset.id);
      if (obj) {
        if (viewer.editing && viewer.editing.obj !== obj) endEdit();
        const raw = { pageId: pv.id, id: obj.id };
        e.preventDefault();
        if (additive(e)) { toggleInSelection(raw); return; }
        if (viewer.multi.length >= 2 && selectionItems().some(i => i.obj === obj)) { startGroupDrag(e, pv); return; }
        // On touch screens a second tap on the selected text starts editing it.
        const again = e.pointerType === 'touch' && (obj.type === 'text' || obj.type === 'shape') && viewer.multi.length < 2 && viewer.sel && viewer.sel.id === obj.id;
        select(raw);
        startMove(e, pv, obj, null, again ? () => (obj.type === 'shape' ? startShapeEdit(pv, obj) : startEdit(pv, obj)) : null);
        return;
      }
    }
    const b = blockAt(pv, pt);
    if (b) {
      const raw = { pageId: pv.id, block: b };
      e.preventDefault();
      if (additive(e)) { toggleInSelection(raw); return; }
      if (viewer.multi.length >= 2 && selectionItems().some(i => i.block === b)) { startGroupDrag(e, pv); return; }
      const again = fromTap && viewer.sel && viewer.sel.block === b && viewer.multi.length < 2;
      select(raw);
      if (again) { editNative(pv, b, e); return; }
      if (!fromTap) startNativeDrag(e, pv, b);
      return;
    }
    if (e.pointerType === 'mouse') { e.preventDefault(); startMarquee(e, pv); return; }
    if (!additive(e)) select(null);
    return;
  }

  if (tool === 'text') {
    if (objEl) {
      const obj = objectsOf(pv.id).find(o => o.id === objEl.dataset.id);
      if (obj && obj.type === 'text') { e.preventDefault(); setTool('select'); select({ pageId: pv.id, id: obj.id }); startEdit(pv, obj); return; }
      if (obj) { select({ pageId: pv.id, id: obj.id }); startMove(e, pv, obj); setTool('select'); return; }
    }
    e.preventDefault();
    const b = blockAt(pv, pt);
    if (b) { editNative(pv, b, e); return; }
    placeNewText(pv, pt);
    return;
  }

  e.preventDefault();
  if (tool === 'draw') return startDraw(e, pv, pt);
  if (tool === 'shape') return startShape(e, pv, pt);
  if (tool === 'scan') return startRectTool(e, pv, pt, 'scan');
  if (tool === 'markup') return startRectTool(e, pv, pt, 'markup');
  if (tool === 'link') return startRectTool(e, pv, pt, 'link');
}

function onDblClick(e, pv) {
  if (viewer.tool !== 'select') return;
  const objEl = e.target.closest('.obj');
  if (objEl) {
    const obj = objectsOf(pv.id).find(o => o.id === objEl.dataset.id);
    if (obj && obj.pageNum) { // one click moves this number, two clicks make the drag move all of them
      select({ pageId: pv.id, id: obj.id });
      viewer.pnAll = true;
      window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('pn.dragAll'), ms: 5000 } }));
      return;
    }
    if (obj && obj.type === 'text') { select({ pageId: pv.id, id: obj.id }); startEdit(pv, obj); }
    else if (obj && obj.type === 'shape' && obj.kind !== 'line') { select({ pageId: pv.id, id: obj.id }); startShapeEdit(pv, obj); }
    return;
  }
  const b = blockAt(pv, clientToBase(pv, e.clientX, e.clientY));
  if (b) editNative(pv, b, e);
}

// A generic drag helper.
function drag(e, onMove, onUp) {
  dragging = true;
  const move = ev => { if (!viewer.pinching) onMove(ev); };
  const up = ev => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    dragging = false;
    onUp(ev);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

// ---- Snapping -------------------------------------------------------------

function snapTargets(pv, excludeId) {
  const skip = excludeId instanceof Set ? excludeId : new Set([excludeId]);
  const cr = cropRect(pv.page);
  const xs = [cr.x, cr.x + cr.w / 2, cr.x + cr.w];
  const ys = [cr.y, cr.y + cr.h / 2, cr.y + cr.h];
  const bases = [];
  for (const b of pv.blocks || []) {
    xs.push(b.x, b.x + b.w);
    if (b.w > 20) xs.push(b.x + b.w / 2);
    ys.push(b.y, b.y + b.h);
    for (const l of b.lines) bases.push(l.y);
  }
  for (const o of objectsOf(pv.id)) {
    if (skip.has(o.id)) continue;
    const bb = aabb(o);
    xs.push(bb.x, bb.x + bb.w / 2, bb.x + bb.w);
    ys.push(bb.y, bb.y + bb.h / 2, bb.y + bb.h);
    if (o.type === 'text') {
      const r = layoutTextSync(o);
      bases.push(o.y + r.firstBaseline);
    }
  }
  return { xs, ys, bases };
}

function snap1(vals, targets, tol) {
  let best = null;
  for (const v of vals) for (const tv of targets) {
    const d = tv - v;
    if (Math.abs(d) <= tol && (best === null || Math.abs(d) < Math.abs(best.d))) best = { d, at: tv };
  }
  return best;
}

function showGuides(pv, gx, gy) {
  pv.uiLayer.querySelectorAll('.guide').forEach(g => g.remove());
  const add = (cls, pos) => {
    const g = document.createElement('div');
    g.className = `guide ${cls}`;
    if (cls === 'v') g.style.left = pos + 'px'; else g.style.top = pos + 'px';
    pv.uiLayer.appendChild(g);
  };
  if (gx !== null && gx !== undefined) add('v', gx);
  if (gy !== null && gy !== undefined) add('h', gy);
}
function hideGuides(pv) { pv.uiLayer.querySelectorAll('.guide').forEach(g => g.remove()); }

// ---- Move -------------------------------------------------------------------

function startMove(e, pv, obj, group = null, onTap = null) {
  const start = clientToBase(pv, e.clientX, e.clientY);
  const all = group && group.length > 1 ? group : [obj];
  const origs = all.map(o => ({ o, x: o.x, y: o.y }));
  const targets = snapTargets(pv, new Set(all.map(o => o.id)));
  const tol = 6 / viewer.zoom;
  let moved = false;
  if (viewer.editing && viewer.editing.obj === obj) return;
  // After a double-click on a page number every number follows the one being dragged.
  const linked = [];
  if (all.length === 1 && obj.pageNum && viewer.pnAll) {
    for (const [pid, other] of viewer.pageViews) {
      if (pid === pv.id) continue;
      for (const o of objectsOf(pid)) if (o.pageNum) linked.push({ o, x: o.x, y: o.y, pv: other });
    }
  }
  drag(e, ev => {
    const pt = clientToBase(pv, ev.clientX, ev.clientY);
    let dx = pt.x - start.x, dy = pt.y - start.y;
    if (!moved && Math.hypot(dx, dy) * viewer.zoom < 3) return;
    moved = true;
    if (ev.shiftKey) { if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0; }
    for (const g of origs) { g.o.x = g.x + dx; g.o.y = g.y + dy; }
    let gx = null, gy = null;
    if (!ev.altKey) {
      // snap the outline of everything being moved
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      for (const g of origs) { const bb = aabb(g.o); x0 = Math.min(x0, bb.x); y0 = Math.min(y0, bb.y); x1 = Math.max(x1, bb.x + bb.w); y1 = Math.max(y1, bb.y + bb.h); }
      const sx = snap1([x0, (x0 + x1) / 2, x1], targets.xs, tol);
      const sy = snap1([y0, (y0 + y1) / 2, y1], targets.ys, tol);
      let sb = null;
      if (all.length === 1 && obj.type === 'text') { const r = layoutTextSync(obj); sb = snap1([obj.y + r.firstBaseline], targets.bases, tol); }
      const pick = sb && (!sy || Math.abs(sb.d) <= Math.abs(sy.d)) ? sb : sy;
      if (sx) { for (const g of origs) g.o.x += sx.d; gx = sx.at; }
      if (pick) { for (const g of origs) g.o.y += pick.d; gy = pick.at; }
    }
    for (const g of origs) { const el = pv.objEls.get(g.o.id); if (el) updateObjectEl(el, g.o); }
    for (const l of linked) {
      l.o.x = l.x + (obj.x - origs[0].x); l.o.y = l.y + (obj.y - origs[0].y);
      const el = l.pv.objEls.get(l.o.id); if (el) updateObjectEl(el, l.o);
    }
    updateSelBox();
    showGuides(pv, gx, gy);
  }, () => {
    hideGuides(pv);
    if (moved) { commit({ pageIds: [pv.id, ...linked.map(l => l.pv.id)] }); } else if (onTap) onTap();
  });
}

// Press on one of several selected items and drag: everything selected on this page moves.
function startGroupDrag(e, pv) {
  const startX = e.clientX, startY = e.clientY;
  const cleanup = () => { window.removeEventListener('pointermove', onMove); window.removeEventListener('pointerup', cleanup); window.removeEventListener('pointercancel', cleanup); };
  const onMove = async ev => {
    if (Math.hypot(ev.clientX - startX, ev.clientY - startY) < 4) return;
    cleanup();
    if (!(await materializeSelection()).length) return;
    const objs = selectionItems().filter(i => i.obj && i.pageId === pv.id).map(i => i.obj);
    if (!objs.length) return;
    startMove({ clientX: startX, clientY: startY }, pv, objs[0], objs);
    window.dispatchEvent(new PointerEvent('pointermove', { clientX: ev.clientX, clientY: ev.clientY, shiftKey: ev.shiftKey }));
  };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', cleanup);
  window.addEventListener('pointercancel', cleanup);
}

function startNativeDrag(e, pv, block) {
  if (block.corrupt) return;
  const startX = e.clientX, startY = e.clientY;
  const cleanup = () => { window.removeEventListener('pointermove', onMove); window.removeEventListener('pointerup', cleanup); window.removeEventListener('pointercancel', cleanup); };
  // A press on the document's own text selects it; dragging it turns it into a movable object.
  const onMove = async ev => {
    if (Math.hypot(ev.clientX - startX, ev.clientY - startY) < 4) return;
    cleanup();
    await prepareBlock(block);
    const obj = materialize(pv, block);
    select({ pageId: pv.id, id: obj.id });
    renderObjects(pv);
    startMove({ clientX: startX, clientY: startY }, pv, obj);
    // startMove listens for the next pointer events; replay the current position
    window.dispatchEvent(new PointerEvent('pointermove', { clientX: ev.clientX, clientY: ev.clientY, shiftKey: ev.shiftKey }));
  };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', cleanup);
  window.addEventListener('pointercancel', cleanup);
}

// ---- Resize / rotate / endpoints ---------------------------------------------

function startHandleDrag(e, pv, handle) {
  if (handle.dataset.g) { startGroupScale(e, pv, handle); return; }
  const sel = getSelection();
  if (!sel) return;
  const obj = sel.obj;
  e.preventDefault();
  e.stopPropagation();
  const h = handle.dataset.h;
  const el = pv.objEls.get(obj.id);
  const targets = snapTargets(pv, obj.id);
  const tol = 6 / viewer.zoom;
  let changed = false;

  if (h === 'p') { // line endpoint
    const idx = Number(handle.dataset.i);
    const orig = obj.pts.map(p => p.slice());
    const origXY = { x: obj.x, y: obj.y };
    drag(e, ev => {
      const pt = clientToBase(pv, ev.clientX, ev.clientY);
      let ax = pt.x, ay = pt.y;
      const other = [origXY.x + orig[1 - idx][0], origXY.y + orig[1 - idx][1]];
      if (ev.shiftKey) {
        const dx = ax - other[0], dy = ay - other[1];
        const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
        const len = Math.hypot(dx, dy);
        ax = other[0] + Math.cos(ang) * len; ay = other[1] + Math.sin(ang) * len;
      }
      const abs = [[origXY.x + orig[0][0], origXY.y + orig[0][1]], [origXY.x + orig[1][0], origXY.y + orig[1][1]]];
      abs[idx] = [ax, ay];
      const x0 = Math.min(abs[0][0], abs[1][0]), y0 = Math.min(abs[0][1], abs[1][1]);
      obj.x = x0; obj.y = y0;
      obj.pts = abs.map(p => [p[0] - x0, p[1] - y0]);
      obj.w = Math.abs(abs[0][0] - abs[1][0]); obj.h = Math.abs(abs[0][1] - abs[1][1]);
      changed = true;
      updateObjectEl(el, obj); updateSelBox();
    }, () => { if (changed) commit({ pageIds: [pv.id] }); });
    return;
  }

  if (h === 'rot') {
    const c = { x: obj.x + obj.w / 2, y: obj.y + obj.h / 2 };
    drag(e, ev => {
      const pt = clientToBase(pv, ev.clientX, ev.clientY);
      let deg = Math.atan2(pt.y - c.y, pt.x - c.x) * 180 / Math.PI + 90;
      deg = ((deg % 360) + 360) % 360;
      const step = ev.shiftKey ? 15 : 0;
      if (step) deg = Math.round(deg / step) * step;
      else for (const s of [0, 90, 180, 270, 360]) if (Math.abs(deg - s) < 3) deg = s % 360;
      obj.rot = Math.round(deg * 10) / 10;
      changed = true;
      updateObjectEl(el, obj); updateSelBox();
    }, () => { if (changed) commit({ pageIds: [pv.id] }); });
    return;
  }

  // resize in the object's own axes, keeping the opposite side fixed
  const o0 = { x: obj.x, y: obj.y, w: obj.w, h: obj.h, rot: obj.rot || 0, size: obj.size, width: obj.width };
  const pts0 = obj.pts ? obj.pts.map(p => p.slice()) : null;
  const rects0 = obj.rects ? obj.rects.map(r => ({ ...r })) : null;
  const c0 = { x: o0.x + o0.w / 2, y: o0.y + o0.h / 2 };
  const hx = h.includes('e') ? 1 : h.includes('w') ? -1 : 0;
  const hy = h.includes('s') ? 1 : h.includes('n') ? -1 : 0;
  const isText = obj.type === 'text';
  const keep = obj.type === 'signature' || obj.type === 'image' || obj.type === 'qr' || obj.type === 'mark' || isText; // marks keep their look: size only, never stretched
  const startPt = clientToBase(pv, e.clientX, e.clientY);

  drag(e, ev => {
    const pt = clientToBase(pv, ev.clientX, ev.clientY);
    const d = rotPoint(pt.x, pt.y, c0.x, c0.y, -o0.rot);
    const s0 = rotPoint(startPt.x, startPt.y, c0.x, c0.y, -o0.rot);
    const dx = d[0] - s0[0], dy = d[1] - s0[1];
    let w = o0.w, hh = o0.h;
    if (hx) w = Math.max(isText ? 12 : 4, o0.w + hx * dx);
    if (hy) hh = Math.max(4, o0.h + hy * dy);
    const proportional = (keep || ev.shiftKey) && hx && hy;
    if (isText) {
      if (hx && hy) {
        const ratio = w / o0.w;
        obj.size = Math.max(4, Math.round(o0.size * ratio * 10) / 10);
        if (!obj.autoWidth) obj.w = o0.w * ratio;
        const r = syncTextSize(obj);
        w = obj.w; hh = obj.h;
      } else if (hx) {
        obj.autoWidth = false;
        obj.w = w;
        syncTextSize(obj);
        hh = obj.h;
      } else { return; }
    } else {
      if (proportional) {
        const ratio = Math.max(w / o0.w, hh / o0.h);
        w = o0.w * ratio; hh = o0.h * ratio;
      } else if (keep && (hx || hy)) {
        // single edge on an image keeps proportions too
        if (hx) hh = o0.h * (w / o0.w); else w = o0.w * (hh / o0.h);
      }
      if (pts0) obj.pts = pts0.map(p => [p[0] * (w / (o0.w || 1)), p[1] * (hh / (o0.h || 1))]);
      if (rects0) obj.rects = rects0.map(r => ({ x: r.x * (w / (o0.w || 1)), y: r.y * (hh / (o0.h || 1)), w: r.w * (w / (o0.w || 1)), h: r.h * (hh / (o0.h || 1)) }));
      obj.w = w; obj.h = hh;
      if (obj.type === 'signature') obj.width = o0.width * (w / o0.w);
    }
    // anchor: the point opposite the handle stays where it was
    const anchorLocal0 = [hx === 1 ? 0 : hx === -1 ? o0.w : o0.w / 2, hy === 1 ? 0 : hy === -1 ? o0.h : o0.h / 2];
    const anchorPage = rotPoint(o0.x + anchorLocal0[0], o0.y + anchorLocal0[1], c0.x, c0.y, o0.rot);
    const anchorLocal1 = [hx === 1 ? 0 : hx === -1 ? obj.w : obj.w / 2, hy === 1 ? 0 : hy === -1 ? obj.h : obj.h / 2];
    // new center such that anchorLocal1 maps onto anchorPage
    const rel = [anchorLocal1[0] - obj.w / 2, anchorLocal1[1] - obj.h / 2];
    const a = o0.rot * Math.PI / 180, cs = Math.cos(a), sn = Math.sin(a);
    const cx = anchorPage[0] - (rel[0] * cs - rel[1] * sn);
    const cy = anchorPage[1] - (rel[0] * sn + rel[1] * cs);
    obj.x = cx - obj.w / 2; obj.y = cy - obj.h / 2;
    changed = true;
    updateObjectEl(el, obj); updateSelBox();
  }, () => {
    if (changed) { commit({ pageIds: [pv.id] }); refreshSelection(); }
  });
}

// ---- Drawing tools ---------------------------------------------------------

function simplify(pts, tol) {
  if (pts.length < 3) return pts;
  const keep = new Array(pts.length).fill(false);
  keep[0] = keep[pts.length - 1] = true;
  const stack = [[0, pts.length - 1]];
  while (stack.length) {
    const [a, b] = stack.pop();
    let maxD = 0, idx = -1;
    for (let i = a + 1; i < b; i++) {
      const [x, y] = pts[i], [x1, y1] = pts[a], [x2, y2] = pts[b];
      const dx = x2 - x1, dy = y2 - y1;
      const L = Math.hypot(dx, dy) || 1e-9;
      const d = Math.abs(dy * x - dx * y + x2 * y1 - y2 * x1) / L;
      if (d > maxD) { maxD = d; idx = i; }
    }
    if (maxD > tol && idx > 0) { keep[idx] = true; stack.push([a, idx], [idx, b]); }
  }
  return pts.filter((_, i) => keep[i]);
}

function startDraw(e, pv, pt) {
  const o = makePath({ kind: 'draw', ...viewer.opts.draw, x: 0, y: 0 });
  const pts = [[pt.x, pt.y]];
  objectsOf(pv.id).push(o);
  const el = createObjectEl(o);
  el.style.pointerEvents = 'none';
  pv.objLayer.appendChild(el);
  pv.objEls.set(o.id, el);
  const live = () => {
    const tmp = { ...o, pts: pts.map(p => p.slice()), x: 0, y: 0 };
    fitPathBounds(tmp);
    Object.assign(o, { pts: tmp.pts, x: tmp.x, y: tmp.y, w: tmp.w, h: tmp.h });
    updateObjectEl(el, o);
  };
  drag(e, ev => {
    const p = clientToBase(pv, ev.clientX, ev.clientY);
    const last = pts[pts.length - 1];
    if (Math.hypot(p.x - last[0], p.y - last[1]) * viewer.zoom < 1.5) return;
    pts.push([p.x, p.y]);
    live();
  }, () => {
    let final = pts.length === 1 ? [[pts[0][0], pts[0][1]], [pts[0][0] + 0.1, pts[0][1] + 0.1]] : simplify(pts, 0.35 / viewer.zoom + 0.2);
    const tmp = { pts: final, x: 0, y: 0 };
    fitPathBounds(tmp);
    Object.assign(o, { pts: tmp.pts, x: tmp.x, y: tmp.y, w: tmp.w, h: tmp.h });
    el.style.pointerEvents = 'auto';
    commit({ pageIds: [pv.id] });
  });
}

function startShape(e, pv, pt) {
  const kind = viewer.opts.shape.kind;
  if (isSymbolKind(kind)) return e.pointerType === 'touch' ? placeMark(pv, pt) : dragMark(e, pv, pt);
  const isLine = kind === 'line' || kind === 'arrow';
  const base = { ...viewer.opts.shape };
  const o = isLine
    ? makePath({ kind, stroke: base.stroke, width: base.width, opacity: base.opacity, x: pt.x, y: pt.y, pts: [[0, 0], [0, 0]] })
    : makeShape({ ...base, kind, x: pt.x, y: pt.y, w: 0, h: 0 });
  if (!isLine && !o.stroke) o.stroke = null;
  objectsOf(pv.id).push(o);
  const el = createObjectEl(o);
  el.style.pointerEvents = 'none';
  pv.objLayer.appendChild(el);
  pv.objEls.set(o.id, el);
  let moved = false;
  drag(e, ev => {
    const p = clientToBase(pv, ev.clientX, ev.clientY);
    let dx = p.x - pt.x, dy = p.y - pt.y;
    if (Math.hypot(dx, dy) * viewer.zoom > 3) moved = true;
    if (ev.shiftKey) {
      if (isLine) { const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4); const L = Math.hypot(dx, dy); dx = Math.cos(ang) * L; dy = Math.sin(ang) * L; }
      else { const m = Math.max(Math.abs(dx), Math.abs(dy)); dx = Math.sign(dx || 1) * m; dy = Math.sign(dy || 1) * m; }
    }
    if (isLine) {
      const x0 = Math.min(pt.x, pt.x + dx), y0 = Math.min(pt.y, pt.y + dy);
      o.x = x0; o.y = y0; o.w = Math.abs(dx); o.h = Math.abs(dy);
      o.pts = [[pt.x - x0, pt.y - y0], [pt.x + dx - x0, pt.y + dy - y0]];
    } else {
      o.x = Math.min(pt.x, pt.x + dx); o.y = Math.min(pt.y, pt.y + dy);
      o.w = Math.abs(dx); o.h = Math.abs(dy);
    }
    updateObjectEl(el, o);
  }, () => {
    if (!moved) {
      // a plain click drops a default-size shape centered on the point
      if (isLine) { o.x = pt.x - 50; o.y = pt.y; o.w = 100; o.h = 0; o.pts = [[0, 0], [100, 0]]; }
      else { o.w = 120; o.h = 80; o.x = pt.x - 60; o.y = pt.y - 40; }
      updateObjectEl(el, o);
    }
    el.style.pointerEvents = 'auto';
    commit({ pageIds: [pv.id] });
    select({ pageId: pv.id, id: o.id });
    setTool('select');
    select({ pageId: pv.id, id: o.id });
  });
}

// A web address as people type it: add https:// when no scheme is given.
export function normalizeUrl(u) {
  u = String(u || '').trim();
  if (!u) return '';
  if (/^(https?:|mailto:|tel:)/i.test(u)) return u;
  return 'https://' + u.replace(/^\/+/, '');
}

// Drag-a-rectangle tools: highlight/underline/strike, and link areas.
function startRectTool(e, pv, pt, kind) {
  const prev = document.createElement('div');
  prev.className = 'marquee';
  pv.uiLayer.appendChild(prev);
  let rect = null;
  const upd = p => {
    rect = { x: Math.min(pt.x, p.x), y: Math.min(pt.y, p.y), w: Math.abs(p.x - pt.x), h: Math.abs(p.y - pt.y) };
    prev.style.cssText = `left:${rect.x}px;top:${rect.y}px;width:${rect.w}px;height:${rect.h}px;`;
  };
  drag(e, ev => upd(clientToBase(pv, ev.clientX, ev.clientY)), () => {
    prev.remove();
    if (!rect || rect.w < 3 || rect.h < 3) return;
    if (kind === 'scan') {
      setTool('select');
      reviewRegion(pv, rect);
      return;
    }
    // markup and link: snap to the text lines the drag crossed
    const rects = [];
    for (const b of pv.blocks || []) {
      for (const l of b.lines) {
        const top = l.y - l.size * 0.92, bottom = l.y + l.size * 0.28;
        const ov = Math.min(bottom, rect.y + rect.h) - Math.max(top, rect.y);
        if (ov < (bottom - top) * 0.35) continue;
        const x0 = Math.max(l.x, rect.x), x1 = Math.min(l.x + l.w, rect.x + rect.w);
        if (x1 - x0 > 1.5) rects.push({ x: x0, y: top, w: x1 - x0, h: bottom - top });
      }
    }
    const use = rects.length ? rects : [rect];
    const x0 = Math.min(...use.map(r => r.x)), y0 = Math.min(...use.map(r => r.y));
    const x1 = Math.max(...use.map(r => r.x + r.w)), y1 = Math.max(...use.map(r => r.y + r.h));
    if (kind === 'link') {
      const url = (viewer.opts.link.url || '').trim();
      if (!url) { hook('onToast', t('link.needUrl')); hook('onLinkNeedUrl'); return; }
      const o = makeLink({ url: normalizeUrl(url), x: x0 - 1, y: y0 - 1, w: x1 - x0 + 2, h: y1 - y0 + 2 });
      objectsOf(pv.id).push(o);
      commit({ pageIds: [pv.id] });
      select({ pageId: pv.id, id: o.id });
      setTool('select');
      select({ pageId: pv.id, id: o.id });
      return;
    }
    const o = makeMarkup({ ...viewer.opts.markup, x: x0, y: y0, w: x1 - x0, h: y1 - y0, rects: use.map(r => ({ x: r.x - x0, y: r.y - y0, w: r.w, h: r.h })) });
    objectsOf(pv.id).push(o);
    commit({ pageIds: [pv.id] });
  });
}

// Symbols (check, cross, dot, dash, date) are sized the way a rectangle is: press, drag, release. The size
// follows the pointer but the shape's proportions never change, so the look is kept. A plain click still
// drops the default size, and a finger drops it with a tap so the page can still be scrolled.
function dragMark(e, pv, pt) {
  const kind = viewer.opts.shape.kind;
  if (kind === 'date') return dragDate(e, pv, pt);
  const dash = kind === 'dash', aspect = dash ? 2.8 : 1;
  const o = makeMark({ kind, color: viewer.opts.mark.color, w: aspect, h: 1, x: pt.x, y: pt.y });
  objectsOf(pv.id).push(o);
  const el = createObjectEl(o);
  el.style.pointerEvents = 'none';
  pv.objLayer.appendChild(el);
  pv.objEls.set(o.id, el);
  let moved = false;
  drag(e, ev => {
    const p = clientToBase(pv, ev.clientX, ev.clientY);
    const dx = p.x - pt.x, dy = p.y - pt.y;
    if (Math.hypot(dx, dy) * viewer.zoom > 4) moved = true;
    if (!moved) return;
    const w = Math.max(aspect, Math.abs(dx), Math.abs(dy) * aspect), h = w / aspect;
    o.w = w; o.h = h;
    o.x = dx < 0 ? pt.x - w : pt.x; o.y = dy < 0 ? pt.y - h : pt.y;
    updateObjectEl(el, o);
  }, () => {
    if (!moved || o.w < 6) {
      const size = dash ? 28 : 22;
      o.w = size; o.h = dash ? 10 : size; o.x = pt.x - o.w / 2; o.y = pt.y - o.h / 2;
      updateObjectEl(el, o);
    }
    el.style.pointerEvents = 'auto';
    commit({ pageIds: [pv.id] });
    setTool('select');
    select({ pageId: pv.id, id: o.id });
  });
}

// The date stamp is text, so dragging scales its font size: same idea, same untouched proportions.
function dragDate(e, pv, pt) {
  const ui = document.documentElement.lang === 'ar' ? 'ar' : 'en';
  const st = { ...viewer.opts.date, iso: viewer.opts.date.iso || todayISO(), lang: viewer.opts.date.lang || ui };
  const style = { ...viewer.textStyle };
  let obj = null, el = null, base = null, last = null, moved = false;
  const ready = ensureStyleReady(style.family, style.bold, style.italic).then(() => {
    obj = makeText({ ...style, text: formatStamp(st, ui), dir: stampDir(st, ui), x: pt.x, y: pt.y, stamp: st, autoWidth: true });
    layoutTextSync(obj); syncTextSize(obj);
    base = { size: obj.size, w: obj.w, h: obj.h };
    objectsOf(pv.id).push(obj);
    el = createObjectEl(obj);
    el.style.pointerEvents = 'none';
    pv.objLayer.appendChild(el);
    pv.objEls.set(obj.id, el);
    if (last) apply(last);
  });
  function apply(p) {
    if (!obj) return;
    const dx = p.x - pt.x, dy = p.y - pt.y;
    const k = Math.max(Math.abs(dx) / base.w, Math.abs(dy) / base.h);
    obj.size = Math.max(6, Math.min(240, base.size * k));
    syncTextSize(obj);
    obj.x = dx < 0 ? pt.x - obj.w : pt.x; obj.y = dy < 0 ? pt.y - obj.h : pt.y;
    updateObjectEl(el, obj);
  }
  drag(e, ev => {
    const p = clientToBase(pv, ev.clientX, ev.clientY);
    last = p;
    if (Math.hypot(p.x - pt.x, p.y - pt.y) * viewer.zoom > 4) moved = true;
    if (moved) apply(p);
  }, async () => {
    await ready;
    if (!moved) {
      // a click: the usual default size, with the text sitting on the clicked line
      objectsOf(pv.id).splice(objectsOf(pv.id).indexOf(obj), 1);
      el.remove(); pv.objEls.delete(obj.id);
      placeText(pv, pt, formatStamp(st, ui), { dir: stampDir(st, ui), extra: { stamp: st, autoWidth: true } });
      return;
    }
    el.style.pointerEvents = 'auto';
    commit({ pageIds: [pv.id] });
    setTool('select');
    select({ pageId: pv.id, id: obj.id });
  });
}

function placeMark(pv, pt) {
  const kind = viewer.opts.shape.kind, color = viewer.opts.mark.color;
  if (kind === 'date') {
    const ui = document.documentElement.lang === 'ar' ? 'ar' : 'en';
    const st = { ...viewer.opts.date, iso: viewer.opts.date.iso || todayISO(), lang: viewer.opts.date.lang || ui };
    placeText(pv, pt, formatStamp(st, ui), { dir: stampDir(st, ui), extra: { stamp: st, autoWidth: true } });
    return;
  }
  const size = kind === 'dash' ? 28 : 22;
  const o = makeMark({ kind, color, w: size, h: kind === 'dash' ? 10 : size, x: pt.x - size / 2, y: pt.y - (kind === 'dash' ? 5 : size / 2) });
  objectsOf(pv.id).push(o);
  commit({ pageIds: [pv.id] });
  setTool('select');
  select({ pageId: pv.id, id: o.id });
}

// ---------------------------------------------------------------------------
// Text: new boxes, editing, editing the document's own text
// ---------------------------------------------------------------------------

function styleFromBlock(pv, b) {
  const m = b.fontMatch;
  return {
    family: m.family, bold: m.bold, italic: m.italic, size: Math.round(b.size * 10) / 10,
    color: b.color || sampleInk(pv, b), lineHeight: Math.round(b.lineHeight * 100) / 100,
  };
}

function sampleCanvas(pv, rect) {
  const sc = pv.canvasScale || 1;
  const c = pv.canvas;
  const x = Math.max(0, Math.floor(rect.x * sc)), y = Math.max(0, Math.floor(rect.y * sc));
  const w = Math.max(1, Math.min(c.width - x, Math.ceil(rect.w * sc))), h = Math.max(1, Math.min(c.height - y, Math.ceil(rect.h * sc)));
  if (!pv.rendered || !pv.canvasScale || c.width < 4 || w <= 0 || h <= 0) return null;
  try { return c.getContext('2d').getImageData(x, y, w, h); } catch { return null; }
}
const hex2 = v => Math.round(v).toString(16).padStart(2, '0');
const toHex = (r, g, b) => '#' + hex2(r) + hex2(g) + hex2(b);

// Median color of a thin ring just outside the rectangle: the page background there.
export function sampleBackground(pv, region) {
  const out = 2.5;
  const strips = [
    { x: region.x - out, y: region.y - out, w: region.w + out * 2, h: out * 0.8 },
    { x: region.x - out, y: region.y + region.h + out * 0.2, w: region.w + out * 2, h: out * 0.8 },
    { x: region.x - out, y: region.y, w: out * 0.8, h: region.h },
    { x: region.x + region.w + out * 0.2, y: region.y, w: out * 0.8, h: region.h },
  ];
  const R = [], G = [], B = [];
  for (const s of strips) {
    const d = sampleCanvas(pv, s);
    if (!d) continue;
    for (let i = 0; i < d.data.length; i += 4 * 3) { R.push(d.data[i]); G.push(d.data[i + 1]); B.push(d.data[i + 2]); }
  }
  if (!R.length) return { color: '#ffffff', uniform: true };
  const med = a => { const s = a.slice().sort((x, y) => x - y); return s[Math.floor(s.length / 2)]; };
  const r = med(R), g = med(G), b = med(B);
  let spread = 0;
  for (let i = 0; i < R.length; i++) spread = Math.max(spread, Math.abs(R[i] - r) + Math.abs(G[i] - g) + Math.abs(B[i] - b));
  return { color: toHex(r, g, b), uniform: spread < 36 };
}

// Darkest-vs-background pixel inside a block: the ink color when the PDF did not tell us.
function sampleInk(pv, b) {
  const d = sampleCanvas(pv, { x: b.x, y: b.y, w: b.w, h: b.h });
  if (!d) return '#000000';
  const bg = sampleBackground(pv, { x: b.x, y: b.y, w: b.w, h: b.h }).color;
  const br = parseInt(bg.slice(1, 3), 16), bgc = parseInt(bg.slice(3, 5), 16), bb = parseInt(bg.slice(5, 7), 16);
  let best = null, bestD = 0;
  for (let i = 0; i < d.data.length; i += 4) {
    const dist = Math.abs(d.data[i] - br) + Math.abs(d.data[i + 1] - bgc) + Math.abs(d.data[i + 2] - bb);
    if (dist > bestD) { bestD = dist; best = [d.data[i], d.data[i + 1], d.data[i + 2]]; }
  }
  return best && bestD > 60 ? toHex(...best) : '#000000';
}

export async function prepareBlock(b) {
  const m = b.fontMatch;
  b.ready = b.ready || ensureStyleReady(m.family, m.bold, m.italic).then(() => { b.isReady = true; });
  return b.ready;
}

// Render a page that is scrolled out of view so its pixels can be sampled.
async function ensureRendered(pv) {
  if (pv.rendered && pv.canvas.width > 4) return false;
  await renderPage(pv);
  return true;
}

// The style a block of the document's own text is shown with in the toolbar.
export function blockStyle(item) {
  const pv = viewer.pageViews.get(item.pageId);
  const b = item.block;
  return { ...styleFromBlock(pv, b), align: b.align, dir: b.dir, underline: false, opacity: 1 };
}

// Build an editable text object from a block of the document's own text.
// With replaces the object takes the original's place (it hides it); without, it is a free copy.
function blockToObject(pv, b, { replaces = true } = {}) {
  const style = styleFromBlock(pv, b);
  const bg = replaces ? sampleBackground(pv, { x: b.x, y: b.y, w: b.w, h: b.h }) : null;
  const obj = makeText({
    ...style, text: b.text, dir: b.dir, align: b.align,
    autoWidth: !b.multiline, w: b.multiline ? b.w + 1 : b.w, x: b.x, y: b.y,
    ...(replaces ? { replaces: { key: blockKey(b), regions: b.regions.map(r => ({ ...r })), bg: bg.color, uniform: bg.uniform, original: b.originalFont, match: b.fontMatch.reason, family: b.fontMatch.family } } : {}),
  });
  const lay = layoutTextSync(obj);
  obj.y = b.baseline - lay.firstBaseline;
  if (!b.multiline) {
    obj.w = lay.w;
    const al = physicalAlign(obj);
    if (al === 'right') obj.x = b.x + b.w - lay.w;
    else if (al === 'center') obj.x = b.x + b.w / 2 - lay.w / 2;
  }
  obj.h = Math.max(lay.h, obj.size * obj.lineHeight);
  return obj;
}

// Turn a block of the document's own text into an editable object that replaces it.
function materialize(pv, b) {
  const obj = blockToObject(pv, b);
  objectsOf(pv.id).push(obj);
  return obj;
}
function materializeOnce(pv, b) {
  const k = blockKey(b);
  return objectsOf(pv.id).find(o => o.replaces && o.replaces.key === k) || materialize(pv, b);
}

// Make every selected piece of the document's own text an editable object (so it can be
// restyled, moved or deleted) and keep it selected.
async function materializeSelection({ includeUnreadable = false } = {}) {
  const items = selectionItems();
  const usable = i => i.block && (includeUnreadable || !i.block.corrupt);
  const blocks = items.filter(usable);
  if (!blocks.length) return items;
  const { cursor, pages, history } = state;
  const selected = items.map(rawOf);
  const current = () => {
    const now = selectionItems().map(rawOf);
    return state.pages === pages && state.history === history && state.cursor === cursor
      && now.length === selected.length && now.every((it, i) => sameRaw(it, selected[i]));
  };
  const rendered = [];
  for (const i of blocks) {
    const pv = viewer.pageViews.get(i.pageId);
    await prepareBlock(i.block);
    if (!current()) break;
    if (await ensureRendered(pv)) rendered.push(pv);
  }
  if (!current()) {
    for (const pv of rendered) if (!pv.visible) releasePage(pv);
    return [];
  }
  const raw = [], touched = new Set();
  for (const it of items) {
    if (it.obj || !usable(it)) { raw.push(rawOf(it)); continue; }
    const pv = viewer.pageViews.get(it.pageId);
    raw.push({ pageId: it.pageId, id: materializeOnce(pv, it.block).id });
    touched.add(it.pageId);
  }
  touched.forEach(id => renderObjects(viewer.pageViews.get(id)));
  if (raw.length === 1) { viewer.multi = []; viewer.sel = raw[0]; } else { viewer.multi = raw; viewer.sel = raw[raw.length - 1]; }
  for (const pv of rendered) if (!pv.visible) releasePage(pv);
  announce();
  return selectionItems();
}

// Phones only raise the on-screen keyboard for a field focused inside the touch itself. Placing or editing
// text has to load page text and fonts first (the very first time that takes a moment), so the real field is
// focused too late. A hidden field is focused right away, inside the tap; the real one then takes over and the
// keyboard stays up.
let kbProxy = null;
function primeKeyboard() {
  if (!matchMedia('(pointer: coarse)').matches) return;
  if (!kbProxy) {
    kbProxy = document.createElement('input');
    kbProxy.type = 'text'; kbProxy.tabIndex = -1; kbProxy.setAttribute('aria-hidden', 'true'); kbProxy.autocomplete = 'off';
    kbProxy.style.cssText = 'position:fixed;left:0;top:50%;width:1px;height:1px;opacity:0;border:0;padding:0;font-size:16px;pointer-events:none;';
    document.body.appendChild(kbProxy);
  }
  try { kbProxy.focus({ preventScroll: true }); } catch { /* not focusable right now */ }
  clearTimeout(primeKeyboard.t);
  primeKeyboard.t = setTimeout(() => { if (document.activeElement === kbProxy) kbProxy.blur(); }, 2500);
}

// Prepare changes off the page. A tab switch, undo or changed query during
// an async font/page load cancels the whole operation before it mutates state.
export async function replaceMatches(hits, replacement, current) {
  endEdit();
  const groups = new Map(), edits = [];
  for (const hit of hits) {
    if (hit.b?.corrupt) continue;
    const target = hit.b || hit.o;
    if (!groups.has(target)) groups.set(target, { ...hit, ranges: [] });
    groups.get(target).ranges.push(hit.m);
  }
  let count = 0;
  for (const { pv, b, o, text, ranges } of groups.values()) {
    if (!current() || viewer.pageViews.get(pv.id) !== pv || (b || o).text !== text) return 0;
    let next = text;
    for (const m of ranges.reverse()) next = next.slice(0, m.start) + replacement + next.slice(m.end);
    if (next === text) continue;
    let obj = o;
    if (b) {
      if (isReplaced(pv, b)) return 0;
      await prepareBlock(b);
      const rendered = await ensureRendered(pv);
      if (!current()) return 0;
      obj = blockToObject(pv, b);
      if (rendered && !pv.visible) releasePage(pv);
    } else await ensureStyleReady(o.family, o.bold, o.italic);
    edits.push({ pv, obj, next, add: !!b });
    count += ranges.length;
  }
  if (!current() || !edits.length) return 0;
  select(null);
  for (const { pv, obj, next, add } of edits) {
    if (add) objectsOf(pv.id).push(obj);
    obj.text = next;
    delete obj.stamp;
    if (obj.type === 'text') {
      const oldWidth = obj.w;
      syncTextSize(obj);
      const align = physicalAlign(obj);
      if (align === 'right') obj.x += oldWidth - obj.w;
      if (align === 'center') obj.x += (oldWidth - obj.w) / 2;
    } else growShapeToText(obj);
  }
  commit({ pageIds: [...new Set(edits.map(e => e.pv.id))] });
  return count;
}

export function restoreOriginal() {
  const selected = getSelection();
  if (!selected?.obj.replaces || viewer.editing) return;
  const { obj, pageId } = selected;
  const list = objectsOf(pageId);
  list.splice(list.indexOf(obj), 1);
  select(null);
  commit({ pageIds: [pageId] });
}

export function reviewSelected() {
  const [item] = selectionItems();
  if (item?.block) reviewRegion(viewer.pageViews.get(item.pageId), item.block, item.block);
}

async function reviewRegion(pv, rect, block = null) {
  const pg = await getPdfPage(pv);
  if (document.getElementById('reviewDialog').open) return;
  if (!pg) { hook('onToast', t('review.pdf')); return; }
  const text = await reviewText(pg, rect, block);
  if (!text || viewer.pageViews.get(pv.id) !== pv) return;
  const dir = detectDir(text, block?.dir);
  let obj;
  if (block) {
    if (isReplaced(pv, block)) return;
    const corrected = { ...block, text, dir, align: dir === block.dir ? block.align : dir === 'rtl' ? 'right' : 'left' };
    if (block.corrupt) {
      corrected.fontMatch = { ...block.fontMatch };
      const source = state.docs.get(pv.page.docId)?.source;
      await matchSourceFont(corrected, fontResources(source?.getPages()[pv.page.src]));
      corrected.ready = null;
    }
    await prepareBlock(corrected);
    obj = blockToObject(pv, corrected);
  } else {
    const { x, y, w, h } = rect;
    const bg = sampleBackground(pv, rect);
    const family = dir === 'rtl' ? 'plexar' : 'arimo';
    await ensureStyleReady(family, false, false);
    obj = makeText({ text, x, y, w, h, dir, family, autoWidth: false, color: sampleInk(pv, rect),
      size: Math.max(4, Math.min(100, h / (1.25 * text.split('\n').length))),
      replaces: { scan: true, key: uid('scan'), regions: [rect], bg: bg.color, uniform: bg.uniform } });
    // Fit the recognized lines, retaining the box the user drew.
    for (let i = 0; i < 16 && obj.size > 4 && layoutTextSync(obj).h > h + 0.5; i++) obj.size *= 0.92;
    obj.size = Math.max(4, Math.floor(obj.size * 10) / 10);
    syncTextSize(obj);
  }
  if (viewer.pageViews.get(pv.id) !== pv) return;
  objectsOf(pv.id).push(obj);
  commit({ pageIds: [pv.id] });
  select({ pageId: pv.id, id: obj.id });
}

async function editNative(pv, block, pointer) {
  if (viewer.tool !== 'select') setTool('select');
  if (block.corrupt) { reviewRegion(pv, block, block); return; }
  primeKeyboard();
  select({ pageId: pv.id, block });
  await prepareBlock(block);
  if (viewer.sel?.block !== block || viewer.pageViews.get(pv.id) !== pv || isReplaced(pv, block)) return;
  const obj = materialize(pv, block);
  renderObjects(pv);
  clearHover(pv);
  select({ pageId: pv.id, id: obj.id });
  startEdit(pv, obj, { created: true, fromNative: block, pointer });
}

async function placeNewText(pv, pt) {
  primeKeyboard();
  setTool('select'); // one click, one text box: the next click selects instead of adding another
  const style = { ...viewer.textStyle };
  let x = pt.x, baseline = null, dir = 'auto', align = 'auto'; // direction follows the first letter typed
  if (!pv.blocks) await loadPageText(pv);
  const blocks = pv.blocks || [];
  // 1. beside a line of text: continue on its baseline with its look
  let near = null, nearD = Infinity;
  for (const b of blocks) for (const l of b.lines) {
    const mid = l.y - l.size * 0.3;
    const dy = Math.abs(pt.y - mid);
    if (dy <= l.size * 0.75) {
      const dx = pt.x < l.x ? l.x - pt.x : pt.x > l.x + l.w ? pt.x - (l.x + l.w) : 0;
      if (dx + dy < nearD) { nearD = dx + dy; near = { b, l, kind: 'line' }; }
    }
  }
  // 2. just under a paragraph: continue it
  if (!near) {
    for (const b of blocks) {
      const last = b.lines[b.lines.length - 1];
      const below = pt.y - last.y;
      if (below > 0.3 * b.pitch && below < 1.8 * b.pitch && pt.x > b.x - 40 && pt.x < b.x + b.w + 20) {
        const d = below;
        if (d < nearD) { nearD = d; near = { b, l: last, kind: 'below' }; }
      }
    }
  }
  if (near) {
    await prepareBlock(near.b);
    Object.assign(style, styleFromBlock(pv, near.b));
    if (near.kind === 'line') {
      baseline = near.l.y;
      if (Math.abs(pt.x - near.b.x) < 14) x = near.b.x;
    } else {
      baseline = near.l.y + near.b.pitch;
      x = Math.abs(pt.x - near.b.x) < 40 ? near.b.x : pt.x;
    }
    if (dir === 'rtl' && pt.x > near.b.x + near.b.w - 14 && pt.x < near.b.x + near.b.w + 20) x = near.b.x + near.b.w;
  } else {
    // free placement: still line up with a nearby baseline or left edge
    const tol = 6;
    const t = snapTargets(pv, null);
    const gx = snap1([x], t.xs, tol); if (gx) x += gx.d;
  }
  await ensureStyleReady(style.family, style.bold, style.italic);
  const obj = makeText({ ...style, text: '', dir, align, autoWidth: true, x, y: pt.y });
  const lay = layoutTextSync(obj);
  obj.y = (baseline !== null ? baseline : pt.y + lay.firstBaseline * 0.6) - lay.firstBaseline;
  if (baseline === null) obj.y = pt.y - lay.firstBaseline * 0.8;
  obj.h = Math.max(lay.h, obj.size * obj.lineHeight);
  obj.w = 2;
  objectsOf(pv.id).push(obj);
  renderObjects(pv);
  select({ pageId: pv.id, id: obj.id });
  startEdit(pv, obj, { created: true });
}

export async function placeText(pv, pt, text, { latin, dir, extra } = {}) {
  const style = { ...viewer.textStyle };
  await ensureStyleReady(style.family, style.bold, style.italic);
  const obj = makeText({ ...style, text, dir: dir || (latin ? 'ltr' : 'auto'), x: pt.x, y: pt.y, ...extra });
  const lay = layoutTextSync(obj);
  obj.y = pt.y - lay.firstBaseline * 0.8;
  syncTextSize(obj);
  objectsOf(pv.id).push(obj);
  commit({ pageIds: [pv.id] });
  select({ pageId: pv.id, id: obj.id });
  setTool('select');
  select({ pageId: pv.id, id: obj.id });
}

function readText(el) {
  // contenteditable may hold <br> or <div> lines when plaintext-only is not available
  let out = '';
  const walk = (n, first) => {
    if (n.nodeType === 3) { out += n.nodeValue; return; }
    if (n.nodeName === 'BR') { out += '\n'; return; }
    const block = n.nodeName === 'DIV' || n.nodeName === 'P';
    if (block && !first && out && !out.endsWith('\n')) out += '\n';
    let i = 0;
    for (const c of n.childNodes) walk(c, i++ === 0);
  };
  let i = 0;
  for (const c of el.childNodes) walk(c, i++ === 0);
  return out.replace(/​/g, '');
}

export async function startEdit(pv, obj, { created = false, fromNative = false, pointer = null } = {}) {
  primeKeyboard();
  if (viewer.editing) { if (viewer.editing.obj === obj) return; endEdit(); }
  await ensureStyleReady(obj.family, obj.bold, obj.italic);
  if (findObject(obj.id)?.obj !== obj || viewer.sel?.id !== obj.id) return;
  const el = pv.objEls.get(obj.id) || (renderObjects(pv), pv.objEls.get(obj.id));
  if (!el) return;
  const txt = el.firstChild;
  const sess = {
    pv, obj, el, txt, before: obj.text, created, fromNative,
    left: obj.x, right: obj.x + obj.w, center: obj.x + obj.w / 2,
  };
  viewer.editing = sess;
  el.style.pointerEvents = 'auto';
  txt.textContent = obj.text;
  updateObjectEl(el, obj, { editing: true });
  try { txt.contentEditable = 'plaintext-only'; } catch { /* fallback below */ }
  if (txt.contentEditable !== 'plaintext-only') txt.contentEditable = 'true';
  txt.spellcheck = false;
  txt.focus({ preventScroll: true });
  const range = document.createRange();
  range.selectNodeContents(txt);
  range.collapse(false);
  // Place the caret at the clicked word, even on a mixed-direction line.
  if (pointer) {
    const x = pointer.clientX, y = pointer.clientY;
    const caret = document.caretPositionFromPoint?.(x, y);
    const fallback = !caret && document.caretRangeFromPoint?.(x, y);
    const node = caret?.offsetNode || fallback?.startContainer;
    if (node && txt.contains(node)) {
      range.setStart(node, caret?.offset ?? fallback.startOffset);
      range.collapse(true);
    }
  }
  const domSel = window.getSelection();
  domSel.removeAllRanges(); domSel.addRange(range);

  initEditHistory(sess);
  sess.onKey = ev => {
    if (ev.isComposing) return;
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); endEdit(); }
    else if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey && !ev.altKey && 'biu'.includes(ev.key.toLowerCase()) && ev.key.length === 1) {
      ev.preventDefault();
      const k = { b: 'bold', i: 'italic', u: 'underline' }[ev.key.toLowerCase()];
      patchSelection({ [k]: !obj[k] });
    }
    else if (ev.key === 'Enter' && !(txt.contentEditable === 'plaintext-only')) {
      ev.preventDefault();
      document.execCommand('insertText', false, '\n');
    }
  };
  sess.onPaste = ev => {
    ev.preventDefault();
    sess.history.group = null;
    const text = (ev.clipboardData || window.clipboardData).getData('text/plain').replace(/\r\n?/g, '\n');
    document.execCommand('insertText', false, text);
  };
  txt.addEventListener('input', sess.onInput);
  txt.addEventListener('keydown', sess.onKey);
  txt.addEventListener('paste', sess.onPaste);
  updateSelBox();
  hook('onEditing', true);
  hook('onStatus', t('hint.editing'));
}

// Text inside a shape: double-click (or Enter, or a second tap) on the shape to type in it.
function growShapeToText(o) {
  if (!o.text) return;
  const r = layoutTextSync(shapeTextObj(o));
  const inner = shapeInner(o);
  if (r.h > inner.h + 0.5) o.h += (r.h - inner.h) * (o.kind === 'ellipse' ? 1.5 : 1);
}

export function editShapeText() {
  const items = selectionItems();
  if (items.length !== 1 || !items[0].obj || items[0].obj.type !== 'shape') return;
  startShapeEdit(viewer.pageViews.get(items[0].pageId), items[0].obj);
}

export async function startShapeEdit(pv, obj) {
  if (viewer.editing) { if (viewer.editing.obj === obj) return; endEdit(); }
  await ensureStyleReady(obj.family, obj.bold, obj.italic);
  if (findObject(obj.id)?.obj !== obj || viewer.sel?.id !== obj.id) return;
  const el = pv.objEls.get(obj.id) || (renderObjects(pv), pv.objEls.get(obj.id));
  if (!el) return;
  const sess = { pv, obj, el, shape: true, before: obj.text, created: false, fromNative: false };
  viewer.editing = sess;
  updateObjectEl(el, obj, { editing: true });
  const txt = el.querySelector(':scope > .shape-text > .txt');
  sess.txt = txt;
  txt.textContent = obj.text;
  try { txt.contentEditable = 'plaintext-only'; } catch { /* fallback below */ }
  if (txt.contentEditable !== 'plaintext-only') txt.contentEditable = 'true';
  txt.spellcheck = false;
  txt.focus({ preventScroll: true });
  const range = document.createRange();
  range.selectNodeContents(txt); range.collapse(false);
  const domSel = window.getSelection();
  domSel.removeAllRanges(); domSel.addRange(range);
  initEditHistory(sess);
  sess.onKey = ev => {
    if (ev.isComposing) return;
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); endEdit(); }
    else if (ev.key === 'Enter' && !(txt.contentEditable === 'plaintext-only')) { ev.preventDefault(); document.execCommand('insertText', false, '\n'); }
  };
  sess.onPaste = ev => {
    ev.preventDefault();
    sess.history.group = null;
    document.execCommand('insertText', false, (ev.clipboardData || window.clipboardData).getData('text/plain').replace(/\r\n?/g, '\n'));
  };
  txt.addEventListener('input', sess.onInput);
  txt.addEventListener('keydown', sess.onKey);
  txt.addEventListener('paste', sess.onPaste);
  updateSelBox();
  hook('onEditing', true);
  hook('onStatus', t('hint.editing'));
}

// Store caret offsets in logical text order, which works for RTL and mixed
// text as well as the browser's multiline contenteditable DOM.
function editSelection(txt) {
  const sel = window.getSelection();
  if (!sel?.rangeCount || !txt.contains(sel.anchorNode) || !txt.contains(sel.focusNode)) return null;
  const offset = (node, at) => {
    const range = document.createRange();
    range.selectNodeContents(txt);
    range.setEnd(node, at);
    return readText(range.cloneContents()).length;
  };
  return [offset(sel.anchorNode, sel.anchorOffset), offset(sel.focusNode, sel.focusOffset)];
}

function initEditHistory(sess) {
  const { obj, txt } = sess;
  sess.initial = structuredClone(obj);
  sess.history = new EditHistory(obj, editSelection(txt) || [obj.text.length, obj.text.length]);
  sess.onBeforeInput = event => {
    if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
      if (!event.cancelable) return;
      event.preventDefault();
      changeHistory(event.inputType === 'historyUndo' ? -1 : 1);
      return;
    }
    const selection = editSelection(txt);
    const entry = sess.history.entries[sess.history.index];
    // A click or cursor movement starts a new typing group.
    if (event.inputType !== 'insertCompositionText' && selection && selection.some((n, i) => n !== entry.selection[i])) sess.history.group = null;
    if (selection) entry.selection = selection;
    sess.inputSelection = selection;
  };
  sess.onInput = event => {
    if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
      // Some mobile browsers deliver a non-cancelable native history event.
      txt.textContent = obj.text;
      changeHistory(event.inputType === 'historyUndo' ? -1 : 1);
      return;
    }
    obj.text = readText(txt);
    if (sess.shape) {
      growShapeToText(obj);
      updateObjectEl(sess.el, obj, { editing: true });
      updateSelBox();
    } else syncAfterTyping(sess);
    const [start, end] = sess.inputSelection || [-1, -2];
    const typing = ['insertText', 'deleteContentBackward', 'deleteContentForward'].includes(event.inputType);
    const type = event.isComposing || event.inputType === 'insertCompositionText' ? 'composition' : event.inputType;
    const group = typing || type === 'composition' ? { type, start, end, time: performance.now() } : null;
    recordEdit(sess, group);
  };
  sess.onCompositionEnd = () => { sess.history.group = null; };
  txt.addEventListener('compositionend', sess.onCompositionEnd);
  txt.addEventListener('beforeinput', sess.onBeforeInput);
}

function recordEdit(sess, group = null) {
  const selection = editSelection(sess.txt) || sess.history.entries[sess.history.index].selection;
  sess.history.record(sess.obj, selection, group);
  hook('onEditText', sess.obj);
}

function restoreEdit(sess, entry) {
  const { obj, txt, el } = sess;
  for (const key of Object.keys(obj)) if (!(key in entry.obj)) delete obj[key];
  Object.assign(obj, structuredClone(entry.obj));
  txt.textContent = obj.text;
  updateObjectEl(el, obj, { editing: true });
  txt.focus({ preventScroll: true });
  const node = txt.firstChild || txt;
  const length = obj.text.length;
  const [anchor, focus] = entry.selection.map(n => Math.min(n, length));
  window.getSelection().setBaseAndExtent(node, anchor, node, focus);
  renderObjects(sess.pv);
  announce();
  hook('onEditText', obj);
}

function editedContentChanged(sess) {
  // Text layout is recalculated while typing. A round trip back to the
  // original text and formatting must not replace the native PDF text.
  return !sameContent(sess.obj, sess.initial);
}

function syncAfterTyping(sess) {
  const { obj, el, pv } = sess;
  // The direction and alignment follow the first strong letter until the user sets them.
  updateObjectEl(el, obj, { editing: true });
  // The live box already has a layout. Read it once instead of creating
  // a Range and remeasuring every character on every keystroke.
  const style = getComputedStyle(sess.txt);
  obj.h = Math.max(parseFloat(style.height) || 0, obj.size * obj.lineHeight);
  if (obj.autoWidth) {
    obj.w = Math.max(parseFloat(style.width) || 0, 2);
    const al = physicalAlign(obj);
    if (al === 'right') obj.x = sess.right - obj.w;
    else if (al === 'center') obj.x = sess.center - obj.w / 2;
    else obj.x = sess.left;
    el.style.left = obj.x + 'px';
  }
  updateSelBox();
}

export function endEdit() {
  formatGesture = null;
  const s = viewer.editing;
  if (!s) return;
  viewer.editing = null;
  const { obj, pv, el, txt } = s;
  txt.removeEventListener('compositionend', s.onCompositionEnd);
  txt.removeEventListener('beforeinput', s.onBeforeInput);
  txt.removeEventListener('input', s.onInput);
  txt.removeEventListener('keydown', s.onKey);
  txt.removeEventListener('paste', s.onPaste);
  txt.removeAttribute('contenteditable');
  window.getSelection().removeAllRanges();
  obj.text = readText(txt).replace(/\n+$/, '');
  const empty = !obj.text.trim();
  if (empty) obj.text = '';
  const changed = editedContentChanged(s);
  const list = objectsOf(pv.id);
  if (s.fromNative && !changed) {
    // Opening a block or undoing all changes keeps its original PDF text.
    list.splice(list.indexOf(obj), 1);
    if (viewer.sel?.id === obj.id) viewer.sel = { pageId: pv.id, block: s.fromNative };
  } else if (empty && !obj.replaces && !s.shape) {
    list.splice(list.indexOf(obj), 1);
    if (viewer.sel?.id === obj.id) viewer.sel = null;
    if (!s.created) commit({ pageIds: [pv.id] });
  } else if (changed || s.created) {
    if (obj.stamp && obj.text !== s.before) delete obj.stamp;
    if (!s.shape) reflowText(pv, obj, s);
    commit({ pageIds: [pv.id] });
  } else {
    // Restore exact geometry, e.g. after temporarily growing a shape.
    Object.assign(obj, s.initial);
  }
  updateObjectEl(el, obj);
  renderObjects(pv);
  updateSelBox();
  // keep the keyboard where the user was: on the object they just edited
  const keep = pv.objEls.get(obj.id);
  if (keep && keep.isConnected && (!document.activeElement || document.activeElement === document.body || el.contains(document.activeElement))) keep.focus({ preventScroll: true });
  hook('onEditing', false);
  announce();
  hook('onStatus', t('hint.' + viewer.tool) || '');
  // remember the style the user chose for the next new text box (not styles inherited from the document)
  if (!empty && !obj.replaces && !s.shape) {
    const { family, size, bold, italic, underline, color, lineHeight } = obj;
    viewer.textStyle = { ...viewer.textStyle, family, size, bold, italic, underline, color, lineHeight };
  }
}

// ---------------------------------------------------------------------------
// Editing the selected object from the toolbar
// ---------------------------------------------------------------------------

export function patchSelection(patch, { commitNow = true } = {}) {
  const items = selectionItems();
  if (!items.length) return Promise.resolve();
  if (items.some(i => i.block && !i.block.corrupt)) return materializeSelection().then(items => { if (items.length) applyPatch(patch, commitNow); });
  applyPatch(patch, commitNow);
  return Promise.resolve();
}

let formatGesture = null;
let restoringHistory = false;

const TEXT_KEYS = new Set(['family', 'size', 'bold', 'italic', 'underline', 'color', 'align', 'dir', 'lineHeight', 'opacity']);

function applyPatch(patch, commitIt) {
  if (restoringHistory) return;
  const items = selectionItems().filter(i => i.obj);
  const several = items.length > 1;
  const pages = new Set();
  const gestureKey = items.map(it => it.obj.id).join(',') + ':' + Object.keys(patch).join(',');
  if (!commitIt && formatGesture?.key !== gestureKey) formatGesture = { key: gestureKey };
  const group = formatGesture?.key === gestureKey ? formatGesture : null;
  if (commitIt) formatGesture = null;
  for (const { obj: o, pageId } of items) {
    const pv = viewer.pageViews.get(pageId);
    for (const [k, v] of Object.entries(patch)) {
      if (!several || k in o || (o.type === 'text' && TEXT_KEYS.has(k)) || k === 'opacity') o[k] = v;
    }
    if (o.type === 'text') ensureStyleReady(o.family, o.bold, o.italic).then(() => { if (findObject(o.id)?.obj === o) reflowText(pv, o); });
    else if (o.type === 'shape' && o.text) ensureStyleReady(o.family, o.bold, o.italic).then(() => { if (findObject(o.id)?.obj === o) { growShapeToText(o); refreshObject(pv, o); } });
    refreshObject(pv, o);
    if (o.type === 'text') reflowText(pv, o);
    pages.add(pageId);
  }
  if (viewer.editing) {
    recordEdit(viewer.editing, group ? { type: 'format', gesture: group } : null);
  } else if (pages.size) commit({ pageIds: [...pages] }, { group });
}

function reflowText(pv, o, ed = viewer.editing?.obj === o ? viewer.editing : null) {
  const oldW = o.w;
  syncTextSize(o);
  if (o.autoWidth) {
    const al = physicalAlign(o);
    const ref = ed ? { left: ed.left, right: ed.right, center: ed.center } : { left: o.x, right: o.x + oldW, center: o.x + oldW / 2 };
    if (al === 'right') o.x = ref.right - o.w;
    else if (al === 'center') o.x = ref.center - o.w / 2;
    else o.x = ref.left;
  }
  const el = pv.objEls.get(o.id);
  if (el) updateObjectEl(el, o, { editing: !!ed });
  updateSelBox();
}

export async function deleteSelection() {
  if (viewer.editing) return;
  if (!selectionItems().length) return;
  const items = await materializeSelection({ includeUnreadable: true });
  if (!items.length) return;
  const pages = new Set();
  for (const { obj, pageId } of items) {
    if (!obj) continue;
    const list = objectsOf(pageId);
    if (obj.replaces) {
      // the document's own text: leave an empty replacement so the original stays hidden
      obj.text = '';
    } else {
      const i = list.indexOf(obj);
      if (i >= 0) list.splice(i, 1);
    }
    pages.add(pageId);
  }
  viewer.sel = null; viewer.multi = []; viewer.selAll = null;
  commit({ pageIds: [...pages] });
}

// Copies of the selection as free objects (never hiding the document's own text).
async function detachedCopies() {
  const items = selectionItems().filter(i => !i.block?.corrupt);
  for (const i of items) if (i.block) await prepareBlock(i.block);
  const out = [];
  for (const it of items) {
    if (it.obj) { const c = structuredClone(it.obj); delete c.replaces; out.push({ pageId: it.pageId, obj: c }); }
    else { const pv = viewer.pageViews.get(it.pageId); out.push({ pageId: it.pageId, obj: blockToObject(pv, it.block, { replaces: false }) }); }
  }
  return out;
}

function placeCopies(entries, { dx = 14, dy = 14, toPage = null } = {}) {
  const raw = [], pages = new Set();
  for (const e of entries) {
    const targetId = toPage || e.pageId;
    const target = state.pages.find(p => p.id === targetId) || state.pages[viewer.currentPage];
    if (!target) continue;
    const c = structuredClone(e.obj);
    c.id = uid();
    c.x = (e.obj.x || 0) + dx; c.y = (e.obj.y || 0) + dy;
    c.x = Math.max(0, Math.min(c.x, Math.max(0, target.w - Math.min(c.w, target.w)))); // keep it on the page
    c.y = Math.max(0, Math.min(c.y, Math.max(0, target.h - Math.min(c.h, target.h))));
    objectsOf(target.id).push(c);
    raw.push({ pageId: target.id, id: c.id });
    pages.add(target.id);
  }
  if (!raw.length) return;
  commit({ pageIds: [...pages] });
  selectMany(raw);
}

export async function duplicateSelection() {
  const entries = await detachedCopies();
  placeCopies(entries);
}

function eachSelectedObject(fn) {
  const pages = new Set();
  for (const it of selectionItems()) if (it.obj) { fn(it.obj, it.pageId); pages.add(it.pageId); }
  if (pages.size) commit({ pageIds: [...pages] });
}

export function reorderSelection(toFront) {
  const items = selectionItems().filter(i => i.obj);
  const pages = new Set();
  const ordered = toFront ? items : items.slice().reverse();
  for (const { obj, pageId } of ordered) {
    const list = objectsOf(pageId);
    const i = list.indexOf(obj);
    if (i < 0) continue;
    list.splice(i, 1);
    if (toFront) list.push(obj); else list.unshift(obj);
    pages.add(pageId);
  }
  if (pages.size) commit({ pageIds: [...pages] });
}

export function rotateSelection() {
  eachSelectedObject(o => { o.rot = ((o.rot || 0) + 90) % 360; });
}

// ---- Clipboard ---------------------------------------------------------------

let clipboard = null; // { id, items: [{ pageId, obj }], text, pastes }
export const hasClipboard = () => !!clipboard;

export async function copySelection() {
  if (!selectionItems().length) return false;
  const items = await detachedCopies();
  if (!items.length) return false;
  const text = items.filter(i => i.obj.type === 'text').map(i => i.obj.text).join('\n');
  // Pictures travel with their data, so they can be pasted into another open document too.
  const assets = new Map();
  for (const it of items) if (it.obj.asset && state.assets.has(it.obj.asset)) { const a = state.assets.get(it.obj.asset); assets.set(it.obj.asset, { bytes: a.bytes, mime: a.mime, w: a.w, h: a.h }); }
  clipboard = { id: uid(), items, text, pastes: 0, assets };
  return true;
}

// What a right-click landed on. An object or text under the pointer becomes the selection (unless it is
// already part of a multiple selection); empty page space clears it.
export function contextAt(cx, cy, target) {
  const pv = pageFromPoint(cx, cy);
  if (!pv) return { kind: 'desk' };
  if (viewer.editing) endEdit();
  const pt = clientToBase(pv, cx, cy);
  const objEl = target && target.closest ? target.closest('.obj') : null;
  if (objEl) {
    const obj = objectsOf(pv.id).find(o => o.id === objEl.dataset.id);
    if (obj) {
      if (!(viewer.multi.length >= 2 && selectionItems().some(i => i.obj === obj))) select({ pageId: pv.id, id: obj.id });
      return { kind: 'item', pv, pt };
    }
  }
  const b = viewer.tool === 'select' || viewer.tool === 'text' ? blockAt(pv, pt) : null;
  if (b) {
    if (!(viewer.multi.length >= 2 && selectionItems().some(i => i.block === b))) select({ pageId: pv.id, block: b });
    return { kind: 'item', pv, pt };
  }
  select(null);
  return { kind: 'page', pv, pt };
}

// The same as pressing Enter on the selection: type into the text or the shape.
export function editSelected() {
  const items = selectionItems();
  if (items.length !== 1) return;
  const it = items[0], pv = viewer.pageViews.get(it.pageId);
  if (it.obj && it.obj.type === 'text') startEdit(pv, it.obj);
  else if (it.obj && it.obj.type === 'shape' && it.obj.kind !== 'line') startShapeEdit(pv, it.obj);
  else if (it.block) editNative(pv, it.block);
}

export function addTextAt(pv, pt) { return placeNewText(pv, pt); }

// After a double-click on a page number, one drag moves them all.
export function moveAllPageNumbers() {
  const it = selectionItems()[0];
  if (!it || !it.obj || !it.obj.pageNum) return;
  viewer.pnAll = true;
  window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('pn.dragAll'), ms: 5000 } }));
}

export function pasteClipboard() {
  if (!clipboard) return;
  clipboard.pastes++;
  const cur = state.pages[viewer.currentPage];
  const pagesInClip = new Set(clipboard.items.map(i => i.pageId));
  const single = pagesInClip.size === 1;
  const n = clipboard.pastes;
  const groups = new Map();
  for (const it of clipboard.items) {
    const target = single ? (cur && cur.id) : (state.pages.some(p => p.id === it.pageId) ? it.pageId : cur && cur.id);
    const off = target === it.pageId ? 16 * n : 16 * (n - 1);
    if (!groups.has(off + ':' + target)) groups.set(off + ':' + target, { off, target, list: [] });
    groups.get(off + ':' + target).list.push(it);
  }
  const raw = [], pages = new Set();
  for (const g of groups.values()) {
    for (const it of g.list) {
      const page = state.pages.find(p => p.id === g.target);
      if (!page) continue;
      const c = structuredClone(it.obj);
      c.id = uid();
      if (c.asset && !state.assets.has(c.asset) && clipboard.assets && clipboard.assets.has(c.asset)) {
        const a = clipboard.assets.get(c.asset);
        const nid = addAsset(a.bytes, a.mime, a.w, a.h);
        clipboard.assets.set(nid, a);
        for (const other of clipboard.items) if (other.obj.asset === c.asset) other.obj.asset = nid; // later pastes into this document reuse it
        c.asset = nid;
      }
      c.x = Math.max(0, Math.min((it.obj.x || 0) + g.off, Math.max(0, page.w - Math.min(c.w, page.w))));
      c.y = Math.max(0, Math.min((it.obj.y || 0) + g.off, Math.max(0, page.h - Math.min(c.h, page.h))));
      objectsOf(page.id).push(c);
      raw.push({ pageId: page.id, id: c.id });
      pages.add(page.id);
    }
  }
  if (!raw.length) return;
  commit({ pageIds: [...pages] });
  selectMany(raw);
}

// Text from outside the app becomes a new text box in the middle of the visible page.
async function pasteExternalText(text) {
  const p = state.pages[viewer.currentPage] || state.pages[0];
  if (!p) return;
  const pv = viewer.pageViews.get(p.id);
  const c = viewCenter(pv);
  await placeText(pv, c, text.replace(/\r\n?/g, '\n').slice(0, 20000), {});
}

function viewCenter(pv) {
  const wr = workspace.getBoundingClientRect(), fr = pv.frame.getBoundingClientRect();
  const cy = Math.min(Math.max(wr.top + wr.height / 2, fr.top + 10), fr.bottom - 10);
  const cx = Math.min(Math.max(wr.left + wr.width / 2, fr.left + 10), fr.right - 10);
  return clientToBase(pv, cx, cy);
}

// Add an image-like object (picture, signature) centered in the visible part of the current page.
export function placeImageObject(assetId, w, h) {
  const p = state.pages[viewer.currentPage] || state.pages[0];
  const pv = viewer.pageViews.get(p.id);
  const maxW = p.w * 0.5, maxH = p.h * 0.4;
  const k = Math.min(1, maxW / w, maxH / h);
  const ww = w * k, hh = h * k;
  const c = viewCenter(pv);
  const o = makeImage({ asset: assetId, w: ww, h: hh, x: c.x - ww / 2, y: c.y - hh / 2 });
  objectsOf(pv.id).push(o);
  commit({ pageIds: [pv.id] });
  setTool('select');
  select({ pageId: pv.id, id: o.id });
}

// Add a ready-made object (QR code) centered in the visible part of the current page.
export function placeObjectCentered(make, w, h) {
  const p = state.pages[viewer.currentPage] || state.pages[0];
  const pv = viewer.pageViews.get(p.id);
  const c = viewCenter(pv);
  const o = make({ w, h, x: c.x - w / 2, y: c.y - h / 2 });
  objectsOf(pv.id).push(o);
  commit({ pageIds: [pv.id] });
  setTool('select');
  select({ pageId: pv.id, id: o.id });
  return o;
}

// ---- Picture background ---------------------------------------------------------

// Make the backdrop of the picture transparent. The original stays available, so the
// strength can be changed later and the result can be undone or restored.
export async function removeImageBackground(obj, { strength = 40, enclosed = false } = {}) {
  const f = findObject(obj.id);
  if (!f) return null;
  const baseId = obj.origAsset || obj.asset;
  const a = state.assets.get(baseId);
  if (!a) return null;
  const originalAsset = obj.asset;
  const r = await removeBackground(a.bytes, a.mime, { strength, enclosed });
  if (findObject(obj.id)?.obj !== obj || obj.asset !== originalAsset) return undefined;
  if (!r.bytes) return null;
  endEdit();
  const id = addAsset(r.bytes, 'image/png', r.w, r.h);
  if (!obj.origAsset) obj.origAsset = obj.asset;
  obj.asset = id;
  obj.bg = { strength, enclosed };
  const pv = viewer.pageViews.get(f.pageId);
  renderObjects(pv);
  commit({ pageIds: [f.pageId] });
  return r.removed;
}

export function restoreImageBackground(obj) {
  const f = findObject(obj.id);
  if (!f || !obj.origAsset) return;
  obj.asset = obj.origAsset;
  delete obj.origAsset; delete obj.bg;
  renderObjects(viewer.pageViews.get(f.pageId));
  commit({ pageIds: [f.pageId] });
}

// ---- Select all ------------------------------------------------------------------

const sigOf = () => selectionItems().map(i => (i.obj ? i.obj.id : i.pageId + blockKey(i.block))).join(',');

// First press: every text object the user made. Second press: every piece of text in the document.
export async function selectAll() {
  if (!state.pages.length) return;
  if (viewer.editing) endEdit();
  const cur = sigOf();
  const again = viewer.selAll && viewer.selAll.stage === 1 && viewer.selAll.sig === cur && cur;
  const mine = [];
  for (const p of state.pages) for (const o of objectsOf(p.id)) if (o.type === 'text') mine.push({ pageId: p.id, id: o.id });
  if (!again && mine.length) {
    selectMany(mine);
    viewer.selAll = { stage: 1, sig: sigOf() };
    // Touch screens have no Ctrl key: the same step is a second tap on the Select all button.
    const msg = t(matchMedia('(pointer: coarse)').matches ? 'selectedTexts.touch' : 'selectedTexts', { n: mine.length });
    hook('onStatus', msg);
    hook('onToast', msg);
    return;
  }
  const pvs = state.pages.map(p => viewer.pageViews.get(p.id)).filter(Boolean);
  const pending = pvs.filter(pv => !pv.blocks);
  if (pending.length > 3) hook('onToast', t('readingText'));
  for (let i = 0; i < pending.length; i += 4) await Promise.all(pending.slice(i, i + 4).map(loadPageText));
  const all = [];
  let skipped = 0;
  for (const pv of pvs) {
    for (const o of objectsOf(pv.id)) if (o.type === 'text') all.push({ pageId: pv.id, id: o.id });
    for (const b of pv.blocks || []) {
      if (isReplaced(pv, b)) continue;
      if (b.corrupt) { skipped++; continue; }
      all.push({ pageId: pv.id, block: b });
    }
  }
  if (!all.length) { hook('onToast', t('noTextFound')); return; }
  selectMany(all);
  viewer.selAll = { stage: 2, sig: sigOf() };
  hook('onToast', t('selectedAllText', { n: all.length }) + (skipped ? ' ' + t('skippedUnreadable', { n: skipped }) : ''));
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

// Consecutive arrow-key nudges form one history step. Record the first
// nudge immediately so undo, saving and tab switching see the current state.
let nudgeTimer = 0;
let nudgeGroup = null;
export function flushNudge() {
  clearTimeout(nudgeTimer);
  nudgeTimer = 0;
  nudgeGroup = null;
}

export function hasPendingEdit() {
  const sess = viewer.editing;
  return !!sess && editedContentChanged(sess) && (!sess.created || !!sess.fromNative || !!sess.obj.text.trim());
}

export function canUndoEdit() {
  return !!viewer.editing?.history.canUndo || canUndo();
}

export function canRedoEdit() {
  const sess = viewer.editing;
  return sess ? sess.history.canRedo || (!editedContentChanged(sess) && canRedo()) : canRedo();
}

export function changeHistory(direction) {
  flushNudge();
  formatGesture = null;
  restoringHistory = true;
  try {
    const sess = viewer.editing;
    if (sess) {
      recordEdit(sess);
      const entry = sess.history.move(direction);
      if (entry) {
        restoreEdit(sess, entry);
        return;
      }
      if (direction < 0 ? !canUndo() : !canRedoEdit()) return;
      endEdit();
    }
    if (direction < 0 ? !canUndo() : !canRedo()) return;
    // A focused number field can otherwise reapply its old value on blur.
    if (document.activeElement?.closest('.contextbar, .menu.pop')) document.activeElement.blur();
    if (direction < 0) undo(); else redo();
  } finally {
    restoringHistory = false;
    hook('onHistoryRestored');
  }
}

let pastePending = 0;

function onKeyDown(e) {
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key && e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const target = e.target;
  if (e.defaultPrevented || e.isComposing || target.closest?.('dialog') || document.querySelector('dialog[open]')) return;
  const direction = historyDirection(e);
  // Number/slider controls mutate the document. Search and rename fields
  // keep their own text undo, as do the fields in modal dialogs.
  if (direction && state.pages.length && (!isEditable(target)
      || viewer.editing?.el.contains(target) || target.matches?.('.contextbar input[type=number], .menu.pop input[type=number]'))) {
    e.preventDefault();
    changeHistory(direction);
    return;
  }
  if (!key?.startsWith('Arrow')) flushNudge();
  if (viewer.editing && viewer.editing.el.contains(target)) return;     // the active text field handles its remaining keys
  if (isEditable(target)) return;                                        // fields keep theirs
  if ((key === '?' || key === '\u061F') && !mod) { e.preventDefault(); hook('onShortcuts'); return; }
  if (!state.pages.length) return;

  if (mod) {
    if (key === 'a') { e.preventDefault(); selectAll(); return; }
    if (key === 'd') { e.preventDefault(); duplicateSelection(); return; }
    if (key === 'c' || key === 'x') {
      if (!selectionItems().length) return;
      const cut = key === 'x';
      copySelection().then(copied => { if (cut && copied) deleteSelection(); });
      return; // the browser's own copy event follows and fills the system clipboard
    }
    if (key === 'v') {
      // Wait for the paste event (it carries pictures and text from other programs);
      // when none arrives, paste what was copied inside the editor.
      clearTimeout(pastePending);
      pastePending = setTimeout(() => { pastePending = 0; if (clipboard) pasteClipboard(); }, 150);
      return;
    }
    if (key === 'p') {
      // Ctrl+P duplicates: pastes what was copied, or copies the selection when nothing was.
      if (clipboard) { e.preventDefault(); pasteClipboard(); return; }
      if (selectionItems().length) { e.preventDefault(); duplicateSelection(); return; }
      e.preventDefault(); window.dispatchEvent(new Event('qalam:print')); // nothing to duplicate: print the document
      return;
    }
    if (key === '=' || key === '+') { e.preventDefault(); zoomBy(1.2); return; }
    if (key === '-') { e.preventDefault(); zoomBy(1 / 1.2); return; }
    if (key === '0') { e.preventDefault(); fitWidth({ smooth: true }); return; }
    if (key === '1') { e.preventDefault(); setZoom(1, null, { smooth: true }); return; }
    if ((key === 'b' || key === 'i' || key === 'u') && !e.shiftKey && !e.altKey) {
      const its = selectionItems();
      if (its.some(i => i.block || (i.obj && i.obj.type === 'text'))) {
        e.preventDefault();
        const k = { b: 'bold', i: 'italic', u: 'underline' }[key];
        const first = its[0];
        patchSelection({ [k]: !(first.obj ? first.obj[k] : (first.block && k === 'bold' ? blockStyle(first).bold : k === 'italic' ? blockStyle(first).italic : false)) });
      }
      return;
    }
    if (key === ']' || key === '[') { if (selectionItems().length) { e.preventDefault(); reorderSelection(key === ']'); } return; }
    return;
  }

  if (viewer.editing) return;
  // Controls that use letters or arrows themselves are left alone.
  const onControl = target.closest && target.closest('select, input[type=range], input[type=number]');
  if (onControl) return;
  const onButton = target.closest && target.closest('button, a[href], summary');
  const items = selectionItems();
  if (key === 'Delete' || key === 'Backspace') {
    if (items.length) { e.preventDefault(); deleteSelection(); }
    return;
  }
  if (key === 'Escape') { select(null); setTool('select'); setMultiMode(false); return; }
  if (onButton) return;   // Enter, Space, arrows and letters act on the focused button
  if (key === 'Enter' && items.length === 1 && items[0].obj && items[0].obj.type === 'text') { e.preventDefault(); startEdit(viewer.pageViews.get(items[0].pageId), items[0].obj); return; }
  if (key === 'Enter' && items.length === 1 && items[0].obj && items[0].obj.type === 'shape' && items[0].obj.kind !== 'line') { e.preventDefault(); startShapeEdit(viewer.pageViews.get(items[0].pageId), items[0].obj); return; }
  if (key === 'Enter' && items.length === 1 && items[0].block) { e.preventDefault(); editNative(viewer.pageViews.get(items[0].pageId), items[0].block); return; }
  if (key.startsWith('Arrow') && items.some(i => i.obj)) {
    e.preventDefault();
    const step = e.shiftKey ? 10 : 1;
    for (const it of items) {
      if (!it.obj) continue;
      const o = it.obj;
      if (key === 'ArrowLeft') o.x -= step; else if (key === 'ArrowRight') o.x += step;
      else if (key === 'ArrowUp') o.y -= step; else o.y += step;
      refreshObject(viewer.pageViews.get(it.pageId), o);
    }
    nudgeGroup ||= {};
    commit({ pageIds: [...new Set(items.map(it => it.pageId))] }, { group: nudgeGroup });
    clearTimeout(nudgeTimer);
    nudgeTimer = setTimeout(flushNudge, 350);
    return;
  }
  if (key === '+' || key === '=') { zoomBy(1.2); return; }
  if (key === '-') { zoomBy(1 / 1.2); return; }
  const map = { v: 'select', t: 'text', p: 'draw', h: 'markup', r: 'shape', i: 'image', s: 'sign', l: 'link' };
  const tool = map[key && key.toLowerCase()];
  if (tool && !e.altKey) { hook('onToolKey', tool); }
}

// System clipboard: copying fills it with the text of the copied boxes (and a marker that
// identifies them); pasting accepts our own marker, pictures and plain text from other programs.
const isFieldTarget = el => isEditable(el) || (el && el.closest && el.closest('dialog'));

function onCopyEvent(e) {
  if (viewer.editing || isFieldTarget(e.target) || !clipboard || !selectionItems().length) return;
  const ds = window.getSelection();
  if (ds && !ds.isCollapsed) return;
  e.clipboardData.setData('text/plain', clipboard.text || ' ');
  e.clipboardData.setData('text/html', `<meta name="qalam-clip" content="${clipboard.id}">`);
  e.preventDefault();
}

function onPasteEvent(e) {
  if (viewer.editing || isFieldTarget(e.target) || !state.pages.length) return;
  clearTimeout(pastePending); pastePending = 0;
  const cd = e.clipboardData;
  const html = cd ? cd.getData('text/html') : '';
  const text = cd ? cd.getData('text/plain') : '';
  const mine = clipboard && ((html && html.includes(clipboard.id)) || (text && text === (clipboard.text || ' ')));
  if (mine) { e.preventDefault(); pasteClipboard(); return; }
  const file = cd && [...cd.files].find(f => f.type.startsWith('image/'));
  if (file) { e.preventDefault(); hook('onPasteImage', file); return; }
  if (text && text.trim()) { e.preventDefault(); pasteExternalText(text); return; }
  if (clipboard) { e.preventDefault(); pasteClipboard(); }
}
document.addEventListener('copy', onCopyEvent);
document.addEventListener('paste', onPasteEvent);


// ---------------------------------------------------------------------------
// Colors of the document
// ---------------------------------------------------------------------------

const rgbOf = hex => [parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16)];
const colorDist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

// The colors that carry a page: bucket the page's pixels, ignore greys and paper, merge near neighbours,
// and keep the biggest clusters that are not just the basic colors again.
function pageColors(pv) {
  const key = pv.renderKey + ':' + pv.canvas.width;
  if (pv.docColorKey === key) return pv.docColors;
  const c = pv.canvas;
  const W = 400, H = Math.max(8, Math.round(W * c.height / c.width));
  const tmp = document.createElement('canvas');
  tmp.width = W; tmp.height = H;
  const g = tmp.getContext('2d', { willReadFrequently: true });
  g.imageSmoothingEnabled = false; // real pixels only: smoothing would invent in-between colors along every text edge
  g.drawImage(c, 0, 0, W, H);
  let d;
  try { d = g.getImageData(0, 0, W, H).data; } catch { return []; }
  const buckets = new Map();
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] < 200) continue;
    const r = d[i], gr = d[i + 1], b = d[i + 2];
    const chroma = Math.max(r, gr, b) - Math.min(r, gr, b);
    if (chroma < 40) continue;
    if (Math.min(r, gr, b) > 190) continue; // pale tints and anti-aliased edges are not the document's colors
    const k = ((r >> 4) << 8) | ((gr >> 4) << 4) | (b >> 4);
    const e = buckets.get(k) || { n: 0, r: 0, g: 0, b: 0, w: 0 };
    e.n++; e.r += r; e.g += gr; e.b += b; e.w += 1 + chroma / 64;
    buckets.set(k, e);
  }
  const clusters = [];
  for (const e of [...buckets.values()].sort((a, b) => b.w - a.w)) {
    const m = [e.r / e.n, e.g / e.n, e.b / e.n];
    const hit = clusters.find(cl => colorDist(cl.c, m) < 66);
    if (hit) { hit.n += e.n; hit.w += e.w; } // the cluster keeps its heaviest bucket's color, the real ink rather than an average with its edges
    else clusters.push({ c: m, n: e.n, w: e.w });
  }
  const basics = BASIC_COLORS.map(rgbOf);
  const total = W * H;
  const out = clusters
    .filter(cl => cl.n / total >= 0.0008 && basics.every(b => colorDist(cl.c, b) > 26))
    .sort((a, b) => b.w - a.w)
    .map(cl => '#' + cl.c.map(v => Math.round(v).toString(16).padStart(2, '0')).join('').toUpperCase());
  pv.docColorKey = key;
  pv.docColors = out;
  return out;
}

// Up to `max` colors that stand out in the page being looked at (or the nearest drawn page).
export function documentColors(max = 3) {
  const order = [viewer.currentPage];
  for (let k = 1; k < state.pages.length; k++) { order.push(viewer.currentPage + k, viewer.currentPage - k); }
  for (const i of order) {
    const p = state.pages[i];
    const pv = p && viewer.pageViews.get(p.id);
    if (!pv || !pv.rendered || pv.canvas.width < 8) continue;
    const cols = pageColors(pv);
    if (cols.length) return cols.slice(0, max);
    if (i !== viewer.currentPage && Math.abs(i - viewer.currentPage) > 3) break;
  }
  return [];
}
