// Country lookup for the Map chart. Accepts English or Arabic names, common short forms and ISO codes.
// The outlines load on first use so the spreadsheet itself does not pay for them.

let world = null, loading = null, index = null;

// Plain-text key: no case, diacritics, tatweel or Arabic letter variants.
export function normalizeName(value) {
  return String(value ?? '')
    .normalize('NFKD').replace(/\p{M}/gu, '').replace(/\u0640/g, '')
    .toLowerCase()
    .replace(/[أإآٱ]/g, 'ا').replace(/ة/g, 'ه').replace(/ى/g, 'ي').replace(/ؤ/g, 'و').replace(/ئ/g, 'ي')
    .replace(/&/g, ' and ').replace(/[.'’`"()،,\-_/]/g, ' ')
    .replace(/\b(the|of|republic|rep)\b/g, '')
    .replace(/\s+/g, ' ').trim();
}

// Alternative names, keyed by ISO alpha-2. Natural Earth uses short forms such as "Dem. Rep. Congo".
const ALIASES = {
  US: ['usa', 'u s a', 'u s', 'us', 'america', 'united states', 'united states of america', 'الولايات المتحدة', 'الولايات المتحدة الامريكية', 'امريكا'],
  GB: ['uk', 'u k', 'great britain', 'britain', 'england', 'المملكة المتحدة', 'بريطانيا', 'بريطانيا العظمى'],
  AE: ['uae', 'emirates', 'الامارات', 'الإمارات', 'الامارات العربية المتحدة'],
  SA: ['ksa', 'saudi', 'السعودية', 'المملكة العربية السعودية'],
  CD: ['drc', 'dr congo', 'democratic republic of the congo', 'democratic republic of congo', 'congo kinshasa', 'congo (kinshasa)', 'الكونغو الديمقراطية', 'جمهورية الكونغو الديمقراطية'],
  CG: ['republic of the congo', 'congo brazzaville', 'congo (brazzaville)', 'جمهورية الكونغو'],
  CI: ['ivory coast', 'cote d ivoire', 'ساحل العاج'],
  CZ: ['czech republic', 'التشيك', 'الجمهورية التشيكية'],
  KR: ['korea', 'republic of korea', 'south korea', 'كوريا', 'كوريا الجنوبية'],
  KP: ['democratic peoples republic of korea', 'north korea', 'كوريا الشمالية'],
  MK: ['macedonia', 'north macedonia', 'مقدونيا', 'مقدونيا الشمالية'],
  SZ: ['swaziland', 'eswatini', 'اسواتيني', 'سوازيلاند'],
  TL: ['east timor', 'timor leste', 'تيمور الشرقية'],
  BA: ['bosnia', 'bosnia and herzegovina', 'البوسنة', 'البوسنة والهرسك'],
  DO: ['dominican republic', 'الجمهورية الدومينيكية'],
  CF: ['central african republic', 'افريقيا الوسطى', 'جمهورية افريقيا الوسطى'],
  GQ: ['equatorial guinea', 'غينيا الاستوائية'],
  SS: ['south sudan', 'جنوب السودان'],
  EH: ['western sahara', 'الصحراء الغربية'],
  FK: ['falkland islands', 'falklands'],
  SB: ['solomon islands'],
  TF: ['french southern and antarctic lands'],
  MM: ['burma', 'ميانمار', 'بورما'],
  VN: ['viet nam', 'فيتنام'],
  LA: ['lao', 'lao pdr', 'لاوس'],
  SY: ['syrian arab republic', 'سوريا', 'سورية'],
  IR: ['islamic republic of iran', 'ايران'],
  TR: ['turkiye', 'türkiye', 'تركيا'],
  RU: ['russian federation', 'روسيا'],
  PS: ['palestinian territories', 'state of palestine', 'فلسطين', 'الاراضي الفلسطينية'],
  NL: ['holland', 'the netherlands', 'هولندا'],
  CV: ['cape verde'],
};

function buildIndex(data) {
  const map = new Map();
  const put = (key, rec) => { const k = normalizeName(key); if (k && !map.has(k)) map.set(k, rec); };
  for (const rec of data.countries) {
    const [a2, a3, en, ar] = rec;
    put(en, rec); put(ar, rec);
    if (a2) put(a2, rec); if (a3) put(a3, rec);
  }
  for (const [a2, names] of Object.entries(ALIASES)) {
    const rec = data.countries.find(c => c[0] === a2); if (rec) for (const n of names) put(n, rec);
  }
  return map;
}

export const worldIfLoaded = () => world;
export function loadWorld() {
  if (world) return Promise.resolve(world);
  loading ||= import('./world.js').then(m => {
    world = m.WORLD; index = buildIndex(world);
    if (typeof document !== 'undefined') document.dispatchEvent(new CustomEvent('daftar:geo'));
    return world;
  }).catch(() => { loading = null; return null; });
  return loading;
}

// The country record for a cell value, or null.
export function matchCountry(value) {
  if (!index) return null;
  const k = normalizeName(value);
  return k ? index.get(k) || null : null;
}
