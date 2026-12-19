// Font registry: the bundled families, how a PDF font name maps onto them,
// and the fallback chain used when a family lacks a character.
// The same chain drives the on-screen CSS font stack and the PDF export,
// so what you see while typing is what gets written to the file.

export const FAMILIES = {
  arimo:   { id: 'arimo',   css: 'Arimo',           kind: 'sans',  script: 'latin',  label: { en: 'Arimo (Arial style)',        ar: 'Arimo (نمط Arial)' },
             files: { r: 'arimo-400', b: 'arimo-700', i: 'arimo-400i', bi: 'arimo-700i' } },
  tinos:   { id: 'tinos',   css: 'Tinos',           kind: 'serif', script: 'latin',  label: { en: 'Tinos (Times style)',        ar: 'Tinos (نمط Times)' },
             files: { r: 'tinos-400', b: 'tinos-700', i: 'tinos-400i', bi: 'tinos-700i' } },
  cousine: { id: 'cousine', css: 'Cousine',         kind: 'mono',  script: 'latin',  label: { en: 'Cousine (Courier style)',    ar: 'Cousine (نمط Courier)' },
             files: { r: 'cousine-400', b: 'cousine-700', i: 'cousine-400i', bi: 'cousine-700i' } },
  plexar:  { id: 'plexar',  css: 'IBM Plex Sans Arabic', kind: 'sans', script: 'arabic', label: { en: 'IBM Plex Sans Arabic', ar: 'IBM Plex Sans Arabic' },
             files: { r: 'plexar-400', b: 'plexar-700' } },
  cairo:   { id: 'cairo',   css: 'Cairo',           kind: 'sans',  script: 'arabic', label: { en: 'Cairo',                      ar: 'القاهرة (Cairo)' },
             files: { r: 'cairo-400', b: 'cairo-700' } },
  tajawal: { id: 'tajawal', css: 'Tajawal',         kind: 'sans',  script: 'arabic', label: { en: 'Tajawal',                    ar: 'تجوال (Tajawal)' },
             files: { r: 'tajawal-400', b: 'tajawal-700' } },
  kufi:    { id: 'kufi',    css: 'Noto Kufi Arabic', kind: 'sans', script: 'arabic', label: { en: 'Noto Kufi Arabic',           ar: 'نوتو كوفي' },
             files: { r: 'kufi-400', b: 'kufi-700' } },
  naskh:   { id: 'naskh',   css: 'Noto Naskh Arabic', kind: 'serif', script: 'arabic', label: { en: 'Noto Naskh Arabic',       ar: 'نوتو نسخ' },
             files: { r: 'naskh-400', b: 'naskh-700' } },
  almarai: { id: 'almarai', css: 'Almarai',        kind: 'sans',  script: 'arabic', label: { en: 'Almarai',                    ar: 'المراعي (Almarai)' },
             files: { r: 'almarai-400', b: 'almarai-700' } },
  notosansar: { id: 'notosansar', css: 'Noto Sans Arabic', kind: 'sans', script: 'arabic', label: { en: 'Noto Sans Arabic',     ar: 'نوتو سانس عربي' },
             files: { r: 'notosansar-400', b: 'notosansar-700' } },
  harmattan: { id: 'harmattan', css: 'Harmattan',   kind: 'sans',  script: 'arabic', label: { en: 'Harmattan',                  ar: 'هرمتان (Harmattan)' },
             files: { r: 'harmattan-400', b: 'harmattan-700' } },
  lateef:  { id: 'lateef',  css: 'Lateef',          kind: 'serif', script: 'arabic', label: { en: 'Lateef',                     ar: 'لطيف (Lateef)' },
             files: { r: 'lateef-400', b: 'lateef-700' } },
  scheherazade: { id: 'scheherazade', css: 'Scheherazade New', kind: 'serif', script: 'arabic', label: { en: 'Scheherazade New', ar: 'شهرزاد (Scheherazade)' },
             files: { r: 'scheherazade-400', b: 'scheherazade-700' } },
  lato:    { id: 'lato',    css: 'Lato',            kind: 'sans',  script: 'latin',  label: { en: 'Lato',                       ar: 'Lato' },
             files: { r: 'lato-400', b: 'lato-700', i: 'lato-400i', bi: 'lato-700i' } },
  ptserif: { id: 'ptserif', css: 'PT Serif',        kind: 'serif', script: 'latin',  label: { en: 'PT Serif',                   ar: 'PT Serif' },
             files: { r: 'ptserif-400', b: 'ptserif-700', i: 'ptserif-400i', bi: 'ptserif-700i' } },
  amiri:   { id: 'amiri',   css: 'Amiri',           kind: 'serif', script: 'arabic', label: { en: 'Amiri',                      ar: 'أميري (Amiri)' },
             files: { r: 'amiri-400', b: 'amiri-700', i: 'amiri-400i', bi: 'amiri-700i' } },
};

