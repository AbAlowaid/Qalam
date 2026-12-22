// Page thumbnails and page-level operations (rotate, delete, move, add).

import { state, on, commit, uid } from './store.js';
import { t, getLang } from './i18n.js';
import { icon } from './icons.js';
import { scrollToPage, viewer } from './viewer.js';
import { cropDisplay } from './crop.js';

let listEl;
let io;
let currentThumb;
const thumbs = new Map();

export function initThumbs(list) {
  listEl = list;
  io = new IntersectionObserver(entries => {
    for (const en of entries) if (en.isIntersecting) drawThumb(en.target);
  }, { root: listEl, rootMargin: '200px' });
  on('change', scope => {
    if (scope.structure || scope.all) renderThumbs(scope.all);
    else for (const id of scope.pageIds || []) {
      const li = thumbs.get(id);
      if (li?.dataset.sketch) invalidate(li);
    }
  });
  listEl.addEventListener('keydown', e => {
    const li = e.target.closest('.thumb');
    if (!li) return;
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      movePage(li.dataset.id, e.key === 'ArrowUp' ? -1 : 1);
    }
  });
}

// ---- Operations ----------------------------------------------------------------

export function rotatePage(id, delta) {
  const p = state.pages.find(x => x.id === id);
  if (!p) return;
  p.rot = (((p.rot || 0) + delta) % 360 + 360) % 360;
  commit({ structure: true });
}

export function deletePage(id) {
  if (state.pages.length <= 1) return false;
  const i = state.pages.findIndex(x => x.id === id);
  if (i < 0) return false;
  state.pages.splice(i, 1);
  delete state.objects[id];
  commit({ structure: true });
  return true;
}

// A copy of a page, with everything added to it, right after the original.
export function duplicatePage(id) {
  const i = state.pages.findIndex(x => x.id === id);
  if (i < 0) return null;
  const src = state.pages[i];
  const copy = { ...structuredClone(src), id: uid('p') };
  state.pages.splice(i + 1, 0, copy);
  state.objects[copy.id] = structuredClone(state.objects[id] || []).map(o => ({ ...o, id: uid() }));
  commit({ structure: true });
  return copy;
}

export function movePage(id, delta) {
  const i = state.pages.findIndex(x => x.id === id);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= state.pages.length) return;
  const [p] = state.pages.splice(i, 1);
  state.pages.splice(j, 0, p);
  commit({ structure: true });
  requestAnimationFrame(() => listEl.querySelector(`[data-id="${id}"] .thumb-btn`)?.focus());
}

export function moveTo(id, index) {
  const i = state.pages.findIndex(x => x.id === id);
  if (i < 0) return;
  const [p] = state.pages.splice(i, 1);
  state.pages.splice(Math.max(0, Math.min(index, state.pages.length)), 0, p);
  commit({ structure: true });
}

export function addBlankAfter(index) {
  const ref = state.pages[Math.max(0, Math.min(index, state.pages.length - 1))];
  const rd = ref ? cropDisplay(ref) : null; // a new page is as big as the visible part of its neighbour
  const p = { id: uid('p'), docId: null, src: null, rot: 0, w: rd ? rd.w : 595.28, h: rd ? rd.h : 841.89 };
  state.pages.splice(index + 1, 0, p);
  state.objects[p.id] = [];
  commit({ structure: true });
  return p;
}

// ---- Rendering ---------------------------------------------------------------------

function btn(name, label, action) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'btn icon-btn';
  b.innerHTML = icon(name);
  b.setAttribute('aria-label', label);
  b.title = label;
  b.addEventListener('click', ev => { ev.stopPropagation(); action(); });
  return b;
}

function invalidate(li) {
  const cv = li.querySelector('canvas');
  delete cv.dataset.drawn;
  io.unobserve(li);
  io.observe(li);
}

