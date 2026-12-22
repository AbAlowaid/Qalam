//! Date stamps in the Gregorian and Umm al-Qura calendars.
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS},
        System::SystemInformation::GetLocalTime,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    /// Days since 1 January 1970.
    pub day: i64,
    pub hijri: bool,
    pub ar: bool,
    pub arabic_digits: bool,
    pub format: usize,
}
pub const FORMATS: usize = 6;
fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + (m <= 2) as i64,
        m,
        doy - (153 * mp + 2) / 5 + 1,
    )
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
pub fn today() -> i64 {
    let t = unsafe { GetLocalTime() };
    days(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}
fn system(day: i64, locale: PCWSTR, format: &str) -> String {
    let (y, m, d) = civil(day);
    let t = SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDay: d as u16,
        ..Default::default()
    };
    let mut b = [0u16; 128];
    let n = unsafe {
        GetDateFormatEx(
            locale,
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&t),
            &HSTRING::from(format),
            Some(&mut b),
            None,
        )
    };
    let s = String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    s.chars()
        .filter(|c| !matches!(*c, '\u{200e}' | '\u{200f}'))
        .map(|c| match c {
            '\u{660}'..='\u{669}' => (c as u32 - 0x660 + 48) as u8 as char,
            c => c,
        })
        .collect()
}
const HIJRI_EN: [&str; 12] = [
    "Muharram",
    "Safar",
    "Rabi I",
    "Rabi II",
    "Jumada I",
    "Jumada II",
    "Rajab",
    "Shaban",
    "Ramadan",
    "Shawwal",
    "Dhu al-Qadah",
    "Dhu al-Hijjah",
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
const WEEK_AR: [&str; 7] = [
    "الخميس",
    "الجمعة",
    "السبت",
    "الأحد",
    "الاثنين",
    "الثلاثاء",
    "الأربعاء",
];
/// Year, month and day in the Umm al-Qura calendar, which is the default of the Saudi locale.
pub fn hijri(day: i64) -> (i64, i64, i64) {
    let s = system(day, w!("ar-SA"), "yyyy M d");
    let mut v = s.split_whitespace().filter_map(|p| p.parse().ok());
    let mut n = || v.next().unwrap_or(1);
    (n(), n(), n())
}
impl Stamp {
    pub fn new(ar: bool) -> Stamp {
        Stamp {
            day: today(),
            hijri: false,
            ar,
            arabic_digits: false,
            format: 0,
        }
    }
    /// Steps by whole months, keeping the day where the month allows it.
    pub fn month(&mut self, by: i64) {
        let (y, m, d) = civil(self.day);
        let n = y * 12 + m - 1 + by;
        let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
        let last = days(y + m / 12, m % 12 + 1, 1) - days(y, m, 1);
        self.day = days(y, m, d.min(last))
    }
    pub fn text(&self) -> String {
        let (y, m, d) = if self.hijri {
            hijri(self.day)
        } else {
            civil(self.day)
        };
        let k = (m - 1).clamp(0, 11) as usize;
        let month = match (self.hijri, self.ar) {
            (true, true) => HIJRI_AR[k].to_owned(),
            (true, false) => HIJRI_EN[k].to_owned(),
            (false, true) => MONTHS_AR[k].to_owned(),
            _ => system(self.day, w!("en-US"), "MMMM"),
        };
        let week = if self.ar {
            WEEK_AR[self.day.rem_euclid(7) as usize].to_owned()
        } else {
            system(self.day, w!("en-US"), "dddd")
        };
        let mut s = match self.format {
            1 => format!("{m:02}/{d:02}/{y}"),
            2 => format!("{y}-{m:02}-{d:02}"),
            3 => format!("{d} {month} {y}"),
            4 if self.ar => format!("{month} {d} {y}"),
            4 => format!("{month} {d}, {y}"),
            5 if self.ar => format!("{week}، {d} {month} {y}"),
            5 => format!("{week}, {d} {month} {y}"),
            _ => format!("{d:02}/{m:02}/{y}"),
        };
        if self.hijri {
            s.push_str(if self.ar { " هـ" } else { " AH" })
        }
        if self.arabic_digits {
            s = warraq_ui::ui::digits(s, true)
        }
        s
    }
}
#[test]
fn stamps() {
    let mut s = Stamp {
        day: days(2026, 3, 31),
        hijri: false,
        ar: false,
        arabic_digits: false,
        format: 5,
    };
    assert_eq!(s.text(), "Tuesday, 31 March 2026");
    s.month(-1);
    s.format = 0;
    assert_eq!(s.text(), "28/02/2026");
    // 1 Ramadan 1447 fell on 18 February 2026.
    s.day = days(2026, 2, 18);
    (s.hijri, s.ar, s.format) = (true, true, 3);
    assert_eq!(s.text(), "1 رمضان 1447 هـ");
    s.arabic_digits = true;
    assert_eq!(s.text(), "١ رمضان ١٤٤٧ هـ");
}