export const PICKER_ORDER = ['arimo', 'lato', 'tinos', 'ptserif', 'cousine', 'plexar', 'notosansar', 'cairo', 'tajawal', 'almarai', 'harmattan', 'kufi', 'naskh', 'amiri', 'lateef', 'scheherazade'];

// Used only to render typed signatures into an image.
export const SIGNATURE_FONTS = [
  { id: 'dancing',    css: 'Dancing Script',  file: 'dancing-400',       script: 'latin' },
  { id: 'greatvibes', css: 'Great Vibes',     file: 'sig-greatvibes',    script: 'latin' },
  { id: 'allura',     css: 'Allura',          file: 'sig-allura',        script: 'latin' },
  { id: 'sacramento', css: 'Sacramento',      file: 'sig-sacramento',    script: 'latin' },
  { id: 'mrdafoe',    css: 'Mr Dafoe',        file: 'sig-mrdafoe',       script: 'latin' },
  { id: 'caveat',     css: 'Caveat',          file: 'caveat-400',        script: 'latin' },
  { id: 'aref',       css: 'Aref Ruqaa',      file: 'aref-400',          script: 'arabic' },
  { id: 'gulzar',     css: 'Gulzar',          file: 'sig-gulzar',        script: 'arabic' },
  { id: 'katibeh',    css: 'Katibeh',         file: 'sig-katibeh',       script: 'arabic' },
  { id: 'mirza',      css: 'Mirza',           file: 'sig-mirza',         script: 'arabic' },
  { id: 'rakkas',     css: 'Rakkas',          file: 'sig-rakkas',        script: 'arabic' },
  { id: 'reemkufi',   css: 'Reem Kufi Ink',   file: 'sig-reemkufi',      script: 'arabic' },
];

const SIGNATURE_BY_ID = Object.fromEntries(SIGNATURE_FONTS.map(f => [f.id, f]));

export function styleKey(bold, italic) { return bold && italic ? 'bi' : bold ? 'b' : italic ? 'i' : 'r'; }

// Pick the best available file for a family + style. synthItalic is true when
// the family has no italic cut, so the caller can shear the glyphs instead.
export function resolveFile(familyId, bold, italic) {
  const fam = FAMILIES[familyId] || FAMILIES.arimo;
  const want = styleKey(bold, italic);
  if (fam.files[want]) return { file: fam.files[want], synthItalic: false, synthBold: false, family: fam };
  // Closest cut, then fake what is missing (slant for italic, outline stroke for bold).
  const hasB = !!fam.files.b, hasI = !!fam.files.i;
  if (italic && bold) {
    if (hasB) return { file: fam.files.b, synthItalic: true, synthBold: false, family: fam };
    if (hasI) return { file: fam.files.i, synthItalic: false, synthBold: true, family: fam };
    return { file: fam.files.r, synthItalic: true, synthBold: true, family: fam };
  }
  if (italic) return { file: fam.files.r, synthItalic: true, synthBold: false, family: fam };
  if (bold) return { file: fam.files.r, synthItalic: false, synthBold: true, family: fam };
  return { file: fam.files.r || Object.values(fam.files)[0], synthItalic: false, synthBold: false, family: fam };
}

// Families tried in order when the chosen one has no glyph for a character.
export function fallbackChain(familyId) {
  const fam = FAMILIES[familyId] || FAMILIES.arimo;
  if (fam.embedded) return [fam.id, ...fallbackChain(fam.fallback)];
  const chain = [fam.id];
  const add = id => { if (!chain.includes(id)) chain.push(id); };
  if (fam.script === 'latin') {
    add(fam.kind === 'serif' ? 'amiri' : 'plexar');
    add(fam.kind === 'serif' ? 'tinos' : 'arimo');
  } else {
    add(fam.kind === 'serif' ? 'tinos' : 'arimo');
    add(fam.kind === 'serif' ? 'amiri' : 'plexar');
  }
  add('arimo'); add('plexar');
  return chain;
}

// Switching faces inside a joining sequence leaves isolated Arabic forms.
// Use a complete face for this box if an Arabic subset runs out of letters.
// Use the same decision for preview, line measurements and PDF output.
export function familyForText(family, text) {
  const face = FAMILIES[family];
  if (!face?.embedded || !face.arabic) return family;
  for (const ch of text || '') {
    if (/\p{Script_Extensions=Arabic}/u.test(ch) && !face.covers(ch.codePointAt(0))) return face.fallback;
  }
  return family;
}

