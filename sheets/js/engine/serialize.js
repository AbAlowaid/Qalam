// Lossless JSON form of a workbook, used for autosave and recovery in the browser.
import { Doc } from './doc.js';
import { MAXC, XlError, errFromCode } from './values.js';
import { Sheet } from './model.js';

const enc = v => (v instanceof XlError ? { e: v.code } : v);
const dec = v => (v && typeof v === 'object' && v.e ? errFromCode(v.e) || v : v);
const b64 = u8 => { let s = ''; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000)); return btoa(s); };
const unb64 = s => { const bin = atob(s); const u8 = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i); return u8; };

export function toJSON(doc, encodeImage = b64) {
  const wb = doc.wb;
  return {
    v: 1, active: wb.active, styles: wb.styles.list, props: wb.props, locale: wb.locale, defaults: { w: wb.defaultColW, h: wb.defaultRowH },
    names: [...wb.names].map(([k, v]) => [k, v]), tables: [...wb.tables].map(([k, v]) => [k, v]), nextId: wb.nextId,
    sheets: wb.sheets.map(s => ({
      id: s.id, name: s.name, visible: s.visible, rtl: s.rtl, showGrid: s.showGrid, showHeaders: s.showHeaders, tabColor: s.tabColor, zoom: s.zoom, freeze: s.freeze,
      colDef: s.colSize.def, rowDef: s.rowSize.def, colSize: [...s.colSize.over], rowSize: [...s.rowSize.over], colStyle: [...s.colStyle], rowStyle: [...s.rowStyle],
      merges: s.merges, cf: s.cf, dv: s.dv, links: [...s.links], notes: [...s.notes], print: s.print, sel: s.sel, scroll: s.scroll, groups: { rows: [...s.groups.rows], cols: [...s.groups.cols] },
      filter: s.filter ? { ...s.filter, cols: Object.fromEntries(Object.entries(s.filter.cols || {}).map(([k, v]) => [k, { ...v, hide: v.hide ? [...v.hide] : undefined }])) } : null,
      pivot: s.pivot, sparks: s.sparks, charts: s.charts, images: s.images.map(im => ({ ...im, data: encodeImage(im.data) })),
      cells: [...s.cells].filter(([, c]) => c.of === undefined).map(([k, c]) => { const o = [k]; const x = {}; if (c.v !== null && c.v !== undefined && c.f === undefined) x.v = enc(c.v); if (c.f !== undefined) { x.f = c.f; if (c.v !== null && c.v !== undefined) x.c = enc(c.v); } if (c.s) x.s = c.s; o.push(x); return o; }),
    })),
  };
}

export function fromJSON(j, decodeImage = unb64) {
  const doc = new Doc(); const wb = doc.wb; wb.sheets.length = 0;
  wb.styles.list = j.styles; wb.styles.map = new Map(j.styles.map((s, i) => [JSON.stringify(s), i]));
  wb.props = j.props || wb.props; wb.locale = j.locale || wb.locale; wb.active = j.active || 0; wb.nextId = j.nextId || 1;
  if (j.defaults) { wb.defaultColW = j.defaults.w; wb.defaultRowH = j.defaults.h; }
  for (const [k, v] of j.names || []) wb.names.set(k, v);
  for (const [k, v] of j.tables || []) wb.tables.set(k, v);
  for (const s of j.sheets) {
    const sh = new Sheet(wb, s.name, s.id); wb.sheets.push(sh);
    Object.assign(sh, { visible: s.visible, rtl: s.rtl, showGrid: s.showGrid, showHeaders: s.showHeaders, tabColor: s.tabColor, zoom: s.zoom, freeze: s.freeze, merges: s.merges, cf: s.cf, dv: s.dv, charts: s.charts || [], print: s.print || sh.print, sel: s.sel || sh.sel, scroll: s.scroll || sh.scroll, pivot: s.pivot || null, sparks: s.sparks || [] });
    sh.colSize.setDefault(s.colDef); sh.rowSize.setDefault(s.rowDef);
    for (const [k, v] of s.colSize) sh.colSize.over.set(k, v); for (const [k, v] of s.rowSize) sh.rowSize.over.set(k, v);
    sh.colSize._keys = null; sh.rowSize._keys = null;
    sh.colStyle = new Map(s.colStyle); sh.rowStyle = new Map(s.rowStyle); sh.links = new Map(s.links); sh.notes = new Map(s.notes);
    sh.groups = { rows: new Map(s.groups.rows), cols: new Map(s.groups.cols) };
    if (s.filter) { sh.filter = { ...s.filter, cols: Object.fromEntries(Object.entries(s.filter.cols || {}).map(([k, v]) => [k, { ...v, hide: v.hide ? new Set(v.hide) : undefined }])) }; }
    sh.images = (s.images || []).map(im => ({ ...im, data: decodeImage(im.data) }));
    for (const [k, x] of s.cells) {
      const cell = {}; if (x.f !== undefined) { cell.f = x.f; cell.v = x.c !== undefined ? dec(x.c) : null; } else cell.v = x.v !== undefined ? dec(x.v) : null;
      if (x.s) cell.s = x.s; sh.cells.set(k, cell); const r = Math.floor(k / MAXC); if (r > sh.ext.r) sh.ext.r = r; if (k % MAXC > sh.ext.c) sh.ext.c = k % MAXC;
    }
  }
  if (!wb.sheets.length) wb.addSheet('Sheet1');
  doc.calc.rebuild(); doc.calc.fullRecalc();
  doc.undoStack.length = 0; doc.dirty = false;
  return doc;
}
