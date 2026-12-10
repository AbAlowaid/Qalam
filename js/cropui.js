// The crop window: the page as a picture with a frame on it, four margin fields, and a choice between
// this page and every page. All geometry is in display space (rotation applied) and turned back into the
// page's own space when applied (see crop.js).

import { state, commit } from './store.js';
import { t } from './i18n.js';
import { fullDisplay, cropDisplay, baseCropFromDisplay } from './crop.js';
import { drawSketch } from './thumbs.js';
import { toast } from './ui.js';

const $ = id => document.getElementById(id);
const MM = 25.4 / 72;                 // points to millimetres
const MIN = 24;                        // smallest frame side, in points
let page = null, full = null, rect = null, k = 1, scope = 'one';

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const round1 = v => Math.round(v * 10) / 10;

function place() {
  const box = $('cropBox');
  box.style.left = rect.x * k + 'px'; box.style.top = rect.y * k + 'px';
  box.style.width = rect.w * k + 'px'; box.style.height = rect.h * k + 'px';
  $('cropT').value = round1(rect.y * MM);
  $('cropL').value = round1(rect.x * MM);
  $('cropR').value = round1((full.w - rect.x - rect.w) * MM);
  $('cropB').value = round1((full.h - rect.y - rect.h) * MM);
}

async function paint() {
  const cv = $('cropCanvas');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const W = Math.round(full.w * k * dpr), H = Math.round(full.h * k * dpr);
  cv.style.width = full.w * k + 'px'; cv.style.height = full.h * k + 'px';
  const stage = $('cropStage');
  stage.style.width = full.w * k + 'px'; stage.style.height = full.h * k + 'px';
  if (!page.docId) {
    cv.width = W; cv.height = H;
    const g = cv.getContext('2d', { willReadFrequently: true }); g.fillStyle = '#fff'; g.fillRect(0, 0, W, H);
    drawSketch(g, page, k * dpr);
    return;
  }
  const doc = state.docs.get(page.docId);
  const pg = await doc.pdf.getPage(page.src + 1);
  const vp = pg.getViewport({ scale: k * dpr, rotation: (pg.rotate + (page.rot || 0)) % 360 });
  const buf = document.createElement('canvas');
  buf.width = Math.ceil(vp.width); buf.height = Math.ceil(vp.height);
  await pg.render({ canvasContext: buf.getContext('2d'), viewport: vp }).promise;
  cv.width = buf.width; cv.height = buf.height;
  cv.getContext('2d', { willReadFrequently: true }).drawImage(buf, 0, 0);
}

// The smallest frame that holds everything that is not paper white, with a little air around it.
function fitContent() {
  const cv = $('cropCanvas');
  const g = cv.getContext('2d', { willReadFrequently: true });
  const w = cv.width, h = cv.height;
  const d = g.getImageData(0, 0, w, h).data;
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      if (d[i + 3] > 20 && (d[i] < 244 || d[i + 1] < 244 || d[i + 2] < 244)) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
    }
  }
  if (x1 < 0) { toast(t('crop.empty'), { ms: 3000 }); return; }
  const sx = full.w / w, sy = full.h / h, pad = 8;
  const nx = clamp(x0 * sx - pad, 0, full.w), ny = clamp(y0 * sy - pad, 0, full.h);
  rect = { x: nx, y: ny, w: clamp((x1 + 1) * sx + pad, 0, full.w) - nx, h: clamp((y1 + 1) * sy + pad, 0, full.h) - ny };
  place();
}

