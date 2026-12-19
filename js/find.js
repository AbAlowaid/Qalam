// Find in document: a small bar, matches highlighted on the pages, next and previous.
// Searches the document's own text (as the editor reads it) and the text you added.

import { state, objectsOf, on } from './store.js';
import { t, formatNumber, onLang } from './i18n.js';
import { icon } from './icons.js';
import { viewer, loadPageText, isBlockReplaced, endEdit, replaceMatches } from './viewer.js';
import { cssStack, ensureStyleReady } from './fonts.js';
import { findAll } from './search.js';

const $ = id => document.getElementById(id);
const ctx = document.createElement('canvas').getContext('2d');

let hits = [];       // { pv, rects: [{x,y,w,h,rot}], els: [] }
let cur = -1;
let token = 0;
let timer = 0;
let lastQuery = '';
let busy = false;

// Fraction of the line's width that lies before character i, measured from the line's start edge.
function fraction(text, i, fm, dir) {
  if (i <= 0) return 0;
  if (i >= text.length) return 1;
  ctx.font = `${fm.bold ? 700 : 400} ${fm.italic ? 'italic ' : ''}100px ${cssStack(fm.family)}`;
  ctx.direction = dir;
  const full = ctx.measureText(text).width;
  if (!full) return i / text.length;
  return Math.min(1, Math.max(0, ctx.measureText(text.slice(0, i)).width / full));
}

async function blockRects(b, start, end) {
  const fm = b.fontMatch || { family: 'arimo', bold: false, italic: false };
  await ensureStyleReady(fm.family, fm.bold, fm.italic);
  const rects = [];
  let off = 0;
  for (const ln of b.lines) {
    const ls = off, le = off + ln.text.length;
    off = le + 1; // the space joining lines
    const a = Math.max(start, ls), z = Math.min(end, le);
    if (z <= a) continue;
    const f0 = fraction(ln.text, a - ls, fm, b.dir), f1 = fraction(ln.text, z - ls, fm, b.dir);
    const x = b.dir === 'rtl' ? ln.x + (1 - f1) * ln.w : ln.x + f0 * ln.w;
    rects.push({ x: x - 1, y: ln.y - ln.size * 0.92, w: Math.max(3, (f1 - f0) * ln.w) + 2, h: ln.size * 1.2 });
  }
  return rects;
}

function clearMarks() {
  for (const pv of viewer.pageViews.values()) if (pv.findLayer) pv.findLayer.replaceChildren();
}

async function run(query) {
  const my = ++token;
  clearMarks();
  hits = []; cur = -1;
  lastQuery = query;
  if (!query.trim()) { render(); return; }
  render();
  setCount(t('find.searching'));
  const found = [];
  for (const p of state.pages) {
    const pv = viewer.pageViews.get(p.id);
    if (!pv) continue;
    if (p.docId && !pv.blocks) { try { await loadPageText(pv); } catch { /* unreadable page */ } }
    if (my !== token) return;
    for (const b of pv.blocks || []) {
      if (b.corrupt || isBlockReplaced(pv, b)) continue;
      const text = b.text;
      for (const m of findAll(text, query)) found.push({ pv, kind: 'block', b, m, text });
    }
    for (const o of objectsOf(p.id)) {
      if ((o.type === 'text' || o.type === 'shape') && o.text) {
        for (const m of findAll(o.text, query)) found.push({ pv, kind: 'obj', o, m, text: o.text });
      }
    }
  }
  if (my !== token) return;
  for (const h of found) {
    if (h.kind === 'block') h.rects = await blockRects(h.b, h.m.start, h.m.end);
    else h.rects = [{ x: h.o.x, y: h.o.y, w: h.o.w, h: h.o.h, rot: h.o.rot || 0 }];
    if (my !== token) return;
  }
  hits = found;
  paint();
  if (hits.length) go(0, { fromRun: true });
  render();
}