export function renderThumbs(refreshSketches = false) {
  // Reconcile in place. Rebuilding seven action buttons per page used to
  // discard keyboard focus and redraw the entire strip on a single rotation.
  const removed = new Set(thumbs.keys());
  let next = listEl.firstElementChild;
  state.pages.forEach((p, i) => {
    let li = thumbs.get(p.id);
    removed.delete(p.id);
    if (!li) {
      li = document.createElement('li');
      li.className = 'thumb';
      li.dataset.id = p.id;
      li.draggable = true;
      const open = document.createElement('button');
      open.type = 'button'; open.className = 'thumb-btn';
      const cv = document.createElement('canvas');
      cv.className = 'thumb-img';
      open.appendChild(cv);
      const num = document.createElement('span');
      num.className = 'thumb-num';
      const acts = document.createElement('div');
      acts.className = 'thumb-actions';
      li.append(open, num, acts);
      open.addEventListener('click', () => scrollToPage(state.pages.findIndex(x => x.id === li.dataset.id)));
      li.addEventListener('dragstart', e => { li.classList.add('dragging'); e.dataTransfer.setData('text/plain', li.dataset.id); e.dataTransfer.effectAllowed = 'move'; });
      li.addEventListener('dragend', () => { li.classList.remove('dragging'); clearDrop(); });
      li.addEventListener('dragover', e => {
        if (!e.dataTransfer.types.includes('text/plain')) return;
        e.preventDefault();
        const r = li.getBoundingClientRect();
        const before = e.clientY < r.top + r.height / 2;
        clearDrop();
        li.classList.add(before ? 'drag-over-before' : 'drag-over-after');
      });
      li.addEventListener('dragleave', () => { li.classList.remove('drag-over-before', 'drag-over-after'); });
      li.addEventListener('drop', e => {
        e.preventDefault();
        const id = e.dataTransfer.getData('text/plain');
        const r = li.getBoundingClientRect();
        const before = e.clientY < r.top + r.height / 2;
        clearDrop();
        const target = state.pages.findIndex(x => x.id === li.dataset.id);
        const from = state.pages.findIndex(x => x.id === id);
        if (from < 0 || target < 0 || id === li.dataset.id) return;
        let idx = before ? target : target + 1;
        if (from < idx) idx -= 1;
        moveTo(id, idx);
      });
      thumbs.set(p.id, li);
      if (!p.docId) li.dataset.sketch = 'true';
    }
    if (next !== li) listEl.insertBefore(li, next);
    else next = li.nextElementSibling;
    const acts = li.querySelector('.thumb-actions');
    const label = t('pageN', { n: i + 1 });
    const num = li.querySelector('.thumb-num');
    if (num.textContent !== label) {
      num.textContent = label;
      li.querySelector('.thumb-btn').setAttribute('aria-label', label);
    }
    if (acts.dataset.locale !== getLang()) {
      acts.dataset.locale = getLang();
      acts.replaceChildren(
      btn('rotateLeft', t('rotatePageLeft'), () => rotatePage(p.id, -90)),
      btn('rotate', t('rotatePageRight'), () => rotatePage(p.id, 90)),
      btn('copy', t('duplicatePage'), () => { const c = duplicatePage(p.id); if (c) { window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('pageDuplicated') } })); requestAnimationFrame(() => scrollToPage(state.pages.findIndex(x => x.id === c.id), { smooth: true })); } }),
      btn('crop', t('crop.title'), () => window.dispatchEvent(new CustomEvent('qalam:crop', { detail: { id: p.id } }))),
      btn('up', t('movePageUp'), () => movePage(p.id, -1)),
      btn('down', t('movePageDown'), () => movePage(p.id, 1)),
      btn('trash', t('deletePage'), () => { if (!deletePage(p.id)) window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('lastPage') } })); else window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('pageDeleted') } })); }),
      );
      acts.lastChild.classList.add('danger');
    }
    if (acts.children[4].disabled !== (i === 0)) acts.children[4].disabled = i === 0;
    if (acts.children[5].disabled !== (i === state.pages.length - 1)) acts.children[5].disabled = i === state.pages.length - 1;
    // canvas box size (draw lazily)
    const cv = li.querySelector('canvas');
    const key = `${p.docId}:${p.src}:${p.rot}:${p.crop ? [p.crop.x, p.crop.y, p.crop.w, p.crop.h].join(',') : ''}`;
    if (key !== cv.dataset.key) {
      const d = cropDisplay(p);
      cv.style.width = '120px';
      cv.style.height = Math.round(120 * d.h / d.w) + 'px';
      cv.dataset.key = key;
      invalidate(li);
    } else if (!p.docId && refreshSketches) invalidate(li);
  });
  for (const id of removed) {
    const li = thumbs.get(id);
    io.unobserve(li);
    li.remove();
    thumbs.delete(id);
  }
  markCurrent(viewer.currentPage);
}

function clearDrop() { listEl.querySelectorAll('.drag-over-before, .drag-over-after').forEach(n => n.classList.remove('drag-over-before', 'drag-over-after')); }

