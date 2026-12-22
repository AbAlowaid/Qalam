use super::book::Book;
use super::doc::Doc;
use super::edit::*;
use super::style::*;
use super::value::*;
use super::{csv, input, pivot};

fn doc() -> Doc {
    Doc::new(Book::default())
}
pub fn at(a: &str) -> Cell {
    parse_cell(a).unwrap()
}
impl Doc {
    pub fn t(&mut self, a: &str, t: &str) {
        let (x, i) = (at(a), self.book.active);
        self.edit(|b| b.put(i, x.r, x.c, t)).unwrap();
    }
    pub fn v(&self, a: &str) -> Value {
        self.book.sheet().value(at(a).r, at(a).c)
    }
    pub fn s(&self, a: &str) -> String {
        self.v(a).text().to_string()
    }
    pub fn f(&self, a: &str) -> String {
        self.book
            .sheet()
            .formula(at(a).r, at(a).c)
            .map_or(String::new(), |f| f.text.to_string())
    }
}
fn g(s: &str) -> Range {
    parse_range(s).unwrap()
}
fn sample() -> Doc {
    let mut d = doc();
    for (i, (n, w)) in [
        (10, "apple"),
        (20, "banana"),
        (30, "cherry"),
        (40, "apple"),
        (50, "date"),
    ]
    .into_iter()
    .enumerate()
    {
        d.t(&format!("A{}", i + 1), &n.to_string());
        d.t(&format!("B{}", i + 1), w);
    }
    d
}

