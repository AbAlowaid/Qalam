// Starting points. Each one builds a small deck in the language of the interface, with the text written for that language
// rather than translated word for word.
import * as M from './model.js';

const fillPh = (slide, ph, lines) => {
  const o = slide.objs.find(x => x.ph === ph);
  if (!o || !o.tx) return;
  const first = o.tx.p[0] || {};
  const attrs = { ...(first.bu ? { bu: first.bu } : {}), ...(first.al ? { al: first.al } : {}) };
  o.tx.p = (Array.isArray(lines) ? lines : [lines]).map(l => {
    if (typeof l === 'string') return M.para(l, attrs);
    return M.para(l.t, { ...attrs, ...(l.lv ? { lv: l.lv } : {}) });
  });
};
function make(deck, specs) {
  for (const sp of specs) {
    const s = M.newSlide(sp.layout, deck);
    for (const k of Object.keys(sp)) if (k !== 'layout' && k !== 'notes' && k !== 'extra') fillPh(s, k, sp[k]);
    if (sp.notes) s.notes = sp.notes;
    if (sp.extra) sp.extra(s, deck);
    deck.slides.push(s);
  }
  return deck;
}
const bigNumber = (n, label, x, y, w, ar) => (s, deck) => {
  void deck;
  s.objs.push(M.textBox(x, y, w, 90, [M.para(n, { al: 'center' })], { tx: { z: 60, b: true, c: '@accent', va: 'b', f: '@head' } }));
  s.objs.push(M.textBox(x, y + 92, w, 50, [M.para(label, { al: 'center' })], { tx: { z: 20, c: '@muted', va: 't' } }));
  void ar;
};
function stats(items, ar) {
  return (s, deck) => {
    const [W] = deck.size, m = Math.round(W * 0.0667), full = W - 2 * m, n = items.length, gap = 24, w = (full - gap * (n - 1)) / n;
    items.forEach(([num, label], i) => {
      const idx = deck.dir === 'rtl' ? n - 1 - i : i;
      bigNumber(num, label, m + idx * (w + gap), 190, w, ar)(s, deck);
    });
  };
}

