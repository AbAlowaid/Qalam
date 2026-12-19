// Signature dialog: draw, type or upload a signature, keep it on this device.
// Drawn and typed signatures retain their vector paths. Uploaded images remain PNGs.

import { t, getLang } from './i18n.js';
import { historyDirection } from './edit-history.js';
import { icon } from './icons.js';
import { drawnSignature, typedSignature, signaturePreview } from './signature.js';
import { SIGNATURE_FONTS, ensureSignatureFont, ARABIC_RE } from './fonts.js';

const INK = '#12233B';
const STORE_KEY = 'qalam.signatures';
const MAX_SAVED = 6;

const $ = id => document.getElementById(id);

function loadSaved() {
  try { return JSON.parse(localStorage.getItem(STORE_KEY) || '[]').filter(s => s && s.url && s.w && s.h); } catch { return []; }
}
function storeSaved(list) {
  try { localStorage.setItem(STORE_KEY, JSON.stringify(list.slice(0, MAX_SAVED))); } catch { /* storage full or blocked */ }
}

// Crop transparent margins and return { canvas, w, h }, or null when nothing is drawn.
function trim(canvas, pad = 6) {
  const w = canvas.width, h = canvas.height;
  const d = canvas.getContext('2d').getImageData(0, 0, w, h).data;
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    if (d[(y * w + x) * 4 + 3] > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  }
  if (x1 < 0) return null;
  x0 = Math.max(0, x0 - pad); y0 = Math.max(0, y0 - pad); x1 = Math.min(w - 1, x1 + pad); y1 = Math.min(h - 1, y1 + pad);
  const out = document.createElement('canvas');
  out.width = x1 - x0 + 1; out.height = y1 - y0 + 1;
  out.getContext('2d').drawImage(canvas, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
  return out;
}

const toBytes = canvas => new Promise((res, rej) => canvas.toBlob(b => {
  if (!b) return rej(new Error('encode failed'));
  b.arrayBuffer().then(buf => res(new Uint8Array(buf)), rej);
}, 'image/png'));

export function initSignDialog(onPlace, toast) {
  const dlg = $('signDialog'), pad = $('signPad'), ctx = pad.getContext('2d', { willReadFrequently: true });
  const tabs = ['Draw', 'Type', 'Upload'].map(n => ({ name: n.toLowerCase(), tab: $('tab' + n), panel: $('panel' + n) }));
  let active = 'draw';
  let strokes = [];
  let ink = INK, drawWidth = 4, typeWidth = 0;
  const colorInput = $('signColor'), widthInput = $('signWidth');
  const syncInk = () => {
    colorInput.value = ink;
    widthInput.min = active === 'type' ? '0' : '1';
    widthInput.max = active === 'type' ? '10' : '18';
    widthInput.step = '0.5';
    widthInput.value = active === 'type' ? typeWidth : drawWidth;
    $('signWidthValue').textContent = widthInput.value;
    $('signInkControls').style.visibility = active === 'upload' ? 'hidden' : '';
    $('signInkControls').inert = active === 'upload';
  };
  // The drawing has its own undo history: one step per stroke (or per Clear).
  let hist = [], hi = 0, drawing = false;
  const tabsEl = dlg.querySelector('.tabs'), stage = dlg.querySelector('.tab-stage');
  const undoBtn = $('signUndo'), redoBtn = $('signRedo');
  const syncHistory = () => {
    const onDraw = active === 'draw', onType = active === 'type';
    undoBtn.disabled = onDraw ? hi <= 0 : !onType;
    redoBtn.disabled = onDraw ? hi >= hist.length - 1 : !onType;
  };
  const snapshot = () => {
    const next = { strokes: structuredClone(strokes), ink, width: drawWidth };
    if (JSON.stringify(hist[hi]) === JSON.stringify(next)) return;
    hist = hist.slice(0, hi + 1);
    hist.push(next); hi = hist.length - 1; syncHistory();
  };
  const goHistory = to => {
    if (to < 0 || to >= hist.length) return;
    hi = to;
    strokes = structuredClone(hist[hi].strokes);
    ink = hist[hi].ink;
    drawWidth = hist[hi].width;
    redraw(); syncInk(); syncHistory();
  };
  const textHistory = cmd => { textIn.focus(); document.execCommand(cmd); renderStyles(); };
  const undo = () => { if (active === 'draw') goHistory(hi - 1); else if (active === 'type') textHistory('undo'); };
  const redo = () => { if (active === 'draw') goHistory(hi + 1); else if (active === 'type') textHistory('redo'); };
  let typedStyle = null;
  let uploaded = null; // { canvas }

  // ---- tabs ----
  function showTab(name, focus) {
    const from = tabs.findIndex(x => x.name === active), to = tabs.findIndex(x => x.name === name);
    const sign = (to > from ? 1 : -1) * (document.documentElement.dir === 'rtl' ? -1 : 1);
    stage.style.setProperty('--from', (to === from ? 0 : sign * 26) + 'px'); // the new panel slides in from the side it came from
    tabsEl.style.setProperty('--ti', String(to));
    active = name;
    for (const x of tabs) {
      const on = x.name === name;
      x.tab.setAttribute('aria-selected', String(on));
      x.tab.tabIndex = on ? 0 : -1;
      x.panel.hidden = !on;
      if (on && focus) x.tab.focus();
    }
    syncInk();
    if (name === 'type') renderStyles();
    else if (name === 'draw') redraw();
    syncHistory();
  }
  tabs.forEach((x, i) => {
    x.tab.addEventListener('click', () => showTab(x.name));
    x.tab.addEventListener('keydown', e => {
      const k = e.key;
      const rtl = document.documentElement.dir === 'rtl';
      let j = null;
      if (k === (rtl ? 'ArrowLeft' : 'ArrowRight')) j = (i + 1) % tabs.length;
      else if (k === (rtl ? 'ArrowRight' : 'ArrowLeft')) j = (i + tabs.length - 1) % tabs.length;
      else if (k === 'Home') j = 0; else if (k === 'End') j = tabs.length - 1;
      if (j !== null) { e.preventDefault(); showTab(tabs[j].name, true); }
    });
  });

  // ---- draw ----
  function redraw() {
    ctx.clearRect(0, 0, pad.width, pad.height);
    ctx.strokeStyle = ink; ctx.fillStyle = ink; ctx.lineWidth = drawWidth; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    for (const s of strokes) {
      if (s.length === 1) { ctx.beginPath(); ctx.arc(s[0][0], s[0][1], drawWidth / 2, 0, Math.PI * 2); ctx.fill(); continue; }
      ctx.beginPath();
      ctx.moveTo(s[0][0], s[0][1]);
      for (let i = 1; i < s.length - 1; i++) {
        const mx = (s[i][0] + s[i + 1][0]) / 2, my = (s[i][1] + s[i + 1][1]) / 2;
        ctx.quadraticCurveTo(s[i][0], s[i][1], mx, my);
      }
      const l = s[s.length - 1];
      ctx.lineTo(l[0], l[1]);
      ctx.stroke();
    }
  }
  const refreshInk = () => {
    syncInk();
    if (active === 'draw') redraw();
    else applyTypedInk();
  };
  colorInput.addEventListener('input', () => { ink = colorInput.value; refreshInk(); });
  widthInput.addEventListener('input', () => {
    if (active === 'draw') drawWidth = Number(widthInput.value);
    else typeWidth = Number(widthInput.value);
    refreshInk();
  });
  for (const control of [colorInput, widthInput]) {
    control.addEventListener('change', () => { if (active === 'draw') snapshot(); });
  }
  const padPoint = e => {
    const r = pad.getBoundingClientRect();
    return [(e.clientX - r.left) * pad.width / r.width, (e.clientY - r.top) * pad.height / r.height];
  };
  pad.addEventListener('pointerdown', e => {
    e.preventDefault();
    if (drawing) return;
    pad.setPointerCapture(e.pointerId);
    strokes.push([padPoint(e)]);
    drawing = true;
    redraw();
  });
  pad.addEventListener('pointermove', e => {
    if (!pad.hasPointerCapture(e.pointerId)) return;
    const s = strokes[strokes.length - 1];
    const p = padPoint(e), l = s[s.length - 1];
    if (Math.hypot(p[0] - l[0], p[1] - l[1]) < 1.5) return;
    s.push(p);
    redraw();
  });
  const endStroke = () => { if (drawing) { drawing = false; snapshot(); } };
  pad.addEventListener('pointerup', endStroke);
  pad.addEventListener('pointercancel', endStroke);
  $('signClear').addEventListener('click', () => { if (!strokes.length) return; strokes = []; redraw(); snapshot(); });
  undoBtn.addEventListener('click', undo);
  redoBtn.addEventListener('click', redo);
  // Ctrl+Z and Ctrl+Y work on the drawing; in the name field the field's own history is used.
  dlg.addEventListener('keydown', e => {
    if (active !== 'draw') return;
    const direction = historyDirection(e);
    if (!direction) return;
    e.preventDefault();
    if (direction < 0) undo(); else redo();
  });

  // ---- type ----
  const textIn = $('signText'), stylesEl = $('signStyles');
  function applyTypedInk() {
    stylesEl.style.setProperty('--sign-color', ink);
    stylesEl.style.setProperty('--sign-outline', (typeWidth * 28 / 120) + 'px');
  }
  let styleGeneration = 0;
  async function renderStyles() {
    const generation = ++styleGeneration;
    const text = textIn.value.trim() || t('sign.namePh');
    const script = sigScript();
    document.querySelectorAll('#sigScript button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.script === script)));
    const ids = SIGNATURE_FONTS.filter(f => f.script === script).map(f => f.id);
    if (!ids.includes(typedStyle)) typedStyle = ids[0];
    await Promise.all(ids.map(ensureSignatureFont));
    if (generation !== styleGeneration) return;
    applyTypedInk();
    stylesEl.replaceChildren();
    for (const id of ids) {
      const f = SIGNATURE_FONTS.find(x => x.id === id);
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'sign-style'; b.setAttribute('role', 'radio');
      b.setAttribute('aria-checked', String(id === typedStyle));
      b.style.fontFamily = `"${f.css}", cursive`;
      b.textContent = text;
      if (ARABIC_RE.test(text)) b.dir = 'rtl';
      b.setAttribute('aria-label', f.css);
      b.addEventListener('click', () => { typedStyle = id; renderStyles(); });
      stylesEl.appendChild(b);
    }
  }
  // Latin or Arabic letterforms: follows what is typed, and the person can switch.
  let scriptPick = null;
  const sigScript = () => {
    if (scriptPick) return scriptPick;
    const v = textIn.value.trim();
    if (v) return ARABIC_RE.test(v) ? 'arabic' : 'latin';
    return getLang() === 'ar' ? 'arabic' : 'latin';
  };
  document.querySelectorAll('#sigScript button').forEach(b => b.addEventListener('click', () => { scriptPick = b.dataset.script; renderStyles(); }));
  textIn.addEventListener('input', () => { scriptPick = null; renderStyles(); });

  // ---- upload ----
  $('signPick').addEventListener('click', () => $('signInput').click());
  $('signInput').addEventListener('change', async e => {
    const file = e.target.files[0];
    e.target.value = '';
    if (!file) return;
    try {
      const bmp = await createImageBitmap(file);
      const k = Math.min(1, 900 / Math.max(bmp.width, bmp.height));
      const c = document.createElement('canvas');
      c.width = Math.max(1, Math.round(bmp.width * k)); c.height = Math.max(1, Math.round(bmp.height * k));
      c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height);
      uploaded = trim(c) || c;
      const img = new Image();
      img.alt = '';
      img.src = uploaded.toDataURL('image/png');
      $('signUploadPreview').replaceChildren(img);
    } catch { toast(t('imageFail'), { error: true }); }
  });

  // ---- saved ----
  function renderSaved() {
    const list = loadSaved();
    $('savedSigs').hidden = !list.length;
    const box = $('savedList');
    box.replaceChildren();
    list.forEach((s, i) => {
      const item = document.createElement('div');
      item.className = 'saved-item';
      const use = document.createElement('button');
      use.type = 'button'; use.className = 'use';
      use.setAttribute('aria-label', t('sign.use'));
      const img = new Image(); img.alt = ''; img.src = s.url;
      use.appendChild(img);
      use.addEventListener('click', async () => {
        if (s.signature) {
          dlg.close();
          onPlace({ signature: s.signature });
          return;
        }
        const bytes = await (await fetch(s.url)).arrayBuffer();
        dlg.close();
        onPlace({ bytes: new Uint8Array(bytes), w: s.w, h: s.h });
      });
      const rm = document.createElement('button');
      rm.type = 'button'; rm.className = 'rm';
      rm.setAttribute('aria-label', t('sign.remove')); rm.title = t('sign.remove');
      rm.innerHTML = icon('close');
      rm.addEventListener('click', () => { const l = loadSaved(); l.splice(i, 1); storeSaved(l); renderSaved(); });
      item.append(use, rm);
      box.appendChild(item);
    });
  }

  $('signForm').addEventListener('submit', async e => {
    e.preventDefault();
    const use = $('signUse');
    if (use.disabled) return;
    use.disabled = true;
    try {
      let signature = null, canvas = null;
      if (active === 'draw') signature = drawnSignature(strokes);
      else if (active === 'type' && textIn.value.trim()) signature = await typedSignature(typedStyle, textIn.value.trim());
      else if (active === 'upload') canvas = uploaded;
      if (signature) {
        signature.stroke = ink;
        signature.width = active === 'type' ? typeWidth : drawWidth;
        canvas = signaturePreview(signature, signature.stroke, signature.width);
      }
      if (!canvas) { toast(t(active === 'type' && textIn.value.trim() ? 'sign.failed' : 'sign.empty'), { error: true }); return; }
      // The thumbnail is kept for local reuse. The original paths remain
      // available so a remembered signature can be styled again later.
      const bytes = signature ? null : await toBytes(canvas);
      if (!dlg.open) return;
      if ($('signRemember').checked) {
        const list = loadSaved();
        list.unshift({ url: canvas.toDataURL('image/png'), w: canvas.width, h: canvas.height, ...(signature ? { signature } : {}) });
        storeSaved(list);
      }
      dlg.close();
      onPlace(signature ? { signature } : { bytes, w: canvas.width, h: canvas.height });
    } catch (err) {
      console.error(err);
      toast(t('sign.failed'), { error: true });
    } finally { use.disabled = false; }
  });
  $('signCancel').addEventListener('click', () => dlg.close());
  // Pressing outside the window closes it. Both the press and the release must land on the backdrop,
  // so a stroke that wanders off the pad and lets go outside does not throw the drawing away.
  let pressedOutside = false;
  dlg.addEventListener('pointerdown', e => { pressedOutside = e.target === dlg; });
  dlg.addEventListener('click', e => { if (pressedOutside && e.target === dlg) dlg.close(); pressedOutside = false; });

  return async function open() {
    strokes = []; ink = INK; drawWidth = 4; typeWidth = 0;
    hist = [{ strokes: [], ink, width: drawWidth }]; hi = 0;
    drawing = false; uploaded = null; textIn.value = ''; scriptPick = null;
    // A taller pad on phones gives a finger enough room without stretching
    // the points when they are placed onto the page.
    pad.width = matchMedia('(max-width: 600px)').matches ? 420 : 640;
    $('signUploadPreview').replaceChildren();
    redraw();
    renderSaved();
    active = 'draw';
    tabsEl.style.setProperty('--ti', '0');
    showTab('draw');
    // The typed-name styles are built before the window shows, so its height is final and switching tabs never resizes it.
    await Promise.race([renderStyles(), new Promise(r => setTimeout(r, 500))]);
    dlg.showModal();
    pad.focus?.();
  };
}
