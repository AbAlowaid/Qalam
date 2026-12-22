//! Every dialog, and the find bar.
use super::*;
use crate::engine::edit::*;
use crate::engine::func;
use crate::engine::link;
use crate::engine::pivot::{self, Pivot, Total};
use crate::engine::sheet::Point as Mark;
use crate::engine::style::*;
use std::hash::Hash;
use warraq_ui::edit::TextEdit;
use warraq_ui::gfx::gfx;
use warraq_ui::text::Align;

/// A dialog, with the height its content took last time.
pub struct Dialog {
    kind: Kind,
    h: f32,
    /// What is wrong with the input.
    bad: Option<String>,
}
enum Kind {
    GoTo(TextEdit),
    Size {
        rows: bool,
        value: TextEdit,
    },
    Confirm {
        cmd: &'static str,
        title: [&'static str; 2],
        text: [&'static str; 2],
        button: [&'static str; 2],
    },
    Format(Box<Looks>),
    Rules {
        list: Vec<Rule>,
        open: Option<Box<RuleForm>>,
    },
    Sort {
        g: Range,
        header: bool,
        keys: Vec<(usize, bool)>,
    },
    Check(Box<CheckForm>),
    Dedupe {
        g: Range,
        header: bool,
        cols: Vec<bool>,
    },
    Split {
        by: usize,
        own: TextEdit,
        merge: bool,
    },
    Names {
        name: TextEdit,
        refers: TextEdit,
    },
    Pivot {
        src: TextEdit,
        row: usize,
        col: usize,
        value: usize,
        total: usize,
        totals: bool,
        here: bool,
    },
    Spark {
        src: TextEdit,
        at: TextEdit,
        kind: usize,
        color: u32,
    },
    Link {
        url: TextEdit,
        text: TextEdit,
        tip: TextEdit,
        had: bool,
    },
    Note {
        text: TextEdit,
        had: bool,
    },
    Functions {
        search: TextEdit,
        cat: usize,
        at: usize,
    },
    Page(Box<PageForm>),
    Paste {
        what: usize,
        op: usize,
        transpose: bool,
        skip: bool,
    },
}
struct Looks {
    tab: usize,
    was: Style,
    now: Style,
    code: TextEdit,
    size: TextEdit,
    turn: TextEdit,
    indent: TextEdit,
    edges: usize,
    line: usize,
    ink: u32,
}
struct RuleForm {
    at: Option<usize>,
    kind: usize,
    op: usize,
    a: TextEdit,
    b: TextEdit,
    look: Overlay,
    colors: [u32; 3],
    three: bool,
    set: usize,
    flip: bool,
    show: bool,
    /// Thresholds of an opened rule stay unless its kind changes.
    was: Option<Rule>,
    ranges: TextEdit,
}
struct CheckForm {
    k: Check,
    a: TextEdit,
    b: TextEdit,
    prompt_title: TextEdit,
    prompt: TextEdit,
    error_title: TextEdit,
    error: TextEdit,
    had: bool,
}
struct PageForm {
    page: Page,
    area: TextEdit,
    rows: TextEdit,
    cols: TextEdit,
    scale: TextEdit,
    wide: TextEdit,
    tall: TextEdit,
    margins: [TextEdit; 4],
    header: TextEdit,
    footer: TextEdit,
    all: bool,
}
const KINDS: [[&str; 2]; 12] = [
    ["Cell value", "قيمة الخلية"],
    ["Text", "النص"],
    ["Date", "التاريخ"],
    ["Blank cells", "الخلايا الفارغة"],
    ["Errors", "الأخطاء"],
    ["Duplicates", "القيم المكررة"],
    ["Top or bottom", "الأعلى أو الأدنى"],
    ["Average", "المتوسط"],
    ["Formula", "صيغة"],
    ["Color scale", "تدرج لوني"],
    ["Data bars", "أشرطة البيانات"],
    ["Icons", "أيقونات"],
];
const CMPS: [[&str; 2]; 8] = [
    ["between", "بين"],
    ["not between", "ليس بين"],
    ["equal to", "يساوي"],
    ["not equal to", "لا يساوي"],
    ["greater than", "أكبر من"],
    ["less than", "أصغر من"],
    ["at least", "أكبر من أو يساوي"],
    ["at most", "أصغر من أو يساوي"],
];
const TEXTS: [(TextOp, [&str; 2]); 4] = [
    (TextOp::Contains, ["contains", "يحتوي على"]),
    (TextOp::NotContains, ["does not contain", "لا يحتوي على"]),
    (TextOp::Begins, ["begins with", "يبدأ بـ"]),
    (TextOp::Ends, ["ends with", "ينتهي بـ"]),
];
const PERIODS: [(Period, [&str; 2]); 10] = [
    (Period::Today, ["today", "اليوم"]),
    (Period::Yesterday, ["yesterday", "أمس"]),
    (Period::Tomorrow, ["tomorrow", "غداً"]),
    (Period::Last7Days, ["last 7 days", "آخر 7 أيام"]),
    (Period::LastWeek, ["last week", "الأسبوع الماضي"]),
    (Period::ThisWeek, ["this week", "هذا الأسبوع"]),
    (Period::NextWeek, ["next week", "الأسبوع القادم"]),
    (Period::LastMonth, ["last month", "الشهر الماضي"]),
    (Period::ThisMonth, ["this month", "هذا الشهر"]),
    (Period::NextMonth, ["next month", "الشهر القادم"]),
];
const CHECKS: [[&str; 2]; 8] = [
    ["Anything", "أي قيمة"],
    ["List of choices", "قائمة خيارات"],
    ["Whole number", "عدد صحيح"],
    ["Decimal number", "عدد عشري"],
    ["Date", "تاريخ"],
    ["Time", "وقت"],
    ["Text length", "طول النص"],
    ["Formula", "صيغة"],
];
const EDGES: [(Option<Edges>, [&str; 2]); 11] = [
    (None, ["No change", "بلا تغيير"]),
    (Some(Edges::None), ["No borders", "بلا حدود"]),
    (Some(Edges::All), ["All borders", "كل الحدود"]),
    (Some(Edges::Outer), ["Outer borders", "الحدود الخارجية"]),
    (Some(Edges::Inner), ["Inner borders", "الحدود الداخلية"]),
    (Some(Edges::Top), ["Top border", "حد علوي"]),
    (Some(Edges::Bottom), ["Bottom border", "حد سفلي"]),
    (Some(Edges::Left), ["Left border", "حد أيسر"]),
    (Some(Edges::Right), ["Right border", "حد أيمن"]),
    (Some(Edges::Across), ["Horizontal lines", "خطوط أفقية"]),
    (Some(Edges::Down), ["Vertical lines", "خطوط رأسية"]),
];
const LINES: [(Line, [&str; 2]); 7] = [
    (Line::Thin, ["Thin", "رفيع"]),
    (Line::Medium, ["Medium", "متوسط"]),
    (Line::Thick, ["Thick", "سميك"]),
    (Line::Dotted, ["Dotted", "منقط"]),
    (Line::Dashed, ["Dashed", "متقطع"]),
    (Line::DashDot, ["Dash and dot", "شرطة ونقطة"]),
    (Line::Double, ["Double", "مزدوج"]),
];
const HALIGNS: [(HAlign, [&str; 2]); 5] = [
    (HAlign::Auto, ["Automatic", "تلقائي"]),
    (HAlign::Left, ["Left", "يسار"]),
    (HAlign::Center, ["Center", "وسط"]),
    (HAlign::Right, ["Right", "يمين"]),
    (HAlign::Justify, ["Justify", "ضبط"]),
];
const VALIGNS: [(VAlign, [&str; 2]); 3] = [
    (VAlign::Top, ["Top", "أعلى"]),
    (VAlign::Middle, ["Middle", "وسط"]),
    (VAlign::Bottom, ["Bottom", "أسفل"]),
];
const SPLITS: [(&str, [&str; 2]); 6] = [
    (",", ["Comma", "فاصلة"]),
    (";", ["Semicolon", "فاصلة منقوطة"]),
    ("\t", ["Tab", "علامة جدولة"]),
    ("", ["Space", "مسافة"]),
    ("،", ["Arabic comma (،)", "فاصلة عربية (،)"]),
    ("|", ["Vertical bar", "خط رأسي"]),
];

fn pick<const N: usize>(ar: bool, v: &[[&'static str; 2]; N]) -> Vec<&'static str> {
    v.iter().map(|x| x[ar as usize]).collect()
}
fn picks<T>(ar: bool, v: &[(T, [&'static str; 2])]) -> Vec<&'static str> {
    v.iter().map(|x| x.1[ar as usize]).collect()
}
fn formula(t: &str) -> String {
    t.trim().trim_start_matches('=').to_string()
}
/// Arabic digits as the ones numbers are read from.
fn plain_digits(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
            '٫' => '.',
            c => c,
        })
        .collect()
}
fn number(e: &TextEdit) -> Option<f32> {
    plain_digits(e.text.trim())
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

/// Lays out labelled controls from top to bottom.
struct Form<'f, 'u> {
    ui: &'f mut Ui<'u>,
    r: Rect,
    y: f32,
}
impl Form<'_, '_> {
    fn row(&mut self, h: f32) -> Rect {
        let r = rect(self.r.x, self.y, self.r.w, h);
        self.y += h + 10.;
        r
    }
    fn labelled(&mut self, label: &str) -> Rect {
        let r = self.row(34.);
        let (a, b) = r.start((r.w * 0.36).min(150.), self.ui.ar);
        self.ui
            .label(a, label, 13.5, 400, self.ui.t.ink2, Align::Start);
        b
    }
    fn text(&mut self, label: &str, hint: &str, e: &mut TextEdit) -> bool {
        let r = self.labelled(label);
        self.ui.text_box(label, r, label, hint, e)
    }
    fn pair(&mut self, label: &str, a: &mut TextEdit, second: Option<(&str, &mut TextEdit)>) {
        let r = self.labelled(label);
        let (one, two) = if second.is_some() {
            r.start(r.w / 2. - 5., self.ui.ar)
        } else {
            (r, r)
        };
        self.ui.text_box(label, one, label, "", a);
        if let Some((l, b)) = second {
            let (_, two) = two.start(10., self.ui.ar);
            self.ui.text_box((label, 2), two, l, "", b);
        }
    }
    fn pick(&mut self, label: &str, options: &[&str], at: &mut usize) -> bool {
        let r = self.labelled(label);
        let hit = self.ui.select(label, r, label, options, *at);
        hit.inspect(|k| *at = *k).is_some()
    }
    fn check(&mut self, label: &str, on: &mut bool) -> bool {
        let r = self.row(28.);
        self.ui.checkbox(r, label, on)
    }
    fn note(&mut self, s: &str, c: Color) {
        let h = self
            .ui
            .paragraph(rect(self.r.x, self.y, self.r.w, 400.), s, 13., c);
        self.y += h + 10.;
    }
    fn title(&mut self, s: &str) {
        let r = self.row(22.);
        self.ui.label(r, s, 13.5, 600, self.ui.t.ink, Align::Start);
    }
    fn color(&mut self, label: &str, v: &mut Option<u32>, clear: bool) -> bool {
        let r = self.labelled(label);
        let (q, _) = r.start(120_f32.min(r.w), self.ui.ar);
        swatch(self.ui, label, q, label, v, clear)
    }
}
/// A button that shows a colour and opens the palette.
fn swatch(
    ui: &mut Ui,
    id: impl Hash,
    r: Rect,
    label: &str,
    v: &mut Option<u32>,
    clear: bool,
) -> bool {
    let id = ui.id(("swatch", id));
    let o = ui.interact(id, r, Role::Button, label, true);
    let now = v.map(rgb);
    ui.describe(None, now.map(|c| format!("#{}", c.hex())));
    ui.p.round(r, 6., ui.t.raised);
    ui.p.round_stroke(
        r,
        6.,
        if o.hovered {
            ui.t.ink3
        } else {
            ui.t.line_strong
        },
        1.,
    );
    let q = r.inset(6., 6.);
    match now {
        Some(c) => ui.p.round(q, 3., c),
        None => ui.label(q, ui.tr("None", "بلا"), 13., 400, ui.t.ink2, Align::Center),
    }
    ui.focus_ring(id, r, 6.);
    let pop = ui.id(("palette", id));
    if o.clicked {
        ui.open_popup(pop, r);
    }
    let hit = ui.color_popup(pop, now, clear);
    hit.map(|c| *v = c.map(|c| c.to_rgb())).is_some()
}

impl Dialog {
    fn new(kind: Kind) -> Dialog {
        Dialog {
            kind,
            h: 0.,
            bad: None,
        }
    }
    pub fn go_to() -> Dialog {
        Dialog::new(Kind::GoTo(TextEdit::new("")))
    }
    pub fn confirm(
        cmd: &'static str,
        title: [&'static str; 2],
        text: [&'static str; 2],
        button: [&'static str; 2],
    ) -> Dialog {
        Dialog::new(Kind::Confirm {
            cmd,
            title,
            text,
            button,
        })
    }
    pub fn size(d: &Daftar, rows: bool) -> Dialog {
        let (s, g) = (d.sheet(), d.sel().last());
        let v = if rows {
            s.heights.full(g.r1).size
        } else {
            s.widths.full(g.c1).size
        };
        let mut value = TextEdit::new(format!("{}", v.round()));
        value.select_all();
        Dialog::new(Kind::Size { rows, value })
    }
    pub fn format(d: &Daftar, tab: usize) -> Dialog {
        let s = (*d.style()).clone();
        let e = |t: String| TextEdit::new(t);
        Dialog::new(Kind::Format(Box::new(Looks {
            tab,
            code: e(s.code().into()),
            size: e(format!("{}", view::pt_size(d.book(), &s))),
            turn: e(s.rotation.to_string()),
            indent: e(s.indent.to_string()),
            edges: 0,
            line: 0,
            ink: 0,
            was: s.clone(),
            now: s,
        })))
    }
    pub fn rules(d: &Daftar) -> Dialog {
        let mut list = d.sheet().rules.to_vec();
        list.sort_by_key(|r| r.priority);
        let open = list
            .is_empty()
            .then(|| Box::new(RuleForm::new(names(&d.sel().ranges))));
        Dialog::new(Kind::Rules { list, open })
    }
    pub fn sort(d: &Daftar) -> Dialog {
        let g = d.region();
        let at = d.at().c.clamp(g.c1, g.c2) - g.c1;
        Dialog::new(Kind::Sort {
            g,
            header: d.has_header(g),
            keys: vec![(at as usize, false)],
        })
    }
    pub fn check(d: &Daftar, dropdown: bool) -> Dialog {
        let at = d.at();
        let old = d.sheet().check_at(at.r, at.c).cloned();
        let had = old.is_some();
        let mut k = old.unwrap_or_default();
        if dropdown {
            k.kind = CheckKind::List;
        }
        let e = |t: &str| TextEdit::new(t);
        // Fixed choices are typed without their quotes.
        let a = if k.kind == CheckKind::List {
            k.a.trim_matches('"').to_string()
        } else {
            k.a.clone()
        };
        let a = if k.kind == CheckKind::List && !k.a.starts_with('"') && !a.is_empty() {
            format!("={a}")
        } else {
            a
        };
        Dialog::new(Kind::Check(Box::new(CheckForm {
            a: e(&a),
            b: e(&k.b),
            prompt_title: e(&k.prompt_title),
            prompt: e(&k.prompt),
            error_title: e(&k.error_title),
            error: e(&k.error),
            had,
            k,
        })))
    }
    pub fn dedupe(d: &Daftar) -> Dialog {
        let g = d.region();
        Dialog::new(Kind::Dedupe {
            g,
            header: d.has_header(g),
            cols: vec![true; g.cols() as usize],
        })
    }
    pub fn split() -> Dialog {
        Dialog::new(Kind::Split {
            by: 0,
            own: TextEdit::new(""),
            merge: false,
        })
    }
    pub fn names(d: &Daftar) -> Dialog {
        let refers = format!("{}!{}", quote_sheet(&d.sheet().name), fixed(d.sel().last()));
        Dialog::new(Kind::Names {
            name: TextEdit::new(""),
            refers: TextEdit::new(refers),
        })
    }
    pub fn pivot(d: &Daftar) -> Dialog {
        let b = d.book();
        if let Some((p, s)) = d
            .sheet()
            .pivot
            .as_ref()
            .and_then(|p| Some((p, b.by_id(p.sheet)?)))
        {
            let src = format!("{}!{}", quote_sheet(&b.sheets[s].name), p.src.name());
            let f = |c: u32| c.saturating_sub(p.src.c1) as usize;
            return Dialog::new(Kind::Pivot {
                src: TextEdit::new(src),
                row: f(p.row),
                col: p.col.map_or(0, |c| f(c) + 1),
                value: f(p.value),
                total: Total::ALL.iter().position(|t| t.0 == p.total).unwrap_or(0),
                totals: p.totals,
                here: true,
            });
        }
        let g = d.region();
        let src = format!("{}!{}", quote_sheet(&d.sheet().name), g.name());
        // The last column of numbers is the likely one to add up.
        let value = (g.c1..=g.c2)
            .rev()
            .find(|c| d.sheet().value((g.r1 + 1).min(g.r2), *c).num().is_some())
            .unwrap_or(g.c2)
            - g.c1;
        Dialog::new(Kind::Pivot {
            src: TextEdit::new(src),
            row: 0,
            col: 0,
            value: value as usize,
            total: 0,
            totals: true,
            here: false,
        })
    }
    pub fn spark(d: &Daftar) -> Dialog {
        let g = d.sel().last();
        let at = if g.is_cell() {
            g.name()
        } else {
            cell_name(g.r1, (g.c2 + 1).min(MAX_COLS - 1))
        };
        let src = if g.is_cell() { String::new() } else { g.name() };
        Dialog::new(Kind::Spark {
            src: TextEdit::new(src),
            at: TextEdit::new(at),
            kind: 0,
            color: 0x1B7A53,
        })
    }
    pub fn link(d: &Daftar) -> Dialog {
        let at = d.at();
        let old = d.sheet().links.get(&at);
        let mut url = TextEdit::new(old.map_or("", |l| &l.url));
        url.select_all();
        Dialog::new(Kind::Link {
            url,
            text: TextEdit::new(d.book().text(d.sheet(), at.r, at.c)),
            tip: TextEdit::new(old.map_or("", |l| &l.tip)),
            had: old.is_some(),
        })
    }
    pub fn note(d: &Daftar) -> Dialog {
        let old = d.sheet().notes.get(&d.at());
        Dialog::new(Kind::Note {
            text: TextEdit::multi(old.map_or("", |n| &n.text)),
            had: old.is_some(),
        })
    }
    pub fn functions() -> Dialog {
        Dialog::new(Kind::Functions {
            search: TextEdit::new(""),
            cat: 0,
            at: 0,
        })
    }
    pub fn page(d: &Daftar) -> Dialog {
        let p = (*d.sheet().page).clone();
        let e = |t: String| TextEdit::new(t);
        let (scale, w, h) = match p.fit {
            Fit::Scale(s) => (s, 1, 0),
            Fit::Pages(w, h) => (100, w, h),
        };
        let or = |n: u16| if n == 0 { String::new() } else { n.to_string() };
        Dialog::new(Kind::Page(Box::new(PageForm {
            area: e(p.area.map_or(String::new(), |g| g.name())),
            rows: e(p
                .title_rows
                .map_or(String::new(), |(a, b)| format!("{}:{}", a + 1, b + 1))),
            cols: e(p.title_cols.map_or(String::new(), |(a, b)| {
                format!("{}:{}", col_name(a), col_name(b))
            })),
            scale: e(scale.to_string()),
            wide: e(or(w)),
            tall: e(or(h)),
            // People here think in millimetres.
            margins: p.margins.map(|m| e(format!("{:.0}", m * 25.4))),
            header: e(p.header.clone()),
            footer: e(p.footer.clone()),
            all: d.print_all,
            page: p,
        })))
    }
    pub fn paste() -> Dialog {
        Dialog::new(Kind::Paste {
            what: 0,
            op: 0,
            transpose: false,
            skip: false,
        })
    }
}
fn names(g: &[Range]) -> String {
    g.iter().map(|g| g.name()).collect::<Vec<_>>().join(", ")
}
pub fn fixed(g: Range) -> String {
    if g.whole_cols() {
        return format!("${}:${}", col_name(g.c1), col_name(g.c2));
    }
    if g.whole_rows() {
        return format!("${}:${}", g.r1 + 1, g.r2 + 1);
    }
    let one = |c: Cell| format!("${}${}", col_name(c.c), c.r + 1);
    if g.is_cell() {
        one(g.start())
    } else {
        format!("{}:{}", one(g.start()), one(g.end()))
    }
}
impl RuleForm {
    fn new(ranges: String) -> RuleForm {
        let look = Overlay {
            fill: Some(0xF9D4CC),
            color: Some(0x8E2A17),
            ..Default::default()
        };
        RuleForm {
            at: None,
            kind: 0,
            op: 4,
            a: TextEdit::new(""),
            b: TextEdit::new(""),
            look,
            colors: [0xF8696B, 0xFFEB84, 0x63BE7B],
            three: true,
            set: 3,
            flip: false,
            show: true,
            was: None,
            ranges: TextEdit::new(ranges),
        }
    }
    fn from(at: usize, r: &Rule) -> RuleForm {
        let mut f = RuleForm {
            at: Some(at),
            look: r.look.clone(),
            was: Some(r.clone()),
            ..RuleForm::new(names(&r.ranges))
        };
        let set = |e: &mut TextEdit, t: &str| *e = TextEdit::new(t);
        match &r.test {
            Test::Cell { op, a, b } => {
                (f.kind, f.op) = (0, Cmp::ALL.iter().position(|c| c.0 == *op).unwrap_or(0));
                set(&mut f.a, a);
                set(&mut f.b, b);
            }
            Test::Text { op, text } => {
                (f.kind, f.op) = (1, TEXTS.iter().position(|t| t.0 == *op).unwrap_or(0));
                set(&mut f.a, text);
            }
            Test::When(p) => {
                (f.kind, f.op) = (2, PERIODS.iter().position(|t| t.0 == *p).unwrap_or(0))
            }
            Test::Blank(yes) => (f.kind, f.op) = (3, !yes as usize),
            Test::Error(yes) => (f.kind, f.op) = (4, !yes as usize),
            Test::Repeat { unique } => (f.kind, f.op) = (5, *unique as usize),
            Test::Top {
                rank,
                percent,
                bottom,
            } => {
                (f.kind, f.op) = (6, *bottom as usize + 2 * *percent as usize);
                set(&mut f.a, &rank.to_string());
            }
            Test::Average { below } => (f.kind, f.op) = (7, *below as usize),
            Test::Expr(e) => {
                f.kind = 8;
                set(&mut f.a, &format!("={e}"));
            }
            Test::Scale { colors, .. } => {
                (f.kind, f.three) = (9, colors.len() > 2);
                f.colors = [
                    colors.first().copied().unwrap_or(0),
                    colors.get(1).copied().unwrap_or(0),
                    colors.last().copied().unwrap_or(0),
                ];
            }
            Test::Bar { color, show, .. } => (f.kind, f.colors[0], f.show) = (10, *color, *show),
            Test::Icons {
                set, reverse, show, ..
            } => {
                (f.kind, f.set, f.flip, f.show) = (
                    11,
                    crate::engine::cf::ICON_SETS
                        .iter()
                        .position(|s| s == set)
                        .unwrap_or(0),
                    *reverse,
                    *show,
                )
            }
        }
        f
    }
    fn build(&self, ar: bool) -> Result<Rule, String> {
        let l = |en: &str, a: &str| if ar { a.to_string() } else { en.to_string() };
        let ranges: Vec<Range> = self
            .ranges
            .text
            .split([',', '،', ';'])
            .filter(|t| !t.trim().is_empty())
            .map(|t| {
                parse_range(t.trim()).ok_or_else(|| {
                    l(
                        "Check the cells this rule applies to.",
                        "تحقق من الخلايا التي تنطبق عليها القاعدة.",
                    )
                })
            })
            .collect::<Result<_, _>>()?;
        if ranges.is_empty() {
            return Err(l(
                "Choose the cells this rule applies to.",
                "حدد الخلايا التي تنطبق عليها القاعدة.",
            ));
        }
        let valid = |t: &str| -> Result<String, String> {
            let t = formula(t);
            if t.is_empty() {
                return Err(l("Enter a value.", "أدخل قيمة."));
            }
            // Plain words are compared as text, not read as names.
            match crate::engine::parse::parse(&t) {
                Ok(e) if !matches!(e, crate::engine::parse::Expr::Name { .. }) => Ok(t),
                _ if t.starts_with('"') => {
                    Err(l("This formula is not complete.", "هذه الصيغة غير مكتملة."))
                }
                _ => Ok(format!("\"{}\"", t.replace('"', "\"\""))),
            }
        };
        let old = self.was.as_ref().map(|r| &r.test);
        let point = |kind, val: &str| Mark {
            kind,
            val: val.into(),
            gte: true,
        };
        let test = match self.kind {
            0 => {
                let op = Cmp::ALL[self.op.min(7)].0;
                Test::Cell {
                    op,
                    a: valid(&self.a.text)?,
                    b: if op.needs_two() {
                        valid(&self.b.text)?
                    } else {
                        String::new()
                    },
                }
            }
            1 if self.a.text.is_empty() => {
                return Err(l("Enter the text to look for.", "أدخل النص المطلوب."))
            }
            1 => Test::Text {
                op: TEXTS[self.op.min(3)].0,
                text: self.a.text.clone(),
            },
            2 => Test::When(PERIODS[self.op.min(9)].0),
            3 => Test::Blank(self.op == 0),
            4 => Test::Error(self.op == 0),
            5 => Test::Repeat {
                unique: self.op == 1,
            },
            6 => {
                let n = number(&self.a)
                    .filter(|n| (1. ..=1000.).contains(n))
                    .ok_or_else(|| {
                        l("Enter a number from 1 to 1000.", "أدخل رقماً من 1 إلى 1000.")
                    })?;
                Test::Top {
                    rank: n as u32,
                    percent: self.op >= 2,
                    bottom: self.op % 2 == 1,
                }
            }
            7 => Test::Average {
                below: self.op == 1,
            },
            8 => {
                let t = formula(&self.a.text);
                if crate::engine::parse::parse(&t).is_err() {
                    return Err(l("This formula is not complete.", "هذه الصيغة غير مكتملة."));
                }
                Test::Expr(t)
            }
            9 => {
                let colors = if self.three {
                    self.colors.to_vec()
                } else {
                    vec![self.colors[0], self.colors[2]]
                };
                let points = match old {
                    Some(Test::Scale { points, .. }) if points.len() == colors.len() => {
                        points.clone()
                    }
                    _ if self.three => vec![
                        point(PointKind::Min, ""),
                        point(PointKind::Percentile, "50"),
                        point(PointKind::Max, ""),
                    ],
                    _ => vec![point(PointKind::Min, ""), point(PointKind::Max, "")],
                };
                Test::Scale { points, colors }
            }
            10 => {
                let (low, high) = match old {
                    Some(Test::Bar { low, high, .. }) => (low.clone(), high.clone()),
                    _ => (point(PointKind::Min, ""), point(PointKind::Max, "")),
                };
                Test::Bar {
                    low,
                    high,
                    color: self.colors[0],
                    show: self.show,
                }
            }
            _ => {
                let set = crate::engine::cf::ICON_SETS[self.set.min(15)];
                let n = crate::engine::cf::icon_count(set);
                let points = match old {
                    Some(Test::Icons { points, .. }) if points.len() == n => points.clone(),
                    _ => (0..n)
                        .map(|k| point(PointKind::Percent, &(100 * k / n).to_string()))
                        .collect(),
                };
                Test::Icons {
                    set: set.into(),
                    points,
                    reverse: self.flip,
                    show: self.show,
                }
            }
        };
        let look = if self.kind < 9 {
            self.look.clone()
        } else {
            Overlay::default()
        };
        Ok(Rule {
            ranges,
            test,
            look,
            priority: 0,
            stop: self.was.as_ref().is_some_and(|r| r.stop),
        })
    }
    fn ui(&mut self, f: &mut Form) {
        let ar = f.ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        f.text(l("Apply to", "تنطبق على"), "A1:C10", &mut self.ranges);
        if f.pick(l("Rule", "القاعدة"), &pick(ar, &KINDS), &mut self.kind) {
            self.op = if self.kind == 0 { 4 } else { 0 };
            self.a = TextEdit::new(if self.kind == 6 { "10" } else { "" });
        }
        let which = l("Condition", "الشرط");
        match self.kind {
            0 => {
                f.pick(which, &pick(ar, &CMPS), &mut self.op);
                let two = Cmp::ALL[self.op.min(7)].0.needs_two();
                f.pair(
                    l("Value", "القيمة"),
                    &mut self.a,
                    two.then_some((l("Second value", "القيمة الثانية"), &mut self.b)),
                );
            }
            1 => {
                f.pick(which, &picks(ar, &TEXTS), &mut self.op);
                f.text(l("Text to find", "النص المطلوب"), "", &mut self.a);
            }
            2 => _ = f.pick(which, &picks(ar, &PERIODS), &mut self.op),
            3 => {
                _ = f.pick(
                    which,
                    &[l("is blank", "فارغة"), l("is not blank", "غير فارغة")],
                    &mut self.op,
                )
            }
            4 => {
                _ = f.pick(
                    which,
                    &[l("has an error", "فيها خطأ"), l("has no error", "بلا أخطاء")],
                    &mut self.op,
                )
            }
            5 => {
                _ = f.pick(
                    which,
                    &[
                        l("appears more than once", "تتكرر أكثر من مرة"),
                        l("appears only once", "تظهر مرة واحدة"),
                    ],
                    &mut self.op,
                )
            }
            6 => {
                f.pick(
                    which,
                    &[
                        l("highest values", "أعلى القيم"),
                        l("lowest values", "أدنى القيم"),
                        l("highest percent", "أعلى نسبة مئوية"),
                        l("lowest percent", "أدنى نسبة مئوية"),
                    ],
                    &mut self.op,
                );
                f.text(l("How many", "العدد"), "10", &mut self.a);
            }
            7 => {
                _ = f.pick(
                    which,
                    &[
                        l("above average", "فوق المتوسط"),
                        l("below average", "تحت المتوسط"),
                    ],
                    &mut self.op,
                )
            }
            8 => {
                f.text(l("Formula", "الصيغة"), "=$C2>100", &mut self.a);
                f.note(
                    l(
                        "Write it for the first cell. It moves along for the others.",
                        "اكتبها للخلية الأولى، وستتغير تلقائياً لبقية الخلايا.",
                    ),
                    f.ui.t.ink3,
                );
            }
            9 => {
                f.check(l("Use a middle color", "استخدام لون أوسط"), &mut self.three);
                for (k, n) in [
                    (0, l("Lowest", "الأدنى")),
                    (1, l("Middle", "الوسط")),
                    (2, l("Highest", "الأعلى")),
                ] {
                    let mut c = Some(self.colors[k]);
                    if (k != 1 || self.three) && f.color(n, &mut c, false) {
                        self.colors[k] = c.unwrap_or(0);
                    }
                }
            }
            10 => {
                let mut c = Some(self.colors[0]);
                if f.color(l("Bar color", "لون الشريط"), &mut c, false) {
                    self.colors[0] = c.unwrap_or(0);
                }
                f.check(l("Show the value too", "إظهار القيمة أيضاً"), &mut self.show);
            }
            _ => {
                let sets = &crate::engine::cf::ICON_SETS;
                let title = l("Icon set", "مجموعة الأيقونات");
                f.title(title);
                let w = 118.;
                let per = ((f.r.w + 8.) / (w + 8.)).floor().max(1.) as usize;
                let top = f.y;
                for (k, set) in sets.iter().enumerate() {
                    let r = rect(f.r.x, top + (k / per) as f32 * 40., f.r.w, 34.);
                    let r = r.start((k % per) as f32 * (w + 8.), ar).1.start(w, ar).0;
                    let id = f.ui.id(("icons", k));
                    let o = f.ui.interact(id, r, Role::Button, set, true);
                    f.ui.describe(Some(self.set == k), None);
                    let on = self.set == k;
                    f.ui.p.round(
                        r,
                        6.,
                        if on {
                            f.ui.t.accent_soft
                        } else if o.hovered {
                            f.ui.t.paper3
                        } else {
                            f.ui.t.raised
                        },
                    );
                    f.ui.p
                        .round_stroke(r, 6., if on { f.ui.t.accent } else { f.ui.t.line }, 1.);
                    let n = crate::engine::cf::icon_count(set);
                    for i in 0..n {
                        let q = rect(
                            r.x + (w - n as f32 * 22.) / 2. + i as f32 * 22. + 3.,
                            r.y + 9.,
                            16.,
                            16.,
                        );
                        view::cf_icon(f.ui.p, set, i, n, q, 1.);
                    }
                    f.ui.focus_ring(id, r, 6.);
                    if o.clicked {
                        self.set = k;
                    }
                }
                f.y = top + sets.len().div_ceil(per) as f32 * 40. + 4.;
                f.check(l("Reverse the order", "عكس الترتيب"), &mut self.flip);
                f.check(l("Show the value too", "إظهار القيمة أيضاً"), &mut self.show);
            }
        }
        if self.kind < 9 {
            f.color(l("Fill", "التعبئة"), &mut self.look.fill, true);
            f.color(l("Text color", "لون النص"), &mut self.look.color, true);
            let (mut b, mut i) = (self.look.bold == Some(true), self.look.italic == Some(true));
            if f.check(l("Bold", "عريض"), &mut b) {
                self.look.bold = b.then_some(true);
            }
            if f.check(l("Italic", "مائل"), &mut i) {
                self.look.italic = i.then_some(true);
            }
        }
    }
}
fn describe(r: &Rule, ar: bool) -> String {
    let k = RuleForm::from(0, r);
    let n = KINDS[k.kind][ar as usize];
    let more = match &r.test {
        Test::Cell { b, a, .. } => format!(
            "{} {a}{}",
            CMPS[k.op][ar as usize],
            if b.is_empty() {
                String::new()
            } else {
                format!(" – {b}")
            }
        ),
        Test::Text { text, .. } => format!("{} \u{2068}{text}\u{2069}", TEXTS[k.op].1[ar as usize]),
        Test::When(_) => PERIODS[k.op].1[ar as usize].into(),
        Test::Expr(e) => format!("\u{2066}={e}\u{2069}"),
        Test::Top { rank, percent, .. } => format!("{rank}{}", if *percent { "%" } else { "" }),
        _ => String::new(),
    };
    if more.is_empty() {
        n.into()
    } else {
        format!("{n}: {more}")
    }
}

/// What a dialog asks for when its frame ends.
enum Do {
    Stay,
    Close,
    Ok,
    /// The extra button beside the main one.
    Other,
}
impl Daftar {
    pub fn dialogs(&mut self, ui: &mut Ui, cx: &mut Cx) {
        self.find_bar(ui, cx);
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let ar = ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let (w, title, ok, other): (f32, &str, &str, &str) = match &d.kind {
            Kind::GoTo(_) => (400., l("Go to", "انتقال إلى"), l("Go", "انتقال"), ""),
            Kind::Size { rows: true, .. } => (
                360.,
                l("Row height", "ارتفاع الصف"),
                l("Apply", "تطبيق"),
                "",
            ),
            Kind::Size { .. } => (
                360.,
                l("Column width", "عرض العمود"),
                l("Apply", "تطبيق"),
                "",
            ),
            Kind::Confirm { title, button, .. } => {
                (420., title[ar as usize], button[ar as usize], "")
            }
            Kind::Format(_) => (
                500.,
                l("Format cells", "تنسيق الخلايا"),
                l("Apply", "تطبيق"),
                "",
            ),
            Kind::Rules { open: Some(_), .. } => (
                520.,
                l("Conditional format", "تنسيق شرطي"),
                l("Apply", "تطبيق"),
                l("All rules", "كل القواعد"),
            ),
            Kind::Rules { .. } => (
                520.,
                l("Conditional formats", "التنسيقات الشرطية"),
                l("Done", "تم"),
                l("New rule", "قاعدة جديدة"),
            ),
            Kind::Sort { .. } => (
                480.,
                l("Sort", "فرز"),
                l("Sort", "فرز"),
                l("Add a level", "إضافة مستوى"),
            ),
            Kind::Check(f) => (
                500.,
                l("Data validation", "التحقق من صحة البيانات"),
                l("Apply", "تطبيق"),
                if f.had { l("Remove", "إزالة") } else { "" },
            ),
            Kind::Dedupe { .. } => (
                420.,
                l("Remove duplicates", "إزالة التكرارات"),
                l("Remove", "إزالة"),
                "",
            ),
            Kind::Split { .. } => (
                420.,
                l("Split text to columns", "تقسيم النص إلى أعمدة"),
                l("Split", "تقسيم"),
                "",
            ),
            Kind::Names { .. } => (
                520.,
                l("Defined names", "الأسماء المعرّفة"),
                l("Add", "إضافة"),
                "",
            ),
            Kind::Pivot { here, .. } => (
                460.,
                l("Pivot table", "جدول محوري"),
                if *here {
                    l("Update", "تحديث")
                } else {
                    l("Create", "إنشاء")
                },
                "",
            ),
            Kind::Spark { .. } => (
                440.,
                l("Sparkline", "مخطط مصغّر"),
                l("Insert", "إدراج"),
                l("Remove", "إزالة"),
            ),
            Kind::Link { had, .. } => (
                460.,
                l("Link", "رابط"),
                l("Apply", "تطبيق"),
                if *had { l("Remove", "إزالة") } else { "" },
            ),
            Kind::Note { had, .. } => (
                420.,
                l("Note", "ملاحظة"),
                l("Apply", "تطبيق"),
                if *had { l("Remove", "إزالة") } else { "" },
            ),
            Kind::Functions { .. } => (
                560.,
                l("Insert function", "إدراج دالة"),
                l("Insert", "إدراج"),
                "",
            ),
            Kind::Page(_) => (
                520.,
                l("Page setup", "إعداد الصفحة"),
                l("Apply", "تطبيق"),
                "",
            ),
            Kind::Paste { .. } => (420., l("Paste special", "لصق خاص"), l("Paste", "لصق"), ""),
        };
        const AROUND: f32 = 32. + 42. + 56.;
        let height = if d.h == 0. { 420. } else { d.h + AROUND };
        let (x, act) = ui.modal("daftar-dialog", w, height, title, |ui, r| {
            let (foot, body) = r.bottom_strip(34.);
            let body = body.bottom_strip(12.).1;
            let bad = d.bad.clone();
            let used = ui.scroll("dialog-body", body, d.h, |ui, r| {
                // Room for the scroll bar when the content does not fit.
                let r = if d.h > body.h + 1. {
                    r.end(12., ui.ar).1
                } else {
                    r
                };
                let mut f = Form { ui, r, y: r.y };
                self.dialog_body(&mut d.kind, &mut f);
                if let Some(t) = &bad {
                    f.note(t, f.ui.t.bad);
                }
                f.y - r.y
            });
            if (used - d.h).abs() > 0.5 {
                d.h = used;
                ui.again();
            }
            let bw = ui.button_width(ok, "").max(88.);
            let (a, rest) = foot.end(bw, ui.ar);
            let mut go = ui.button(a, ok, "", true, true);
            let cancel = ui.tr("Cancel", "إلغاء").to_owned();
            let cw = ui.button_width(&cancel, "");
            let (b, rest) = rest.end(8., ui.ar).1.end(cw, ui.ar);
            let no = ui.button(b, &cancel, "", false, true);
            let more = !other.is_empty() && {
                let c = rest.start(ui.button_width(other, ""), ui.ar).0;
                ui.button(c, other, "", false, true)
            };
            // Enter that no other control used accepts the dialog.
            go |= !no && !more && ui.pressed(key::ENTER, Mods::default());
            if go {
                Do::Ok
            } else if no {
                Do::Close
            } else if more {
                Do::Other
            } else {
                Do::Stay
            }
        });
        let keep = match act {
            _ if x => false,
            Do::Close => false,
            Do::Stay => true,
            Do::Ok => match self.finish(&mut d.kind, cx) {
                Ok(done) => {
                    d.bad = None;
                    !done
                }
                Err(e) => {
                    d.bad = Some(e);
                    true
                }
            },
            Do::Other => {
                d.bad = None;
                self.other(&mut d.kind)
            }
        };
        if keep {
            // A command run by the dialog may have opened another one.
            self.dialog.get_or_insert(d);
        } else {
            self.refocus = true;
            ui.again();
        }
    }
    fn other(&mut self, k: &mut Kind) -> bool {
        let sel = self.sel().ranges;
        let at = self.at();
        match k {
            Kind::Rules { open, .. } => {
                *open = if open.is_some() {
                    None
                } else {
                    Some(Box::new(RuleForm::new(names(&sel))))
                }
            }
            Kind::Sort { g, keys, .. } => {
                let free = (0..g.cols() as usize).find(|c| !keys.iter().any(|k| k.0 == *c));
                if let Some(c) = free.filter(|_| keys.len() < 16) {
                    keys.push((c, false));
                }
            }
            Kind::Check(_) => {
                self.change(|b, i| cmd::set_check(b.sheet_mut(i), &sel, None));
                return false;
            }
            Kind::Spark { at, .. } => {
                if let Some(g) = parse_range(at.text.trim()) {
                    self.change(|b, i| {
                        Arc::make_mut(&mut b.sheet_mut(i).sparks).retain(|s| !g.has(s.at.r, s.at.c))
                    });
                }
                return false;
            }
            Kind::Link { .. } => {
                self.change(|b, i| {
                    Arc::make_mut(&mut b.sheet_mut(i).links).remove(&at);
                    b.restyle(i, &[at.into()], |s| (s.underline, s.color) = (0, None));
                });
                return false;
            }
            Kind::Note { .. } => {
                self.change(|b, i| _ = Arc::make_mut(&mut b.sheet_mut(i).notes).remove(&at));
                return false;
            }
            _ => {}
        }
        true
    }
    fn heads(&self, g: Range, header: bool, ar: bool) -> Vec<String> {
        (g.c1..=g.c2)
            .map(|c| {
                let t = if header {
                    self.book().text(self.sheet(), g.r1, c)
                } else {
                    String::new()
                };
                let n = format!("{} {}", if ar { "العمود" } else { "Column" }, col_name(c));
                if t.is_empty() {
                    n
                } else {
                    t
                }
            })
            .collect()
    }
    fn dialog_body(&mut self, k: &mut Kind, f: &mut Form) {
        let ar = f.ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let faint = f.ui.t.ink3;
        match k {
            Kind::GoTo(e) => {
                f.text(l("Cell or name", "خلية أو اسم"), "B12", e);
            }
            Kind::Size { value, .. } => {
                f.text(l("Pixels", "بكسل"), "", value);
            }
            Kind::Confirm { text, .. } => f.note(text[ar as usize], f.ui.t.ink2),
            Kind::Format(s) => self.looks(s, f),
            Kind::Rules { open: Some(r), .. } => r.ui(f),
            Kind::Rules { list, open } => {
                if list.is_empty() {
                    f.note(
                        l(
                            "This sheet has no conditional formats.",
                            "لا توجد تنسيقات شرطية في هذه الورقة.",
                        ),
                        faint,
                    );
                }
                enum Act {
                    Open,
                    Up,
                    Gone,
                }
                let mut act = None;
                for (i, r) in list.iter().enumerate() {
                    let q = f.row(44.);
                    let id = f.ui.id(("rule", i));
                    let (bin, rest) = q.end(32., ar);
                    let (up, rest) = rest.end(32., ar);
                    let o =
                        f.ui.interact(id, rest, Role::Button, &describe(r, ar), true);
                    f.ui.p.round(
                        rest,
                        6.,
                        if o.hovered {
                            f.ui.t.paper3
                        } else {
                            f.ui.t.raised
                        },
                    );
                    f.ui.focus_ring(id, rest, 6.);
                    let (chip, words) = rest.inset(10., 0.).start(34., ar);
                    let chip = rect(chip.x, chip.y + 12., 24., 20.);
                    let fill = match &r.test {
                        Test::Scale { colors, .. } => colors.last().copied(),
                        Test::Bar { color, .. } => Some(*color),
                        _ => r.look.fill,
                    };
                    match &r.test {
                        Test::Icons { set, points, .. } => view::cf_icon(
                            f.ui.p,
                            set,
                            points.len().saturating_sub(1),
                            points.len(),
                            rect(chip.x + 3., chip.y + 1., 18., 18.),
                            1.,
                        ),
                        _ => {
                            f.ui.p.round(chip, 4., fill.map_or(f.ui.t.paper, rgb));
                            f.ui.p.round_stroke(chip, 4., f.ui.t.line_strong, 1.);
                            f.ui.label(
                                chip,
                                l("Aa", "أب"),
                                11.,
                                600,
                                r.look.color.map_or(
                                    if fill.is_some() {
                                        Color::BLACK
                                    } else {
                                        f.ui.t.ink
                                    },
                                    rgb,
                                ),
                                Align::Center,
                            );
                        }
                    }
                    let (a, b) = words.top(24.);
                    f.ui.label(
                        rect(a.x, a.y + 4., a.w, 20.),
                        &describe(r, ar),
                        13.5,
                        500,
                        f.ui.t.ink,
                        Align::Start,
                    );
                    f.ui.label(
                        rect(b.x, b.y - 2., b.w, 18.),
                        &format!("\u{2066}{}\u{2069}", names(&r.ranges)),
                        12.,
                        400,
                        faint,
                        Align::Start,
                    );
                    if o.clicked {
                        act = Some((i, Act::Open));
                    }
                    if f.ui
                        .icon_button(
                            ("rule-up", i),
                            up,
                            "chevU",
                            l("Move up", "نقل لأعلى"),
                            false,
                            i > 0,
                        )
                        .clicked
                    {
                        act = Some((i, Act::Up));
                    }
                    if f.ui
                        .icon_button(
                            ("rule-del", i),
                            bin,
                            "trash",
                            l("Delete rule", "حذف القاعدة"),
                            false,
                            true,
                        )
                        .clicked
                    {
                        act = Some((i, Act::Gone));
                    }
                }
                match act {
                    Some((i, Act::Open)) => *open = Some(Box::new(RuleForm::from(i, &list[i]))),
                    Some((i, Act::Up)) => list.swap(i, i - 1),
                    Some((i, Act::Gone)) => _ = list.remove(i),
                    None => {}
                }
            }
            Kind::Sort { g, header, keys } => {
                f.note(
                    &if ar {
                        format!("الخلايا \u{2066}{}\u{2069}", g.name())
                    } else {
                        format!("Cells {}", g.name())
                    },
                    faint,
                );
                f.check(
                    l("The first row holds headings", "الصف الأول عناوين"),
                    header,
                );
                let heads = self.heads(*g, *header, ar);
                let heads: Vec<&str> = heads.iter().map(String::as_str).collect();
                let many = keys.len() > 1;
                let mut gone = None;
                for (i, (c, down)) in keys.iter_mut().enumerate() {
                    let r = f.labelled(if i == 0 {
                        l("Sort by", "فرز حسب")
                    } else {
                        l("Then by", "ثم حسب")
                    });
                    let (bin, r) = if many { r.end(34., ar) } else { (r, r) };
                    if many
                        && f.ui
                            .icon_button(
                                ("key", i),
                                bin,
                                "close",
                                l("Remove this level", "إزالة هذا المستوى"),
                                false,
                                true,
                            )
                            .clicked
                    {
                        gone = Some(i);
                    }
                    let (a, b) = r.start(r.w * 0.55, ar);
                    if let Some(k) =
                        f.ui.select(("col", i), a, l("Column", "العمود"), &heads, *c)
                    {
                        *c = k;
                    }
                    let b = b.start(8., ar).1;
                    if let Some(k) = f.ui.select(
                        ("dir", i),
                        b,
                        l("Order", "الترتيب"),
                        &[l("A to Z", "تصاعدي"), l("Z to A", "تنازلي")],
                        *down as usize,
                    ) {
                        *down = k == 1;
                    }
                }
                if let Some(i) = gone {
                    keys.remove(i);
                }
            }
            Kind::Check(c) => {
                let mut at = CheckKind::ALL
                    .iter()
                    .position(|x| x.0 == c.k.kind)
                    .unwrap_or(0);
                if f.pick(l("Allow", "السماح بـ"), &pick(ar, &CHECKS), &mut at) {
                    c.k.kind = CheckKind::ALL[at].0;
                }
                match c.k.kind {
                    CheckKind::Any => {}
                    CheckKind::List => {
                        f.text(
                            l("Choices", "الخيارات"),
                            l("Yes, No, Maybe or =A1:A9", "نعم، لا، ربما أو ‎=A1:A9"),
                            &mut c.a,
                        );
                        f.check(
                            l("Show a list in the cell", "إظهار قائمة في الخلية"),
                            &mut c.k.dropdown,
                        );
                    }
                    CheckKind::Custom => {
                        f.text(l("Formula", "الصيغة"), "=LEN(A1)=10", &mut c.a);
                    }
                    _ => {
                        let mut op = Cmp::ALL.iter().position(|x| x.0 == c.k.op).unwrap_or(0);
                        f.pick(l("Condition", "الشرط"), &pick(ar, &CMPS), &mut op);
                        c.k.op = Cmp::ALL[op].0;
                        f.pair(
                            l("Value", "القيمة"),
                            &mut c.a,
                            c.k.op
                                .needs_two()
                                .then_some((l("Second value", "القيمة الثانية"), &mut c.b)),
                        );
                    }
                }
                if c.k.kind != CheckKind::Any {
                    f.check(
                        l("Allow empty cells", "السماح بالخلايا الفارغة"),
                        &mut c.k.blank,
                    );
                    f.check(l("Refuse other entries", "رفض القيم الأخرى"), &mut c.k.stop);
                    f.title(l(
                        "Message when the entry does not fit",
                        "الرسالة عند إدخال قيمة غير مقبولة",
                    ));
                    f.text(l("Error title", "عنوان الخطأ"), "", &mut c.error_title);
                    f.text(l("Error message", "رسالة الخطأ"), "", &mut c.error);
                }
                f.title(l(
                    "Help when the cell is selected",
                    "تلميح عند تحديد الخلية",
                ));
                f.text(l("Help title", "عنوان التلميح"), "", &mut c.prompt_title);
                f.text(l("Help message", "نص التلميح"), "", &mut c.prompt);
            }
            Kind::Dedupe { g, header, cols } => {
                f.check(
                    l("The first row holds headings", "الصف الأول عناوين"),
                    header,
                );
                f.title(l("Compare these columns", "مقارنة هذه الأعمدة"));
                for (i, n) in self.heads(*g, *header, ar).iter().enumerate().take(200) {
                    f.ui.scope(i, |ui| {
                        let r = rect(f.r.x, f.y, f.r.w, 28.);
                        ui.checkbox(r, n, &mut cols[i])
                    });
                    f.y += 32.;
                }
            }
            Kind::Split { by, own, merge } => {
                let mut o = picks(ar, &SPLITS);
                o.push(l("Other", "غير ذلك"));
                f.pick(l("Split at", "التقسيم عند"), &o, by);
                if *by == SPLITS.len() {
                    f.text(l("Separator", "الفاصل"), "", own);
                }
                f.check(
                    l(
                        "Treat repeated separators as one",
                        "اعتبار الفواصل المتتالية فاصلاً واحداً",
                    ),
                    merge,
                );
                f.note(
                    l(
                        "The results fill the cells after this column.",
                        "تُكتب النتائج في الخلايا التالية لهذا العمود.",
                    ),
                    faint,
                );
            }
            Kind::Names { name, refers } => {
                let all: Vec<_> = self
                    .book()
                    .names
                    .iter()
                    .map(|(k, n)| (k.clone(), n.clone()))
                    .collect();
                if all.is_empty() {
                    f.note(l("No names yet. A name stands for cells in formulas, such as =SUM(Sales).", "لا توجد أسماء بعد. يمثل الاسم خلايا في الصيغ، مثل ‎=SUM(Sales)."), faint);
                }
                for (i, (k, n)) in all.iter().enumerate().take(500) {
                    let r = f.row(34.);
                    let (bin, r) = r.end(34., ar);
                    let id = f.ui.id(("name", i));
                    let o = f.ui.interact(id, r, Role::Button, &n.name, true);
                    f.ui.p.round(
                        r,
                        6.,
                        if o.hovered {
                            f.ui.t.paper3
                        } else {
                            f.ui.t.raised
                        },
                    );
                    f.ui.focus_ring(id, r, 6.);
                    let (a, b) = r.inset(10., 0.).start(r.w * 0.36, ar);
                    f.ui.label(a, &n.name, 13.5, 500, f.ui.t.ink, Align::Start);
                    f.ui.label(
                        b,
                        &format!("\u{2066}={}\u{2069}", n.text),
                        12.5,
                        400,
                        f.ui.t.ink2,
                        Align::Start,
                    );
                    if o.clicked {
                        (*name, *refers) = (TextEdit::new(&*n.name), TextEdit::new(&*n.text));
                    }
                    if f.ui
                        .icon_button(
                            ("name-del", i),
                            bin,
                            "trash",
                            l("Delete name", "حذف الاسم"),
                            false,
                            true,
                        )
                        .clicked
                    {
                        self.change(|b, _| _ = Arc::make_mut(&mut b.names).remove(k));
                    }
                }
                f.title(l("New name", "اسم جديد"));
                f.text(l("Name", "الاسم"), "", name);
                f.text(l("Refers to", "يشير إلى"), "Sheet1!$A$1:$A$9", refers);
            }
            Kind::Pivot {
                src,
                row,
                col,
                value,
                total,
                totals,
                ..
            } => {
                f.text(l("Source", "المصدر"), "Sheet1!A1:D20", src);
                let own = self.i();
                let Some((s, g)) = link::areas(self.book(), own, &src.text)
                    .first()
                    .copied()
                    .filter(|x| x.1.cols() <= 2000)
                else {
                    return;
                };
                let names = pivot::fields(self.book(), s, g, ar);
                let v: Vec<&str> = names.iter().map(String::as_str).collect();
                f.pick(l("Rows", "الصفوف"), &v, row);
                let mut c = vec![l("None", "بلا")];
                c.extend(&v);
                f.pick(l("Columns", "الأعمدة"), &c, col);
                f.pick(l("Values", "القيم"), &v, value);
                let t: Vec<&str> = Total::ALL
                    .iter()
                    .map(|t| if ar { t.2 } else { t.1 })
                    .collect();
                f.pick(l("Calculate", "الحساب"), &t, total);
                f.check(l("Show totals", "إظهار الإجماليات"), totals);
            }
            Kind::Spark {
                src,
                at,
                kind,
                color,
            } => {
                f.text(l("Data", "البيانات"), "B2:M2", src);
                f.text(l("Place in", "الموضع"), "N2", at);
                f.pick(
                    l("Type", "النوع"),
                    &[
                        l("Line", "خط"),
                        l("Columns", "أعمدة"),
                        l("Win and loss", "ربح وخسارة"),
                    ],
                    kind,
                );
                let mut c = Some(*color);
                if f.color(l("Color", "اللون"), &mut c, false) {
                    *color = c.unwrap_or(0);
                }
            }
            Kind::Link { url, text, tip, .. } => {
                f.text(
                    l("Address", "العنوان"),
                    l("https:// or Sheet1!A1", "https:// أو Sheet1!A1"),
                    url,
                );
                f.text(l("Text", "النص"), "", text);
                f.text(l("Tip", "تلميح"), "", tip);
            }
            Kind::Note { text, .. } => {
                let r = f.row(130.);
                f.ui.text_box(
                    "note",
                    r,
                    l("Note", "ملاحظة"),
                    l("Write a note", "اكتب ملاحظة"),
                    text,
                );
            }
            Kind::Functions { search, cat, at } => {
                let r = f.row(34.);
                let (a, b) = r.start(r.w * 0.55, ar);
                let mut changed = f.ui.text_box(
                    "search",
                    a,
                    l("Search functions", "بحث في الدوال"),
                    l("Search functions", "بحث في الدوال"),
                    search,
                );
                let mut cats = vec![l("All", "الكل")];
                cats.extend(func::CATEGORIES.iter().map(|c| if ar { c.1 } else { c.0 }));
                if let Some(k) = f.ui.select(
                    "cat",
                    b.start(8., ar).1,
                    l("Category", "الفئة"),
                    &cats,
                    *cat,
                ) {
                    *cat = k;
                    changed = true;
                }
                if changed {
                    *at = 0;
                }
                let found = functions(&search.text, *cat, ar);
                let area = f.row(264.);
                f.ui.p.round_stroke(area, 6., f.ui.t.line, 1.);
                if f.ui.box_focused("search") {
                    for (k, d) in [(key::DOWN, 1), (key::UP, -1)] {
                        if f.ui.pressed(k, Mods::default()) {
                            *at = (*at as i32 + d).clamp(0, found.len().max(1) as i32 - 1) as usize;
                            f.ui.scroll_to(
                                "functions",
                                *at as f32 * 44.,
                                (*at + 1) as f32 * 44.,
                                area.h,
                            );
                        }
                    }
                }
                f.ui.scroll("functions", area, found.len() as f32 * 44., |ui, r| {
                    let first = ((area.y - r.y) / 44.).max(0.) as usize;
                    for (i, d) in found.iter().enumerate().skip(first).take(8) {
                        let q = rect(r.x + 4., r.y + i as f32 * 44. + 2., r.w - 14., 40.);
                        let id = ui.id(("fn", d.name));
                        let o = ui.interact(id, q, Role::MenuItem, d.name, true);
                        ui.p.round(
                            q,
                            5.,
                            if i == *at {
                                ui.t.accent_soft
                            } else if o.hovered {
                                ui.t.paper3
                            } else {
                                ui.t.paper
                            },
                        );
                        let x = q.inset(8., 2.);
                        let (a, b) = x.top(19.);
                        ui.label(
                            a,
                            &format!("\u{2066}{}\u{2069}", d.signature),
                            13.,
                            600,
                            ui.t.ink,
                            Align::Start,
                        );
                        ui.label(b, d.about(ar), 12.5, 400, ui.t.ink2, Align::Start);
                        if o.clicked {
                            *at = i;
                        }
                    }
                });
                if found.is_empty() {
                    f.ui.label(
                        area,
                        l("No functions match.", "لا توجد دوال مطابقة."),
                        13.5,
                        400,
                        faint,
                        Align::Center,
                    );
                }
            }
            Kind::Page(p) => {
                let mut k = Paper::ALL
                    .iter()
                    .position(|x| x.0 == p.page.paper)
                    .unwrap_or(0);
                let papers: Vec<&str> = Paper::ALL.iter().map(|x| x.1).collect();
                if f.pick(l("Paper", "الورق"), &papers, &mut k) {
                    p.page.paper = Paper::ALL[k].0;
                }
                let mut wide = p.page.landscape as usize;
                if f.pick(
                    l("Direction", "الاتجاه"),
                    &[l("Portrait", "طولي"), l("Landscape", "عرضي")],
                    &mut wide,
                ) {
                    p.page.landscape = wide == 1;
                }
                let mut fit = matches!(p.page.fit, Fit::Pages(..)) as usize;
                if f.pick(
                    l("Size on paper", "الحجم على الورق"),
                    &[
                        l("Fixed scale", "نسبة ثابتة"),
                        l("Fit to pages", "ملاءمة لعدد صفحات"),
                    ],
                    &mut fit,
                ) {
                    p.page.fit = if fit == 1 {
                        Fit::Pages(1, 0)
                    } else {
                        Fit::Scale(100)
                    };
                }
                if fit == 1 {
                    f.text(
                        l("Pages wide", "عدد الصفحات عرضاً"),
                        l("Automatic", "تلقائي"),
                        &mut p.wide,
                    );
                    f.text(
                        l("Pages tall", "عدد الصفحات طولاً"),
                        l("Automatic", "تلقائي"),
                        &mut p.tall,
                    );
                } else {
                    f.text(l("Scale (%)", "النسبة (%)"), "100", &mut p.scale);
                }
                f.text(
                    l("Print area", "منطقة الطباعة"),
                    l("Whole sheet", "الورقة كاملة"),
                    &mut p.area,
                );
                f.text(l("Repeat rows", "تكرار الصفوف"), "1:1", &mut p.rows);
                f.text(l("Repeat columns", "تكرار الأعمدة"), "A:A", &mut p.cols);
                f.check(l("Print all sheets", "طباعة كل الأوراق"), &mut p.all);
                f.check(l("Print grid lines", "طباعة خطوط الشبكة"), &mut p.page.grid);
                f.check(
                    l(
                        "Print row and column headings",
                        "طباعة عناوين الصفوف والأعمدة",
                    ),
                    &mut p.page.headings,
                );
                f.check(
                    l("Center across the page", "توسيط أفقي في الصفحة"),
                    &mut p.page.center,
                );
                f.title(l("Margins in millimeters", "الهوامش بالمليمتر"));
                let [a, b, c, d] = &mut p.margins;
                f.pair(
                    l("Left and right", "الأيسر والأيمن"),
                    a,
                    Some((l("Right", "الأيمن"), c)),
                );
                f.pair(
                    l("Top and bottom", "العلوي والسفلي"),
                    b,
                    Some((l("Bottom", "السفلي"), d)),
                );
                f.title(l("Header and footer", "الرأس والتذييل"));
                f.text(l("Header", "الرأس"), "&A", &mut p.header);
                f.text(l("Footer", "التذييل"), "&P / &N", &mut p.footer);
                f.note(l("&P is the page number, &N the number of pages, &A the sheet name and &D the date.", "‏‎&P رقم الصفحة، و‎&N عدد الصفحات، و‎&A اسم الورقة، و‎&D التاريخ."), faint);
            }
            Kind::Paste {
                what,
                op,
                transpose,
                skip,
            } => {
                f.pick(
                    l("Paste", "لصق"),
                    &[
                        l("Everything", "الكل"),
                        l("Values", "القيم"),
                        l("Formulas", "الصيغ"),
                        l("Formatting", "التنسيق"),
                        l("Column widths", "عرض الأعمدة"),
                        l("Values and formatting", "القيم والتنسيق"),
                    ],
                    what,
                );
                f.pick(
                    l("Calculate", "الحساب"),
                    &[
                        l("Nothing", "بلا"),
                        l("Add", "جمع"),
                        l("Subtract", "طرح"),
                        l("Multiply", "ضرب"),
                        l("Divide", "قسمة"),
                    ],
                    op,
                );
                f.check(l("Skip empty cells", "تخطي الخلايا الفارغة"), skip);
                f.check(
                    l("Swap rows and columns", "تبديل الصفوف والأعمدة"),
                    transpose,
                );
            }
        }
    }
    fn looks(&self, s: &mut Looks, f: &mut Form) {
        let ar = f.ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let r = f.row(36.);
        f.ui.tabs(
            "looks",
            r,
            &[
                l("Number", "الأرقام"),
                l("Alignment", "المحاذاة"),
                l("Font", "الخط"),
                l("Borders", "الحدود والتعبئة"),
            ],
            &mut s.tab,
        );
        match s.tab {
            0 => {
                let code = |c: &'static str| match c {
                    "currency" => format::currency(ar, false),
                    "accounting" => format::currency(ar, true),
                    c => c,
                };
                let at = self.at();
                let v = self.sheet().value(at.r, at.c);
                let o = warraq_chart::numfmt::Options {
                    arabic: ar,
                    ..Default::default()
                };
                for (i, (c, en, a, sample)) in format::FORMATS.iter().enumerate() {
                    let c = code(c);
                    let r = rect(f.r.x, f.y, f.r.w, 30.);
                    f.y += 31.;
                    let id = f.ui.id(("format", i));
                    let w = f.ui.interact(id, r, Role::Button, l(en, a), true);
                    let on = s.now.code() == c;
                    f.ui.describe(Some(on), None);
                    if on || w.hovered {
                        f.ui.p.round(
                            r,
                            5.,
                            if on {
                                f.ui.t.accent_soft
                            } else {
                                f.ui.t.paper3
                            },
                        );
                    }
                    f.ui.focus_ring(id, r, 5.);
                    let x = r.inset(10., 0.);
                    f.ui.label(
                        x,
                        l(en, a),
                        13.5,
                        if on { 600 } else { 400 },
                        f.ui.t.ink,
                        Align::Start,
                    );
                    let v = if v.num().is_some() {
                        v.clone()
                    } else {
                        sample
                            .parse::<f64>()
                            .map_or_else(|_| (*sample).into(), Value::Num)
                    };
                    f.ui.label(
                        x,
                        &crate::engine::book::show(&v, c, &o).text,
                        13.,
                        400,
                        f.ui.t.ink2,
                        Align::End,
                    );
                    if w.clicked {
                        s.now.set_format(c);
                        s.code = TextEdit::new(c);
                    }
                }
                f.y += 8.;
                if f.text(l("Format code", "رمز التنسيق"), "#,##0.00", &mut s.code) {
                    s.now.set_format(s.code.text.trim());
                }
            }
            1 => {
                let mut k = HALIGNS
                    .iter()
                    .position(|x| x.0 == s.now.halign)
                    .unwrap_or(0);
                f.pick(l("Horizontal", "أفقي"), &picks(ar, &HALIGNS), &mut k);
                s.now.halign = HALIGNS[k].0;
                let mut k = VALIGNS
                    .iter()
                    .position(|x| x.0 == s.now.valign)
                    .unwrap_or(2);
                f.pick(l("Vertical", "رأسي"), &picks(ar, &VALIGNS), &mut k);
                s.now.valign = VALIGNS[k].0;
                let mut k = s.now.rtl.map_or(0, |r| 1 + r as usize);
                f.pick(
                    l("Text direction", "اتجاه النص"),
                    &[
                        l("From the text", "حسب النص"),
                        l("Left to right", "من اليسار إلى اليمين"),
                        l("Right to left", "من اليمين إلى اليسار"),
                    ],
                    &mut k,
                );
                s.now.rtl = [None, Some(false), Some(true)][k];
                f.text(l("Indent", "المسافة البادئة"), "0", &mut s.indent);
                f.text(
                    l("Rotation in degrees", "الدوران بالدرجات"),
                    "0",
                    &mut s.turn,
                );
                f.check(l("Wrap text", "التفاف النص"), &mut s.now.wrap);
                f.check(l("Shrink to fit", "تصغير للملاءمة"), &mut s.now.shrink);
            }
            2 => {
                let r = f.labelled(l("Font", "الخط"));
                let id = f.ui.id("font");
                let now = view::family(self.book(), &s.now);
                if let Some(v) =
                    f.ui.combo(id, r, l("Font", "الخط"), &now, &gfx().families(), true)
                {
                    s.now.font = Some(v.as_str().into());
                }
                f.text(l("Size", "الحجم"), "11", &mut s.size);
                f.check(l("Bold", "عريض"), &mut s.now.bold);
                f.check(l("Italic", "مائل"), &mut s.now.italic);
                f.check(l("Strikethrough", "يتوسطه خط"), &mut s.now.strike);
                let mut u = s.now.underline.min(2) as usize;
                f.pick(
                    l("Underline", "تسطير"),
                    &[
                        l("None", "بلا"),
                        l("Single", "خط واحد"),
                        l("Double", "خط مزدوج"),
                    ],
                    &mut u,
                );
                s.now.underline = u as u8;
                f.color(l("Text color", "لون النص"), &mut s.now.color, true);
            }
            _ => {
                f.pick(l("Borders", "الحدود"), &picks(ar, &EDGES), &mut s.edges);
                if s.edges > 1 {
                    f.pick(l("Line", "الخط"), &picks(ar, &LINES), &mut s.line);
                    let mut c = Some(s.ink);
                    if f.color(l("Line color", "لون الخط"), &mut c, false) {
                        s.ink = c.unwrap_or(0);
                    }
                }
                f.color(l("Fill", "التعبئة"), &mut s.now.fill, true);
            }
        }
    }
    /// Carries out a dialog. Ok(true) closes it, and an error stays in it.
    fn finish(&mut self, k: &mut Kind, cx: &mut Cx) -> Result<bool, String> {
        let ar = cx.ar;
        let l = |en: &str, a: &str| if ar { a.to_string() } else { en.to_string() };
        let sel = self.sel().ranges;
        let at = self.at();
        match k {
            Kind::GoTo(e) => {
                if !self.go_to(&e.text, cx) {
                    return Err(l(
                        "There is no such cell or name.",
                        "لا توجد خلية أو اسم كهذا.",
                    ));
                }
            }
            Kind::Size { rows, value } => {
                let v = number(value)
                    .filter(|v| (1. ..=2000.).contains(v))
                    .ok_or_else(|| l("Enter a size from 1 to 2000.", "أدخل حجماً من 1 إلى 2000."))?;
                let rows = *rows;
                self.change(|b, i| {
                    for g in &sel {
                        let (a, z) = if rows { (g.r1, g.r2) } else { (g.c1, g.c2) };
                        b.resize(i, rows, a..=z, v, true);
                    }
                });
            }
            Kind::Confirm { cmd, .. } => {
                self.run(cmd, "yes", cx);
            }
            Kind::Format(s) => {
                s.now.size = number(&s.size)
                    .filter(|v| (1. ..=400.).contains(v))
                    .map(|v| (v * 2.).round() as u16)
                    .ok_or_else(|| {
                        l(
                            "The font size must be from 1 to 400.",
                            "يجب أن يكون حجم الخط من 1 إلى 400.",
                        )
                    })?;
                if s.was.size == 0 && s.now.size == self.book().size {
                    s.now.size = 0;
                }
                s.now.rotation = number(&s.turn)
                    .filter(|v| (-90. ..=90.).contains(v) || *v == 255.)
                    .ok_or_else(|| {
                        l(
                            "The rotation must be from -90 to 90.",
                            "يجب أن يكون الدوران من ‎-90 إلى 90.",
                        )
                    })? as i16;
                s.now.indent = number(&s.indent)
                    .filter(|v| (0. ..=15.).contains(v))
                    .ok_or_else(|| {
                        l(
                            "The indent must be from 0 to 15.",
                            "يجب أن تكون المسافة البادئة من 0 إلى 15.",
                        )
                    })? as u8;
                let (was, now) = (s.was.clone(), s.now.clone());
                let edges = EDGES[s.edges].0.map(|e| self.stored_side(e));
                let line = Border {
                    line: LINES[s.line].0,
                    color: Some(s.ink).filter(|c| *c != 0),
                };
                self.change(|b, i| {
                    // Only what was changed is applied, so mixed selections keep the rest.
                    b.restyle(i, &sel, |x| {
                        macro_rules! set { ($($f:ident),*) => { $(if was.$f != now.$f { x.$f = now.$f.clone(); })* } }
                        set!(font, size, bold, italic, underline, strike, color, fill, format, halign, valign, wrap, shrink, indent, rotation, rtl);
                    });
                    if let Some(e) = edges {
                        for g in &sel {
                            b.border(i, *g, e, (e != Edges::None).then_some(line));
                        }
                    }
                });
                self.fit_changed(&sel);
            }
            Kind::Rules { list, open } => {
                if let Some(f) = open {
                    let r = f.build(ar)?;
                    match f.at {
                        Some(i) if i < list.len() => list[i] = r,
                        _ => list.insert(0, r),
                    }
                }
                let mut v = std::mem::take(list);
                v.iter_mut()
                    .enumerate()
                    .for_each(|(i, r)| r.priority = i as i32 + 1);
                if *self.sheet().rules != v {
                    self.change(|b, i| b.sheet_mut(i).rules = Arc::new(v));
                }
            }
            Kind::Sort { g, header, keys } => {
                if self.sheet().merges.iter().any(|m| m.meets(g)) {
                    return Err(l(
                        "Unmerge the cells before sorting.",
                        "ألغِ دمج الخلايا قبل الفرز.",
                    ));
                }
                let keys: Vec<(u32, bool)> =
                    keys.iter().map(|k| (g.c1 + k.0 as u32, k.1)).collect();
                self.change(|b, i| b.sort(i, *g, &keys, *header));
            }
            Kind::Check(f) => {
                let mut k = f.k.clone();
                k.a = formula(&f.a.text);
                k.b = if k.op.needs_two() {
                    formula(&f.b.text)
                } else {
                    String::new()
                };
                match k.kind {
                    CheckKind::Any => {}
                    CheckKind::List if f.a.text.trim().is_empty() => {
                        return Err(l("Enter the choices.", "أدخل الخيارات."))
                    }
                    CheckKind::List => {
                        if !f.a.text.trim().starts_with('=') {
                            let items: Vec<&str> =
                                k.a.split([',', '،', ';'])
                                    .map(str::trim)
                                    .filter(|t| !t.is_empty())
                                    .collect();
                            k.a = format!("\"{}\"", items.join(",").replace('"', "'"));
                            // Other programs refuse longer lists.
                            if k.a.chars().count() > 257 {
                                return Err(l("Typed choices can hold 255 letters. Put longer lists in cells and refer to them, such as =A1:A9.", "تتسع الخيارات المكتوبة لـ 255 حرفاً. ضع القوائم الأطول في خلايا وأشر إليها، مثل ‎=A1:A9."));
                            }
                        }
                    }
                    _ => {
                        let day = self.book().day_first;
                        let typed = |t: &str| {
                            crate::engine::input::read(t, "General", day)
                                .ok()
                                .filter(|v| v.formula.is_none())
                                .and_then(|v| v.value.num())
                        };
                        let good =
                            |t: &str| crate::engine::parse::parse(t).is_ok() || typed(t).is_some();
                        if !good(&k.a)
                            || (k.op.needs_two() && k.kind != CheckKind::Custom && !good(&k.b))
                        {
                            return Err(l("Enter a value or a formula.", "أدخل قيمة أو صيغة."));
                        }
                        // Typed dates and times become the numbers files store.
                        for t in [&mut k.a, &mut k.b] {
                            if let Some(n) = typed(t) {
                                *t = warraq_chart::numfmt::num_to_str(n);
                            }
                        }
                    }
                }
                (k.prompt_title, k.prompt, k.error_title, k.error) = (
                    f.prompt_title.text.clone(),
                    f.prompt.text.clone(),
                    f.error_title.text.clone(),
                    f.error.text.clone(),
                );
                let empty =
                    k.kind == CheckKind::Any && k.prompt.is_empty() && k.prompt_title.is_empty();
                self.change(|b, i| cmd::set_check(b.sheet_mut(i), &sel, (!empty).then_some(k)));
            }
            Kind::Dedupe { g, header, cols } => {
                let c: Vec<u32> = cols
                    .iter()
                    .enumerate()
                    .filter(|x| *x.1)
                    .map(|x| g.c1 + x.0 as u32)
                    .collect();
                if c.is_empty() {
                    return Err(l(
                        "Choose at least one column.",
                        "اختر عموداً واحداً على الأقل.",
                    ));
                }
                let n = self.change(|b, i| b.dedupe(i, *g, &c, *header));
                cx.toast(match (n, ar) {
                    (0, false) => "There were no duplicates.".into(),
                    (0, true) => "لا توجد تكرارات.".into(),
                    (n, false) => format!("Duplicate rows removed: {n}"),
                    (n, true) => format!("الصفوف المكررة المحذوفة: {}", digits(n, true)),
                });
            }
            Kind::Split { by, own, merge } => {
                let sep = SPLITS
                    .get(*by)
                    .map_or(own.text.as_str(), |s| s.0)
                    .to_string();
                if *by == SPLITS.len() && sep.is_empty() {
                    return Err(l("Enter the separator.", "أدخل الفاصل."));
                }
                let g = *sel.last().unwrap_or(&at.into());
                let m = *merge;
                if self.change(|b, i| b.split(i, g, &sep, m)) == 0 {
                    return Err(l(
                        "No text in this column has that separator.",
                        "لا يوجد نص في هذا العمود يحتوي على هذا الفاصل.",
                    ));
                }
            }
            Kind::Names { name, refers } => {
                if name.text.trim().is_empty() {
                    return Ok(true);
                }
                let (n, t) = (name.text.trim().to_string(), refers.text.trim().to_string());
                let set = |b: &mut Book| b.set_name(&n, &t, None).then_some(()).ok_or(());
                if t.is_empty() || self.doc.attempt(set).is_err() {
                    return Err(l("A name starts with a letter, has no spaces and does not look like a cell. It refers to cells or a formula.", "يبدأ الاسم بحرف ولا يحتوي على مسافات ولا يشبه عنوان خلية، ويشير إلى خلايا أو صيغة."));
                }
                (*name, *refers) = (TextEdit::new(""), TextEdit::new(""));
                return Ok(false);
            }
            Kind::Pivot {
                src,
                row,
                col,
                value,
                total,
                totals,
                here,
            } => {
                let i = self.i();
                let (s, g) = *link::areas(self.book(), i, &src.text)
                    .first()
                    .ok_or_else(|| l("Check the source range.", "تحقق من نطاق المصدر."))?;
                let last = g.cols() as usize - 1;
                let c = |k: usize| g.c1 + k.min(last) as u32;
                let p = Pivot {
                    sheet: self.book().sheets[s].id,
                    src: g,
                    row: c(*row),
                    col: (*col > 0).then(|| c(*col - 1)),
                    value: c(*value),
                    total: Total::ALL[*total].0,
                    totals: *totals,
                };
                let here = *here;
                if here && p.sheet == self.sheet().id {
                    return Err(l(
                        "The source must be on another sheet.",
                        "يجب أن يكون المصدر في ورقة أخرى.",
                    ));
                }
                let r = self.doc.attempt(|b| {
                    let at = if here {
                        i
                    } else {
                        let n = b.free_name(if ar { "جدول محوري" } else { "Pivot" });
                        let rtl = b.sheets[i].rtl;
                        b.add_sheet(i + 1, &n, rtl)
                    };
                    pivot::write(b, at, &p, ar).map(|()| b.active = at)
                });
                r.map_err(|e| e.text(ar).to_string())?;
                self.select(cell(0, 0));
            }
            Kind::Spark {
                src,
                at,
                kind,
                color,
            } => {
                let i = self.i();
                let bad = || l("Check the data and the place.", "تحقق من البيانات والموضع.");
                let (s, g) = *link::areas(self.book(), i, &src.text)
                    .first()
                    .ok_or_else(bad)?;
                let to = parse_range(at.text.trim()).ok_or_else(bad)?;
                let kind = [SparkKind::Line, SparkKind::Column, SparkKind::WinLoss][*kind];
                // One place per row or column of the data, or one for all of it.
                let one = to.is_cell();
                let across = to.rows() == g.rows() && to.cols() == 1;
                if !one && !across && !(to.cols() == g.cols() && to.rows() == 1)
                    || to.area() > 10_000
                {
                    return Err(l(
                        "Choose one cell, or one for each row or column of the data.",
                        "اختر خلية واحدة، أو خلية لكل صف أو عمود من البيانات.",
                    ));
                }
                let id = self.book().sheets[s].id;
                let (own, c) = (id == self.sheet().id, *color);
                self.change(|b, i| {
                    let v = Arc::make_mut(&mut b.sheet_mut(i).sparks);
                    v.retain(|x| !to.has(x.at.r, x.at.c));
                    for (k, (r, col)) in to.cells().enumerate() {
                        let k = k as u32;
                        let src = if one {
                            g
                        } else if across {
                            Range {
                                r1: g.r1 + k,
                                r2: g.r1 + k,
                                ..g
                            }
                        } else {
                            Range {
                                c1: g.c1 + k,
                                c2: g.c1 + k,
                                ..g
                            }
                        };
                        v.push(Spark {
                            at: cell(r, col),
                            sheet: (!own).then_some(id),
                            src,
                            kind,
                            color: Some(c),
                        });
                    }
                });
            }
            Kind::Link { url, text, tip, .. } => {
                let u = url.text.trim();
                let place = link::areas(self.book(), self.i(), u.trim_start_matches('#'));
                let target = if u.is_empty() {
                    None
                } else if !place.is_empty() {
                    Some(format!("#{}", u.trim_start_matches(['#', '='])))
                } else if u.contains('@') && !u.contains([':', '/']) {
                    Some(format!("mailto:{u}"))
                } else if !u.contains(':') && u.contains('.') && !u.contains(char::is_whitespace) {
                    Some(format!("https://{u}"))
                } else {
                    crate::engine::xlsx_read::safe_url(u).map(String::from)
                };
                let Some(target) = target else {
                    return Err(l(
                        "Use a web address, an email address or a cell such as Sheet1!A1.",
                        "استخدم عنوان ويب أو بريداً إلكترونياً أو خلية مثل Sheet1!A1.",
                    ));
                };
                let shown = if text.text.is_empty() {
                    u.to_string()
                } else {
                    text.text.clone()
                };
                let old = self.book().text(self.sheet(), at.r, at.c);
                let tip = tip.text.clone();
                self.change(|b, i| {
                    if shown != old {
                        b.sheet_mut(i).set_formula(at.r, at.c, None);
                        b.sheet_mut(i).set_value(at.r, at.c, shown.into());
                    }
                    Arc::make_mut(&mut b.sheet_mut(i).links).insert(
                        at,
                        Link {
                            url: target.into(),
                            tip: tip.into(),
                        },
                    );
                    b.restyle(i, &[at.into()], |s| {
                        (s.underline, s.color) = (1, Some(0x0563C1))
                    });
                });
            }
            Kind::Note { text, .. } => {
                let t = text.text.trim_end().to_string();
                let author = self
                    .sheet()
                    .notes
                    .get(&at)
                    .map(|n| n.author.clone())
                    .unwrap_or_else(|| "".into());
                self.change(|b, i| {
                    let n = Arc::make_mut(&mut b.sheet_mut(i).notes);
                    if t.is_empty() {
                        n.remove(&at);
                    } else {
                        n.insert(
                            at,
                            Note {
                                text: t.into(),
                                author,
                            },
                        );
                    }
                });
            }
            Kind::Functions { search, cat, at } => {
                let Some(d) = functions(&search.text, *cat, ar).get(*at).copied() else {
                    return Ok(false);
                };
                match &mut self.edit {
                    Some(e) => {
                        let t = if e.is_formula() {
                            format!("{}(", d.name)
                        } else {
                            format!("={}(", d.name)
                        };
                        e.text.insert(&t);
                    }
                    None => self.begin(Some(&format!("={}(", d.name)), false),
                }
            }
            Kind::Page(f) => {
                let mut p = f.page.clone();
                let bad = || {
                    l("Check the ranges. A print area looks like A1:F40, rows like 1:2 and columns like A:B.", "تحقق من النطاقات. منطقة الطباعة مثل A1:F40 والصفوف مثل 1:2 والأعمدة مثل A:B.")
                };
                let area = |e: &TextEdit| {
                    if e.text.trim().is_empty() {
                        Ok(None)
                    } else {
                        parse_range(e.text.trim()).map(Some).ok_or_else(bad)
                    }
                };
                p.area = area(&f.area)?;
                p.title_rows = area(&f.rows)?.map(|g| (g.r1, g.r2));
                p.title_cols = area(&f.cols)?.map(|g| (g.c1, g.c2));
                p.fit = match p.fit {
                    Fit::Scale(_) => Fit::Scale(
                        number(&f.scale)
                            .filter(|v| (10. ..=400.).contains(v))
                            .ok_or_else(|| {
                                l(
                                    "The scale must be from 10 to 400.",
                                    "يجب أن تكون النسبة من 10 إلى 400.",
                                )
                            })? as u16,
                    ),
                    Fit::Pages(..) => {
                        let n = |e: &TextEdit| {
                            if e.text.trim().is_empty() {
                                Ok(0)
                            } else {
                                number(e)
                                    .filter(|v| (0. ..=999.).contains(v))
                                    .map(|v| v as u16)
                                    .ok_or_else(|| {
                                        l(
                                            "Enter a number of pages up to 999.",
                                            "أدخل عدد صفحات حتى 999.",
                                        )
                                    })
                            }
                        };
                        Fit::Pages(n(&f.wide)?, n(&f.tall)?)
                    }
                };
                for (m, e) in p.margins.iter_mut().zip(&f.margins) {
                    let v = number(e)
                        .filter(|v| (0. ..=100.).contains(v))
                        .ok_or_else(|| {
                            l(
                                "Margins must be from 0 to 100 millimeters.",
                                "يجب أن تكون الهوامش من 0 إلى 100 مليمتر.",
                            )
                        })?;
                    // An untouched margin keeps its exact size.
                    if (*m * 25.4 - v).abs() > 0.51 {
                        *m = v / 25.4;
                    }
                }
                (p.header, p.footer) = (f.header.text.clone(), f.footer.text.clone());
                self.print_all = f.all;
                if *self.sheet().page != p {
                    self.change(|b, i| b.sheet_mut(i).page = Arc::new(p));
                }
            }
            Kind::Paste {
                what,
                op,
                transpose,
                skip,
            } => {
                let what = [
                    Paste::All,
                    Paste::Values,
                    Paste::Formulas,
                    Paste::Formats,
                    Paste::Widths,
                    Paste::ValuesFormats,
                ][*what];
                let op = [
                    None,
                    Some(PasteOp::Add),
                    Some(PasteOp::Sub),
                    Some(PasteOp::Mul),
                    Some(PasteOp::Div),
                ][*op];
                self.paste(
                    PasteHow {
                        what,
                        op,
                        transpose: *transpose,
                        skip_blanks: *skip,
                        cut: false,
                    },
                    cx,
                );
            }
        }
        Ok(true)
    }
}
fn functions(search: &str, cat: usize, ar: bool) -> Vec<&'static func::Doc> {
    let q = search.trim().to_lowercase();
    let mut v: Vec<&func::Doc> = func::docs()
        .iter()
        .filter(|d| {
            (cat == 0 || d.category == func::CATEGORIES[cat - 1].0)
                && (q.is_empty()
                    || d.name.to_lowercase().contains(&q)
                    || d.about(ar).to_lowercase().contains(&q))
        })
        .collect();
    v.sort_by_key(|d| (!d.name.to_lowercase().starts_with(&q), d.name));
    v
}

/// The bar that searches the workbook.
pub struct Find {
    text: TextEdit,
    with: TextEdit,
    replace: bool,
    opts: Query,
    all: bool,
    hits: Vec<(usize, Cell)>,
    at: Option<usize>,
    /// The search the hits belong to.
    for_: Option<(u64, usize, bool, Query)>,
    fresh: bool,
}
impl Find {
    pub fn new(replace: bool, old: Option<Find>) -> Find {
        let mut f = old.unwrap_or(Find {
            text: TextEdit::new(""),
            with: TextEdit::new(""),
            replace,
            opts: Query::default(),
            all: false,
            hits: vec![],
            at: None,
            for_: None,
            fresh: true,
        });
        (f.replace, f.fresh) = (replace, true);
        f.text.select_all();
        f
    }
}
impl Daftar {
    fn find_bar(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut f) = self.find.take() else {
            return;
        };
        let ar = ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let w = 372_f32.min(self.area.w - 24.);
        let h = if f.replace { 164. } else { 124. };
        let r = self.area.top(h + 10.).0.end(w + 24., ar).0;
        let r = rect(r.x + if ar { 4. } else { 20. } - 8., r.y + 10., w, h);
        let mut open = true;
        let mut go = 0;
        ui.float(20, r, |ui| {
            ui.p.shadow(r, 8., 12., Color::BLACK.alpha(0.18));
            ui.p.round(r, 8., ui.t.raised);
            ui.p.round_stroke(r, 8., ui.t.line, 1.);
            let b = r.inset(10., 10.);
            let (line, rest) = b.top(32.);
            let (x, line) = line.end(32., ar);
            let (n, line) = line.end(32., ar);
            let (p, line) = line.end(36., ar);
            let field = line;
            if f.fresh {
                let id = ui.id("find-text");
                ui.focus(id);
                f.fresh = false;
            }
            let inside = ui.box_focused("find-text") || ui.box_focused("find-with");
            if ui.box_focused("find-text") {
                if ui.pressed(key::ENTER, Mods::default()) {
                    go = 1;
                } else if ui.pressed(
                    key::ENTER,
                    Mods {
                        shift: true,
                        ..Default::default()
                    },
                ) {
                    go = -1;
                }
            }
            if inside && ui.pressed(key::ESC, Mods::default()) {
                open = false;
            }
            let typed = ui.text_box(
                "find-text",
                field,
                l("Find", "بحث"),
                l("Find in cells", "بحث في الخلايا"),
                &mut f.text,
            );
            f.opts.text = f.text.text.clone();
            let i = self.i();
            let key = (
                self.doc.revision(),
                if f.all { usize::MAX } else { i },
                f.all,
                f.opts.clone(),
            );
            if f.for_.as_ref() != Some(&key) {
                let sheets: Vec<usize> = if f.all {
                    (0..self.book().sheets.len())
                        .filter(|k| !self.book().sheets[*k].hidden)
                        .collect()
                } else {
                    vec![i]
                };
                // A selection of several cells is searched alone.
                f.hits = f.opts.find(self.book(), sheets, None);
                f.for_ = Some(key);
                f.at = None;
                if typed {
                    let at = self.at();
                    f.at = f
                        .hits
                        .iter()
                        .position(|x| x.0 > i || (x.0 == i && x.1 >= at))
                        .or((!f.hits.is_empty()).then_some(0));
                    if let Some(k) = f.at {
                        self.show_hit(f.hits[k]);
                    }
                }
            }
            let some = !f.hits.is_empty();
            if ui
                .icon_button(
                    "find-prev",
                    p.end(32., ar).0,
                    "chevU",
                    l("Previous match", "النتيجة السابقة"),
                    false,
                    some,
                )
                .clicked
            {
                go = -1;
            }
            if ui
                .icon_button(
                    "find-next",
                    n,
                    "chevD",
                    l("Next match", "النتيجة التالية"),
                    false,
                    some,
                )
                .clicked
            {
                go = 1;
            }
            if ui
                .icon_button("find-close", x, "close", l("Close", "إغلاق"), false, true)
                .clicked
            {
                open = false;
            }
            if go != 0 && some {
                let n = f.hits.len() as i64;
                let here = (i, self.at());
                let k = match f.at {
                    Some(k) => (k as i64 + go).rem_euclid(n),
                    None if go > 0 => f.hits.iter().position(|x| *x >= here).unwrap_or(0) as i64,
                    None => f
                        .hits
                        .iter()
                        .rposition(|x| *x < here)
                        .map_or(n - 1, |k| k as i64),
                };
                f.at = Some(k as usize);
                self.show_hit(f.hits[k as usize]);
            }
            let mut rest = rest.top(8.).1;
            if f.replace {
                let (line, next) = rest.top(32.);
                rest = next.top(8.).1;
                let (all, one) = (l("Replace all", "استبدال الكل"), l("Replace", "استبدال"));
                let (a, line) = line.end(ui.button_width(all, ""), ar);
                let (b, line) = line.end(6., ar).1.end(ui.button_width(one, ""), ar);
                ui.text_box(
                    "find-with",
                    line.end(6., ar).1,
                    l("Replace with", "استبدال بـ"),
                    l("Replace with", "استبدال بـ"),
                    &mut f.with,
                );
                if ui.button(b, one, "", false, some) {
                    let k = f.at.unwrap_or(0).min(f.hits.len() - 1);
                    let hit = f.hits[k];
                    let with = f.with.text.clone();
                    self.doc.edit(|b| f.opts.replace(b, &[hit], &with));
                    f.hits = f.opts.find(
                        self.book(),
                        if f.all {
                            (0..self.book().sheets.len()).collect()
                        } else {
                            vec![i]
                        },
                        None,
                    );
                    f.for_ = Some((
                        self.doc.revision(),
                        if f.all { usize::MAX } else { i },
                        f.all,
                        f.opts.clone(),
                    ));
                    // The next match after the one just replaced.
                    f.at = f
                        .hits
                        .iter()
                        .position(|x| *x > hit)
                        .or((!f.hits.is_empty()).then_some(0));
                    if let Some(k) = f.at {
                        self.show_hit(f.hits[k]);
                    }
                }
                if ui.button(a, all, "", false, some) {
                    let with = f.with.text.clone();
                    let n = self.doc.edit(|b| f.opts.replace(b, &f.hits, &with));
                    cx.toast(if ar {
                        format!("الخلايا المستبدلة: {}", digits(n, true))
                    } else {
                        format!("Cells replaced: {n}")
                    });
                }
            }
            let (line, rest) = rest.top(26.);
            let half = line.w / 3.;
            ui.checkbox(
                line.start(half, ar).0,
                l("Match case", "مطابقة الحالة"),
                &mut f.opts.case,
            );
            ui.checkbox(
                line.start(half, ar).1.start(half, ar).0,
                l("Whole cell", "الخلية كاملة"),
                &mut f.opts.whole,
            );
            ui.checkbox(line.end(half, ar).0, l("Pattern", "نمط"), &mut f.opts.regex);
            let (line, _) = rest.top(26.);
            ui.checkbox(
                line.start(half, ar).0,
                l("Formulas", "الصيغ"),
                &mut f.opts.formulas,
            );
            ui.checkbox(
                line.start(half, ar).1.start(half, ar).0,
                l("All sheets", "كل الأوراق"),
                &mut f.all,
            );
            let t = if f.text.text.is_empty() {
                String::new()
            } else if let Some(k) = f.at {
                if ar {
                    format!("{} من {}", digits(k + 1, true), digits(f.hits.len(), true))
                } else {
                    format!("{} of {}", k + 1, f.hits.len())
                }
            } else if f.hits.is_empty() {
                l("No matches", "لا نتائج").into()
            } else if ar {
                format!("النتائج: {}", digits(f.hits.len(), true))
            } else {
                format!("Matches: {}", f.hits.len())
            };
            ui.label(line.end(half, ar).0, &t, 12.5, 400, ui.t.ink2, Align::End);
        });
        if open {
            self.find.get_or_insert(f);
        } else {
            self.refocus = true;
            ui.again();
        }
    }
    fn show_hit(&mut self, (i, at): (usize, Cell)) {
        if self.i() != i {
            self.go_sheet(i);
            self.refocus = false;
        }
        self.select(at);
        self.reveal(at);
    }
}
