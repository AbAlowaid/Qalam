// Mouse, touch, wheel and keyboard on the grid.
import { MAXR, MAXC } from './engine/values.js';
import { clamp } from './util.js';
import { t } from './i18n.js';

export function bindInteraction(app) {
  const g = app.grid, cv = g.canvas, host = g.host, sel = app.sel;
  let drag = null, lastTap = 0, lastTapCell = null, spaceDown = false;

  const pos = e => { const r = cv.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  const cursorFor = (h, p) => {
    if (!h) return 'default';
    if (g.onFillHandle(p.x, p.y)) return 'crosshair';
    if (h.type === 'colResize') return 'col-resize'; if (h.type === 'rowResize') return 'row-resize';
    if (h.type === 'colHeader' || h.type === 'rowHeader') return 'default';
    if (h.type === 'cell' && g.onSelEdge(p.x, p.y)) return 'move';
    return h.type === 'cell' ? 'cell' : 'default';
  };

  cv.addEventListener('pointermove', e => {
    if (drag || e.pointerType === 'touch') return; const p = pos(e); const h = g.hit(p.x, p.y);
    cv.style.cursor = cursorFor(h, p);
    if (h && h.type === 'cell') { const k = h.r * MAXC + h.c; const note = g.sheet.notes.get(k); app.showNote(note ? { note, x: e.clientX, y: e.clientY } : null); } else app.showNote(null);
  });
  cv.addEventListener('pointerleave', () => app.showNote(null));

  // Pointer events report detail 0, so repeated presses are counted here: same place, same device, within 500 ms.
  let lastPress = { t: -1e9, x: 0, y: 0, type: '', n: 0 };
  const pressCount = e => {
    const near = e.pointerType === lastPress.type && e.timeStamp - lastPress.t < 500 && Math.hypot(e.clientX - lastPress.x, e.clientY - lastPress.y) < 6;
    const n = near ? lastPress.n + 1 : 1;
    lastPress = { t: e.timeStamp, x: e.clientX, y: e.clientY, type: e.pointerType, n: n >= 2 ? 0 : n };
    return n;
  };
  cv.addEventListener('pointerdown', e => {
    if (e.button === 2) { const p = pos(e); const h = g.hit(p.x, p.y); app.pendingContext = h; if (h && h.type === 'cell' && !inSelection(h.r, h.c)) sel.click(h.r, h.c); else if (h && h.type === 'colHeader' && !colSelected(h.c)) sel.cols(h.c, h.c); else if (h && h.type === 'rowHeader' && !rowSelected(h.r)) sel.rows(h.r, h.r); return; }
    if (e.button !== 0) return; app.showNote(null);
    const presses = pressCount(e);
    const p = pos(e); const h = g.hit(p.x, p.y); if (!h) return;
    if (e.pointerType === 'touch') { touchStart(e, p, h); return; }
    cv.setPointerCapture(e.pointerId);
    const ed = app.editor;
    // while editing a formula, clicking a cell inserts a reference instead of leaving the editor
    if (ed.active && h.type === 'cell') {
      const ta = ed.edit.fromBar ? ed.bar : ed.ta;
      if (ed.isFormula && ed.expectsRef(ta)) { e.preventDefault(); const rg = { r1: h.r, c1: h.c, r2: h.r, c2: h.c }; ed.point(rg, app.sheet, true); drag = { kind: 'point', anchor: { r: h.r, c: h.c } }; return; }
      if (!ed.commit({ move: null })) { e.preventDefault(); return; }
    } else if (ed.active && !ed.commit({ move: null })) return;
    g.focus({ preventScroll: true }); e.preventDefault();
    if (h.type === 'corner') { sel.all(); return; }
    if (h.type === 'colResize') {
      if (presses >= 2) { app.autofitCols(sel.ranges.some(x => h.c >= x.c1 && h.c <= x.c2 && x.r1 === 0 && x.r2 === MAXR - 1) ? colsOfSelection() : [h.c]); return; }
      const cols = sel.ranges.some(x => h.c >= x.c1 && h.c <= x.c2 && x.r1 === 0 && x.r2 === MAXR - 1) ? colsOfSelection() : [h.c];
      drag = { kind: 'colResize', cols, start: p.x, sizes: cols.map(c => g.sheet.colSize.get(c)), c: h.c, base: g.sheet.colSize.get(h.c) }; return;
    }
    if (h.type === 'rowResize') {
      if (presses >= 2) { app.autofitRows(sel.ranges.some(x => h.r >= x.r1 && h.r <= x.r2 && x.c1 === 0 && x.c2 === MAXC - 1) ? rowsOfSelection() : [h.r]); return; }
      const rows = sel.ranges.some(x => h.r >= x.r1 && h.r <= x.r2 && x.c1 === 0 && x.c2 === MAXC - 1) ? rowsOfSelection() : [h.r];
      drag = { kind: 'rowResize', rows, start: p.y, sizes: rows.map(r => g.sheet.rowSize.get(r)), r: h.r, base: g.sheet.rowSize.get(h.r) }; return;
    }
    if (h.type === 'colUnhide') { app.setColHidden([h.c], false); return; }
    if (h.type === 'colHeader') {
      sel.cols(h.c, h.c, { shift: e.shiftKey, ctrl: e.ctrlKey || e.metaKey }); drag = { kind: 'cols', anchor: e.shiftKey ? g.sel.anchor.c : h.c, ctrl: e.ctrlKey || e.metaKey }; return;
    }
    if (h.type === 'rowHeader') {
      sel.rows(h.r, h.r, { shift: e.shiftKey, ctrl: e.ctrlKey || e.metaKey }); drag = { kind: 'rows', anchor: e.shiftKey ? g.sel.anchor.r : h.r, ctrl: e.ctrlKey || e.metaKey }; return;
    }
    // cell area
    if (g.onFillHandle(p.x, p.y)) { const rg = sel.last; drag = { kind: 'fill', src: { ...rg }, dir: null }; return; }
    if (presses === 2 && !e.shiftKey) { // double click: edit, or follow edge to data
      if (g.onSelEdge(p.x, p.y) && sel.last.r1 === sel.last.r2 && sel.last.c1 === sel.last.c2) { const j = sel.jump(h.r, h.c, 1, 0); sel.cell(j.r, j.c); return; }
      app.startEdit(h.r, h.c, { mode: 'edit' }); return;
    }
    if (g.onSelEdge(p.x, p.y) && !e.shiftKey && inSelection(h.r, h.c) && (sel.last.r1 !== sel.last.r2 || sel.last.c1 !== sel.last.c2 || g.onSelEdge(p.x, p.y))) {
      drag = { kind: 'move', src: { ...sel.last }, grab: { r: h.r, c: h.c }, to: null }; return;
    }
    const ctrl = e.ctrlKey || e.metaKey;
    // follow hyperlinks with Ctrl/Cmd+click
    if (ctrl && g.sheet.links.has(h.r * MAXC + h.c)) { app.openLink(g.sheet.links.get(h.r * MAXC + h.c)); return; }
    sel.click(h.r, h.c, { shift: e.shiftKey, ctrl });
    drag = { kind: 'select' };
  });

  cv.addEventListener('pointermove', e => {
    if (!drag || (e.pointerType === 'touch' && !drag.handle)) return; const p = pos(e);
    if (drag.handle) { // aim from the handle's own corner (the handle sits just outside it); a press that barely moves is a tap
      if (!drag.moved && Math.hypot(p.x - drag.px, p.y - drag.py) < 6) return; drag.moved = true;
      p.x = drag.ox + (p.x - drag.px); p.y = drag.oy + (p.y - drag.py);
    }
    switch (drag.kind) {
      case 'select': { const c = autoScroll(p); sel.extendTo(c.r, c.c); break; }
      case 'point': { const c = autoScroll(p); const a = drag.anchor; app.editor.point({ r1: Math.min(a.r, c.r), c1: Math.min(a.c, c.c), r2: Math.max(a.r, c.r), c2: Math.max(a.c, c.c) }, app.sheet, false); break; }
      case 'cols': { const c = g.colAtV(g.rtl ? g.W - p.x : p.x); sel.cols(drag.anchor, c, { shift: true }); autoScroll(p, true); break; }
      case 'rows': { const r = g.rowAtV(p.y); sel.rows(drag.anchor, r, { shift: true }); autoScroll(p, true); break; }
      case 'colResize': { const d = (g.rtl ? -(p.x - drag.start) : p.x - drag.start) / g.z; drag.cols.forEach((c, i) => g.sheet.colSize.set(c, Math.max(8, Math.round((drag.cols.length > 1 ? drag.sizes[i] : drag.base) + d)))); g.invalidate(); app.layoutObjects(); app.showSizeTip(e, Math.round(g.sheet.colSize.get(drag.c)) + ' px'); break; }
      case 'rowResize': { const d = (p.y - drag.start) / g.z; drag.rows.forEach((r, i) => g.sheet.rowSize.set(r, Math.max(6, Math.round((drag.rows.length > 1 ? drag.sizes[i] : drag.base) + d)))); g.invalidate(); app.layoutObjects(); app.showSizeTip(e, Math.round(g.sheet.rowSize.get(drag.r)) + ' px'); break; }
      case 'fill': {
        const h = g.hit(p.x, p.y); if (!h || h.type !== 'cell') break; const s = drag.src; autoScroll(p);
        let dir = null, r2 = s.r2, c2 = s.c2, r1 = s.r1, c1 = s.c1;
        const dr = h.r > s.r2 ? h.r - s.r2 : h.r < s.r1 ? h.r - s.r1 : 0, dc = h.c > s.c2 ? h.c - s.c2 : h.c < s.c1 ? h.c - s.c1 : 0;
        if (Math.abs(dr) >= Math.abs(dc) && dr) { dir = dr > 0 ? 'down' : 'up'; if (dr > 0) r2 = h.r; else r1 = h.r; } else if (dc) { dir = dc > 0 ? 'right' : 'left'; if (dc > 0) c2 = h.c; else c1 = h.c; }
        drag.dir = dir; drag.dst = { r1, c1, r2, c2 }; g.dragPreview = dir ? drag.dst : null; g.invalidate(); break;
      }
      case 'move': {
        const h = g.hit(p.x, p.y); if (!h || h.type !== 'cell') break; const s = drag.src; const dr = h.r - drag.grab.r, dc = h.c - drag.grab.c;
        const r1 = clamp(s.r1 + dr, 0, MAXR - (s.r2 - s.r1 + 1)), c1 = clamp(s.c1 + dc, 0, MAXC - (s.c2 - s.c1 + 1));
        drag.to = { r1, c1, r2: r1 + s.r2 - s.r1, c2: c1 + s.c2 - s.c1 }; g.dragPreview = drag.to; g.invalidate(); break;
      }
      default: break;
    }
  });
  const endDrag = e => {
    if (!drag || drag.kind === 'touch') return; const d = drag; drag = null; g.dragPreview = null;
    if (d.handle && !d.moved) { // a handle that was only tapped passes the tap to the cell beneath it
      const q = pos(e), h = g.hit(q.x, q.y); if (h && app.commitActive()) applyTap(h, performance.now()); g.invalidate(); app.emit('selection'); return;
    }
    if (d.kind === 'colResize') { const sizes = d.cols.map(c => g.sheet.colSize.get(c)); d.cols.forEach((c, i) => g.sheet.colSize.set(c, d.sizes[i])); for (let i = 0; i < d.cols.length; i++) app.doc.setSizes(g.sheet, 'col', [d.cols[i]], sizes[i]); app.hideSizeTip(); }
    else if (d.kind === 'rowResize') { const sizes = d.rows.map(r => g.sheet.rowSize.get(r)); d.rows.forEach((r, i) => g.sheet.rowSize.set(r, d.sizes[i])); for (let i = 0; i < d.rows.length; i++) { app.doc.setSizes(g.sheet, 'row', [d.rows[i]], sizes[i]); g.sheet.rowManual = g.sheet.rowManual || new Set(); g.sheet.rowManual.add(d.rows[i]); } app.hideSizeTip(); }
    else if (d.kind === 'fill' && d.dir && d.dst) { app.doc.fillRange(g.sheet, d.src, d.dst, d.dir, { copyOnly: e && e.altKey }); sel.set([d.dst], { r: d.src.r1, c: d.src.c1 }); }
    else if (d.kind === 'move' && d.to && (d.to.r1 !== d.src.r1 || d.to.c1 !== d.src.c1)) app.moveSelection(d.src, d.to, e && (e.ctrlKey || e.altKey));
    g.invalidate(); app.emit('selection');
  };
  cv.addEventListener('pointerup', endDrag); cv.addEventListener('pointercancel', endDrag);
  cv.addEventListener('lostpointercapture', () => { if (drag && drag.kind !== 'touch') endDrag(); });

  function autoScroll(p, noCell) {
    const m = 24; let dx = 0, dy = 0; const box = g.contentBox();
    if (p.x < box.x + m) dx = -(box.x + m - p.x); else if (p.x > g.W - m) dx = p.x - (g.W - m);
    if (p.y < box.y + m) dy = -(box.y + m - p.y); else if (p.y > g.H - m) dy = p.y - (g.H - m);
    if (g.rtl) dx = -dx; if (dx || dy) { g.scrollBy(dx * 0.6, dy * 0.6); }
    if (noCell) return null; const x = clamp(p.x, 0, g.W - 1), y = clamp(p.y, g.headH, g.H - 1); const vx = g.rtl ? g.W - x : x;
    return { r: g.rowAtV(y), c: g.colAtV(Math.max(g.headW, vx)) };
  }
  const inSelection = (r, c) => sel.ranges.some(x => r >= x.r1 && r <= x.r2 && c >= x.c1 && c <= x.c2);
  const colSelected = c => sel.ranges.some(x => x.r1 === 0 && x.r2 === MAXR - 1 && c >= x.c1 && c <= x.c2);
  const rowSelected = r => sel.ranges.some(x => x.c1 === 0 && x.c2 === MAXC - 1 && r >= x.r1 && r <= x.r2);
  const colsOfSelection = () => { const s = new Set(); for (const x of sel.ranges) if (x.r1 === 0 && x.r2 === MAXR - 1) for (let c = x.c1; c <= x.c2 && s.size < 2000; c++) s.add(c); return [...s]; };
  const rowsOfSelection = () => { const s = new Set(); for (const x of sel.ranges) if (x.c1 === 0 && x.c2 === MAXC - 1) for (let r = x.r1; r <= x.r2 && s.size < 2000; r++) s.add(r); return [...s]; };

  // ---- wheel & zoom -----------------------------------------------------------------------------------------------------------
  host.addEventListener('wheel', e => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      const delta = clamp(e.deltaY * (e.deltaMode === 1 ? 16 : 1), -80, 80);
      app.setZoom(g.z * Math.exp(-delta * 0.0026), pos(e));
      return;
    }
    let dx = e.deltaX, dy = e.deltaY; if (e.deltaMode === 1) { dx *= 32; dy *= 32; } else if (e.deltaMode === 2) { dx *= g.W; dy *= g.H; }
    if (e.shiftKey && !dx) { dx = dy; dy = 0; }
    if (g.rtl) dx = -dx; g.scrollBy(dx, dy);
  }, { passive: false });

  // Selection handles (touch): stretch the selection from either corner, or drag the fill handle.
  app.beginHandleDrag = (e, kind) => {
    const rg = sel.last; if (!rg) return; e.preventDefault(); e.stopPropagation();
    if (!app.commitActive()) return;
    const n = { r1: Math.min(rg.r1, rg.r2), c1: Math.min(rg.c1, rg.c2), r2: Math.max(rg.r1, rg.r2), c2: Math.max(rg.c1, rg.c2) };
    const rr = g.rangeRect(n), p0 = pos(e), inset = 5, side = g.rtl ? -1 : 1;
    const end = [g.rtl ? rr.x + inset : rr.x + rr.w - inset, rr.y + rr.h - inset], start = [g.rtl ? rr.x + rr.w - inset : rr.x + inset, rr.y + inset];
    cv.setPointerCapture(e.pointerId);
    const base = { handle: true, px: p0.x, py: p0.y };
    if (kind === 'fill') drag = { ...base, kind: 'fill', src: n, dir: null, ox: end[0], oy: end[1] };
    else if (kind === 'start') { sel.set([n], g.sel.active, { r: n.r2, c: n.c2 }, { r: n.r1, c: n.c1 }); drag = { ...base, kind: 'select', ox: start[0], oy: start[1] }; }
    else { sel.set([n], g.sel.active, { r: n.r1, c: n.c1 }, { r: n.r2, c: n.c2 }); drag = { ...base, kind: 'select', ox: end[0], oy: end[1] }; }
    void side;
  };
  // ---- touch: drag to scroll with momentum, tap to select, double tap to edit, pinch to zoom -----------------------------------------
  const touches = new Map(); let pinch = null, fling = null;
  app.panOrTap = (e, tap) => {
    e.preventDefault();
    e.stopPropagation();
    touchStart(e, pos(e), { type: 'overlay', tap });
  };
  function touchStart(e, p, h) {
    cv.setPointerCapture(e.pointerId); touches.set(e.pointerId, { x: e.clientX, y: e.clientY, t: performance.now() });
    if (fling) { cancelAnimationFrame(fling); fling = null; }
    if (touches.size > 2) return;
    if (touches.size === 2) { const [a, b] = [...touches.values()]; pinch = { d: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)), z: g.z }; drag = { kind: 'touch', moved: true }; return; }
    drag = { kind: 'touch', sx: e.clientX, sy: e.clientY, lx: e.clientX, ly: e.clientY, moved: false, h, v: [{ x: e.clientX, y: e.clientY, t: performance.now() }], id: e.pointerId, t0: performance.now() };
    if (h.type === 'colResize') drag.base = g.sheet.colSize.get(h.c);
    if (h.type === 'rowResize') drag.base = g.sheet.rowSize.get(h.r);
  }
  cv.addEventListener('pointermove', touchMove);
  cv.addEventListener('pointerup', touchEnd);
  cv.addEventListener('pointercancel', touchEnd);
  function touchMove(e) {
    if (e.pointerType !== 'touch') return; const t0 = touches.get(e.pointerId); if (!t0) return; t0.x = e.clientX; t0.y = e.clientY;
    if (pinch && touches.size === 2) { const [a, b] = [...touches.values()]; const d = Math.hypot(a.x - b.x, a.y - b.y); app.setZoom(pinch.z * d / pinch.d, pos({ clientX: (a.x + b.x) / 2, clientY: (a.y + b.y) / 2 })); return; }
    if (!drag || drag.kind !== 'touch' || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.lx, dy = e.clientY - drag.ly; if (!drag.moved && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 8) return; drag.moved = true;
    if (drag.h && (drag.h.type === 'colResize' || drag.h.type === 'rowResize')) { return; }
    if (!drag.axis) drag.axis = Math.abs(dx) > 2.5 * Math.abs(dy) ? 'x' : Math.abs(dy) > 2.5 * Math.abs(dx) ? 'y' : 'both';
    g.scrollBy(drag.axis === 'y' ? 0 : g.rtl ? dx : -dx, drag.axis === 'x' ? 0 : -dy); drag.lx = e.clientX; drag.ly = e.clientY; const now = performance.now();
    drag.v.push({ x: e.clientX, y: e.clientY, t: now });
    while (drag.v.length > 2 && now - drag.v[0].t > 100) drag.v.shift();
  }
  // A tap on a cell selects it; a second tap on the same cell soon after edits it. Headers select their line.
  function applyTap(h, now) {
    if (h.type === 'cell') {
      const same = lastTapCell && lastTapCell.r === h.r && lastTapCell.c === h.c;
      if (same && now - lastTap < 450) { app.startEdit(h.r, h.c, { mode: 'edit' }); lastTap = 0; return; }
      sel.click(h.r, h.c); lastTap = now; lastTapCell = { r: h.r, c: h.c };
    } else if (h.type === 'colHeader') sel.cols(h.c, h.c); else if (h.type === 'rowHeader') sel.rows(h.r, h.r); else if (h.type === 'corner') sel.all();
  }
  function touchEnd(e) {
    if (e.pointerType !== 'touch') return; touches.delete(e.pointerId); if (touches.size < 2) pinch = null;
    if (touches.size) return;
    const d = drag; if (!d || d.kind !== 'touch' || d.id !== e.pointerId) return; drag = null;
    if (e.type === 'pointercancel') return;
    if (d.moved && d.base != null) {
      const col = d.h.type === 'colResize';
      const delta = col ? (e.clientX - d.sx) * (g.rtl ? -1 : 1) : e.clientY - d.sy;
      if (Math.abs(delta) >= 8) app.doc.setSizes(g.sheet, col ? 'col' : 'row', [col ? d.h.c : d.h.r], Math.max(12, Math.round(d.base + delta / g.z)));
      return;
    }
    if (!d.moved) { // tap
      const h = d.h; const now = performance.now();
      const ed = app.editor;
      if (h.type === 'cell' && ed.active && ed.isFormula && ed.expectsRef(ed.edit.fromBar ? ed.bar : ed.ta)) {
        ed.point({ r1: h.r, c1: h.c, r2: h.r, c2: h.c }, app.sheet, true);
        return;
      }
      if (!app.commitActive()) return;
      if (h.tap) {
        // The compatibility click can target a newly opened menu under the finger.
        const cancelClick = ev => {
          if (!ev.isTrusted || !ev.detail || Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) > 12) return;
          ev.preventDefault(); ev.stopImmediatePropagation(); cleanup();
        };
        function cleanup() {
          document.removeEventListener('click', cancelClick, true);
          document.removeEventListener('pointerdown', cleanup, true);
        }
        document.addEventListener('click', cancelClick, true);
        document.addEventListener('pointerdown', cleanup, true);
        setTimeout(cleanup, 450);
        return h.tap();
      }
      applyTap(h, now);
      return;
    }
    const a = d.v[0], b = d.v.at(-1), sheet = g.sheet;
    let last = performance.now();
    if (last - b.t > 80 || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const dt = Math.max(16, b.t - a.t);
    let vx = d.axis === 'y' ? 0 : clamp((b.x - a.x) * (g.rtl ? 1 : -1) / dt, -2.4, 2.4);
    let vy = d.axis === 'x' ? 0 : clamp((a.y - b.y) / dt, -2.4, 2.4);
    const step = now => {
      const elapsed = clamp(now - last, 0, 48), decay = Math.exp(-elapsed / 190);
      last = now;
      if (g.sheet !== sheet || Math.hypot(vx, vy) < .03) { fling = null; return; }
      g.scrollBy(vx * elapsed, vy * elapsed);
      vx *= decay; vy *= decay;
      fling = requestAnimationFrame(step);
    };
    if (Math.hypot(vx, vy) > .15) fling = requestAnimationFrame(step);
  }

  // ---- context menu -----------------------------------------------------------------------------------------------------------------
  host.addEventListener('contextmenu', e => { e.preventDefault(); app.openContextMenu(e.clientX, e.clientY, app.pendingContext); });
  let pressTimer = null;
  cv.addEventListener('pointerdown', e => { if (e.pointerType !== 'touch') return; clearTimeout(pressTimer); pressTimer = setTimeout(() => { if (drag && drag.kind === 'touch' && !drag.moved) { navigator.vibrate && navigator.vibrate(8); const hit = g.hit(pos(e).x, pos(e).y);
      if (hit?.type === 'cell' && !inSelection(hit.r, hit.c)) sel.click(hit.r, hit.c);
      app.openContextMenu(e.clientX, e.clientY, hit);
      drag.moved = true; } }, 520); });
  cv.addEventListener('pointerup', () => clearTimeout(pressTimer)); cv.addEventListener('pointermove', () => { if (drag && drag.moved) clearTimeout(pressTimer); });

  // ---- keyboard ---------------------------------------------------------------------------------------------------------------------
  document.addEventListener('keydown', e => {
    if (e.target.closest?.('#toolLinks, .tool-switch')) return;
    if (e.defaultPrevented || e.isComposing || app.dom.app.dataset.view !== 'editor') return;
    if (app.objects?.selected && /^(Arrow|Delete|Backspace|Escape)/.test(e.key)) return;
    if (e.target.closest?.('button') && ['Enter', ' '].includes(e.key)) return;
    const tag = (document.activeElement && document.activeElement.tagName) || ''; const inField = /INPUT|TEXTAREA|SELECT/.test(tag) || (document.activeElement && document.activeElement.isContentEditable);
    if (document.querySelector('.veil')) return; // a dialog is open
    const mod = e.ctrlKey || e.metaKey; const k = e.key; const ed = app.editor;
    if (inField && document.activeElement !== g.catcher) { if (mod && app.handleGlobalKey(e, true)) return; return; }
    if (ed.active) return;
    if (app.handleGlobalKey(e, false)) return;
    const sh = e.shiftKey;
    const hd = g.rtl ? -1 : 1;
    switch (k) {
      case 'ArrowDown': e.preventDefault(); sel.move(1, 0, { shift: sh, ctrl: mod }); return;
      case 'ArrowUp': e.preventDefault(); sel.move(-1, 0, { shift: sh, ctrl: mod }); return;
      case 'ArrowLeft': e.preventDefault(); sel.move(0, -hd, { shift: sh, ctrl: mod }); return;
      case 'ArrowRight': e.preventDefault(); sel.move(0, hd, { shift: sh, ctrl: mod }); return;
      case 'Tab': e.preventDefault(); sel.advance(sh ? 'left' : 'right'); return;
      case 'Enter': e.preventDefault(); if (sh) sel.advance('up'); else if (mod) app.startEdit(sel.active.r, sel.active.c, { mode: 'edit' }); else app.startEdit(sel.active.r, sel.active.c, { mode: 'edit' }); return;
      case 'Home': e.preventDefault(); if (mod) sel.cell(0, 0); else sel.home(false, sh); return;
      case 'End': e.preventDefault(); sel.end(mod); return;
      case 'PageDown': e.preventDefault(); if (e.altKey) g.scrollBy(g.W * 0.8, 0); else sel.page(1, sh); return;
      case 'PageUp': e.preventDefault(); if (e.altKey) g.scrollBy(-g.W * 0.8, 0); else sel.page(-1, sh); return;
      case 'Delete': e.preventDefault(); app.clearSelection(); return;
      case 'Backspace': e.preventDefault(); app.startEdit(sel.active.r, sel.active.c, { text: '', mode: 'enter' }); return;
      case 'F2': e.preventDefault(); app.startEdit(sel.active.r, sel.active.c, { mode: 'edit' }); return;
      case 'Escape': if (g.copyRange) { g.copyRange = null; g.invalidate(); } return;
      case ' ': if (mod) { e.preventDefault(); sel.cols(sel.active.c, sel.active.c, { shift: false }); return; } if (sh) { e.preventDefault(); sel.rows(sel.active.r, sel.active.r); return; } break;
      default: break;
    }
    // typing starts editing
    if (!mod && !e.altKey && k.length === 1) { e.preventDefault(); app.startEdit(sel.active.r, sel.active.c, { text: k, mode: 'enter' }); }
  });

  // clipboard events (real ones carry the system clipboard)
  document.addEventListener('copy', e => { if (inEditor()) return; if (!document.querySelector('.veil') && app.copySelection(false, e)) { /* handled */ } });
  document.addEventListener('cut', e => { if (inEditor()) return; if (!document.querySelector('.veil') && app.copySelection(true, e)) { /* handled */ } });
  document.addEventListener('paste', e => { if (inEditor() || document.querySelector('.veil')) return; e.preventDefault(); app.pasteEvent(e); });
  const inEditor = () => { if (app.dom.app.dataset.view !== 'editor') return true; const a = document.activeElement; return a && (a === app.editor.ta || a === app.editor.bar || (/INPUT|TEXTAREA/.test(a.tagName) && a !== g.catcher)); };

  return { cancelDrag: () => { drag = null; } };
}