export const TEMPLATES = [
  { id: 'blank', en: 'Blank presentation', ar: 'عرض فارغ', desc: { en: 'A title slide to start from.', ar: 'شريحة عنوان للبدء منها.' }, theme: 'amber',
    build(ar) { const d = M.newDeck({ theme: 'amber', lang: ar ? 'ar' : 'en' }); return make(d, [{ layout: 'title' }]); } },
  { id: 'pitch', en: 'Pitch', ar: 'عرض فكرة', desc: { en: 'Problem, solution, numbers and a clear ask.', ar: 'المشكلة والحل والأرقام وطلب واضح.' }, theme: 'night',
    build(ar) {
      const d = M.newDeck({ theme: 'night', lang: ar ? 'ar' : 'en' });
      return make(d, [
        { layout: 'title', title: ar ? 'اسم مشروعك' : 'Your project name', sub: ar ? 'جملة واحدة تشرح ما تفعله ولمن' : 'One line on what it does and who it is for', notes: ar ? 'ابدأ بالقصة قبل المنتج.' : 'Start with the story, not the product.' },
        { layout: 'titleContent', title: ar ? 'المشكلة' : 'The problem', body: ar ? ['ما الذي يعاني منه الناس اليوم؟', 'كم يكلفهم ذلك من وقت أو مال؟', 'لماذا لم يُحل بعد؟'] : ['What are people struggling with today?', 'What does it cost them in time or money?', 'Why has it not been solved yet?'] },
        { layout: 'titleContent', title: ar ? 'الحل' : 'The solution', body: ar ? ['ما الذي تقدمه ببساطة', 'كيف يختلف عما هو موجود', 'لماذا سيفضله الناس'] : ['What you offer, in plain words', 'How it differs from what exists', 'Why people will choose it'] },
        { layout: 'titleOnly', title: ar ? 'الأرقام' : 'The numbers', extra: stats(ar ? [['١٠٠٠+', 'مستخدم'], ['٣×', 'نمو سنوي'], ['٩٢٪', 'رضا العملاء']] : [['1,000+', 'users'], ['3×', 'yearly growth'], ['92%', 'satisfaction']], ar) },
        { layout: 'twoContent', title: ar ? 'السوق والمنافسة' : 'Market and competition', body: ar ? ['حجم السوق', 'نموه المتوقع'] : ['Size of the market', 'Where it is heading'], body2: ar ? ['من ينافسك', 'ما ميزتك عليهم'] : ['Who else is here', 'Where you are stronger'] },
        { layout: 'section', title: ar ? 'ما نحتاجه' : 'What we are asking for', sub: ar ? 'المبلغ، وكيف سيُستخدم، وما الذي سيتحقق' : 'The amount, how it will be used, and what it unlocks' },
      ]);
    } },
  { id: 'lesson', en: 'Lesson', ar: 'درس', desc: { en: 'Goals, ideas, an example and a short quiz.', ar: 'أهداف وأفكار ومثال واختبار قصير.' }, theme: 'forest',
    build(ar) {
      const d = M.newDeck({ theme: 'forest', lang: ar ? 'ar' : 'en' });
      return make(d, [
        { layout: 'title', title: ar ? 'عنوان الدرس' : 'Lesson title', sub: ar ? 'المادة · الصف · التاريخ' : 'Subject · Class · Date' },
        { layout: 'titleContent', title: ar ? 'أهداف الدرس' : 'What we will learn', body: ar ? ['أن يفهم الطالب المفهوم الأساسي', 'أن يطبّقه على مثال', 'أن يشرحه بكلماته'] : ['Understand the main idea', 'Apply it to an example', 'Explain it in your own words'] },
        { layout: 'picture', title: ar ? 'الفكرة الأساسية' : 'The main idea', body: ar ? ['اشرح الفكرة في جملتين', 'اربطها بما يعرفه الطلاب'] : ['Explain it in two sentences', 'Connect it to what students know'] },
        { layout: 'compare', title: ar ? 'مقارنة' : 'Compare', body: ar ? 'الأول' : 'First', body2: ar ? ['صفة', 'مثال'] : ['Trait', 'Example'], body3: ar ? 'الثاني' : 'Second', body4: ar ? ['صفة', 'مثال'] : ['Trait', 'Example'] },
        { layout: 'quote', body: ar ? 'اكتب هنا سؤالاً يدعو للتفكير' : 'Write a question worth thinking about', sub: ar ? 'ناقشوه مع زميل' : 'Discuss it with a partner' },
        { layout: 'titleContent', title: ar ? 'اختبر نفسك' : 'Check yourself', body: ar ? ['السؤال الأول', 'السؤال الثاني', 'السؤال الثالث'] : ['Question one', 'Question two', 'Question three'] },
      ]);
    } },
  { id: 'report', en: 'Report', ar: 'تقرير', desc: { en: 'Summary, findings, a table and next steps.', ar: 'ملخص ونتائج وجدول وخطوات تالية.' }, theme: 'ocean',
    build(ar) {
      const d = M.newDeck({ theme: 'ocean', lang: ar ? 'ar' : 'en' });
      return make(d, [
        { layout: 'title', title: ar ? 'تقرير الربع' : 'Quarterly report', sub: ar ? 'الفريق · التاريخ' : 'Team · Date' },
        { layout: 'titleContent', title: ar ? 'الملخص' : 'Summary', body: ar ? ['أهم ما تحقق', 'أهم ما تعثّر', 'ما نحتاجه للمتابعة'] : ['What went well', 'What did not', 'What we need to continue'] },
        { layout: 'titleOnly', title: ar ? 'النتائج بالأرقام' : 'Results in numbers', extra: (s, deck) => {
          const [W] = deck.size, m = Math.round(W * 0.0667), w = W - 2 * m;
          const tb = M.tableObj(4, 3, m, 170, w, 200);
          const rows = ar ? [['المؤشر', 'الهدف', 'الفعلي'], ['الإيرادات', '١٠٠', '١١٢'], ['العملاء', '٥٠٠', '٤٨٠'], ['الرضا', '٩٠٪', '٩٢٪']] : [['Measure', 'Target', 'Actual'], ['Revenue', '100', '112'], ['Customers', '500', '480'], ['Satisfaction', '90%', '92%']];
          rows.forEach((r, i) => r.forEach((v, j) => { tb.rows[i][j].p = [M.para(v)]; }));
          if (deck.dir === 'rtl') { tb.rows.forEach(r => r.reverse()); }
          s.objs.push(tb);
        } },
        { layout: 'twoContent', title: ar ? 'ما الذي نتعلمه' : 'What we learned', body: ar ? ['نقطة قوة', 'نقطة قوة'] : ['A strength', 'A strength'], body2: ar ? ['فرصة للتحسين', 'فرصة للتحسين'] : ['An area to improve', 'An area to improve'] },
        { layout: 'titleContent', title: ar ? 'الخطوات التالية' : 'Next steps', body: ar ? ['الإجراء الأول — المسؤول — الموعد', 'الإجراء الثاني — المسؤول — الموعد'] : ['First action — owner — date', 'Second action — owner — date'] },
      ]);
    } },
  { id: 'event', en: 'Event', ar: 'فعالية', desc: { en: 'Welcome, agenda, speakers and a closing slide.', ar: 'ترحيب وجدول وضيوف وشريحة ختام.' }, theme: 'rose',
    build(ar) {
      const d = M.newDeck({ theme: 'rose', lang: ar ? 'ar' : 'en' });
      return make(d, [
        { layout: 'title', title: ar ? 'اسم الفعالية' : 'Event name', sub: ar ? 'التاريخ · المكان' : 'Date · Place' },
        { layout: 'titleContent', title: ar ? 'جدول اليوم' : 'Today’s agenda', body: ar ? ['٩:٠٠ استقبال وتسجيل', '٩:٣٠ الكلمة الافتتاحية', '١٠:٣٠ الجلسة الأولى', '١٢:٠٠ استراحة'] : ['9:00 Arrival and registration', '9:30 Opening remarks', '10:30 First session', '12:00 Break'] },
        { layout: 'picture', title: ar ? 'ضيف الفعالية' : 'Our guest', body: ar ? ['الاسم', 'نبذة قصيرة عنه'] : ['Name', 'A short introduction'] },
        { layout: 'section', title: ar ? 'شكراً لحضوركم' : 'Thank you for coming', sub: ar ? 'للتواصل: اسمك · بريدك' : 'Stay in touch: your name · your email' },
      ]);
    } },
];
export const templateById = id => TEMPLATES.find(t => t.id === id) || TEMPLATES[0];
