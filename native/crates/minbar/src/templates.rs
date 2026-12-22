//! Starting decks. The Arabic text is written for Arabic, not translated word for word.
use crate::{layouts, model::*};
use std::sync::Arc;
use warraq_ui::text::Align;
use warraq_ui::theme::rect;

/// (id, English name, Arabic name, English note, Arabic note, theme)
#[rustfmt::skip]
pub const LIST: [(&str, &str, &str, &str, &str, &str); 5] = [
    ("blank", "Blank presentation", "عرض فارغ", "A title slide to start from.", "شريحة عنوان للبدء منها.", "amber"),
    ("pitch", "Pitch", "عرض فكرة", "Problem, solution, numbers and a clear ask.", "المشكلة والحل والأرقام وطلب واضح.", "night"),
    ("lesson", "Lesson", "درس", "Goals, ideas, an example and a short quiz.", "أهداف وأفكار ومثال واختبار قصير.", "forest"),
    ("report", "Report", "تقرير", "Summary, findings, a table and next steps.", "ملخص ونتائج وجدول وخطوات تالية.", "ocean"),
    ("event", "Event", "فعالية", "Welcome, agenda, speakers and a closing slide.", "ترحيب وجدول وضيوف وشريحة ختام.", "rose"),
];
pub fn build(id: &str, ar: bool) -> Deck {
    let t = LIST.iter().find(|t| t.0 == id).unwrap_or(&LIST[0]);
    let mut d = layouts::new_deck(t.5, ar);
    // Placeholder texts in reading order; paragraphs are split by newlines.
    let mut add = |key: &str, en: &[&str], a: &[&str]| {
        let l = layouts::NAMES.iter().position(|n| n.0 == key).unwrap_or(0);
        let mut s = layouts::new_slide(&d, l);
        for (o, t) in s.objs.iter_mut().zip(if ar { a } else { en }) {
            if let Some(b) = Arc::make_mut(o).body_mut() {
                b.set_text(t)
            }
        }
        d.slides.push(Arc::new(s));
        d.slides.len() - 1
    };
    match t.0 {
        "pitch" => {
            add(
                "title",
                &[
                    "Your project name",
                    "One line on what it does and who it is for",
                ],
                &["اسم مشروعك", "جملة واحدة تشرح ما تفعله ولمن"],
            );
            add(
                "titleContent",
                &["The problem", "What are people struggling with today?\nWhat does it cost them in time or money?\nWhy has it not been solved yet?"],
                &["المشكلة", "ما الذي يعاني منه الناس اليوم؟\nكم يكلفهم ذلك من وقت أو مال؟\nلماذا لم يُحل بعد؟"],
            );
            add(
                "titleContent",
                &["The solution", "What you offer, in plain words\nHow it differs from what exists\nWhy people will choose it"],
                &["الحل", "ما الذي تقدمه ببساطة\nكيف يختلف عما هو موجود\nلماذا سيفضله الناس"],
            );
            let n = add("titleOnly", &["The numbers"], &["الأرقام"]);
            add(
                "twoContent",
                &[
                    "Market and competition",
                    "Size of the market\nWhere it is heading",
                    "Who else is here\nWhere you are stronger",
                ],
                &[
                    "السوق والمنافسة",
                    "حجم السوق\nنموه المتوقع",
                    "من ينافسك\nما ميزتك عليهم",
                ],
            );
            add(
                "section",
                &[
                    "What we are asking for",
                    "The amount, how it will be used, and what it unlocks",
                ],
                &["ما نحتاجه", "المبلغ، وكيف سيُستخدم، وما الذي سيتحقق"],
            );
            let items = if ar {
                [
                    ("١٠٠٠+", "مستخدم"),
                    ("٣×", "نمو سنوي"),
                    ("٩٢٪", "رضا العملاء"),
                ]
            } else {
                [
                    ("1,000+", "users"),
                    ("3×", "yearly growth"),
                    ("92%", "satisfaction"),
                ]
            };
            let m = 64.;
            let w = (d.w - 2. * m - 48.) / 3.;
            let s = Arc::make_mut(&mut d.slides[n]);
            for (i, (num, label)) in items.into_iter().enumerate() {
                let x = m + if ar { 2 - i } else { i } as f32 * (w + 24.);
                let mut big = text_box(rect(x, 190., w, 90.), num, 60.);
                let mut small = text_box(rect(x, 282., w, 50.), label, 20.);
                for (o, big) in [(&mut big, true), (&mut small, false)] {
                    let id = s.next_id();
                    o.id = id;
                    let b = o.body_mut().expect("text box");
                    b.fit = Fit::None;
                    b.anchor = if big { Anchor::Bottom } else { Anchor::Top };
                    let p = &mut b.flow.paras[0];
                    p.fmt.align = Align::Center;
                    let r = &mut p.runs[0].1;
                    r.color = Some(slot(if big { ACCENT } else { MUTED }));
                    if big {
                        r.weight = 700;
                        r.family = HEAD_FONT.into()
                    }
                    s.objs.push(Arc::new(o.clone()))
                }
            }
            Arc::make_mut(&mut d.slides[0]).notes = if ar {
                "ابدأ بالقصة قبل المنتج."
            } else {
                "Start with the story, not the product."
            }
            .into();
        }
        "lesson" => {
            add(
                "title",
                &["Lesson title", "Subject · Class · Date"],
                &["عنوان الدرس", "المادة · الصف · التاريخ"],
            );
            add(
                "titleContent",
                &["What we will learn", "Understand the main idea\nApply it to an example\nExplain it in your own words"],
                &["أهداف الدرس", "أن يفهم الطالب المفهوم الأساسي\nأن يطبّقه على مثال\nأن يشرحه بكلماته"],
            );
            add(
                "picture",
                &[
                    "The main idea",
                    "Explain it in two sentences\nConnect it to what students know",
                ],
                &[
                    "الفكرة الأساسية",
                    "اشرح الفكرة في جملتين\nاربطها بما يعرفه الطلاب",
                ],
            );
            add(
                "compare",
                &[
                    "Compare",
                    "First",
                    "Trait\nExample",
                    "Second",
                    "Trait\nExample",
                ],
                &["مقارنة", "الأول", "صفة\nمثال", "الثاني", "صفة\nمثال"],
            );
            add(
                "quote",
                &[
                    "Write a question worth thinking about",
                    "Discuss it with a partner",
                ],
                &["اكتب هنا سؤالاً يدعو للتفكير", "ناقشوه مع زميل"],
            );
            add(
                "titleContent",
                &[
                    "Check yourself",
                    "Question one\nQuestion two\nQuestion three",
                ],
                &["اختبر نفسك", "السؤال الأول\nالسؤال الثاني\nالسؤال الثالث"],
            );
        }
        "report" => {
            add(
                "title",
                &["Quarterly report", "Team · Date"],
                &["تقرير الربع", "الفريق · التاريخ"],
            );
            add(
                "titleContent",
                &[
                    "Summary",
                    "What went well\nWhat did not\nWhat we need to continue",
                ],
                &["الملخص", "أهم ما تحقق\nأهم ما تعثّر\nما نحتاجه للمتابعة"],
            );
            let n = add("titleOnly", &["Results in numbers"], &["النتائج بالأرقام"]);
            add(
                "twoContent",
                &[
                    "What we learned",
                    "A strength\nA strength",
                    "An area to improve\nAn area to improve",
                ],
                &[
                    "ما الذي نتعلمه",
                    "نقطة قوة\nنقطة قوة",
                    "فرصة للتحسين\nفرصة للتحسين",
                ],
            );
            add(
                "titleContent",
                &[
                    "Next steps",
                    "First action — owner — date\nSecond action — owner — date",
                ],
                &[
                    "الخطوات التالية",
                    "الإجراء الأول — المسؤول — الموعد\nالإجراء الثاني — المسؤول — الموعد",
                ],
            );
            let rows = if ar {
                [
                    ["المؤشر", "الهدف", "الفعلي"],
                    ["الإيرادات", "١٠٠", "١١٢"],
                    ["العملاء", "٥٠٠", "٤٨٠"],
                    ["الرضا", "٩٠٪", "٩٢٪"],
                ]
            } else {
                [
                    ["Measure", "Target", "Actual"],
                    ["Revenue", "100", "112"],
                    ["Customers", "500", "480"],
                    ["Satisfaction", "90%", "92%"],
                ]
            };
            let w = d.w - 128.;
            let mut t = Table::new(4, 3, w, 200., ar);
            for (r, line) in t.rows.iter_mut().zip(rows) {
                for (c, v) in r.cells.iter_mut().zip(line) {
                    c.body.set_text(v)
                }
            }
            let mut o = Obj::new("Table", rect(64., 170., w, 200.), Kind::Table(t));
            let s = Arc::make_mut(&mut d.slides[n]);
            o.id = s.next_id();
            s.objs.push(Arc::new(o))
        }
        "event" => {
            add(
                "title",
                &["Event name", "Date · Place"],
                &["اسم الفعالية", "التاريخ · المكان"],
            );
            add(
                "titleContent",
                &["Today’s agenda", "9:00 Arrival and registration\n9:30 Opening remarks\n10:30 First session\n12:00 Break"],
                &["جدول اليوم", "٩:٠٠ استقبال وتسجيل\n٩:٣٠ الكلمة الافتتاحية\n١٠:٣٠ الجلسة الأولى\n١٢:٠٠ استراحة"],
            );
            add(
                "picture",
                &["Our guest", "Name\nA short introduction"],
                &["ضيف الفعالية", "الاسم\nنبذة قصيرة عن الضيف"],
            );
            add(
                "section",
                &[
                    "Thank you for coming",
                    "Stay in touch: your name · your email",
                ],
                &["شكراً لحضوركم", "للتواصل: اسمك · بريدك"],
            );
        }
        _ => {
            add("title", &[], &[]);
        }
    }
    d
}
