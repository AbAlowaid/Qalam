// Cell editing: an in-cell editor that stays in sync with the formula bar.
// Formulas get syntax colours, matching coloured outlines on the grid, click-to-insert references,
// function autocomplete and an argument hint.
import { tokenize } from './engine/parser.js';
import { REG } from './engine/fnutil.js';
import { colName, cellName, MAXR, MAXC, quoteSheet } from './engine/values.js';
import { FN_DOCS } from './funcdocs.js';
import { t, isAr } from './i18n.js';
import { el, esc, fontStack, textDir, clamp } from './util.js';

export const REF_COLORS = ['#2F6FDE', '#D6452B', '#7A4BC8', '#C77F0A', '#0B8A7A', '#C2358F', '#5C7A1E', '#B5472B'];
const OPERATOR_BEFORE_REF = '=(,+-*/^&<>;:{ ';

export class Editor {
  constructor(app) {
    this.app = app; this.edit = null; this.ac = null; this.suppressBlur = false;
    this.box = el('div', { class: 'cell-editor', hidden: true });
    this.under = el('div', { class: 'ce-under', 'aria-hidden': 'true' });
    this.ta = el('textarea', { class: 'ce-input', spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', 'aria-label': t('Cell editor', 'محرر الخلية'), rows: 1 });
    this.box.append(this.under, this.ta);
    this.pop = el('div', { class: 'fx-pop', hidden: true });
    app.grid.layer.append(this.box); document.body.append(this.pop);
    // formula bar (created by the app shell)
    this.bar = app.dom.fbarInput; this.barUnder = app.dom.fbarUnder;
    for (const ta of [this.ta, this.bar]) {
      ta.addEventListener('input', () => this.onInput(ta));
      ta.addEventListener('keydown', e => this.onKey(e, ta));
      ta.addEventListener('keyup', () => this.refresh(ta));
      ta.addEventListener('click', () => this.refresh(ta));
      ta.addEventListener('focusout', e => this.onBlur(e, ta));
      ta.addEventListener('scroll', () => { const u = ta === this.ta ? this.under : this.barUnder; u.scrollTop = ta.scrollTop; u.scrollLeft = ta.scrollLeft; });
    }
    this.bar.addEventListener('focus', () => { if (!this.edit && app.canEditActive()) this.open(app.grid.sel.active.r, app.grid.sel.active.c, { mode: 'edit', fromBar: true }); });
  }
  get active() { return !!this.edit; }
  get isFormula() { return !!this.edit && this.edit.text.startsWith('='); }

  open(r, c, opts = {}) {
    const app = this.app, sheet = app.sheet; const m = sheet.mergeAt(r, c); if (m) { r = m.r1; c = m.c1; }
    if (this.edit && !this.commit({ move: null, keep: true })) return;
    let text = opts.text !== undefined ? opts.text : app.doc.editText(sheet, r, c);
    this.edit = { sheet, r, c, text, orig: app.doc.editText(sheet, r, c), mode: opts.mode || 'edit', pointing: null, fromBar: !!opts.fromBar };
    app.grid.editing = { r, c }; app.grid.invalidate();
    this.place(); this.box.hidden = false; this.syncAll();
    const target = opts.fromBar ? this.bar : this.ta;
    target.focus({ preventScroll: true });
    const pos = opts.caret === 'start' ? 0 : opts.select === 'all' ? null : text.length;
    if (pos === null) target.setSelectionRange(0, text.length); else target.setSelectionRange(pos, pos);
    this.refresh(target); app.emit('editing', true);
  }

  place() {
    if (!this.edit) return; const { sheet, r, c } = this.edit; const g = this.app.grid; const st = this.app.doc.wb.styles.get(sheet.styleAt(r, c));
    if (sheet !== this.app.sheet) { this.box.hidden = true; return; }
    this.app.grid.ensureVisible(r, c);
    const rect = g.blockRect(r, c); const z = g.z;
    const fontPx = Math.max(8, (st.sz || 11) * (96 / 72) * z);
    const dir = this.isFormula ? 'ltr' : textDir(this.edit.text) || (g.rtl ? 'rtl' : 'ltr');
    const isNum = this.edit.text !== '' && !Number.isNaN(+this.edit.text);
    const ha = st.ha ? { l: 'left', c: 'center', r: 'right', j: 'left' }[st.ha] : (this.isFormula ? (g.rtl ? 'right' : 'left') : isNum ? 'right' : dir === 'rtl' ? 'right' : 'left');
    Object.assign(this.box.style, { left: rect.x + 'px', top: rect.y + 'px', minWidth: rect.w + 'px', minHeight: rect.h + 'px', font: `${st.i ? 'italic ' : ''}${st.b ? '700 ' : '400 '}${fontPx}px/${Math.round(fontPx * 1.3)}px ${fontStack(st.fn)}`, color: st.c || 'var(--ink)', background: st.bg || 'var(--cell-bg)', textAlign: ha });
    this.box.style.setProperty('--ce-pad', Math.round(5 * Math.min(z, 1.2)) + 'px');
    this.ta.dir = this.under.dir = dir; this.autosize();
  }
  autosize() {
    if (!this.edit) return; const g = this.app.grid; const rect = g.blockRect(this.edit.r, this.edit.c);
    const lines = this.ta.value.split('\n'); const cs = getComputedStyle(this.box); const font = cs.font;
    let w = 0; for (const ln of lines) w = Math.max(w, g.measure(font, ln || ' '));
    const pad = parseFloat(cs.getPropertyValue('--ce-pad')) * 2 + 8;
    const growLeft = g.rtl || (this.ta.dir === 'rtl' && this.box.style.textAlign === 'right');
    const maxW = Math.max(rect.w, growLeft ? rect.x + rect.w - 4 : g.W - rect.x - 12); const want = Math.min(maxW, Math.max(rect.w, w + pad));
    this.box.style.width = want + 'px';
    this.ta.style.height = '0px'; const hh = Math.max(rect.h, Math.min(g.H - rect.y - 8, this.ta.scrollHeight + 2)); this.ta.style.height = hh + 'px'; this.box.style.height = hh + 'px';
    if (growLeft) { const right = rect.x + rect.w; this.box.style.left = Math.max(4, right - want) + 'px'; }
  }

  syncAll() {
    const e = this.edit; if (!e) { this.bar.value = ''; this.barUnder.innerHTML = ''; return; }
    if (this.app.desktop && e.text !== (e.notified ?? e.orig)) {
      e.notified = e.text;
      this.app.desktop.changed(this.app.meta.name);
    }
    for (const ta of [this.ta, this.bar]) if (ta.value !== e.text) ta.value = e.text;
    this.paint();
  }
  paint() {
    const e = this.edit; if (!e) return; const html = this.isFormula ? highlight(e.text, this.app.sheet.name).html : esc(e.text);
    this.app.lastBarText = null;
    this.bar.dir = this.barUnder.dir = this.isFormula ? 'ltr' : 'auto';
    this.under.innerHTML = html + '\n'; this.barUnder.innerHTML = html + '\n';
    this.app.grid.refHighlights = this.isFormula ? highlight(e.text, e.sheet.name).refs.map(r => ({ ...r })).filter(r => !r.sheetName || r.sheetName.toLowerCase() === e.sheet.name.toLowerCase()) : [];
    this.app.grid.invalidate();
  }
  onInput(ta) {
    if (!this.edit) { this.edit = { sheet: this.app.sheet, r: this.app.grid.sel.active.r, c: this.app.grid.sel.active.c, text: ta.value, orig: '', mode: 'edit', pointing: null, fromBar: true }; this.app.grid.editing = { r: this.edit.r, c: this.edit.c }; this.box.hidden = false; this.place(); }
    this.edit.text = ta.value; this.edit.pointing = null; if (this.edit.mode === 'enter' && ta === this.bar) this.edit.mode = 'edit';
    this.syncAll(); this.place(); this.refresh(ta);
  }

  // ---- assist: autocomplete and argument hints -------------------------------------------------------------------------
  refresh(ta) {
    const e = this.edit; if (!e || !this.isFormula) { this.hidePop(); return; }
    const caret = ta.selectionStart; const before = e.text.slice(0, caret);
    const m = /(^|[=(,+\-*\/^&<>;:{\s])([A-Za-z_؀-ۿ][\w.؀-ۿ]*)$/.exec(before);
    // inside a string? no assist
    if ((before.match(/"/g) || []).length % 2 === 1) { this.hidePop(); return; }
    if (m && m[2].length >= 1 && e.text[caret] !== '(' ) {
      const pre = m[2].toUpperCase(); const names = [...REG.keys()].filter(n => n.startsWith(pre) && n !== pre).sort((a, b) => (FN_DOCS.has(b) ? 1 : 0) - (FN_DOCS.has(a) ? 1 : 0) || a.length - b.length || (a < b ? -1 : 1));
      for (const [k, v] of this.app.wb.names) if (v.name.toUpperCase().startsWith(pre) && !names.includes(v.name)) names.push(v.name);
      if (names.length) { this.showAc(ta, names.slice(0, 8), m[2].length); return; }
    }
    this.ac = null; this.showHint(ta, before);
  }
  showAc(ta, names, prefixLen) {
    this.ac = { names, i: 0, prefixLen, ta };
    this.pop.className = 'fx-pop ac'; this.pop.replaceChildren(...names.map((n, i) => { const d = FN_DOCS.get(n); return el('div', { class: 'fx-item' + (i === 0 ? ' on' : ''), dataset: { i }, onmousedown: ev => { ev.preventDefault(); this.ac.i = i; this.acceptAc(); } }, el('b', { text: n }), el('span', { text: d ? (isAr() ? d.ar : d.en) : '' })); }));
    this.positionPop(ta); this.pop.hidden = false;
  }
  acceptAc() {
    const e = this.edit, a = this.ac; if (!e || !a) return false; const name = a.names[a.i]; const ta = a.ta; const caret = ta.selectionStart;
    const isFn = REG.has(name); const ins = isFn ? name + '(' : name;
    e.text = e.text.slice(0, caret - a.prefixLen) + ins + e.text.slice(caret); const pos = caret - a.prefixLen + ins.length;
    this.ac = null; this.syncAll(); ta.setSelectionRange(pos, pos); ta.focus(); this.place(); this.refresh(ta); return true;
  }
  showHint(ta, before) {
    // find the innermost open function call and the argument index
    let toks; try { toks = tokenize(before); } catch { this.hidePop(); return; }
    const stack = [];
    for (const tk of toks) { if (tk.t === 'func') stack.push({ name: tk.v, arg: 0, open: false }); else if (tk.t === 'op' && tk.v === '(') { const top = stack[stack.length - 1]; if (top && !top.open) top.open = true; else stack.push({ name: null, arg: 0, open: true }); } else if (tk.t === 'op' && tk.v === ')') stack.pop(); else if (tk.t === 'op' && tk.v === ',') { const top = stack[stack.length - 1]; if (top) top.arg++; } }
    let fnc = null; for (let i = stack.length - 1; i >= 0; i--) if (stack[i].name) { fnc = stack[i]; break; }
    if (!fnc) { this.hidePop(); return; }
    const d = FN_DOCS.get(fnc.name); if (!d) { this.hidePop(); return; }
    const inner = d.sig.slice(d.sig.indexOf('(') + 1, d.sig.lastIndexOf(')')); const parts = inner ? inner.split(/,\s*(?![^\[]*\])/) : [];
    const html = esc(fnc.name) + '(' + parts.map((p, i) => (i === Math.min(fnc.arg, parts.length - 1) || (p.includes('…') && fnc.arg >= i) ? `<b>${esc(p)}</b>` : esc(p))).join(', ') + ')';
    this.pop.className = 'fx-pop hint'; this.pop.innerHTML = `<div class="fx-sig" dir="ltr">${html}</div><div class="fx-desc">${esc(isAr() ? d.ar : d.en)}</div>`;
    this.positionPop(ta); this.pop.hidden = false;
  }
  positionPop(ta) {
    const r = (ta === this.bar ? this.bar : this.box).getBoundingClientRect(); const top = r.bottom + 4;
    this.pop.style.top = Math.min(top, innerHeight - 160) + 'px'; this.pop.style[isAr() ? 'right' : 'left'] = ''; this.pop.style.left = clamp(r.left, 8, innerWidth - 340) + 'px'; this.pop.style.right = 'auto';
  }
  hidePop() { this.pop.hidden = true; this.ac = null; }

  // ---- keys ---------------------------------------------------------------------------------------------------------------------------
  onKey(e, ta) {
    if (!this.edit) return;
    if (this.ac && !this.pop.hidden) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); const n = this.ac.names.length; this.ac.i = (this.ac.i + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; [...this.pop.children].forEach((c, i) => c.classList.toggle('on', i === this.ac.i)); return; }
      if (e.key === 'Tab' || (e.key === 'Enter' && !e.altKey)) { e.preventDefault(); this.acceptAc(); return; }
      if (e.key === 'Escape') { e.preventDefault(); this.hidePop(); return; }
    }
    const mod = e.ctrlKey || e.metaKey;
    switch (e.key) {
      case 'Enter':
        if (e.altKey || (mod && e.shiftKey)) { e.preventDefault(); const p = ta.selectionStart; this.edit.text = ta.value.slice(0, p) + '\n' + ta.value.slice(ta.selectionEnd); this.syncAll(); ta.setSelectionRange(p + 1, p + 1); this.place(); return; }
        if (e.isComposing) return;
        e.preventDefault(); this.commit({ move: mod ? 'stay' : e.shiftKey ? 'up' : 'down' }); return;
      case 'Tab': e.preventDefault(); this.commit({ move: e.shiftKey ? 'left' : 'right' }); return;
      case 'Escape': e.preventDefault(); this.cancel(); return;
      case 'F4': if (this.isFormula) { e.preventDefault(); this.toggleAbs(ta); } return;
      case 'F2': e.preventDefault(); this.edit.mode = this.edit.mode === 'enter' ? 'edit' : 'enter'; return;
      case 'ArrowUp': case 'ArrowDown': case 'ArrowLeft': case 'ArrowRight': {
        if (e.shiftKey && !this.expectsRef(ta)) return;
        if (this.isFormula && this.expectsRef(ta) && !mod) { e.preventDefault(); this.pointKey(e.key, e.shiftKey); return; }
        if (this.edit.mode === 'enter' && !this.isFormula && !mod && !e.shiftKey && ta === this.ta) { e.preventDefault(); this.commit({ move: e.key === 'ArrowUp' ? 'up' : e.key === 'ArrowDown' ? 'down' : e.key === 'ArrowLeft' ? (this.app.grid.rtl ? 'right' : 'left') : (this.app.grid.rtl ? 'left' : 'right') }); }
        return;
      }
      default: return;
    }
  }
  onBlur(e, ta) {
    if (!this.edit || this.suppressBlur) return;
    const to = e.relatedTarget; if (to && (this.box.contains(to) || this.bar === to || this.pop.contains(to))) return;
    if (to && to.closest && to.closest('.veil, .pop, [data-keep-edit]')) return;
    setTimeout(() => { if (this.edit && document.activeElement !== this.ta && document.activeElement !== this.bar && !(document.activeElement && document.activeElement.closest && document.activeElement.closest('.veil, .pop'))) this.commit({ move: null }); }, 0);
  }

  // ---- reference pointing ---------------------------------------------------------------------------------------------------------------
  expectsRef(ta = this.ta) {
    const e = this.edit; if (!e || !this.isFormula) return false;
    if (e.pointing) return true;
    const caret = ta.selectionStart; if (ta.selectionEnd !== caret) { /* a selected span is replaced */ }
    let i = caret - 1; while (i >= 0 && e.text[i] === ' ') i--; if (i < 0) return false;
    if ((e.text.slice(0, caret).match(/"/g) || []).length % 2 === 1) return false;
    return OPERATOR_BEFORE_REF.includes(e.text[i]) && !(e.text[i] === ')' );
  }
  refText(g, sheet) {
    const same = sheet === this.edit.sheet; const prefix = same ? '' : quoteSheet(sheet.name) + '!';
    const one = g.r1 === g.r2 && g.c1 === g.c2;
    if (g.r1 === 0 && g.r2 === MAXR - 1) return prefix + (g.c1 === g.c2 ? colName(g.c1) + ':' + colName(g.c1) : colName(g.c1) + ':' + colName(g.c2));
    if (g.c1 === 0 && g.c2 === MAXC - 1) return prefix + (g.r1 + 1) + ':' + (g.r2 + 1);
    return prefix + (one ? cellName(g.r1, g.c1) : cellName(g.r1, g.c1) + ':' + cellName(g.r2, g.c2));
  }
  // begin or update pointing: the text between start and end is the inserted reference
  point(g, sheet, begin) {
    const e = this.edit; if (!e) return; const ta = e.fromBar ? this.bar : this.ta; const txt = this.refText(g, sheet);
    if (begin || !e.pointing) { const s = ta.selectionStart, en = ta.selectionEnd; e.pointing = { start: s, end: s }; e.text = e.text.slice(0, s) + e.text.slice(en); }
    const p = e.pointing; e.text = e.text.slice(0, p.start) + txt + e.text.slice(p.end); p.end = p.start + txt.length; p.g = g; p.sheet = sheet;
    this.syncAll(); ta.setSelectionRange(p.end, p.end); this.place(); this.hidePop();
  }
  pointKey(key, shift) {
    const e = this.edit, g = this.app.grid; let p = e.pointing; const rtl = g.rtl;
    const dr = key === 'ArrowUp' ? -1 : key === 'ArrowDown' ? 1 : 0, dc = key === 'ArrowLeft' ? (rtl ? 1 : -1) : key === 'ArrowRight' ? (rtl ? -1 : 1) : 0;
    let cur = p && p.g ? { ...p.g } : { r1: e.r, c1: e.c, r2: e.r, c2: e.c }; let focus = p && p.focus ? { ...p.focus } : { r: cur.r2, c: cur.c2 }; const anchor = p && p.anchor ? p.anchor : { r: cur.r1, c: cur.c1 };
    if (!p) { focus = { r: e.r, c: e.c }; }
    focus = { r: clamp(focus.r + dr, 0, MAXR - 1), c: clamp(focus.c + dc, 0, MAXC - 1) };
    const a = shift ? anchor : focus; const gg = { r1: Math.min(a.r, focus.r), c1: Math.min(a.c, focus.c), r2: Math.max(a.r, focus.r), c2: Math.max(a.c, focus.c) };
    this.point(gg, e.sheet, !p); e.pointing.focus = focus; e.pointing.anchor = shift ? anchor : focus; g.ensureVisible(focus.r, focus.c);
  }
  toggleAbs(ta) {
    const e = this.edit; const caret = ta.selectionStart;
    let toks; try { toks = tokenize(e.text); } catch { return; }
    const tk = toks.find(x => x.t === 'ref' && caret >= x.start && caret <= x.end); if (!tk) return;
    const body = e.text.slice(tk.start, tk.end); const m = /^((?:'[^']+'|[^!'$]+)!)?(\$?)([A-Za-z]+)(\$?)(\d+)(?::(\$?)([A-Za-z]+)(\$?)(\d+))?$/.exec(body); if (!m) return;
    const cur = (m[2] ? 1 : 0) + (m[4] ? 2 : 0); const next = { 0: [1, 1], 3: [0, 1], 2: [1, 0], 1: [0, 0] }[cur]; // A1 -> $A$1 -> A$1 -> $A1 -> A1
    const seq = [[0, 0], [1, 1], [0, 1], [1, 0]]; const idx = seq.findIndex(s => s[0] === (m[2] ? 1 : 0) && s[1] === (m[4] ? 1 : 0)); const [ac, ar] = seq[(idx + 1) % 4]; void next;
    let out = (m[1] || '') + (ac ? '$' : '') + m[3] + (ar ? '$' : '') + m[5];
    if (m[7]) out += ':' + (ac ? '$' : '') + m[7] + (ar ? '$' : '') + m[9];
    e.text = e.text.slice(0, tk.start) + out + e.text.slice(tk.end); this.syncAll(); const pos = tk.start + out.length; ta.setSelectionRange(pos, pos); this.place();
  }

  // ---- finishing -------------------------------------------------------------------------------------------------------------------------------
  tidy(text) {
    if (!text.startsWith('=')) return text;
    let out = text;
    try { const toks = tokenize(text.slice(1)); let res = '', last = 0; const src = text.slice(1); for (const tk of toks) if (tk.t === 'func') { res += src.slice(last, tk.start) + src.slice(tk.start, tk.end).toUpperCase(); last = tk.end; } out = '=' + res + src.slice(last); } catch { /* leave as typed */ }
    // close any open parentheses (outside strings)
    let depth = 0, q = false; for (const ch of out) { if (ch === '"') q = !q; else if (!q) { if (ch === '(') depth++; else if (ch === ')') depth--; } }
    if (!q && depth > 0) out += ')'.repeat(depth);
    return out;
  }
  commit({ move = 'down', keep = false } = {}) {
    const e = this.edit; if (!e) return true;
    const text = this.tidy(e.text); const app = this.app;
    const res = app.commitCell(e.sheet, e.r, e.c, text, e.orig);
    if (res && res.ok === false) { app.toast(res.error, { kind: 'bad' }); (e.fromBar ? this.bar : this.ta).focus(); return false; }
    this.close(); if (!keep) app.afterCommit(e.sheet, e.r, e.c, move);
    return true;
  }
  cancel() {
    if (!this.edit) return;
    if (this.edit.text !== this.edit.orig) this.app.desktop?.changed(this.app.meta.name);
    this.close(); this.app.grid.focus({ preventScroll: true }); this.app.emit('selection');
  }
  close() {
    this.edit = null; this.box.hidden = true; this.hidePop(); this.app.grid.editing = null; this.app.grid.refHighlights = [];
    this.ta.value = ''; this.app.grid.invalidate(); this.app.emit('editing', false); this.app.refreshBar();
  }
}

// ---- formula highlighting --------------------------------------------------------------------------------------------------------------
export function highlight(text, sheetName) {
  if (!text.startsWith('=')) return { html: esc(text), refs: [] };
  const src = text.slice(1); let toks;
  try { toks = tokenize(src); } catch { return { html: esc(text), refs: [] }; }
  let html = '=', last = 0; const refs = []; const colorOf = new Map();
  for (const tk of toks) {
    html += esc(src.slice(last, tk.start)); const raw = src.slice(tk.start, tk.end); last = tk.end;
    switch (tk.t) {
      case 'ref': {
        const key = raw.replace(/\$/g, '').toUpperCase(); if (!colorOf.has(key)) colorOf.set(key, REF_COLORS[colorOf.size % REF_COLORS.length]); const color = colorOf.get(key);
        refs.push({ r1: tk.r1, c1: tk.c1, r2: tk.r2, c2: tk.c2, color, sheetName: tk.sheet });
        html += `<span class="tk-ref" style="color:${color}">${esc(raw)}</span>`; break;
      }
      case 'func': html += `<span class="tk-fn">${esc(raw)}</span>`; break;
      case 'num': html += `<span class="tk-num">${esc(raw)}</span>`; break;
      case 'str': html += `<span class="tk-str">${esc(raw)}</span>`; break;
      case 'err': html += `<span class="tk-err">${esc(raw)}</span>`; break;
      case 'bool': html += `<span class="tk-num">${esc(raw)}</span>`; break;
      case 'name': html += `<span class="tk-name">${esc(raw)}</span>`; break;
      default: html += esc(raw);
    }
  }
  html += esc(src.slice(last)); void sheetName;
  return { html, refs };
}
