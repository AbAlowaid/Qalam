// The keyboard rule: shrink to the visible height only when a keyboard is open and the page is not pinch-zoomed.
import assert from 'node:assert/strict';
const { visibleHeight, bindKeyboard } = await import('../sheets/js/viewport.js');
assert.equal(visibleHeight({ innerHeight: 800, height: 800, scale: 1 }), null, 'no keyboard');
assert.equal(visibleHeight({ innerHeight: 800, height: 760, scale: 1 }), null, 'a collapsing address bar is not a keyboard');
assert.equal(visibleHeight({ innerHeight: 800, height: 470, scale: 1 }), 470, 'keyboard open');
assert.equal(visibleHeight({ innerHeight: 800, height: 400, scale: 2 }), null, 'a pinch-zoomed page is not a keyboard');
assert.equal(visibleHeight({ innerHeight: 800, height: 0, scale: 1 }), null);
// bindKeyboard reacts to resize events, keeps the typed cell in view, and cleans up
const listeners = {}; const props = {}; const calls = [];
const vv = { height: 800, scale: 1, addEventListener: (k, f) => { listeners[k] = f; }, removeEventListener: k => { delete listeners[k]; } };
const win = { visualViewport: vv, innerHeight: 800, document: { documentElement: { style: { setProperty: (k, v) => { props[k] = v; }, removeProperty: k => { delete props[k]; } } } }, requestAnimationFrame: f => { f(); return 1; }, scrollTo: () => calls.push('scroll') };
const app = { grid: { resize: () => calls.push('resize'), ensureVisible: (r, c, pad) => calls.push(['visible', r, c, pad]) }, editor: { active: true, edit: { r: 12, c: 3 }, place: () => calls.push('place') } };
const off = bindKeyboard(app, win);
vv.height = 450; listeners.resize(); assert.equal(props['--vvh'], '450px'); assert.deepEqual(calls.filter(c => Array.isArray(c)), [['visible', 12, 3, 8]]); assert.ok(calls.includes('place'));
vv.height = 800; listeners.resize(); assert.equal(props['--vvh'], undefined, 'height returns to the browser value when the keyboard closes');
off(); assert.equal(Object.keys(listeners).length, 0);
console.log('PASS keyboard sizing follows the visible viewport and ignores pinch zoom');