// A small stand-in for pages built from objects only (blank or converted pages): fills, outlines,
// pictures, and a bar per line of text.
export function drawSketch(g, p, k) {
  const objs = state.objects[p.id] || [];
  g.save();
  g.scale(k, k);
  for (const o of objs) {
    g.save();
    if (o.rot) { g.translate(o.x + o.w / 2, o.y + o.h / 2); g.rotate(o.rot * Math.PI / 180); g.translate(-o.w / 2 - o.x, -o.h / 2 - o.y); }
    if (o.type === 'shape') {
      if (o.fill) { g.fillStyle = o.fill; g.fillRect(o.x, o.y, o.w, o.h); }
      if (o.stroke && o.width) { g.strokeStyle = o.stroke; g.lineWidth = Math.max(o.width, 1 / k); g.strokeRect(o.x, o.y, o.w, o.h); }
    } else if (o.type === 'image') {
      const a = state.assets.get(o.asset);
      g.fillStyle = '#d9d6cc'; g.fillRect(o.x, o.y, o.w, o.h);
      if (a && a.thumb) g.drawImage(a.thumb, o.x, o.y, o.w, o.h);
    } else if (o.type === 'text' && o.text) {
      const pitch = o.size * (o.lineHeight || 1.2);
      const rows = Math.max(1, Math.round((o.h || pitch) / pitch));
      const lines = o.text.split('\n');
      g.fillStyle = o.color || '#000'; g.globalAlpha = 0.55;
      const th = Math.max(o.size * 0.42, 1.2 / k);
      for (let i = 0; i < rows; i++) {
        const last = i === rows - 1;
        const len = (lines.length > 1 ? (lines[i] || '').length : o.text.length) || 1;
        const w = Math.min(o.w, last && rows > 1 ? o.w * 0.6 : (rows === 1 ? Math.min(o.w, len * o.size * 0.5) : o.w));
        const x = o.dir === 'rtl' || o.align === 'right' ? o.x + o.w - w : o.align === 'center' ? o.x + (o.w - w) / 2 : o.x;
        g.fillRect(x, o.y + i * pitch + (pitch - th) / 2, w, th);
      }
    } else if (o.type === 'path' && o.pts && o.pts.length > 1) {
      g.strokeStyle = o.stroke || '#000'; g.lineWidth = Math.max(o.width || 1, 1 / k); g.beginPath();
      o.pts.forEach((q, i) => (i ? g.lineTo(o.x + q[0], o.y + q[1]) : g.moveTo(o.x + q[0], o.y + q[1]))); g.stroke();
    }
    g.restore();
  }
  g.restore();
}

async function drawThumb(li) {
  const p = state.pages.find(x => x.id === li.dataset.id);
  if (!p) return;
  const cv = li.querySelector('canvas');
  const key = cv.dataset.key;
  if (cv.dataset.drawn === key) return; // remembered on the canvas itself, so a rebuilt list (another tab) always redraws
  cv.dataset.drawn = key;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const d = cropDisplay(p);
  const scale = Math.min((120 / d.w) * dpr, 4000 / Math.max(p.w, p.h));
  if (!p.docId) {
    cv.width = Math.round(d.w * scale); cv.height = Math.round(d.h * scale);
    const g = cv.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, cv.width, cv.height);
    if (p.crop) g.translate(-d.ox * scale, -d.oy * scale);
    if (p.rot === 90) g.translate(p.h * scale, 0);
    else if (p.rot === 180) g.translate(p.w * scale, p.h * scale);
    else if (p.rot === 270) g.translate(0, p.w * scale);
    if (p.rot) g.rotate(p.rot * Math.PI / 180);
    drawSketch(g, p, scale);
    return;
  }
  const doc = state.docs.get(p.docId);
  if (!doc) return;
  let pg;
  try { pg = await doc.pdf.getPage(p.src + 1); } catch { return; } // the document may have closed
  if (!li.isConnected || cv.dataset.key !== key) return;
  const vp = pg.getViewport({ scale, rotation: (pg.rotate + (p.rot || 0)) % 360 });
  const buf = document.createElement('canvas');
  buf.width = Math.ceil(vp.width); buf.height = Math.ceil(vp.height);
  try { await pg.render({ canvasContext: buf.getContext('2d'), viewport: vp }).promise; } catch { return; }
  if (!li.isConnected || cv.dataset.key !== key) return;
  cv.width = Math.max(1, Math.round(d.w * scale)); cv.height = Math.max(1, Math.round(d.h * scale));
  cv.getContext('2d').drawImage(buf, d.ox * scale, d.oy * scale, cv.width, cv.height, 0, 0, cv.width, cv.height);
}

export function markCurrent(index) {
  if (!listEl) return;
  const next = listEl.children[index];
  if (currentThumb === next) return;
  currentThumb?.removeAttribute('aria-current');
  currentThumb = next;
  currentThumb?.setAttribute('aria-current', 'true');
}

export function scrollThumbIntoView(index) {
  const li = listEl && listEl.children[index];
  if (li) li.scrollIntoView({ block: 'nearest' });
}
