//! Starting points for new documents.
use crate::{build::*, model::*};
use std::sync::Arc;
use warraq_ui::{text::Align, theme::rgb, ui::digits};
/// Id, English, Arabic, descriptions, icon.
pub const TEMPLATES: [(&str, &str, &str, &str, &str, &str); 5] = [
    (
        "blank",
        "Blank document",
        "مستند فارغ",
        "An empty page.",
        "صفحة فارغة.",
        "file",
    ),
    (
        "letter",
        "Letter",
        "خطاب",
        "A formal letter with a date and a closing.",
        "خطاب رسمي بتاريخ وخاتمة.",
        "comment",
    ),
    (
        "report",
        "Report",
        "تقرير",
        "A title, headings and a summary.",
        "عنوان وعناوين فرعية وملخص.",
        "heading",
    ),
    (
        "minutes",
        "Meeting minutes",
        "محضر اجتماع",
        "Attendees, agenda and action items.",
        "الحضور وجدول الأعمال والمهام.",
        "check",
    ),
    (
        "resume",
        "Résumé",
        "سيرة ذاتية",
        "Name, contact line and sections.",
        "الاسم وبيانات التواصل وأقسام.",
        "info",
    ),
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_AR: [&str; 12] = [
    "يناير",
    "فبراير",
    "مارس",
    "أبريل",
    "مايو",
    "يونيو",
    "يوليو",
    "أغسطس",
    "سبتمبر",
    "أكتوبر",
    "نوفمبر",
    "ديسمبر",
];
const HIJRI_AR: [&str; 12] = [
    "محرم",
    "صفر",
    "ربيع الأول",
    "ربيع الآخر",
    "جمادى الأولى",
    "جمادى الآخرة",
    "رجب",
    "شعبان",
    "رمضان",
    "شوال",
    "ذو القعدة",
    "ذو الحجة",
];
const HIJRI: [&str; 12] = [
    "Muharram",
    "Safar",
    "Rabi I",
    "Rabi II",
    "Jumada I",
    "Jumada II",
    "Rajab",
    "Sha'ban",
    "Ramadan",
    "Shawwal",
    "Dhu al-Qi'dah",
    "Dhu al-Hijjah",
];
fn now() -> windows::Win32::Foundation::SYSTEMTIME {
    // SAFETY: returns the time by value.
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }
}
pub fn gregorian(ar: bool) -> String {
    let t = now();
    let m = (t.wMonth as usize).clamp(1, 12) - 1;
    if ar {
        format!(
            "{} {} {}",
            digits(t.wDay, true),
            MONTHS_AR[m],
            digits(t.wYear, true)
        )
    } else {
        format!("{} {} {}", t.wDay, MONTHS[m], t.wYear)
    }
}
pub fn time(ar: bool) -> String {
    let t = now();
    digits(format!("{:02}:{:02}", t.wHour, t.wMinute), ar)
}
/// Umm al-Qura date, as Windows computes it.
pub fn hijri(ar: bool) -> Option<String> {
    use windows::{core::PCWSTR, Win32::Globalization::*};
    let t = now();
    let mut b = [0u16; 32];
    // SAFETY: the format, locale and buffer are valid for the call.
    let n = unsafe {
        GetDateFormatEx(
            windows::core::w!("ar-SA"),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&t),
            windows::core::w!("d'/'M'/'yyyy"),
            Some(&mut b),
            PCWSTR::null(),
        )
    };
    let s = String::from_utf16_lossy(b.get(..(n.max(1) - 1) as usize)?);
    let v: Vec<u32> = s
        .split('/')
        .map(|p| {
            p.chars()
                .filter_map(|c| c.to_digit(10))
                .fold(0, |a, d| a * 10 + d)
        })
        .collect();
    let [d, m, y] = v[..] else { return None };
    // Some systems answer with the Gregorian calendar.
    if !(1300..1700).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    Some(if ar {
        format!(
            "{} {} {} هـ",
            digits(d, true),
            HIJRI_AR[m as usize - 1],
            digits(y, true)
        )
    } else {
        format!("{d} {} {y} AH", HIJRI[m as usize - 1])
    })
}
enum L {
    P(&'static str, String),
    C(&'static str, String),
    End(String),
    Bold(String),
    Item(&'static str, &'static str),
    Tasks([&'static str; 3]),
}
pub fn build(id: &str, ar: bool) -> Doc {
    use L::*;
    let mut d = Doc::blank(ar);
    let t = |en: &str, a: &str| if ar { a.to_owned() } else { en.to_owned() };
    let p = |en: &str, a: &str| P("Normal", t(en, a));
    let h = |s: &'static str, en: &str, a: &str| P(s, t(en, a));
    let dots = "........................................";
    let lines = match id {
        "letter" if ar => vec![
            Bold("بسم الله الرحمن الرحيم".into()),
            p("", ""),
            P(
                "Normal",
                format!("{} م{}", gregorian(true), hijri(true).map_or(String::new(), |h| format!(" — {h}"))),
            ),
            p("", ""),
            P("Normal", format!("السيد/ {dots} المحترم")),
            p("", "السلام عليكم ورحمة الله وبركاته،"),
            p("", ""),
            P("Normal", format!("أكتب إليكم بشأن {dots} وأرجو التكرم بالنظر في ذلك.")),
            p("", ""),
            p("", "وتفضلوا بقبول فائق الاحترام والتقدير،"),
            p("", ""),
            P("Normal", dots.into()),
        ],
        "letter" => vec![
            End(gregorian(false)),
            p("", ""),
            P("Normal", format!("Dear {dots},")),
            p("", ""),
            P("Normal", format!("I am writing to you about {dots} and would be grateful for your consideration.")),
            p("", ""),
            p("Yours sincerely,", ""),
            p("", ""),
            P("Normal", dots.into()),
        ],
        "report" => vec![
            h("Title", "Report title", "عنوان التقرير"),
            P("Subtitle", format!("{} ........ — {}", t("Prepared by", "إعداد:"), gregorian(ar))),
            h("Heading1", "Executive summary", "الملخص التنفيذي"),
            p("Summarise the report in a few lines.", "اكتب هنا خلاصة التقرير في بضعة أسطر."),
            h("Heading1", "Introduction", "المقدمة"),
            p("Give the background and the purpose of the report.", "اذكر الخلفية والهدف من التقرير."),
            h("Heading1", "Findings", "النتائج"),
            h("Heading2", "First finding", "النتيجة الأولى"),
            p("", ""),
            h("Heading1", "Recommendations", "التوصيات"),
            p("", ""),
        ],
        "minutes" => vec![
            h("Title", "Meeting minutes", "محضر اجتماع"),
            P("Normal", format!("{}{}", t("Date: ", "التاريخ: "), gregorian(ar))),
            p("Place: ........................", "المكان: ........................"),
            h("Heading2", "Attendees", "الحضور"),
            Item("bullet", if ar { "الاسم الأول" } else { "First name" }),
            h("Heading2", "Agenda", "جدول الأعمال"),
            Item("number", if ar { "البند الأول" } else { "First item" }),
            h("Heading2", "Action items", "المهام"),
            Tasks(if ar { ["المهمة", "المسؤول", "الموعد"] } else { ["Task", "Owner", "Due"] }),
            p("", ""),
        ],
        "resume" => vec![
            C("Title", t("Full name", "الاسم الكامل")),
            C("Normal", t("City · Phone · Email", "المدينة · الهاتف · البريد الإلكتروني")),
            h("Heading1", "Summary", "الملخص المهني"),
            p("A short profile of your experience and skills.", "نبذة قصيرة عن خبراتك ومهاراتك."),
            h("Heading1", "Experience", "الخبرات"),
            h("Heading3", "Job title — Employer", "المسمى الوظيفي — جهة العمل"),
            p("What you achieved in this role.", "ما أنجزته في هذا الدور."),
            h("Heading1", "Education", "التعليم"),
            p("", ""),
            h("Heading1", "Skills", "المهارات"),
            p("", ""),
        ],
        _ => return d,
    };
    let center = |id: &str| PFmt {
        align: Some(Align::Center),
        ..styled(id)
    };
    let mut v = vec![];
    for l in lines {
        v.push(match l {
            P(id, s) => text_para(&d, styled(id), &s),
            C(id, s) => text_para(&d, center(id), &s),
            End(s) => text_para(
                &d,
                PFmt {
                    align: Some(Align::End),
                    ..Default::default()
                },
                &s,
            ),
            Bold(s) => {
                let mut p = empty(&d, center("Normal"));
                put(&d, &mut p, &s, |x| x.weight = 700);
                Block::Para(Arc::new(p))
            }
            Item(kind, s) => {
                let num = add_list(&mut d, kind);
                text_para(
                    &d,
                    PFmt {
                        list: Some(ListRef { num, lvl: 0 }),
                        ..Default::default()
                    },
                    s,
                )
            }
            Tasks(head) => {
                let w = d.section.text_width();
                let mut t = crate::ops::new_table(3, 3, w, d.styles.base("Normal", ar), ar);
                t.cols = vec![w * 0.5, w * 0.25, w * 0.25];
                t.rows[0].header = true;
                for (c, s) in t.rows[0].cells.iter_mut().zip(head) {
                    c.shade = Some(rgb(0xeeeeee));
                    if let Block::Para(p) = &mut c.blocks[0] {
                        put(&d, Arc::make_mut(p), s, |x| x.weight = 700)
                    }
                }
                Block::Table(Arc::new(t))
            }
        })
    }
    d.body = Arc::new(v);
    d
}
