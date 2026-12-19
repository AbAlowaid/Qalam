// A small, fast XML reader for OOXML (no DOM, so it runs in Node and in workers).
// Element: { n: local name, a: attributes, c: child elements, t: text }

const ENT = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
export function unescapeXml(s) {
  if (s.indexOf('&') < 0) return s;
  return s.replace(/&(#x[0-9a-fA-F]+|#\d+|amp|lt|gt|quot|apos);/g, (m, e) => {
    if (e[0] === '#') { const cp = e[1] === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10); try { return String.fromCodePoint(cp); } catch { return ''; } }
    return ENT[e];
  });
}
export function escapeXml(s) {
  return String(s).replace(/[&<>"]/g, c => (c === '&' ? '&amp;' : c === '<' ? '&lt;' : c === '>' ? '&gt;' : '&quot;')).replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F]/g, '');
}

const TOKEN = /<!--[\s\S]*?-->|<!\[CDATA\[([\s\S]*?)\]\]>|<\?[\s\S]*?\?>|<!DOCTYPE[^>]*>|<(\/?)([A-Za-z_][\w:.-]*)((?:\s+[^\s=\/>]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(\/?)>|([^<]+)/g;
const ATTR = /([^\s=\/>]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
const local = n => { const i = n.indexOf(':'); return i < 0 ? n : n.slice(i + 1); };

export function parseXml(src) {
  const root = { n: '#root', a: {}, c: [], t: '' }; const stack = [root]; let cur = root;
  TOKEN.lastIndex = 0; let m;
  while ((m = TOKEN.exec(src))) {
    if (m[2] !== undefined) {
      const closing = m[2] === '/', name = local(m[3]);
      if (closing) { stack.pop(); cur = stack[stack.length - 1] || root; continue; }
      const a = {};
      if (m[4]) { ATTR.lastIndex = 0; let am; while ((am = ATTR.exec(m[4]))) { const k = am[1]; if (k === 'xmlns' || k.startsWith('xmlns:')) continue; a[k.startsWith('r:') ? k : local(k) === k ? k : k.slice(k.indexOf(':') + 1)] = unescapeXml(am[2] !== undefined ? am[2] : am[3]); } }
      const el = { n: name, a, c: [], t: '' };
      cur.c.push(el);
      if (m[5] !== '/') { stack.push(el); cur = el; }
    } else if (m[1] !== undefined) cur.t += m[1];
    else if (m[6] !== undefined) { const t = m[6]; if (cur !== root) cur.t += unescapeXml(t); }
  }
  return root.c[0] || root;
}

export const kid = (el, name) => (el ? el.c.find(x => x.n === name) || null : null);
export const kids = (el, name) => (el ? el.c.filter(x => x.n === name) : []);
export const attr = (el, k, d = undefined) => (el && el.a[k] !== undefined ? el.a[k] : d);
export const textOf = el => { if (!el) return ''; let s = el.t; for (const k of el.c) s += textOf(k); return s; };
// <si><t>..</t></si> or rich text runs <r><t>..</t></r> (phonetic runs <rPh> are skipped)
export function stringItem(si) { let s = ''; for (const x of si.c) { if (x.n === 't') s += x.t; else if (x.n === 'r') { const t = kid(x, 't'); if (t) s += t.t; } } return s; }