export function cssStack(familyId) {
  return fallbackChain(familyId).map(id => `"${FAMILIES[id].css}"`).join(', ') + ', sans-serif';
}

// ---- Loading -------------------------------------------------------------

const loaded = new Map();      // file -> Promise<ArrayBuffer>
const customBytes = new Map(); // file -> ArrayBuffer (fonts the user added)
const faceLoaded = new Map();  // key -> Promise<void>

export function fontUrl(file) { return new URL(`../fonts/${file}.ttf`, import.meta.url).href; }

export function loadFontBytes(file) {
  if (customBytes.has(file)) return Promise.resolve(customBytes.get(file));
  if (!loaded.has(file)) {
    loaded.set(file, fetch(fontUrl(file)).then(r => {
      if (!r.ok) throw new Error('Font file missing: ' + file);
      return r.arrayBuffer();
    }));
  }
  return loaded.get(file);
}

// Register one @font-face per (family, style) so the browser can render it.
export function ensureFace(familyId, bold, italic) {
  const { file, family } = resolveFile(familyId, bold, italic);
  // Declare the file with its own weight and style. When an italic is requested
  // from a family that only has upright files, the browser then slants it itself,
  // which is what the export does too.
  const fileBold = /-700i?$|-b$|-bi$/.test(file);
  const fileItalic = /\di$|-i$|-bi$/.test(file);
  const key = `${family.css}|${file}`;
  if (!faceLoaded.has(key)) {
    const src = customBytes.has(file) ? customBytes.get(file) : `url(${fontUrl(file)})`;
    const ff = new FontFace(family.css, src, { weight: fileBold ? '700' : '400', style: fileItalic ? 'italic' : 'normal' });
    faceLoaded.set(key, ff.load().then(f => { document.fonts.add(f); }).catch(() => {}));
  }
  return faceLoaded.get(key);
}

// Make sure every face needed to show/measure a style is ready.
export async function ensureStyleReady(familyId, bold, italic) {
  const chain = fallbackChain(familyId);
  await Promise.all(chain.flatMap(id => [ensureFace(id, bold, italic)]));
}

export async function ensureSignatureFont(id) {
  const f = SIGNATURE_BY_ID[id];
  if (!f) return;
  const key = `sig|${f.css}`;
  if (!faceLoaded.has(key)) {
    const ff = new FontFace(f.css, `url(${fontUrl(f.file)})`);
    faceLoaded.set(key, ff.load().then(x => { document.fonts.add(x); }).catch(() => {}));
  }
  return faceLoaded.get(key);
}

// ---- Fonts the user adds (files or fonts installed on the device) --------------

let customSeq = 0;
export const normName = n => String(n || '').toLowerCase().replace(/^[a-z]{6}\+/, '').replace(/[^a-z0-9\u0600-\u06ff]/g, '');
export const customFamilies = () => Object.values(FAMILIES).filter(f => f.custom && !f.embedded);

// An embedded face belongs to one PDF font resource. Never use its name to
// satisfy a different document: two subsets can have disjoint alphabets.
function editable(fk) {
  const flags = fk['OS/2']?.fsType;
  return !flags || !(flags.noEmbedding || flags.viewOnly || flags.bitmapOnly || flags.noSubsetting);
}

export async function registerEmbedded(name, bytes, fk, style) {
  if (!editable(fk)) return null;
  const id = 'pdf' + (++customSeq);
  const cut = styleKey(style.bold, style.italic);
  const file = id + '-' + cut;
  const css = 'Warraq PDF ' + id;
  const face = new FontFace(css, bytes, {
    weight: style.bold ? '700' : '400', style: style.italic ? 'italic' : 'normal',
  });
  await face.load(); // let the browser's font sanitizer reject broken subsets
  document.fonts.add(face);
  customBytes.set(file, bytes);
  faceLoaded.set(css + '|' + file, Promise.resolve());
  FAMILIES[id] = {
    id, css, embedded: true, name, files: { r: file, [cut]: file },
    label: { en: name, ar: name }, fallback: style.family,
    script: FAMILIES[style.family].script, kind: FAMILIES[style.family].kind,
    arabic: fk.hasGlyphForCodePoint(0x0628) || fk.hasGlyphForCodePoint(0x0627),
    covers: cp => fk.hasGlyphForCodePoint(cp),
  };
  return id;
}

