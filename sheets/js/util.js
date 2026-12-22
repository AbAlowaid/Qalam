// Small shared helpers for the Daftar interface.
export const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
export const el = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const k in props) {
    const v = props[k]; if (v === undefined || v === null || v === false) continue;
    if (k === 'class') e.className = v; else if (k === 'text') e.textContent = v; else if (k === 'html') e.innerHTML = v; // html: only ever static markup (icons)
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (k === 'style' && typeof v === 'object') { for (const p in v) { if (p.startsWith('--')) e.style.setProperty(p, v[p]); else e.style[p] = v[p]; } } else if (k === 'dataset') Object.assign(e.dataset, v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  for (const c of kids.flat()) { if (c === null || c === undefined || c === false) continue; e.append(c.nodeType ? c : document.createTextNode(c)); }
  return e;
};
export const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// Fonts. Spreadsheet files name fonts we do not ship; map them to the closest bundled family.
const STACKS = {
  default: '"Warraq UI", "IBM Plex Sans Arabic", system-ui, sans-serif',
  Plex: '"Warraq UI", system-ui, sans-serif',
  Arial: '"Arimo", Arial, "Warraq UI", sans-serif', Helvetica: '"Arimo", Helvetica, "Warraq UI", sans-serif', Verdana: '"Arimo", Verdana, "Warraq UI", sans-serif', Tahoma: '"Arimo", Tahoma, "Warraq UI", sans-serif',
  'Times New Roman': '"Tinos", "Times New Roman", "Amiri", serif', Georgia: '"PT Serif", Georgia, "Amiri", serif', Cambria: '"PT Serif", Cambria, "Amiri", serif',
  'Courier New': '"Cousine", "Courier New", monospace', Consolas: '"Cousine", Consolas, monospace',
  Cairo: '"Cairo", "Warraq UI", sans-serif', Tajawal: '"Tajawal", "Warraq UI", sans-serif', Almarai: '"Almarai", "Warraq UI", sans-serif', Amiri: '"Amiri", serif',
  Lateef: '"Lateef", serif', Scheherazade: '"Scheherazade New", "Scheherazade", serif', 'Noto Naskh Arabic': '"Noto Naskh Arabic", "Amiri", serif', 'Reem Kufi': '"Reem Kufi", "Cairo", sans-serif', 'Aref Ruqaa': '"Aref Ruqaa", serif',
  Lato: '"Lato", "Warraq UI", sans-serif', 'PT Serif': '"PT Serif", serif', Caveat: '"Caveat", cursive', 'Dancing Script': '"Dancing Script", cursive',
};
export const FONT_CHOICES = ['Plex', 'Arial', 'Times New Roman', 'Courier New', 'Georgia', 'Lato', 'Cairo', 'Tajawal', 'Almarai', 'Amiri', 'Noto Naskh Arabic', 'Lateef', 'Scheherazade', 'Reem Kufi', 'Aref Ruqaa', 'Caveat', 'Dancing Script'];
export const fontStack = n => STACKS[n || 'default'] || `"${n}", ${STACKS.default}`;

const RTL_RE = /[֐-ࣿיִ-﷿ﹰ-﻿]/, LTR_RE = /[A-Za-zÀ-ɏͰ-ϿЀ-ӿ]/;
// Direction of text by its first strong character (spreadsheets mix Arabic and English in the same column).
export function textDir(s) {
  for (let i = 0; i < s.length && i < 200; i++) { const ch = s[i]; if (RTL_RE.test(ch)) return 'rtl'; if (LTR_RE.test(ch)) return 'ltr'; }
  return null;
}

export function luminance(hex) {
  if (!hex || hex[0] !== '#') return 1; let h = hex.slice(1); if (h.length === 3) h = h.split('').map(x => x + x).join('');
  const f = i => { const v = parseInt(h.slice(i, i + 2), 16) / 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
  return 0.2126 * f(0) + 0.7152 * f(2) + 0.0722 * f(4);
}
export const contrastText = bg => (luminance(bg) > 0.42 ? '#17262E' : '#FFFFFF');

export function debounce(fn, ms) { let t; const d = (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; d.flush = (...a) => { clearTimeout(t); fn(...a); }; d.cancel = () => clearTimeout(t); return d; }
export function raf(fn) { let q = false; return () => { if (q) return; q = true; requestAnimationFrame(() => { q = false; fn(); }); }; }

export function download(name, data, mime) {
  const blob = data instanceof Blob ? data : new Blob([data], { type: mime });
  if (window.warraqDesktop) return window.warraqDesktop.export(blob, name);
  const a = document.createElement('a'); a.href = URL.createObjectURL(blob); a.download = name; document.body.append(a); a.click();
  setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 4000);
}
export const baseName = n => n.replace(/\.[^.]+$/, '');
export const fileSize = n => (n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(0) + ' KB' : (n / 1048576).toFixed(1) + ' MB');

// Links come from files other people made, so only a short list of schemes is ever followed.
export const safeUrl = s => { const v = String(s || '').trim(); return /^(https?:\/\/|mailto:|tel:|#)/i.test(v) ? v : ''; };
