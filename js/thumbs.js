// Page thumbnails and page-level operations (rotate, delete, move, add).

import { state, on, commit, uid } from './store.js';
import { t } from './i18n.js';
import { icon } from './icons.js';
import { scrollToPage, viewer } from './viewer.js';

let listEl;
let io;
const rendered = new Map(); // pageId -> key

export function initThumbs(list) {
  listEl = list;
  io = new IntersectionObserver(entries => {
    for (const en of entries) if (en.isIntersecting) drawThumb(en.target);
  }, { root: listEl, rootMargin: '200px' });
  on('change', scope => { if (scope.structure || scope.all) renderThumbs(); });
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
  const p = { id: uid('p'), docId: null, src: null, rot: 0, w: ref ? (ref.rot % 180 ? ref.h : ref.w) : 595.28, h: ref ? (ref.rot % 180 ? ref.w : ref.h) : 841.89 };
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

export function renderThumbs() {
  const old = new Map([...listEl.children].map(li => [li.dataset.id, li]));
  const frag = document.createDocumentFragment();
  state.pages.forEach((p, i) => {
    let li = old.get(p.id);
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
      io.observe(li);
    }
    li.querySelector('.thumb-num').textContent = t('pageN', { n: i + 1 });
    li.querySelector('.thumb-btn').setAttribute('aria-label', t('pageN', { n: i + 1 }));
    const acts = li.querySelector('.thumb-actions');
    acts.replaceChildren(
      btn('rotateLeft', t('rotatePageLeft'), () => rotatePage(p.id, -90)),
      btn('rotate', t('rotatePageRight'), () => rotatePage(p.id, 90)),
      btn('up', t('movePageUp'), () => movePage(p.id, -1)),
      btn('down', t('movePageDown'), () => movePage(p.id, 1)),
      btn('trash', t('deletePage'), () => { if (!deletePage(p.id)) window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('lastPage') } })); else window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('pageDeleted') } })); }),
    );
    acts.lastChild.classList.add('danger');
    acts.children[2].disabled = i === 0;
    acts.children[3].disabled = i === state.pages.length - 1;
    // canvas box size (draw lazily)
    const cv = li.querySelector('canvas');
    const d = p.rot % 180 === 0 ? { w: p.w, h: p.h } : { w: p.h, h: p.w };
    const tw = 120, th = Math.round(tw * d.h / d.w);
    cv.style.width = tw + 'px'; cv.style.height = th + 'px';
    cv.dataset.key = `${p.docId}:${p.src}:${p.rot}`;
    li.dataset.pageid = p.id;
    frag.appendChild(li);
  });
  listEl.replaceChildren(frag);
  // anything whose key changed needs a redraw
  for (const li of listEl.children) {
    const cv = li.querySelector('canvas');
    if (rendered.get(li.dataset.id) !== cv.dataset.key) { cv.width = 1; cv.height = 1; io.unobserve(li); io.observe(li); }
  }
  markCurrent(viewer.currentPage);
}

function clearDrop() { listEl.querySelectorAll('.drag-over-before, .drag-over-after').forEach(n => n.classList.remove('drag-over-before', 'drag-over-after')); }

async function drawThumb(li) {
  const p = state.pages.find(x => x.id === li.dataset.id);
  if (!p) return;
  const cv = li.querySelector('canvas');
  const key = cv.dataset.key;
  if (rendered.get(p.id) === key) return;
  rendered.set(p.id, key);
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const d = p.rot % 180 === 0 ? { w: p.w, h: p.h } : { w: p.h, h: p.w };
  const scale = (120 / d.w) * dpr;
  if (!p.docId) {
    cv.width = Math.round(d.w * scale); cv.height = Math.round(d.h * scale);
    const g = cv.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, cv.width, cv.height);
    return;
  }
  const doc = state.docs.get(p.docId);
  if (!doc) return;
  const pg = await doc.pdf.getPage(p.src + 1);
  const vp = pg.getViewport({ scale, rotation: (pg.rotate + (p.rot || 0)) % 360 });
  const buf = document.createElement('canvas');
  buf.width = Math.ceil(vp.width); buf.height = Math.ceil(vp.height);
  try { await pg.render({ canvasContext: buf.getContext('2d'), viewport: vp }).promise; } catch { return; }
  if (cv.dataset.key !== key) return;
  cv.width = buf.width; cv.height = buf.height;
  cv.getContext('2d').drawImage(buf, 0, 0);
}

export function markCurrent(index) {
  if (!listEl) return;
  [...listEl.children].forEach((li, i) => {
    if (i === index) { li.setAttribute('aria-current', 'true'); } else li.removeAttribute('aria-current');
  });
}

export function scrollThumbIntoView(index) {
  const li = listEl && listEl.children[index];
  if (li) li.scrollIntoView({ block: 'nearest' });
}
