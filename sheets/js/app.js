// The Daftar application: document state, selection, editing, files, and the pieces that tie the interface together.
import { Doc } from './engine/doc.js';
import './engine/doc-ops.js';
import { MAXR, MAXC, colName, cellName, rangeName, isErr, parseRange, parseCell } from './engine/values.js';
import { normRange, rangeContains } from './engine/model.js';
import { compile } from './engine/parser.js';
import { toJSON, fromJSON } from './engine/serialize.js';
import { Grid } from './grid.js';
import { Selection } from './selection.js';
import { Editor, highlight } from './editor.js';
import { bindInteraction } from './interaction.js';
import * as clip from './clipboard.js';
import { toast as kitToast, showMenu, popover, closePops, dialog, confirmDialog } from './ui-kit.js';
import { t, tf, isAr, onChange as onI18n, num as nfmt, ago } from './i18n.js';
import { el, debounce, clamp, fontStack, safeUrl } from './util.js';
import { saveDoc, loadDoc, newId } from './store.js';
import { validateInput } from './validation.js';

export class App {
  constructor(dom) {
    this.dom = dom; this.listeners = new Map();
    this.doc = new Doc(); this.meta = { id: newId(), name: '', created: Date.now(), updated: Date.now(), saved: true };
    this.grid = new Grid(dom.stage, this); this.sel = new Selection(this); this.editor = new Editor(this);
    this.interaction = bindInteraction(this); this.status = { stats: 'auto' };
    this.bindDoc(); this.grid.setSheet(this.sheet);
    this.revision = 0;
    const schedule = debounce(() => this.persist(), 700);
    this.autosave = () => {
      this.revision++;
      this.meta.saved = false;
      this.setSaveState('dirty');
      if (this.desktop) this.desktop.changed(this.meta.name);
      else schedule();
    };
    onI18n(k => { this.emit(k); });
    addEventListener('beforeunload', e => {
      if (this.desktop) return;
      const edit = this.editor.edit;
      if (!this.meta.saved || (edit && edit.text !== edit.orig)) {
        this.persist();
        e.preventDefault();
        e.returnValue = '';
      }
    });
    document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') this.persist(); });
  }
  get wb() { return this.doc.wb; }
  get sheet() { return this.doc.wb.sheets[this.doc.wb.active] || this.doc.wb.sheets[0]; }
  on(evt, fn) { let s = this.listeners.get(evt); if (!s) this.listeners.set(evt, s = new Set()); s.add(fn); return () => s.delete(fn); }
  emit(evt, a) { const s = this.listeners.get(evt); if (s) for (const f of [...s]) f(a); }
  toast(msg, o) { return kitToast(msg, o); }

