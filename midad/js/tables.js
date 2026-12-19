// Table structure. A table is rows of cells with optional colspan and rowspan, so every operation first
// builds a grid that says which cell covers which position.
import { makeBlock, makeCell, finishBlock, parseStyle, roundTo } from './model.js';

export const rowsOf = t => [...t.rows].filter(r => !r.classList.contains('pgsp'));
export function gridOf(t) {
  const rows = rowsOf(t), grid = [];
  rows.forEach((tr, r) => {
    grid[r] = grid[r] || [];
    let c = 0;
    for (const td of tr.cells) {
      while (grid[r][c]) c++;
      const cs = Math.max(1, parseInt(td.getAttribute('colspan')) || 1), rs = Math.max(1, parseInt(td.getAttribute('rowspan')) || 1);
      for (let dr = 0; dr < rs && r + dr < rows.length; dr++) {
        grid[r + dr] = grid[r + dr] || [];
        for (let dc = 0; dc < cs; dc++) grid[r + dr][c + dc] = td;
      }
      td._r = r; td._c = c; td._cs = cs; td._rs = Math.min(rs, rows.length - r);
      c += cs;
    }
  });
  const cols = Math.max(0, ...grid.map(r => r.length));
  return { rows, grid, cols };
}
const blank = dir => { const td = makeCell(); td.append(finishBlock(makeBlock('p', dir ? { dir } : {}))); return td; };
const set = (td, k, v) => { if (v > 1) td.setAttribute(k, String(v)); else td.removeAttribute(k); };
const originIndex = (tr, col) => { let n = 0; for (const td of tr.cells) { if (td._c < col) n++; } return n; };

function widthsOf(t) {
  const cols = [...t.querySelectorAll(':scope > colgroup > col')];
  return cols.map(c => parseFloat(parseStyle(c.getAttribute('style')).width) || 0);
}
export function setWidths(t, w) {
  let cg = t.querySelector(':scope > colgroup');
  if (!cg) { cg = document.createElement('colgroup'); t.prepend(cg); }
  const sum = w.reduce((a, b) => a + b, 0) || 1;
  cg.replaceChildren(...w.map(x => { const c = document.createElement('col'); c.setAttribute('style', 'width:' + roundTo(x / sum * 100, 2) + '%'); return c; }));
}
export function equalize(t) {
  const { cols } = gridOf(t);
  setWidths(t, Array(cols).fill(1));
}

export function insertRow(t, td, after) {
  const { rows, grid, cols } = gridOf(t);
  const r0 = td._r + (after ? td._rs : 0);
  const tr = document.createElement('tr');
  const seen = new Set();
  let first = null;
  for (let c = 0; c < cols; c++) {
    const above = grid[r0 - 1]?.[c], below = grid[r0]?.[c];
    if (above && above === below) { if (!seen.has(above)) { seen.add(above); set(above, 'rowspan', above._rs + 1); } continue; }
    const n = blank(t.getAttribute('dir'));
    first = first || n;
    tr.append(n);
  }
  if (r0 < rows.length) rows[r0].before(tr); else (rows[0]?.parentNode || t).append(tr);
  return first || tr.cells[0];
}
export function deleteRow(t, td) {
  const { rows, grid, cols } = gridOf(t);
  if (rows.length <= 1) return false;
  const r = td._r, tr = rows[r];
  const seen = new Set();
  for (let c = 0; c < cols; c++) {
    const cell = grid[r][c];
    if (!cell || seen.has(cell)) continue;
    seen.add(cell);
    if (cell._r < r) set(cell, 'rowspan', cell._rs - 1);
    else if (cell._rs > 1) { // the cell starts here and continues below: it moves down one row
      const next = rows[r + 1];
      set(cell, 'rowspan', cell._rs - 1);
      next.insertBefore(cell, next.cells[originIndex(next, cell._c)] || null);
    }
  }
  const target = (rows[r + 1] || rows[r - 1]);
  tr.remove();
  return target;
}
export function insertCol(t, td, after) {
  const { rows, grid, cols } = gridOf(t);
  const at = td._c + (after ? td._cs : 0);
  const seen = new Set();
  let made = null;
  rows.forEach((tr, r) => {
    const left = grid[r]?.[at - 1], right = grid[r]?.[at];
    if (left && left === right) { if (!seen.has(left)) { seen.add(left); set(left, 'colspan', left._cs + 1); } return; }
    const n = blank(t.getAttribute('dir'));
    if (right && right._r < r) { /* a tall cell is to the right; its own column keeps going */ }
    tr.insertBefore(n, tr.cells[originIndex(tr, at)] || null);
    if (r === td._r) made = n;
  });
  const w = widthsOf(t);
  const base = w.length === cols ? w : Array(cols).fill(100 / Math.max(1, cols));
  const avg = base.reduce((a, b) => a + b, 0) / Math.max(1, cols);
  base.splice(at, 0, avg);
  setWidths(t, base);
  return made;
}
export function deleteCol(t, td) {
  const { rows, grid, cols } = gridOf(t);
  if (cols <= 1) return false;
  const c = td._c, seen = new Set();
  rows.forEach((tr, r) => {
    const cell = grid[r][c];
    if (!cell || seen.has(cell)) return;
    seen.add(cell);
    if (cell._cs > 1) set(cell, 'colspan', cell._cs - 1); else cell.remove();
  });
  const w = widthsOf(t);
  if (w.length === cols) { w.splice(c, 1); setWidths(t, w); }
  for (const tr of rows) if (!tr.cells.length) tr.remove();
  const next = grid[td._r]?.[c + 1] || grid[td._r]?.[c - 1];
  return next || t.rows[0]?.cells[0];
}
// Cells in the rectangle between two cells.
export function cellsBetween(t, a, b) {
  const { grid, rows, cols } = gridOf(t);
  const r1 = Math.min(a._r, b._r), r2 = Math.max(a._r + a._rs - 1, b._r + b._rs - 1);
  const c1 = Math.min(a._c, b._c), c2 = Math.max(a._c + a._cs - 1, b._c + b._cs - 1);
  const out = new Set();
  for (let r = r1; r <= r2 && r < rows.length; r++) for (let c = c1; c <= c2 && c < cols; c++) if (grid[r][c]) out.add(grid[r][c]);
  return [...out];
}