/// Results of the web engine for the same formulas and cells. Twelve that it gets wrong (NETWORKDAYS and WORKDAY on
/// cells, IPMT and its family, WEEKDAY type 16) hold the values Excel documents instead.
#[test]
fn matches_the_web_engine() {
    let mut d = doc();
    let rows = [
        "10|apple|2024-01-15|TRUE|x",
        "20|banana|2024-02-20|FALSE|7",
        "30|cherry|2023-12-31|TRUE|",
        "40|apple|2024-07-04||-3.5",
        "50|date|2025-03-01|TRUE|نص",
        "-5|Banana|2024-02-29|FALSE|0",
        "12.5|fig|2026-12-22|TRUE|1e3",
    ];
    d.edit(|b| {
        for (r, l) in rows.iter().enumerate() {
            for (c, t) in l.split('|').enumerate() {
                b.put(0, r as u32, c as u32, t).unwrap();
            }
        }
    });
    let show = |v: Value| match v {
        Value::Empty => String::new(),
        Value::Num(n) => format!(
            "n{}",
            warraq_chart::numfmt::num_to_str(format!("{n:.10e}").parse().unwrap())
        ),
        Value::Bool(b) => format!("b{b}"),
        Value::Text(t) => format!("t{t}"),
        Value::Err(e) => e.code().into(),
    };
    let mut wrong = vec![];
    let mut n = 0;
    for l in include_str!("corpus.txt").lines() {
        let (f, want) = l.split_once('\t').unwrap();
        n += 1;
        let ok = d.edit(|b| b.put(0, 20, 8, f)).is_ok();
        let s = d.book.sheet();
        let (rows, cols) = s
            .spills
            .anchors
            .get(&cell(20, 8))
            .filter(|x| !x.2)
            .map_or((1, 1), |x| (x.0, x.1));
        let got = if ok {
            (0..rows)
                .map(|r| {
                    (0..cols)
                        .map(|c| show(s.value(20 + r, 8 + c)))
                        .collect::<Vec<_>>()
                        .join("¦")
                })
                .collect::<Vec<_>>()
                .join("‖")
        } else {
            "SYNTAX".into()
        };
        let same = got == want || {
            let num = |s: &str| s.strip_prefix('n').and_then(|s| s.parse::<f64>().ok());
            let (a, b): (Vec<&str>, Vec<&str>) = (
                got.split(['¦', '‖']).collect(),
                want.split(['¦', '‖']).collect(),
            );
            a.len() == b.len()
                && a.iter().zip(&b).all(|(a, b)| {
                    a == b
                        || num(a).zip(num(b)).is_some_and(|(a, b)| {
                            (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-6)
                        })
                })
        };
        if !same {
            wrong.push(format!("{f}\n   got {got}\n   web {want}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {n} differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn recalculates_and_spills() {
    let mut d = sample();
    d.t("D1", "=SUM(A1:A5)");
    d.t("A1", "100");
    assert_eq!(d.v("D1"), Value::Num(240.));
    d.t("F1", "=SORT(A1:A5)");
    assert_eq!((d.s("F1"), d.s("F5")), ("20".into(), "100".into()));
    d.t("G1", "=SUM(F1#)");
    assert_eq!(d.s("G1"), "240");
    d.t("F3", "x");
    assert_eq!(
        (d.s("F1"), d.s("F2"), d.s("F3")),
        ("#SPILL!".into(), String::new(), "x".into())
    );
    d.t("F3", "");
    assert_eq!(d.s("F3"), "40");
    d.t("A2", "1");
    assert_eq!(
        (d.s("F1"), d.s("F2"), d.s("G1")),
        ("1".into(), "30".into(), "221".into())
    );
    d.t("F1", "=FILTER(A1:A5,A1:A5>45)");
    assert_eq!(
        (d.s("F1"), d.s("F2"), d.s("F3")),
        ("100".into(), "50".into(), String::new())
    );
    d.t("J1", "=J2+1");
    d.t("J2", "=J1+1");
    d.t("K1", "=IFERROR(J1,\"loop\")");
    assert_eq!((d.s("J1"), d.s("K1")), ("#CIRC!".into(), "loop".into()));
    d.t("J2", "5");
    assert_eq!((d.s("J1"), d.s("K1")), ("6".into(), "6".into()));
    d.t("L1", "=INDIRECT(\"D\"&1)");
    d.t("A3", "0");
    assert_eq!(d.s("L1"), d.s("D1"));
}
#[test]
fn shared_ranges_and_undo() {
    let mut d = doc();
    d.edit(|b| {
        for i in 0..200u32 {
            b.put(0, i, 0, &(i + 1).to_string()).unwrap();
            b.put(0, i, 1, &format!("Item{}", (i + 1) % 40)).unwrap();
        }
        for i in 0..50u32 {
            b.put(0, i, 3, &format!("=SUM($A:$A)+{}", i + 1)).unwrap();
        }
    });
    assert_eq!(d.s("D1"), "20101");
    d.t("A7", "1000");
    assert_eq!((d.s("D1"), d.s("D50")), ("21094".into(), "21143".into()));
    d.t("D1", "text");
    d.t("A8", "0");
    assert_eq!(d.s("D2"), "21087");
    d.edit(|b| b.sort(0, g("A1:B200"), &[(1, false)], false));
    assert_eq!((d.s("D50"), d.s("B1")), ("21135".into(), "Item0".into()));
    d.undo();
    assert_eq!((d.s("D50"), d.s("A7")), ("21135".into(), "1000".into()));
    d.t("A9", "10");
    assert_eq!(d.s("D50"), "21136");
    d.t("F1", "=SUM(F:F)");
    d.t("G1", "=SUM(A:A)");
    assert_eq!((d.s("F1"), d.s("G1")), ("#CIRC!".into(), "21086".into()));
}
#[test]
fn lines_move_references() {
    let mut d = sample();
    d.t("M1", "=SUM(A1:A5)");
    d.t("M2", "=A3*2");
    d.edit(|b| {
        b.merge(0, g("C4:D5"), Join::All);
        b.set_name("Fruit", "Sheet1!$A$1:$A$5", None);
        b.shift_lines(0, true, 1, 2);
    });
    assert_eq!(
        (d.f("M1"), d.f("M4"), d.s("M1")),
        ("SUM(A1:A7)".into(), "A5*2".into(), "150".into())
    );
    assert_eq!(d.book.sheet().merges[0], g("C6:D7"));
    assert_eq!(&*d.book.name("fruit", 1).unwrap().text, "Sheet1!$A$1:$A$7");
    d.undo();
    assert_eq!((d.f("M1"), d.s("M2")), ("SUM(A1:A5)".into(), "60".into()));
    d.edit(|b| b.shift_lines(0, true, 2, -1));
    assert_eq!(
        (d.f("M1"), d.s("M1"), d.f("M2")),
        ("SUM(A1:A4)".into(), "120".into(), "#REF!*2".into())
    );
    d.t("C1", "=Fruit");
    assert_eq!(d.s("C1"), "#NAME?");
}
#[test]
fn copies_fills_and_moves() {
    let mut d = sample();
    d.t("N1", "=A1*2");
    let c = d.book.copy(0, g("N1"));
    d.edit(|b| b.paste(0, g("N5"), &c, PasteHow::default()));
    assert_eq!((d.f("N5"), d.s("N5")), ("A5*2".into(), "100".into()));
    // A cut cell keeps its own references, and formulas that read it follow.
    d.t("O1", "=N1+1");
    let c = d.book.copy(0, g("N1"));
    d.edit(|b| {
        b.paste(
            0,
            g("P9"),
            &c,
            PasteHow {
                cut: true,
                ..Default::default()
            },
        )
    });
    assert_eq!(
        (d.f("P9"), d.f("O1"), d.s("O1"), d.s("N1")),
        ("A1*2".into(), "P9+1".into(), "21".into(), String::new())
    );
    let c = d.book.copy(0, g("A1:B2"));
    d.edit(|b| {
        b.paste(
            0,
            g("S1"),
            &c,
            PasteHow {
                transpose: true,
                what: Paste::Values,
                ..Default::default()
            },
        )
    });
    assert_eq!((d.s("T1"), d.s("S2")), ("20".into(), "apple".into()));
    d.t("P1", "1");
    d.t("P2", "2");
    d.t("Q1", "يناير");
    d.t("R1", "Item 09");
    d.edit(|b| {
        b.fill(0, g("P1:P2"), g("P1:P5"), false);
        b.fill(0, g("Q1"), g("Q1:Q3"), false);
        b.fill(0, g("R1"), g("R1:R2"), false);
        b.fill(0, g("O1"), g("O1:O2"), false);
    });
    assert_eq!(
        (d.s("P5"), d.s("Q3"), d.s("R2"), d.f("O2")),
        ("5".into(), "مارس".into(), "Item 10".into(), "P10+1".into())
    );
}
#[test]
fn styles_and_borders() {
    let mut d = sample();
    d.edit(|b| {
        b.restyle(0, &[range(0, 0, MAX_ROWS - 1, 0)], |s| s.bold = true);
        b.restyle(0, &[g("A2")], |s| s.italic = true);
        b.restyle(0, &[range(1, 0, 1, MAX_COLS - 1)], |s| s.strike = true);
        b.border(0, g("C3:D4"), Edges::Outer, Some(Border::default()));
    });
    let s = |r, c| d.book.style_at(d.book.sheet(), r, c);
    assert!(
        s(900_000, 0).bold
            && s(1, 0).bold
            && s(1, 0).italic
            && s(1, 0).strike
            && !s(0, 0).strike
            && s(1, 500).strike
    );
    assert!(
        s(2, 2).borders[TOP].is_some()
            && s(1, 2).borders[BOTTOM].is_some()
            && s(2, 2).borders[RIGHT].is_none()
            && s(3, 4).borders[LEFT].is_some()
    );
    d.edit(|b| b.restyle(0, &[g("A5")], |s| *s = Style::default()));
    assert!(!d.book.style_at(d.book.sheet(), 4, 0).bold);
    d.undo();
    assert!(d.book.style_at(d.book.sheet(), 4, 0).bold);
}
#[test]
fn sheets_follow_renames_and_deletion() {
    let mut d = sample();
    d.edit(|b| b.add_sheet(1, "بيانات عام", true));
    d.t("A1", "=Sheet1!A1+1");
    assert_eq!(d.s("A1"), "11");
    d.edit(|b| b.rename_sheet(0, "My data"));
    assert_eq!(
        (d.f("A1"), d.s("A1")),
        ("'My data'!A1+1".into(), "11".into())
    );
    d.edit(|b| b.duplicate_sheet(0));
    assert_eq!(
        (&*d.book.sheet().name, d.s("A5")),
        ("My data (2)", "50".into())
    );
    d.edit(|b| b.delete_sheet(0));
    d.book.active = 1;
    assert_eq!(d.s("A1"), "#REF!");
    d.undo();
    d.book.active = 2;
    assert_eq!(d.s("A1"), "11");
    assert!(
        d.book.check_name(None, "a/b").is_err()
            && d.book.check_name(None, "my DATA").is_err()
            && d.book.check_name(Some(0), "my DATA").is_ok()
    );
}
#[test]
fn finds_and_replaces() {
    let mut d = doc();
    for (a, t) in [
        ("A1", "Price USD 5"),
        ("A2", "usd only"),
        ("A3", "=A1&\"!\""),
        ("A4", "order-123"),
    ] {
        d.t(a, t);
    }
    let q = Query {
        text: "usd".into(),
        ..Default::default()
    };
    let hits = q.find(&d.book, 0..1, None);
    assert_eq!(hits.len(), 3);
    assert_eq!(d.edit(|b| q.replace(b, &hits, "$&$1")), 2);
    assert_eq!(d.s("A1"), "Price $&$1 5");
    d.undo();
    assert_eq!(d.s("A1"), "Price USD 5");
    let q = Query {
        text: "^order-(\\d+)$".into(),
        regex: true,
        ..Default::default()
    };
    let hits = q.find(&d.book, 0..1, None);
    d.edit(|b| q.replace(b, &hits, "No. $1"));
    assert_eq!(d.s("A4"), "No. 123");
    assert!(Query {
        text: "(".into(),
        regex: true,
        ..Default::default()
    }
    .find(&d.book, 0..1, None)
    .is_empty());
    d.t("C1", "=SEQUENCE(3)");
    let q = Query {
        text: "2".into(),
        whole: true,
        ..Default::default()
    };
    let hits = q.find(&d.book, 0..1, None);
    assert_eq!((hits.len(), d.edit(|b| q.replace(b, &hits, "9"))), (1, 0));
}
#[test]
fn filters_dedupes_and_pivots() {
    let mut d = doc();
    for (r, l) in [
        "Fruit|City|Qty",
        "apple|Riyadh|5",
        "fig|Jeddah|7",
        "apple|Jeddah|1",
        "apple|Riyadh|5",
        "|Riyadh|2",
    ]
    .iter()
    .enumerate()
    {
        for (c, t) in l.split('|').enumerate() {
            d.t(&cell_name(r as u32, c as u32), t);
        }
    }
    d.t("E1", "=SUBTOTAL(9,C2:C6)");
    d.edit(|b| {
        let cols = [(0, super::sheet::FilterBy::Hide(["fig".into()].into()))].into();
        b.active_mut().filter = Some(
            super::sheet::Filter {
                range: g("A1:C6"),
                cols,
            }
            .into(),
        );
        b.filter(0);
    });
    assert!(d.book.sheet().heights.hidden(2) && !d.book.sheet().heights.hidden(1));
    assert_eq!(
        (
            d.s("E1"),
            d.book.choices(0, 0).len(),
            d.book.choices(0, 1).len()
        ),
        ("13".into(), 3, 2)
    );
    d.undo();
    assert_eq!(d.s("E1"), "20");
    let p = pivot::Pivot {
        sheet: d.book.sheet().id,
        src: g("A1:C6"),
        row: 0,
        col: Some(1),
        value: 2,
        total: pivot::Total::Sum,
        totals: true,
    };
    d.edit(|b| {
        let i = b.add_sheet(1, "Pivot", false);
        pivot::write(b, i, &p, false).unwrap();
    });
    assert_eq!(
        (d.s("A3"), d.s("C3"), d.s("D3"), d.s("A5"), d.s("D6")),
        (
            "apple".into(),
            "10".into(),
            "11".into(),
            "(blank)".into(),
            "20".into()
        )
    );
    d.book.active = 0;
    assert_eq!(d.edit(|b| b.dedupe(0, g("A1:C6"), &[0, 1, 2], true)), 1);
    assert_eq!((d.s("C5"), d.s("C6")), ("2".into(), String::new()));
}
#[test]
fn reads_typed_text() {
    let r = |t: &str| {
        let p = input::read(t, "General", true).unwrap();
        (p.value, p.format)
    };
    assert_eq!(r("١٢٫٥"), (Value::Num(12.5), None));
    assert_eq!(r("12%"), (Value::Num(0.12), Some("0%")));
    assert_eq!(r("$1,200"), (Value::Num(1200.), Some("\"$\"#,##0.00")));
    assert_eq!(r("5/3/2024"), (Value::Num(45356.), Some("dd/mm/yyyy")));
    assert_eq!(r("14:30"), (Value::Num(14.5 / 24.), Some("hh:mm")));
    assert_eq!(r("'007").0, "007".into());
    assert!(
        input::read("=SUM(1", "General", true).is_err()
            && input::read("=1+", "General", true).is_err()
    );
    let mut d = doc();
    for t in ["'007", "2024-03-05", "12.5%", "'=x", "TRUE", "نص", "0.1"] {
        d.t("A1", t);
        assert_eq!(input::edit_text(&d.book, 0, 0, 0), t);
        d.edit(|b| b.clear(0, &[g("A1")], Clear::All));
    }
}
#[test]
fn reads_and_writes_csv() {
    let mut d = doc();
    let t = "a;b;c\r\n1;\"x;y\";3\r\n";
    assert_eq!(csv::delimiter(t), ';');
    d.edit(|b| csv::load(b, 0, cell(0, 0), t, ';'));
    assert_eq!((d.s("B2"), d.v("C2")), ("x;y".into(), Value::Num(3.)));
    assert_eq!(csv::write(&d.book, 0, ',', false), "a,b,c\r\n1,x;y,3");
    let b = [
        0xC7, 0xE1, 0xDA, 0xD1, 0xC8, 0xED, 0xC9, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7,
    ];
    assert!(csv::decode(&b).starts_with("العربية"));
}