  // ---- document ------------------------------------------------------------------------------------------------------------------------
  bindDoc() { if (this._off) this._off(); this._off = this.doc.on(info => this.onDocChange(info)); }
  onDocChange(info) {
    this.meta.edited = Date.now(); this.grid.invalidate();
    if (info.type === 'structure') {
      if (this.grid.sheet !== this.sheet) {
        this.grid.setSheet(this.sheet);
        this.sel.focus = this.sel.active;
      }
      this.grid.clampScroll(); this.emit('sheets');
    }
    this.emit('change', info); this.emit('selection'); this.autosave();
  }
  loadDocument(doc, meta) {
    if (this.editor.active) this.editor.cancel();
    this.objects?.select(null);
    this.dom.panel.hidden = true;
    this.revision++;
    this.doc = doc; this.bindDoc(); this.meta = { ...meta, saved: true };
    this.grid.setSheet(this.sheet); this.grid.readTheme(); this.sel.cell(this.sheet.sel.r, this.sheet.sel.c, { ensure: false });
    this.grid.copyRange = null; this.emit('sheets'); this.emit('doc'); this.emit('selection'); this.refreshBar(); this.setSaveState('saved');
  }
  async prepareSwitch() {
    if (!this.commitActive()) return false;
    if (await this.persist()) return true;
    this.toast(t('Could not save. Download a backup before leaving.', 'تعذّر الحفظ. نزّل نسخة احتياطية قبل المغادرة.'), { kind: 'bad' });
    return false;
  }
  async persist() {
    if (this.desktop || this.meta.saved || !this.meta.id) return true;
    const revision = this.revision;
    this.setSaveState('saving'); this.grid.saveSel();
    const sh0 = this.wb.sheets[0]; const preview = []; for (let r = 0; r < 6; r++) { const row = []; for (let c = 0; c < 5; c++) row.push(this.doc.display(sh0, r, c, { maxLen: 10 }).text.slice(0, 14)); preview.push(row); }
    const rec = { preview, id: this.meta.id, name: this.meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان'), source: this.meta.source, edited: this.meta.edited, created: this.meta.created, updated: Date.now(), sheets: this.wb.sheets.length, cells: this.wb.sheets.reduce((a, s) => a + s.cells.size, 0), data: toJSON(this.doc) };
    const ok = await saveDoc(rec);
    // A completed IndexedDB write only covers the snapshot that started it.
    if (revision !== this.revision) return false;
    if (ok) this.meta.updated = rec.updated;
    this.meta.saved = ok;
    this.setSaveState(ok ? 'saved' : 'error');
    return ok;
  }
  setSaveState(s) { this.saveState = s; this.emit('savestate', s); }
  async openStored(id) { const rec = await loadDoc(id); if (!rec) return false; this.loadDocument(fromJSON(rec.data), { id: rec.id, name: rec.name, created: rec.created, updated: rec.updated, source: rec.source, edited: rec.edited }); return true; }
  setName(n) { this.meta.name = n.trim(); this.meta.edited = Date.now(); this.meta.saved = false; this.emit('doc'); this.autosave(); }

  // ---- sheets --------------------------------------------------------------------------------------------------------------------------------
  setActive(i) {
    i = clamp(i, 0, this.wb.sheets.length - 1);
    if (i === this.wb.active && this.grid.sheet === this.sheet) return;
    const keep = this.editor.active && this.editor.isFormula;
    if (!keep && !this.commitActive()) return;
    this.grid.saveSel(); this.wb.active = i; const sh = this.sheet; if (!sh.visible) sh.visible = true;
    this.grid.setSheet(sh); this.sel.focus = this.sel.active; this.autosave(); this.emit('sheets'); this.emit('selection'); this.refreshBar(); this.layoutObjects();
    if (keep) this.editor.place();
  }
  addSheet() { if (!this.commitActive()) return; const rtl = this.sheet.rtl; const s = this.doc.addSheet(undefined, undefined, rtl); this.grid.setSheet(s); this.sel.cell(0, 0, { ensure: false }); this.emit('sheets'); return s; }

  // ---- selection helpers ---------------------------------------------------------------------------------------------------------------------
  get ranges() { return this.sel.ranges; }
  canEditActive() { return !!this.sheet; }
  activeStyle() { const a = this.sel.active; return this.wb.styles.get(this.sheet.styleAt(a.r, a.c)); }
  // style patch applied to all selected ranges; toggle-aware helpers pass functions
  format(patch, label) { this.doc.styleRange(this.sheet, this.ranges.map(normRange), patch, label || t('Format', 'تنسيق')); this.autofitWrapRows(); }
  toggle(key, extra = {}) { const on = !!this.activeStyle()[key]; this.format({ [key]: on ? null : (extra.value ?? true) }); }
  setFont(name) { this.format({ fn: name === 'Plex' ? null : name }); }
  setSize(pt) { this.format({ sz: pt === 11 ? null : pt }); }
  stepSize(d) { const cur = this.activeStyle().sz || 11; const sizes = [6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72]; let i = sizes.findIndex(x => x >= cur); if (d > 0) i = sizes.findIndex(x => x > cur); else i = sizes.map(x => x < cur).lastIndexOf(true); if (i < 0) i = d > 0 ? sizes.length - 1 : 0; this.setSize(sizes[i]); }
  setNumFmt(code) { this.format({ nf: code === 'General' ? null : code }, t('Number format', 'تنسيق الأرقام')); }
  decimals(delta) { import('./engine/numfmt.js').then(m => { const cur = this.activeStyle().nf || 'General'; let next; if (cur === 'General') next = delta > 0 ? '0.0' : 'General'; else next = m.changeDecimals(cur, delta); this.setNumFmt(next); }); }

  // ---- editing -----------------------------------------------------------------------------------------------------------------------------------------
  startEdit(r, c, opts = {}) {
    if (this.sheet.getCell(r, c) && this.sheet.getCell(r, c).of !== undefined && opts.mode === 'enter') { /* typing over a spill result replaces it */ }
    this.editor.open(r, c, opts);
  }
  commitCell(sheet, r, c, text, orig) {
    if (text === orig) return { ok: true };
    const bad = validateInput(this, sheet, r, c, text); if (bad && bad.block) return { ok: false, error: bad.message };
    if (bad && bad.warn) { /* informational / warning styles still accept */ this.toast(bad.message, { kind: '' }); }
    const res = this.doc.setInput(sheet, r, c, text);
    if (res.ok === false) return { ok: false, error: t('This formula has a mistake: ', 'في الصيغة خطأ: ') + res.error };
    if (/^(https?:\/\/|www\.)\S+$/i.test(text.trim()) && !text.startsWith('=')) { const url = text.trim().startsWith('www.') ? 'https://' + text.trim() : text.trim(); sheet.links.set(r * MAXC + c, { url }); }
    this.autofitWrapRows([r]); return { ok: true };
  }
  afterCommit(sheet, r, c, move) {
    this.grid.focus({ preventScroll: true }); if (sheet !== this.sheet) this.setActive(this.wb.sheets.indexOf(sheet));
    this.sel.cell(r, c, { ensure: false });
    if (move === 'stay' || move === null) { this.grid.ensureVisible(r, c); this.emit('selection'); return; }
    this.sel.advance(move); this.refreshBar();
  }
  clearSelection(what = 'values') { this.doc.clear(this.sheet, this.ranges.map(normRange), what); this.autofitWrapRows(); }
  commitActive() { return !this.editor.active || this.editor.commit({ move: null }); }

  // ---- clipboard -----------------------------------------------------------------------------------------------------------------------------------------
  copySelection(cut, ev) { if (this.editor.active) return false; const ok = clip.copy(this, { cut }, ev); if (ok) this.toast(cut ? t('Cut — select where to paste', 'تم القصّ — حدّد مكان اللصق') : t('Copied', 'تم النسخ'), { ms: 1200 }); return ok; }
  pasteEvent(e) { const cd = e.clipboardData; clip.pasteData(this, { html: cd.getData('text/html'), text: cd.getData('text/plain') }, 'all'); }
  paste(mode = 'all', opts = {}) { return clip.pasteFromSystem(this, mode, opts); }
  afterPaste(r0, c0, h, w, transposed) { const rg = { r1: r0, c1: c0, r2: Math.min(MAXR - 1, r0 + (transposed ? w : h) - 1), c2: Math.min(MAXC - 1, c0 + (transposed ? h : w) - 1) }; this.sel.set([rg], { r: r0, c: c0 }); this.autofitWrapRows(); }
  moveSelection(src, to, copy) {
    const payload = this.doc.copyPayload(this.sheet, src);
    this.doc.run(copy ? 'Copy cells' : 'Move cells', () => {
      this.doc.pastePayload(this.sheet, to.r1, to.c1, payload, 'all', { cut: !copy });
    });
    this.sel.set([{ ...to }], { r: to.r1, c: to.c1 });
  }

  // ---- row & column sizing ---------------------------------------------------------------------------------------------------------------------------------
  autofitCols(cols) {
    const sh = this.sheet; const g = this.grid; const maxW = 600;
    for (const c of cols) {
      let w = 0; const ex = sh.extent();
      for (let r = 0; r <= ex.r; r++) { const cell = sh.getCell(r, c); if (!cell || cell.v === null || cell.v === undefined || sh.mergeAt(r, c)) continue; const st = this.activeStyleOf(r, c); const d = this.doc.display(sh, r, c, { maxLen: 30 }); const font = g.fontFor(st, 1); w = Math.max(w, g.measure(font, d.text) + 14 + (st.ind || 0) * 9); if (sh.filter && r === sh.filter.r1 && c >= sh.filter.c1 && c <= sh.filter.c2) w += 22; }
      this.doc.setSizes(sh, 'col', [c], clamp(Math.ceil(w) || sh.colSize.def, 24, maxW));
    }
  }
  activeStyleOf(r, c) { return this.wb.styles.get(this.sheet.styleAt(r, c)); }
  autofitRows(rows) {
    const sh = this.sheet; const g = this.grid; const def = sh.rowSize.def;
    for (const r of rows) {
      let h = def; const ex = sh.extent();
      for (let c = 0; c <= ex.c; c++) { const cell = sh.getCell(r, c); if (!cell || cell.v === null || cell.v === undefined) continue; const st = this.activeStyleOf(r, c); const px = (st.sz || 11) * (96 / 72); let lines = 1; if (st.wr && typeof cell.v !== 'number') { const d = this.doc.display(sh, r, c); lines = g.wrapLines(d.text, g.fontFor(st, 1), Math.max(10, sh.colSize.get(c) - 10)).length; } h = Math.max(h, Math.ceil(lines * px * 1.28 + 8)); }
      this.doc.setSizes(sh, 'row', [r], h); if (sh.rowManual) sh.rowManual.delete(r);
    }
  }
  autofitWrapRows(rows) {
    const sh = this.sheet; const set = new Set(rows || []); if (!rows) for (const g of this.ranges) for (let r = g.r1; r <= Math.min(g.r2, g.r1 + 400); r++) set.add(r);
    const need = []; for (const r of set) { if (sh.rowManual && sh.rowManual.has(r)) continue; let wrap = false; const ex = sh.extent(); for (let c = 0; c <= Math.min(ex.c, 60); c++) { const cell = sh.getCell(r, c); if (cell && this.activeStyleOf(r, c).wr) { wrap = true; break; } } if (wrap || sh.rowSize.over.has(r)) need.push(r); }
    const wrapRows = need.filter(r => { const ex = sh.extent(); for (let c = 0; c <= Math.min(ex.c, 60); c++) if (sh.getCell(r, c) && this.activeStyleOf(r, c).wr) return true; return false; });
    if (wrapRows.length && wrapRows.length < 400) this.autofitRows(wrapRows);
  }
  setColHidden(cols, hidden) { this.doc.setSizes(this.sheet, 'col', cols, hidden ? 0 : this.sheet.colSize.def); }
  setRowHidden(rows, hidden) { this.doc.setSizes(this.sheet, 'row', rows, hidden ? 0 : this.sheet.rowSize.def); }
  showSizeTip(e, text) { if (!this._tip) { this._tip = el('div', { class: 'tip' }); document.body.append(this._tip); } this._tip.textContent = text; this._tip.style.left = e.clientX + 14 + 'px'; this._tip.style.top = e.clientY + 14 + 'px'; }
  hideSizeTip() { if (this._tip) { this._tip.remove(); this._tip = null; } }
  showNote(info) {
    if (!info) { if (this._note) { this._note.remove(); this._note = null; } return; }
    if (!this._note) { this._note = el('div', { class: 'note-tip' }); document.body.append(this._note); }
    this._note.textContent = typeof info.note === 'string' ? info.note : info.note.text; this._note.style.left = Math.min(innerWidth - 260, info.x + 12) + 'px'; this._note.style.top = info.y + 16 + 'px';
  }
  openLink(link) {
    if (link.url.startsWith('#')) { const ref = link.url.slice(1); const m = /^(?:'?([^'!]+)'?!)?(.+)$/.exec(ref); if (m) { if (m[1]) { const i = this.wb.sheets.findIndex(s => s.name === m[1]); if (i >= 0) this.setActive(i); } const g = parseRange(m[2]); if (g) this.sel.set([g], { r: g.r1, c: g.c1 }); this.grid.ensureVisible(g.r1, g.c1); } return; }
    const url = safeUrl(link.url); if (!url) { this.toast(t('This link type is blocked for safety.', 'نوع هذا الرابط محجوب للأمان.'), { kind: 'bad' }); return; }
    window.open(url, '_blank', 'noopener,noreferrer');
  }

  // ---- zoom -------------------------------------------------------------------------------------------------------------------------------------------------------
  setZoom(z, point) {
    const g = this.grid, sh = this.sheet, old = sh.zoom;
    z = clamp(Math.round(z * 100) / 100, 0.25, 4);
    if (!Number.isFinite(z) || z === old) return;
    const x = point ? (g.rtl ? g.W - point.x : point.x) : g.W / 2;
    const y = point?.y ?? g.H / 2;
    const frozen = g.frozenSize(), left = g.headW, top = g.headH;
    sh.zoom = z;
    if (x > left + frozen.w) sh.scroll.x += (x - left) / old - (x - g.headW) / z;
    if (y > top + frozen.h) sh.scroll.y += (y - top) / old - (y - g.headH) / z;
    g.clampScroll(); g.measureCache.clear(); g.invalidate(); this.layoutObjects();
    if (this.editor.active) this.editor.place();
    this.emit('zoom'); this.autosave();
  }
  zoomToSelection() {
    const g = this.grid, sh = this.sheet, range = normRange(this.sel.last);
    const f = g.frozenSize();
    const width = sh.colSize.offset(range.c2 + 1) - sh.colSize.offset(range.c1);
    const height = sh.rowSize.offset(range.r2 + 1) - sh.rowSize.offset(range.r1);
    const fit = Math.min((g.W - g.headW * 1.4 - 18) / (width + f.cw), (g.H - g.headH * 1.4 - 18) / (height + f.ch));
    this.setZoom(Math.floor(fit * 100) / 100);
    g.scrollTo(sh.colSize.offset(range.c1) - f.cw, sh.rowSize.offset(range.r1) - f.ch);
  }
  zoomBy(d) { this.setZoom(this.sheet.zoom + d); }

  // ---- formula bar -----------------------------------------------------------------------------------------------------------------------------------------------
  refreshBar() {
    const a = this.sel.active, d = this.dom; if (!a) return;
    const g = this.sel.last; const multi = g && (g.r1 !== g.r2 || g.c1 !== g.c2) && !this.sheet.mergeAt(a.r, a.c);
    const name = multi ? (g.r1 === 0 && g.r2 === MAXR - 1 ? colName(g.c1) + ':' + colName(g.c2) : g.c1 === 0 && g.c2 === MAXC - 1 ? (g.r1 + 1) + ':' + (g.r2 + 1) : `${cellName(g.r1, g.c1)}:${cellName(g.r2, g.c2)}`) : cellName(a.r, a.c);
    if (document.activeElement !== d.nameBox) d.nameBox.value = this.nameFor(name, multi, g);
    if (!this.editor.active) {
      const text = this.doc.editText(this.sheet, a.r, a.c);
      if (d.fbarInput.value !== text) d.fbarInput.value = text;
      if (this.lastBarText !== text || !d.fbarUnder.hasChildNodes()) {
        d.fbarUnder.innerHTML = highlight(text).html + '\n';
        this.lastBarText = text;
      }
      d.fbarInput.dir = d.fbarUnder.dir = text.startsWith('=') ? 'ltr' : 'auto';
      this.sizeBar();
    }
  }
  nameFor(a1, multi, g) { // show a defined name when the selection is exactly one
    for (const v of this.wb.names.values()) { const m = /^(?:'?([^'!]+)'?!)?(.+)$/.exec(v.ref); if (!m) continue; const sh = m[1] ? this.wb.sheetByName(m[1]) : null; if (m[1] && sh !== this.sheet) continue; const rg = parseRange(m[2]); if (rg && g && rg.r1 === g.r1 && rg.c1 === g.c1 && rg.r2 === g.r2 && rg.c2 === g.c2) return v.name; if (rg && !multi && rg.r1 === this.sel.active.r && rg.c1 === this.sel.active.c && rg.r2 === rg.r1 && rg.c2 === rg.c1) return v.name; }
    return a1;
  }
  sizeBar() { const ta = this.dom.fbarInput; const wrap = this.dom.fbar; if (wrap.classList.contains('open')) return; ta.style.height = ''; }
  goTo(text) {
    text = text.trim(); if (!text) return false;
    const m = /^(?:'([^']+)'|([^!']+))!(.+)$/.exec(text); let sheet = this.sheet, ref = text;
    if (m) { const s = this.wb.sheetByName(m[1] || m[2]); if (s) { this.setActive(this.wb.sheets.indexOf(s)); sheet = s; ref = m[3]; } }
    let g = parseRange(ref);
    if (!g) { const nm = this.wb.names.get(ref.toUpperCase()) || this.wb.names.get(sheet.id + ':' + ref.toUpperCase()); if (nm) { const mm = /^(?:'?([^'!]+)'?!)?(.+)$/.exec(nm.ref); if (mm) { if (mm[1]) { const s = this.wb.sheetByName(mm[1]); if (s) this.setActive(this.wb.sheets.indexOf(s)); } g = parseRange(mm[2]); } } }
    if (!g) return false;
    this.sel.set([g], { r: g.r1, c: g.c1 }); this.grid.ensureVisible(g.r1, g.c1); return true;
  }

  // ---- objects (charts, pictures) and marks over the grid -----------------------------------------------------------------------------------------------------
  layoutObjects() { if (this.objects) this.objects.layout(); }
  layoutMarks() { if (this.marks) this.marks.layout(); }

  // ---- statistics for the status bar ----------------------------------------------------------------------------------------------------------------------------------
  selectionStats() {
    const sh = this.sheet; let count = 0, nums = 0, sum = 0, min = Infinity, max = -Infinity;
    const seen = this.ranges.length > 1 ? new Set() : null;
    for (const g0 of this.ranges) {
      const g = normRange(g0); const area = (g.r2 - g.r1 + 1) * (g.c2 - g.c1 + 1);
      const visit = (r, c) => {
        if (sh.rowSize.get(r) === 0 || sh.colSize.get(c) === 0) return;
        const key = r * MAXC + c;
        const value = sh.cells.get(key)?.v;
        if (value == null || value === '' || seen?.has(key)) return;
        seen?.add(key);
        count++;
        if (typeof value === 'number') { nums++; sum += value; min = Math.min(min, value); max = Math.max(max, value); }
      };
      if (area > sh.cells.size * 2 + 100) { for (const k of sh.cells.keys()) { const r = Math.floor(k / MAXC), c = k - r * MAXC; if (rangeContains(g, r, c)) visit(r, c); } }
      else for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) visit(r, c);
    }
    return { count, nums, sum, avg: nums ? sum / nums : 0, min: nums ? min : 0, max: nums ? max : 0 };
  }
}
