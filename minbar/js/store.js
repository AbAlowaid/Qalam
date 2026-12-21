// Local storage of presentations (IndexedDB). Presentations never leave the device.
// Files handed over from other Warraq pages use the shared handoff in sheets/js/store.js.
export { takeHandoff, handoff, newId } from '../../sheets/js/store.js';

const DB = 'warraq-minbar', STORE = 'decks';
let dbp = null;
function open() {
  if (dbp) return dbp;
  dbp = new Promise((res, rej) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => { if (!r.result.objectStoreNames.contains(STORE)) r.result.createObjectStore(STORE, { keyPath: 'id' }); };
    r.onsuccess = () => res(r.result);
    r.onerror = () => { dbp = null; rej(r.error); };
    r.onblocked = () => rej(new Error('blocked'));
  });
  return dbp;
}
async function run(mode, fn) {
  const db = await open();
  return new Promise((res, rej) => {
    const t = db.transaction(STORE, mode);
    const out = fn(t.objectStore(STORE));
    t.oncomplete = () => res(out && 'result' in out ? out.result : out);
    t.onerror = () => rej(t.error);
    t.onabort = () => rej(t.error);
  });
}
export const saveDeck = async rec => { try { await run('readwrite', s => s.put(rec)); return true; } catch { return false; } };
export const loadDeck = async id => { try { return await run('readonly', s => s.get(id)); } catch { return null; } };
export const deleteDeck = async id => { try { await run('readwrite', s => s.delete(id)); return true; } catch { return false; } };
// The list never reads the slides or their pictures, only the summary fields.
export async function listDecks({ strict = false } = {}) {
  try {
    const db = await open();
    return await new Promise((res, rej) => {
      const out = [];
      const c = db.transaction(STORE).objectStore(STORE).openCursor();
      c.onsuccess = () => {
        const cur = c.result;
        if (cur) { const { id, name, updated, slides, words, preview, dir } = cur.value; out.push({ id, name, updated, slides, words, preview, dir }); cur.continue(); }
        else res(out.sort((a, b) => b.updated - a.updated));
      };
      c.onerror = () => rej(c.error);
    });
  } catch (error) { if (strict) throw error; return []; }
}
