// Local storage of documents (IndexedDB). Files never leave the device.
const DB = 'warraq-daftar', STORE = 'docs', HAND = 'handoff';
let dbp = null;
function open() {
  if (dbp) return dbp;
  dbp = new Promise((res, rej) => {
    const r = indexedDB.open(DB, 2);
    r.onupgradeneeded = () => { const db = r.result; if (!db.objectStoreNames.contains(STORE)) db.createObjectStore(STORE, { keyPath: 'id' }); if (!db.objectStoreNames.contains(HAND)) db.createObjectStore(HAND); };
    r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error);
  });
  return dbp;
}
const tx = async (store, mode, fn) => { const db = await open(); return new Promise((res, rej) => { const t = db.transaction(store, mode); const out = fn(t.objectStore(store)); t.oncomplete = () => res(out && 'result' in out ? out.result : out); t.onerror = () => rej(t.error); t.onabort = () => rej(t.error); }); };

export const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
export async function saveDoc(rec) { try { await tx(STORE, 'readwrite', s => s.put(rec)); return true; } catch { return false; } }
export async function loadDoc(id) { try { return await tx(STORE, 'readonly', s => s.get(id)); } catch { return null; } }
export async function deleteDoc(id) { try { await tx(STORE, 'readwrite', s => s.delete(id)); return true; } catch { return false; } }
export async function listDocs({ strict = false } = {}) {
  try {
    const db = await open();
    return await new Promise((res, rej) => { const out = []; const c = db.transaction(STORE).objectStore(STORE).openCursor(); c.onsuccess = () => { const cur = c.result; if (cur) { const { id, name, updated, sheets, cells, preview } = cur.value; out.push({ id, name, updated, sheets, cells, preview }); cur.continue(); } else res(out.sort((a, b) => b.updated - a.updated)); }; c.onerror = () => rej(c.error); });
  } catch (error) { if (strict) throw error; return []; }
}
// A file handed over from another Warraq page or the installed app's "open with".
export async function handoff(file) {
  const key = newId();
  await tx(HAND, 'readwrite', s => s.put({ name: file.name, blob: file }, key));
  return key;
}
export async function takeHandoff() {
  const id = new URLSearchParams(location.search).get('handoff');
  const key = id && id !== '1' ? id : 'file';
  try {
    return await tx(HAND, 'readwrite', s => {
      const req = s.get(key);
      s.delete(key);
      return req;
    });
  } catch { return null; }
}