// files: { r, b, i, bi } -> ArrayBuffer. script: 'arabic' | 'latin'.
export function registerCustomFont({ id, name, files, script, kind = 'sans' }) {
  id = id || `u${++customSeq}`;
  const n = Number(String(id).replace(/\D/g, ''));
  if (n > customSeq) customSeq = n;
  const map = {};
  for (const k of Object.keys(files)) { map[k] = `${id}-${k}`; customBytes.set(map[k], files[k]); }
  FAMILIES[id] = {
    id, css: `Qalam User ${id}`, kind, script, custom: true, files: map, name,
    label: { en: name, ar: name }, names: [normName(name)].filter(x => x.length >= 3),
  };
  return id;
}
export function unregisterCustomFont(id) {
  const f = FAMILIES[id];
  if (!f || !f.custom) return;
  for (const file of Object.values(f.files)) customBytes.delete(file);
  delete FAMILIES[id];
}

// Read font files chosen by the user. Files of one family (regular, bold, italic) are grouped.
// TrueType and OpenType/CFF outlines can be subset into the exported PDF.
export async function addFontFiles(fileList) {
  const groups = new Map(), errors = [];
  for (const file of fileList) {
    try {
      const buf = await file.arrayBuffer();
      let fk = window.fontkit.create(new Uint8Array(buf));
      const tables = fk.directory?.tables;
      if (!tables?.cmap || !(tables.glyf || tables['CFF ']) || !editable(fk)) { errors.push({ name: file.name, reason: 'outlines' }); continue; }
      const name = fk.familyName || file.name.replace(/\.[^.]+$/, '');
      const tag = `${fk.subfamilyName || ''} ${file.name}`.toLowerCase();
      const bold = /bold|black|heavy/.test(tag) && !/semi|demi/.test(tag);
      const italic = /italic|oblique/.test(tag) || !!fk.italicAngle;
      const key = bold ? (italic ? 'bi' : 'b') : (italic ? 'i' : 'r');
      let g = groups.get(name);
      if (!g) { g = { name, files: {}, arabic: false, latin: false }; groups.set(name, g); }
      g.files[key] = buf;
      g.arabic = g.arabic || fk.hasGlyphForCodePoint(0x0628);
      g.latin = g.latin || fk.hasGlyphForCodePoint(0x0041);
    } catch (e) { errors.push({ name: file.name, reason: 'parse' }); }
  }
  const ids = [];
  for (const g of groups.values()) {
    if (!g.files.r) g.files.r = g.files.b || g.files.i || g.files.bi;
    // Older cuts may still be referenced by another tab or an undo snapshot.
    ids.push(registerCustomFont({ name: g.name, files: g.files, script: g.arabic && !g.latin ? 'arabic' : 'latin' }));
  }
  return { ids, errors };
}

// ---- Matching a PDF's font to a bundled family ---------------------------

const has = (s, re) => re.test(s);

