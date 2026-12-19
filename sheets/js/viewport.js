// The on-screen keyboard. On phones it covers the bottom of the page without shrinking the layout, so the sheet
// tabs and the cell being typed in would sit underneath it. While it is open, size the app to what is still visible.
// Pinch-zooming the page also shrinks the visual viewport, so a zoomed page is never mistaken for a keyboard.
export const KEYBOARD_MIN = 120;

// Height the app should take, or null to leave it at the browser's own value.
export function visibleHeight({ innerHeight, height, scale }) {
  if (!(height > 0) || Math.abs((scale || 1) - 1) > 0.02) return null;
  return innerHeight - height > KEYBOARD_MIN ? Math.round(height) : null;
}

export function bindKeyboard(app, win = window) {
  const vv = win.visualViewport; if (!vv) return () => {};
  const root = win.document.documentElement; let last = null, pending = false;
  const sync = () => {
    const h = visibleHeight({ innerHeight: win.innerHeight, height: vv.height, scale: vv.scale });
    if (h === last) return; last = h;
    if (h === null) root.style.removeProperty('--vvh'); else root.style.setProperty('--vvh', h + 'px');
    app.grid.resize && app.grid.resize();
    const e = app.editor && app.editor.active && app.editor.edit; // keep the cell being typed in above the keyboard
    if (h !== null && e) { app.grid.ensureVisible(e.r, e.c, 8); app.editor.place && app.editor.place(); }
    if (h !== null) win.scrollTo(0, 0);
  };
  const queue = () => { if (pending) return; pending = true; win.requestAnimationFrame(() => { pending = false; sync(); }); };
  vv.addEventListener('resize', queue); vv.addEventListener('scroll', queue); sync();
  return () => { vv.removeEventListener('resize', queue); vv.removeEventListener('scroll', queue); };
}