// Merge the cells in the rectangle around `cells` into one. The rectangle grows until it covers whole cells.
// Text in the other cells follows the first one's text; an empty cell adds nothing. Returns the merged cell or null.
export function mergeCells(t, cells) {
  const { grid, rows, cols } = gridOf(t);
  if (cells.length < 2) return null;
  let r1 = Infinity, c1 = Infinity, r2 = -1, c2 = -1;
  for (const td of cells) { r1 = Math.min(r1, td._r); c1 = Math.min(c1, td._c); r2 = Math.max(r2, td._r + td._rs - 1); c2 = Math.max(c2, td._c + td._cs - 1); }
  for (let again = true; again;) {
    again = false;
    for (let r = r1; r <= r2; r++) for (let c = c1; c <= c2; c++) {
      const td = grid[r]?.[c];
      if (!td) continue;
      if (td._r < r1 || td._c < c1 || td._r + td._rs - 1 > r2 || td._c + td._cs - 1 > c2) {
        r1 = Math.min(r1, td._r); c1 = Math.min(c1, td._c); r2 = Math.max(r2, td._r + td._rs - 1); c2 = Math.max(c2, td._c + td._cs - 1); again = true;
      }
    }
  }
  r2 = Math.min(r2, rows.length - 1); c2 = Math.min(c2, cols - 1);
  const target = grid[r1][c1];
  const seen = new Set([target]);
  for (let r = r1; r <= r2; r++) for (let c = c1; c <= c2; c++) {
    const td = grid[r][c];
    if (!td || seen.has(td)) continue;
    seen.add(td);
    const kids = [...td.children].filter(p => !(p.localName === 'p' && !p.textContent.trim() && !p.querySelector('img')));
    const first = target.children.length === 1 && !target.textContent.trim() && !target.querySelector('img');
    if (kids.length && first) target.replaceChildren();
    target.append(...kids);
    td.remove();
  }
  if (!target.firstChild) target.append(finishBlock(makeBlock('p', {})));
  set(target, 'colspan', c2 - c1 + 1);
  set(target, 'rowspan', r2 - r1 + 1);
  return target;
}
// Undo a merge: the cell goes back to one grid square and new empty cells fill the rest.
export function splitCell(t, td) {
  const { rows } = gridOf(t);
  const cs = td._cs, rs = td._rs;
  if (cs <= 1 && rs <= 1) return false;
  const dir = t.getAttribute('dir');
  for (let r = td._r; r < td._r + rs && r < rows.length; r++) {
    for (let c = td._c; c < td._c + cs; c++) {
      if (r === td._r && c === td._c) continue;
      const n = blank(dir); n._c = c;
      rows[r].insertBefore(n, rows[r].cells[originIndex(rows[r], c)] || null);
    }
  }
  td.removeAttribute('colspan'); td.removeAttribute('rowspan');
  return td;
}
// The boundaries between columns as fractions of the table width, from the column list.
export function columnEdges(t) {
  const w = widthsOf(t);
  const { cols } = gridOf(t);
  const base = w.length === cols && w.every(x => x > 0) ? w : Array(cols).fill(100 / Math.max(1, cols));
  const sum = base.reduce((a, b) => a + b, 0) || 1;
  let acc = 0;
  return base.map(x => (acc += x / sum));
}
export { widthsOf };