function drag(e, mode) {
  e.preventDefault();
  const start = { x: e.clientX, y: e.clientY }, r0 = { ...rect };
  const move = ev => {
    const dx = (ev.clientX - start.x) / k, dy = (ev.clientY - start.y) / k;
    let { x, y, w, h } = r0;
    if (mode === 'move') { x = clamp(r0.x + dx, 0, full.w - r0.w); y = clamp(r0.y + dy, 0, full.h - r0.h); }
    else {
      if (mode.includes('w')) { const nx = clamp(r0.x + dx, 0, r0.x + r0.w - MIN); w = r0.x + r0.w - nx; x = nx; }
      if (mode.includes('e')) w = clamp(r0.w + dx, MIN, full.w - r0.x);
      if (mode.includes('n')) { const ny = clamp(r0.y + dy, 0, r0.y + r0.h - MIN); h = r0.y + r0.h - ny; y = ny; }
      if (mode.includes('s')) h = clamp(r0.h + dy, MIN, full.h - r0.y);
    }
    rect = { x, y, w, h };
    place();
  };
  const up = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', up); };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

function fromFields() {
  const mm = id => Math.max(0, Number($(id).value) || 0) / MM;
  let l = mm('cropL'), tp = mm('cropT'), r = mm('cropR'), b = mm('cropB');
  l = Math.min(l, full.w - MIN); tp = Math.min(tp, full.h - MIN);
  r = Math.min(r, full.w - l - MIN); b = Math.min(b, full.h - tp - MIN);
  rect = { x: l, y: tp, w: full.w - l - r, h: full.h - tp - b };
}

function setCrop(p, r) {
  const f = fullDisplay(p);
  const whole = r.x < 0.5 && r.y < 0.5 && r.w > f.w - 1 && r.h > f.h - 1;
  if (whole) delete p.crop; else p.crop = baseCropFromDisplay(p, r);
}

function apply() {
  const m = { l: rect.x, t: rect.y, r: full.w - rect.x - rect.w, b: full.h - rect.y - rect.h };
  const targets = scope === 'all' ? state.pages : [page];
  for (const p of targets) {
    if (p === page) { setCrop(p, rect); continue; }
    const f = fullDisplay(p);
    const l = Math.min(m.l, f.w - MIN), tp = Math.min(m.t, f.h - MIN);
    setCrop(p, { x: l, y: tp, w: f.w - l - Math.min(m.r, f.w - l - MIN), h: f.h - tp - Math.min(m.b, f.h - tp - MIN) });
  }
  commit({ structure: true });
  toast(t(scope === 'all' ? 'crop.doneAll' : 'crop.done'), { ms: 4000 });
}

export function resetCrop(id) {
  const p = state.pages.find(x => x.id === id);
  if (!p || !p.crop) return;
  delete p.crop;
  commit({ structure: true });
  toast(t('crop.removed'), { ms: 3000 });
}

export function initCrop() {
  const dlg = $('cropDialog');
  const scopeBox = $('cropScope');
  const buildScope = () => {
    scopeBox.replaceChildren();
    for (const [id, key] of [['one', 'crop.thisPage'], ['all', 'crop.allPages']]) {
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'btn toggle'; b.setAttribute('role', 'radio'); b.dataset.scope = id; b.textContent = t(key);
      b.setAttribute('aria-checked', String(scope === id)); b.setAttribute('aria-pressed', String(scope === id));
      b.addEventListener('click', () => { scope = id; scopeBox.querySelectorAll('button').forEach(x => { const on = x.dataset.scope === scope; x.setAttribute('aria-checked', String(on)); x.setAttribute('aria-pressed', String(on)); }); });
      scopeBox.appendChild(b);
    }
  };
  $('cropBox').addEventListener('pointerdown', e => {
    const h = e.target.closest('i');
    drag(e, h ? h.dataset.h : 'move');
  });
  for (const id of ['cropT', 'cropL', 'cropR', 'cropB']) $(id).addEventListener('input', () => { fromFields(); const box = $('cropBox'); box.style.left = rect.x * k + 'px'; box.style.top = rect.y * k + 'px'; box.style.width = rect.w * k + 'px'; box.style.height = rect.h * k + 'px'; });
  for (const id of ['cropT', 'cropL', 'cropR', 'cropB']) $(id).addEventListener('change', () => { fromFields(); place(); });
  $('cropFit').addEventListener('click', fitContent);
  $('cropReset').addEventListener('click', () => { rect = { x: 0, y: 0, w: full.w, h: full.h }; place(); });
  $('cropCancel').addEventListener('click', () => dlg.close());
  $('cropForm').addEventListener('submit', e => { e.preventDefault(); dlg.close(); apply(); });
  let pressedOutside = false;
  dlg.addEventListener('pointerdown', e => { pressedOutside = e.target === dlg; });
  dlg.addEventListener('click', e => { if (pressedOutside && e.target === dlg) dlg.close(); pressedOutside = false; });

  return async function openCrop(id) {
    page = state.pages.find(x => x.id === id);
    if (!page) return;
    full = fullDisplay(page);
    const cd = cropDisplay(page);
    rect = { x: cd.ox, y: cd.oy, w: cd.w, h: cd.h };
    scope = 'one';
    buildScope();
    const narrow = window.innerWidth <= 720;
    const maxW = narrow ? Math.min(window.innerWidth - 80, 420) : 400, maxH = Math.max(180, window.innerHeight * (narrow ? 0.3 : 0.56));
    k = Math.min(maxW / full.w, maxH / full.h);
    place();
    dlg.showModal();
    await paint();
  };
}