// name: PostScript-ish name from the PDF ("ABCDEF+Calibri-BoldItalic").
// info: optional flags from pdf.js ({ bold, italic, serif, mono }).
// text: the string being edited, used to decide between Latin and Arabic families.
export function matchPdfFont(rawName, info = {}, text = '') {
  const name = String(rawName || '').replace(/^[A-Z]{6}\+/, '');
  const n = name.toLowerCase().replace(/[\s_]/g, '');
  const bold = !!info.bold || has(n, /bold|black|heavy|semibold|demi|extrabold/);
  const italic = !!info.italic || has(n, /italic|oblique|ital\b|-it\b|slanted/);
  // Pick an Arabic family only when Arabic letters outnumber Latin ones; a mostly
  // Latin line with a few Arabic words keeps its Latin family and falls back per glyph.
  const arCount = (text.match(/[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/g) || []).length;
  const laCount = (text.match(/[A-Za-z\u00C0-\u024F]/g) || []).length;
  const arabicText = arCount > 0 && arCount >= laCount;

  let family = null;
  let reason = '';
  const pick = (id, why) => { family = id; reason = why; };

  const mine = customFamilies().reverse().find(f => f.names.some(nm => normName(n).includes(nm)));
  if (mine) pick(mine.id, 'custom');
  else if (has(n, /cairo/)) pick('cairo', 'name');
  else if (has(n, /almarai/)) pick('almarai', 'name');
  else if (has(n, /harmattan/)) pick('harmattan', 'name');
  else if (has(n, /lateef/)) pick('lateef', 'name');
  else if (has(n, /scheherazade/)) pick('scheherazade', 'name');
  else if (has(n, /notosansarabic|notosansar\b/)) pick('notosansar', 'name');
  else if (has(n, /^lato|-lato|lato-/)) pick('lato', 'name');
  else if (has(n, /ptserif/)) pick('ptserif', 'name');
  else if (has(n, /tajawal/)) pick('tajawal', 'name');
  else if (has(n, /kufi/)) pick('kufi', 'name');
  else if (has(n, /amiri/)) pick('amiri', 'name');
  else if (has(n, /naskh|traditionalarabic|simplifiedarabic|arabictypesetting|sakkal|majalla|droidarabicnaskh|mcsnaskh|decotypenaskh|ae_?(?:arab|sultan)|akhbar|bahijnazanin|lotus|badr|mitra|yagut|zar|nazanin|titr/)) pick('naskh', 'name');
  else if (has(n, /janna|ge ?ss|gess|frutiger.*arab|din.?next.*arab|helvetica.*arab|neue.*arab|jazeera|myriad.*arab|bahij|thesans|stc|sst|noor|droidarabickufi|kufi|hacen|tanseek/) && arabicText) pick('notosansar', 'name');
  else if (has(n, /plex.*arab|dubai|segoeui|tahoma|arabic|ibmplex/) && arabicText) pick('plexar', 'name');
  else if (has(n, /courier|consolas|mono|menlo|lucidaconsole|andale|cousine|typewriter|source.?code|inconsolata/) || info.mono) pick('cousine', 'name');
  else if (has(n, /times|georgia|cambria|garamond|palatino|minion|bookantiqua|bookman|century|baskerville|didot|tinos|serif(?!.*sans)|caslon|merriweather|playfair|lora|libre|charter/) || (info.serif && !has(n, /sans|arial|helvet|calibri|verdana/))) pick('tinos', 'name');
  else if (has(n, /arial|helvet|calibri|verdana|tahoma|segoe|roboto|opensans|lato|inter|sans|gothic|trebuchet|futura|myriad|frutiger|univers|noto|arimo|dejavu|liberation|ubuntu|montserrat|poppins|nunito/)) pick('arimo', 'name');
  else if (info.serif) pick('tinos', 'flags');
  else pick('arimo', 'default');

  const fam = FAMILIES[family];
  // Latin family chosen but the text is Arabic: switch to the Arabic family
  // with the same character (serif -> Naskh, otherwise sans).
  if (arabicText && fam.script === 'latin' && !fam.custom) {
    family = fam.kind === 'serif' ? 'naskh' : 'plexar';
    reason = 'arabic';
  }
  return { family, bold, italic, reason, name };
}

export function describeFamily(id, lang) {
  const f = FAMILIES[id];
  return f ? (f.label[lang] || f.label.en) : id;
}

// Characters
export const ARABIC_RE = /[֐-ࣿיִ-﷿ﹰ-﻿]/;
export const STRONG_RTL_RE = /[֐-ࣿיִ-﷿ﹰ-﻿]/;
const STRONG_LTR_RE = /[A-Za-zÀ-ɏͰ-ϿЀ-ӿ]/;

// First strong character decides the paragraph direction (UAX #9 rule P2).
export function detectDir(text, fallback = 'ltr') {
  for (const ch of text) {
    if (STRONG_RTL_RE.test(ch) && /\p{L}/u.test(ch)) return 'rtl';
    if (STRONG_LTR_RE.test(ch)) return 'ltr';
  }
  return fallback;
}

// Text pulled out of a PDF often carries Arabic presentation forms (the shaped
// glyph shapes), Latin ligatures and NUL characters for glyphs with no Unicode
// value. Turn that back into plain letters so it can be edited and re-shaped.
const PRESENTATION_RE = /[\uFB00-\uFB06\uFB50-\uFDFF\uFE70-\uFEFF]/g;
export function normalizeExtracted(str) {
  return str.replace(/[\u0000\uFEFF]/g, '').replace(PRESENTATION_RE, ch => ch.normalize('NFKC').replace(/^ (?=\p{M})/u, ''));
}

// Device fonts are only enumerated after the user chooses this command.
// Return the single matching face, never a list of installed fonts.
export async function matchDeviceFont(original) {
  const name = normName(original?.replace(/-\d+$/, ''));
  if (!name) return null;
  const fonts = await window.queryLocalFonts();
  const match = fonts.find(f => normName(f.postscriptName) === name) ||
    fonts.find(f => normName(f.fullName) === name) ||
    fonts.find(f => normName(f.family) === name && /regular|normal|book/i.test(f.style));
  if (!match) return null;
  const file = new File([await match.blob()], match.postscriptName + '.ttf');
  return (await addFontFiles([file])).ids[0];
}
