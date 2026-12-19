// Starting points. Each one is written in the language the interface is using, so an Arabic document starts as
// right-to-left Arabic text rather than as an English page to be translated.
import { makeBlock, addText, finishBlock, emptyTable, defaultSettings, newListId } from './model.js';

const hijri = () => { try { return new Intl.DateTimeFormat('ar-SA-u-ca-islamic-umalqura-nu-arab', { dateStyle: 'long' }).format(new Date()); } catch { return ''; } };
const gregorian = ar => new Intl.DateTimeFormat(ar ? 'ar-SA-u-ca-gregory-nu-arab' : 'en-GB', { dateStyle: 'long' }).format(new Date());

function build(ar, lines) {
  const dir = ar ? 'rtl' : 'ltr';
  const out = [];
  for (const [kind, text, extra = {}] of lines) {
    if (kind === 'table') { out.push(text); continue; }
    const b = makeBlock(kind, { dir: 'auto', ...extra });
    if (text) addText(b, text, extra.st || {});
    out.push(finishBlock(b));
  }
  void dir;
  return out;
}
function table(ar, rows, widths) {
  const t = emptyTable(rows.length, rows[0].length, ar ? 'rtl' : 'ltr');
  const cells = t.querySelectorAll('td');
  let i = 0;
  for (const row of rows) for (const text of row) { const p = cells[i++].firstChild; p.replaceChildren(); addText(p, text); finishBlock(p); }
  if (widths) { const cols = t.querySelectorAll('col'); widths.forEach((w, k) => cols[k].setAttribute('style', 'width:' + w + '%')); }
  return t;
}

export const TEMPLATES = [
  { id: 'blank', en: 'Blank document', ar: 'مستند فارغ', desc: ['An empty page.', 'صفحة فارغة.'], icon: 'file',
    build: ar => ({ blocks: build(ar, [['p', '']]), settings: defaultSettings(ar ? 'ar' : 'en') }) },
  { id: 'letter', en: 'Letter', ar: 'خطاب', desc: ['A formal letter with a date and a closing.', 'خطاب رسمي بتاريخ وخاتمة.'], icon: 'comment',
    build: ar => ({ settings: defaultSettings(ar ? 'ar' : 'en'), blocks: build(ar, ar ? [
      ['p', 'بسم الله الرحمن الرحيم', { align: 'center', st: { b: true } }],
      ['p', ''],
      ['p', gregorian(true) + ' م' + (hijri() ? ' — ' + hijri() : '')],
      ['p', ''],
      ['p', 'السيد/ ........................................ المحترم'],
      ['p', 'السلام عليكم ورحمة الله وبركاته،'],
      ['p', ''],
      ['p', 'أكتب إليكم بشأن ........................................ وأرجو التكرم بالنظر في ذلك.'],
      ['p', ''],
      ['p', 'وتفضلوا بقبول فائق الاحترام والتقدير،'],
      ['p', ''],
      ['p', '........................................'],
    ] : [
      ['p', gregorian(false), { align: 'end' }],
      ['p', ''],
      ['p', 'Dear ........................................,'],
      ['p', ''],
      ['p', 'I am writing to you about ........................................ and would be grateful for your consideration.'],
      ['p', ''],
      ['p', 'Yours sincerely,'],
      ['p', ''],
      ['p', '........................................'],
    ]) }) },
  { id: 'report', en: 'Report', ar: 'تقرير', desc: ['A title, headings and a summary.', 'عنوان وعناوين فرعية وملخص.'], icon: 'chart',
    build: ar => ({ settings: defaultSettings(ar ? 'ar' : 'en'), blocks: build(ar, ar ? [
      ['title', 'عنوان التقرير'],
      ['subtitle', 'إعداد: ........ — ' + gregorian(true)],
      ['h1', 'الملخص التنفيذي'],
      ['p', 'اكتب هنا خلاصة التقرير في بضعة أسطر.'],
      ['h1', 'المقدمة'],
      ['p', 'اذكر الخلفية والهدف من التقرير.'],
      ['h1', 'النتائج'],
      ['h2', 'النتيجة الأولى'],
      ['p', ''],
      ['h1', 'التوصيات'],
      ['p', ''],
    ] : [
      ['title', 'Report title'],
      ['subtitle', 'Prepared by ........ — ' + gregorian(false)],
      ['h1', 'Executive summary'],
      ['p', 'Summarise the report in a few lines.'],
      ['h1', 'Introduction'],
      ['p', 'Give the background and the purpose of the report.'],
      ['h1', 'Findings'],
      ['h2', 'First finding'],
      ['p', ''],
      ['h1', 'Recommendations'],
      ['p', ''],
    ]) }) },
  { id: 'minutes', en: 'Meeting minutes', ar: 'محضر اجتماع', desc: ['Attendees, agenda and action items.', 'الحضور وجدول الأعمال والمهام.'], icon: 'check',
    build: ar => { const lid = newListId(); return { settings: defaultSettings(ar ? 'ar' : 'en'), blocks: build(ar, ar ? [
      ['title', 'محضر اجتماع'],
      ['p', 'التاريخ: ' + gregorian(true)],
      ['p', 'المكان: ........................'],
      ['h2', 'الحضور'],
      ['p', 'الاسم الأول', { list: { kind: 'bullet', lvl: 0, lid } }],
      ['h2', 'جدول الأعمال'],
      ['p', 'البند الأول', { list: { kind: 'number', lvl: 0, lid: newListId() } }],
      ['h2', 'المهام'],
      ['table', table(true, [['المهمة', 'المسؤول', 'الموعد'], ['', '', ''], ['', '', '']], [50, 25, 25])],
      ['p', ''],
    ] : [
      ['title', 'Meeting minutes'],
      ['p', 'Date: ' + gregorian(false)],
      ['p', 'Place: ........................'],
      ['h2', 'Attendees'],
      ['p', 'First name', { list: { kind: 'bullet', lvl: 0, lid } }],
      ['h2', 'Agenda'],
      ['p', 'First item', { list: { kind: 'number', lvl: 0, lid: newListId() } }],
      ['h2', 'Action items'],
      ['table', table(false, [['Task', 'Owner', 'Due'], ['', '', ''], ['', '', '']], [50, 25, 25])],
      ['p', ''],
    ]) }; } },
  { id: 'resume', en: 'Résumé', ar: 'سيرة ذاتية', desc: ['Name, contact line and sections.', 'الاسم وبيانات التواصل وأقسام.'], icon: 'star',
    build: ar => ({ settings: defaultSettings(ar ? 'ar' : 'en'), blocks: build(ar, ar ? [
      ['title', 'الاسم الكامل', { align: 'center' }],
      ['p', 'المدينة · الهاتف · البريد الإلكتروني', { align: 'center' }],
      ['h1', 'الملخص المهني'],
      ['p', 'نبذة قصيرة عن خبراتك ومهاراتك.'],
      ['h1', 'الخبرات'],
      ['h3', 'المسمى الوظيفي — جهة العمل'],
      ['p', 'ما أنجزته في هذا الدور.'],
      ['h1', 'التعليم'],
      ['p', ''],
      ['h1', 'المهارات'],
      ['p', ''],
    ] : [
      ['title', 'Full name', { align: 'center' }],
      ['p', 'City · Phone · Email', { align: 'center' }],
      ['h1', 'Summary'],
      ['p', 'A short profile of your experience and skills.'],
      ['h1', 'Experience'],
      ['h3', 'Job title — Employer'],
      ['p', 'What you achieved in this role.'],
      ['h1', 'Education'],
      ['p', ''],
      ['h1', 'Skills'],
      ['p', ''],
    ]) }) },
];