function paint() {
  clearMarks();
  for (const h of hits) {
    h.els = [];
    for (const r of h.rects) {
      const d = document.createElement('div');
      d.className = 'find-hit';
      d.style.cssText = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;` + (r.rot ? `transform:rotate(${r.rot}deg);` : '');
      h.pv.findLayer.appendChild(d);
      h.els.push(d);
    }
  }
}

function go(i, { fromRun = false } = {}) {
  if (!hits.length) return;
  if (cur >= 0 && hits[cur]) hits[cur].els.forEach(e => e.classList.remove('cur'));
  cur = (i + hits.length) % hits.length;
  const h = hits[cur];
  h.els.forEach(e => e.classList.add('cur'));
  const el = h.els[0];
  if (el) {
    const ws = $('workspace'), wr = ws.getBoundingClientRect(), er = el.getBoundingClientRect();
    const margin = 90;
    let dy = 0, dx = 0;
    if (er.top < wr.top + margin || er.bottom > wr.bottom - margin) dy = er.top - wr.top - wr.height * 0.35;
    if (er.left < wr.left + 30 || er.right > wr.right - 30) dx = er.left - wr.left - wr.width * 0.3;
    if (dy || dx) ws.scrollBy({ top: dy, left: dx, behavior: fromRun || matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  }
  render();
}

function setCount(text) { $('findCount').textContent = text; }
function render() {
  const q = $('findInput').value.trim();
  if (!q) { setCount(''); }
  else if (!hits.length) setCount(t('find.none'));
  else setCount(t('find.count', { n: formatNumber(cur + 1), total: formatNumber(hits.length) }));
  $('findPrev').disabled = $('findNext').disabled = hits.length < 1;
  const stale = busy || $('findInput').value !== lastQuery || !hits.length;
  $('replaceOne').disabled = stale || !!hits[cur]?.b?.corrupt;
  $('replaceAll').disabled = stale || hits.every(h => h.b?.corrupt);
  $('findBar').dataset.empty = String(!!q && !hits.length);
}

export function openFind() {
  if (!state.pages.length) return;
  const bar = $('findBar');
  endEdit();
  const wasHidden = bar.hidden;
  bar.hidden = false;
  const input = $('findInput');
  input.focus(); input.select();
  if (wasHidden && input.value.trim()) run(input.value);
}

export function closeFind() {
  const bar = $('findBar');
  if (bar.hidden) return;
  bar.hidden = true;
  token++;
  clearTimeout(timer);
  clearMarks();
  hits = []; cur = -1;
}

export function initFind() {
  $('findPrev').innerHTML = icon('up');
  $('findNext').innerHTML = icon('down');
  $('findClose').innerHTML = icon('close');
  const row = $('replaceRow');
  $('findToggle').onclick = () => {
    row.hidden = !row.hidden;
    $('findToggle').setAttribute('aria-expanded', String(!row.hidden));
    $(row.hidden || !$('findInput').value ? 'findInput' : 'replaceInput').focus();
  };
  const replace = async all => {
    if (busy || $('findInput').value !== lastQuery || !hits.length) return;
    busy = true;
    render();
    const matches = all ? hits : [hits[cur]];
    const session = token;
    try {
      const count = await replaceMatches(matches, $('replaceInput').value, () => token === session);
      if (count) window.dispatchEvent(new CustomEvent('qalam:toast', { detail: { text: t('find.replaced', { n: formatNumber(count) }), ms: 2400 } }));
    } finally {
      busy = false;
      clearTimeout(timer);
      if (!$('findBar').hidden) run($('findInput').value);
    }
  };
  $('replaceAll').onclick = () => replace(true);
  $('replaceOne').onclick = () => replace(false);
  $('replaceInput').onkeydown = e => {
    if (e.key === 'Enter') { e.preventDefault(); $('replaceOne').click(); }
  };
  $('findBar').addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.stopPropagation(); closeFind(); }
  });
  window.addEventListener('qalam:shell', closeFind);
  const input = $('findInput');
  input.addEventListener('input', () => { token++; render(); clearTimeout(timer); timer = setTimeout(() => run(input.value), 180); });
  input.addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); clearTimeout(timer); if (input.value !== lastQuery) run(input.value); else go(cur + (e.shiftKey ? -1 : 1)); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeFind(); }
  });
  $('findNext').addEventListener('click', () => go(cur + 1));
  $('findPrev').addEventListener('click', () => go(cur - 1));
  $('findClose').addEventListener('click', closeFind);
  window.addEventListener('keydown', e => {
    if (document.querySelector('dialog[open]')) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
      if (!state.pages.length) return;
      e.preventDefault(); openFind();
    } else if (e.key === 'F3' && !$('findBar').hidden) { e.preventDefault(); go(cur + (e.shiftKey ? -1 : 1)); }
  }, true);
  // Edits change what there is to find.
  on('change', () => { if (!$('findBar').hidden && input.value.trim()) { token++; hits = []; cur = -1; clearMarks(); render(); clearTimeout(timer); timer = setTimeout(() => run(input.value), 400); } });
  onLang(() => render());
}
