// Document state and undo history.
//
//   pages:   ordered list of { id, docId, src, rot, w, h }
//              docId + src point at a page of a loaded PDF (src is a 0-based index),
//              or docId is null for a blank page. rot is the extra rotation the
//              user applied (0, 90, 180, 270). w and h are the page size in points
//              at its natural rotation.
//   objects: pageId -> array of objects, drawn in order (last is on top).
//   docs:    docId -> { id, name, bytes, pdf (pdf.js), source (pdf-lib) }  (not in history)
//   assets:  assetId -> { bytes, mime, url, w, h }                (not in history)
//
// History stores clones of pages + objects only, so undo is cheap and exact.

let seq = 0;
export const uid = (p = 'o') => `${p}${Date.now().toString(36)}${(++seq).toString(36)}`;

const listeners = new Map(); // event -> Set<fn>
export function on(evt, fn) {
  if (!listeners.has(evt)) listeners.set(evt, new Set());
  listeners.get(evt).add(fn);
  return () => listeners.get(evt).delete(fn);
}
function emit(evt, data) { (listeners.get(evt) || []).forEach(fn => fn(data)); }

export const state = {
  name: '',
  docs: new Map(),
  assets: new Map(),
  pages: [],
  objects: {},
  history: [],
  cursor: -1,
  savedCursor: -1,
};

let lastGroup = null;

const clone = v => (typeof structuredClone === 'function' ? structuredClone(v) : JSON.parse(JSON.stringify(v)));

function snapshot() {
  return { pages: clone(state.pages), objects: clone(state.objects) };
}

export function resetDocument(name) {
  lastGroup = null;
  state.name = name || '';
  state.nameCustom = false; // true once the user renames the file
  state.docs = new Map();      // new containers, never cleared: a document set aside in a tab keeps its own
  state.assets = new Map();
  state.pages = [];
  state.objects = {};
  state.history = [];
  state.cursor = -1;
  state.savedCursor = -1;
}

// A whole document (pages, objects, files and undo history) so it can be set aside in a tab and brought back.
export function captureDoc() {
  return { name: state.name, nameCustom: state.nameCustom, docs: state.docs, assets: state.assets, pages: state.pages, objects: state.objects, history: state.history, cursor: state.cursor, savedCursor: state.savedCursor };
}
export function loadDoc(d) {
  lastGroup = null;
  Object.assign(state, d);
  emit('history');
}

// Call after the initial document has been set up.
export function initHistory() {
  lastGroup = null;
  state.history = [snapshot()];
  state.cursor = 0;
  state.savedCursor = 0;
  emit('history');
}

// Record the current pages/objects as one undo step.
//   scope: { structure: bool, pageIds: [...] } tells the viewer what to redraw.
export function commit(scope = {}, { group = null } = {}) {
  const next = snapshot();
  const previous = state.history[state.cursor];
  // Slider change events and no-op edits must not use up an undo step.
  if (!previous || JSON.stringify(previous) !== JSON.stringify(next)) {
    const merge = group && group === lastGroup && state.cursor > 0
      && state.cursor !== state.savedCursor && state.cursor === state.history.length - 1;
    if (state.savedCursor > state.cursor) state.savedCursor = -1;
    state.history = state.history.slice(0, state.cursor + 1);
    if (merge) state.history[state.cursor] = next;
    else state.history.push(next);
    if (state.history.length > 120) {
      state.history.shift();
      state.savedCursor = Math.max(-1, state.savedCursor - 1);
    }
    state.cursor = state.history.length - 1;
    lastGroup = group;
  } else if (lastGroup !== group) lastGroup = null;
  emit('change', scope);
  emit('history');
}

function restore(i) {
  lastGroup = null;
  const s = state.history[i];
  state.pages = clone(s.pages);
  state.objects = clone(s.objects);
  state.cursor = i;
  emit('change', { structure: true, all: true, fromHistory: true });
  emit('history');
}

export const canUndo = () => state.cursor > 0;
export const canRedo = () => state.cursor < state.history.length - 1;
export function undo() { if (canUndo()) restore(state.cursor - 1); }
export function redo() { if (canRedo()) restore(state.cursor + 1); }
export const isDirty = () => state.cursor !== state.savedCursor;
export function markSaved() { lastGroup = null; state.savedCursor = state.cursor; emit('history'); }

export const pageById = id => state.pages.find(p => p.id === id);
export const objectsOf = pid => (state.objects[pid] || (state.objects[pid] = []));
export function findObject(id) {
  for (const pid of Object.keys(state.objects)) {
    const o = state.objects[pid].find(x => x.id === id);
    if (o) return { obj: o, pageId: pid };
  }
  return null;
}

// Register image bytes as an asset (kept outside history so undo can switch between versions).
export function addAsset(bytes, mime, w, h) {
  const id = uid('a');
  const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
  state.assets.set(id, { bytes, mime, url, w, h });
  return id;
}
