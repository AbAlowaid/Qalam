//! Built-in layouts, and moving a slide's content between layouts.
use crate::model::*;
use std::sync::Arc;
use warraq_ui::text::Align;
use warraq_ui::theme::{rect, Rect};

pub const NAMES: [(&str, &str, &str); 9] = [
    ("title", "Title", "عنوان"),
    ("titleContent", "Title and content", "عنوان ومحتوى"),
    ("section", "Section header", "عنوان قسم"),
    ("twoContent", "Two columns", "عمودان"),
    ("compare", "Comparison", "مقارنة"),
    ("picture", "Picture and text", "صورة ونص"),
    ("titleOnly", "Title only", "عنوان فقط"),
    ("quote", "Quote", "اقتباس"),
    ("blank", "Blank", "فارغة"),
];
/// Name shown in the interface.
pub fn label(l: &Layout, ar: bool) -> String {
    let known = |k: &str| {
        NAMES
            .iter()
            .find(|n| n.0 == k || n.1 == k)
            .map(|n| if ar { n.2 } else { n.1 }.to_owned())
    };
    known(l.key)
        .or_else(|| known(&l.name))
        .unwrap_or_else(|| l.name.clone())
}
pub fn hint(r: PhRole, ar: bool) -> &'static str {
    let (en, a) = match r {
        PhRole::Title => ("Click to add a title", "انقر لإضافة عنوان"),
        PhRole::Subtitle => ("Click to add a subtitle", "انقر لإضافة عنوان فرعي"),
        PhRole::Picture => ("Click to add a picture", "انقر لإضافة صورة"),
        _ => ("Click to add text", "انقر لإضافة نص"),
    };
    if ar {
        a
    } else {
        en
    }
}
struct Frame {
    role: PhRole,
    idx: u32,
    r: Rect,
    size: f32,
    anchor: Anchor,
    bold: bool,
    italic: bool,
    head: bool,
    muted: bool,
    accent: bool,
    bullet: bool,
    align: Align,
}
fn frames(key: &str, w: f32, h: f32, rtl: bool) -> Vec<Frame> {
    let m = (w * 0.0667).round();
    let (gap, full, top) = (32., w - 2. * m, 36.);
    let th = (h * 0.19).round();
    let by = top + th + 14.;
    let bh = h - by - 48.;
    let f = |role, idx, r, size| Frame {
        role,
        idx,
        r,
        size,
        anchor: Anchor::Top,
        bold: false,
        italic: false,
        head: false,
        muted: false,
        accent: false,
        bullet: false,
        align: Align::Start,
    };
    let title = |r, size, anchor| Frame {
        bold: true,
        head: true,
        anchor,
        ..f(PhRole::Title, 0, r, size)
    };
    let main = || title(rect(m, top, full, th), 38., Anchor::Middle);
    let body = |idx, r, size| Frame {
        bullet: true,
        ..f(PhRole::Body, idx, r, size)
    };
    let half = (full - gap) / 2.;
    let col = |i: usize| {
        if (i == 0) != rtl {
            m
        } else {
            m + half + gap
        }
    };
    let y = |k: f32| (h * k).round();
    let sub = |r, size| Frame {
        muted: true,
        ..f(PhRole::Subtitle, 1, r, size)
    };
    match key {
        "title" => vec![
            title(rect(m, y(0.27), full, y(0.24)), 50., Anchor::Bottom),
            sub(rect(m, y(0.54), full, y(0.16)), 26.),
        ],
        "section" => vec![
            title(rect(m, y(0.34), full, y(0.2)), 46., Anchor::Bottom),
            sub(rect(m, y(0.57), full, y(0.14)), 24.),
        ],
        "titleContent" => vec![main(), body(1, rect(m, by, full, bh), 26.)],
        "titleOnly" => vec![main()],
        "twoContent" => vec![
            main(),
            body(1, rect(col(0), by, half, bh), 24.),
            body(2, rect(col(1), by, half, bh), 24.),
        ],
        "compare" => {
            let hh = 44.;
            let cap = |idx, x| Frame {
                bold: true,
                accent: true,
                anchor: Anchor::Middle,
                ..f(PhRole::Body, idx, rect(x, by, half, hh), 24.)
            };
            let text = |idx, x| body(idx, rect(x, by + hh + 6., half, bh - hh - 6.), 22.);
            vec![
                main(),
                cap(1, col(0)),
                text(2, col(0)),
                cap(3, col(1)),
                text(4, col(1)),
            ]
        }
        "picture" => {
            let pw = (full * 0.46).round();
            let tw = full - pw - gap;
            let (px, tx) = if rtl {
                (m + tw + gap, m)
            } else {
                (m, m + pw + gap)
            };
            vec![
                title(rect(tx, 48., tw, 110.), 34., Anchor::Middle),
                body(1, rect(tx, 176., tw, h - 176. - 48.), 22.),
                f(PhRole::Picture, 13, rect(px, 48., pw, h - 96.), 18.),
            ]
        }
        // Arabic has no italics, and an artificial slant looks wrong.
        "quote" => vec![
            Frame {
                italic: !rtl,
                head: true,
                anchor: Anchor::Middle,
                align: Align::Center,
                ..f(
                    PhRole::Body,
                    1,
                    rect(m + 40., y(0.24), full - 80., y(0.34)),
                    36.,
                )
            },
            Frame {
                align: Align::Center,
                ..sub(rect(m + 40., y(0.62), full - 80., 44.), 20.)
            },
        ],
        _ => vec![],
    }
}
fn placeholder(f: Frame, id: u32) -> Obj {
    let mut s = style(f.size);
    if f.bold {
        s.weight = 700
    }
    s.italic = f.italic;
    if f.head {
        s.family = HEAD_FONT.into()
    }
    if f.muted {
        s.color = Some(slot(MUTED))
    }
    if f.accent {
        s.color = Some(slot(ACCENT))
    }
    let level = |l: u8| {
        (
            s.clone(),
            ParaFmt {
                align: f.align,
                level: l,
                bullet: if f.bullet {
                    Bullet::Char('•')
                } else {
                    Bullet::None
                },
                before: if f.bullet { 6. } else { 0. },
                ..Default::default()
            },
        )
    };
    let levels: Arc<Levels> = Arc::new((0..9).map(level).collect());
    let mut b = Body::new("", levels[0].0.clone(), levels[0].1);
    b.levels = Some(levels);
    b.anchor = f.anchor;
    b.fit = if f.role == PhRole::Picture {
        Fit::None
    } else {
        Fit::Shrink
    };
    let (name, kind) = match f.role {
        PhRole::Title => ("Title", Some("title")),
        PhRole::Subtitle => ("Subtitle", Some("subTitle")),
        PhRole::Picture => ("Picture placeholder", Some("pic")),
        _ => ("Content", None),
    };
    let mut o = Obj::new(
        name,
        f.r,
        Kind::Shape(Shape {
            geom: "rect".into(),
            adj: None,
            path: None,
            fill: Fill::None,
            line: None,
            text_box: true,
            body: b,
        }),
    );
    o.id = id;
    o.ph = Some(Ph {
        role: f.role,
        idx: f.idx,
        kind: kind.map(Into::into),
    });
    o
}
pub fn built_in(w: f32, h: f32, rtl: bool) -> Vec<Arc<Layout>> {
    NAMES
        .iter()
        .map(|n| {
            Arc::new(Layout {
                key: n.0,
                name: n.1.into(),
                master: 0,
                bg: None,
                show_master: true,
                objs: frames(n.0, w, h, rtl)
                    .into_iter()
                    .enumerate()
                    .map(|(i, f)| Arc::new(placeholder(f, i as u32 + 2)))
                    .collect(),
                src: None,
                orig: None,
            })
        })
        .collect()
}
/// Is this layout placeholder copied to new slides?
pub fn is_content(o: &Obj) -> bool {
    o.ph.as_ref()
        .is_some_and(|p| !matches!(p.role, PhRole::Number | PhRole::Footer | PhRole::Date))
}
/// An empty slide placeholder for a layout placeholder.
fn fresh(l: &Obj) -> Obj {
    let mut o = l.clone();
    o.raw = None;
    if let Some(b) = o.body_mut() {
        let (s, f) = match b.levels.as_ref().and_then(|l| l.first()) {
            Some(l) => l.clone(),
            None => (b.flow.paras[0].runs[0].1.clone(), b.flow.paras[0].fmt),
        };
        b.flow = Body::new("", s, f).flow
    }
    o
}
pub fn new_slide(deck: &Deck, layout: usize) -> Slide {
    let mut s = Slide {
        id: deck.new_slide_id(),
        layout: 0,
        bg: None,
        notes: String::new(),
        trans: Trans::None,
        hide: false,
        objs: vec![],
        plain: false,
        src: None,
        orig: None,
    };
    apply(&mut s, deck, layout);
    s
}
/// Placeholders move to the frames of the new layout, matched by role. Text without a place becomes
/// a plain text box and empty extras go away.
pub fn apply(slide: &mut Slide, deck: &Deck, layout: usize) {
    let layout = layout.min(deck.layouts.len() - 1);
    let l = &deck.layouts[layout];
    let want: Vec<&Arc<Obj>> = l.objs.iter().filter(|o| is_content(o)).collect();
    let mut have: Vec<Option<Arc<Obj>>> = vec![];
    let mut rest = vec![];
    for o in slide.objs.drain(..) {
        if is_content(&o) {
            have.push(Some(o))
        } else {
            rest.push(o)
        }
    }
    let family = |r: PhRole| match r {
        PhRole::Subtitle | PhRole::Other => PhRole::Body,
        r => r,
    };
    let mut take: Vec<Option<Arc<Obj>>> = vec![None; want.len()];
    type Test<'a> = dyn Fn(&Ph, &Ph) -> bool + 'a;
    let tests: [&Test; 3] = [
        &|a, b| a.role == b.role && a.idx == b.idx,
        &|a, b| a.role == b.role,
        &|a, b| family(a.role) == family(b.role),
    ];
    for t in tests {
        for (i, w) in want.iter().enumerate() {
            if take[i].is_some() {
                continue;
            }
            let hit = have.iter_mut().find(|h| {
                h.as_ref().is_some_and(|h| match (&h.ph, &w.ph) {
                    (Some(a), Some(b)) => t(a, b),
                    _ => false,
                })
            });
            if let Some(h) = hit {
                take[i] = h.take()
            }
        }
    }
    let mut next = slide.next_id().max(
        have.iter()
            .chain(&take)
            .flatten()
            .chain(&rest)
            .map(|o| o.id + 1)
            .max()
            .unwrap_or(2),
    );
    let mut out = vec![];
    for (w, t) in want.iter().zip(take) {
        let mut o = fresh(w);
        match t {
            Some(old) => {
                let mut n = (*old).clone();
                n.set_frame(o.r);
                n.rot = 0.;
                if n.ph != o.ph {
                    // The markup names another placeholder, so it is written again.
                    n.raw = None
                }
                n.ph = o.ph.clone();
                if let (Some(b), Some(f)) = (n.body_mut(), o.body()) {
                    if let Some(l) = &f.levels {
                        b.rebase(l)
                    }
                    (b.anchor, b.inset, b.fit) = (f.anchor, f.inset, f.fit);
                }
                out.push(Arc::new(n))
            }
            None => {
                o.id = next;
                next += 1;
                out.push(Arc::new(o))
            }
        }
    }
    out.extend(rest);
    for o in have.into_iter().flatten().filter(|o| !o.is_empty_ph()) {
        let mut o = (*o).clone();
        o.ph = None;
        o.raw = None;
        if let Some(b) = o.body_mut() {
            b.levels = None
        }
        out.push(Arc::new(o))
    }
    slide.objs = out;
    slide.layout = layout;
    slide.reconnect()
}
pub fn new_deck(preset: &str, rtl: bool) -> Deck {
    let (w, h) = (960., 540.);
    let p = PRESETS
        .iter()
        .find(|p| p.id == preset)
        .unwrap_or(&PRESETS[0]);
    Deck {
        w,
        h,
        rtl,
        masters: vec![Arc::new(Master {
            pal: p.palette(),
            bg: Fill::Solid(slot(BG)),
            deco: p.deco,
            objs: vec![],
            src: None,
            theme_part: None,
            orig: None,
        })],
        layouts: built_in(w, h, rtl),
        slides: vec![],
        footer: Footer::default(),
        source: None,
        losses: Default::default(),
    }
}
fn each_obj(deck: &mut Deck, f: &mut dyn FnMut(&mut Obj)) {
    for s in &mut deck.slides {
        let s = Arc::make_mut(s);
        s.objs.iter_mut().for_each(|o| f(Arc::make_mut(o)))
    }
    for l in &mut deck.layouts {
        let l = Arc::make_mut(l);
        l.objs.iter_mut().for_each(|o| f(Arc::make_mut(o)))
    }
    for m in &mut deck.masters {
        let m = Arc::make_mut(m);
        m.objs.iter_mut().for_each(|o| f(Arc::make_mut(o)))
    }
}
/// Changes the slide size. Content scales with the slide so the design keeps its proportions.
pub fn resize(deck: &mut Deck, w: f32, h: f32) {
    let (kx, ky) = (w / deck.w, h / deck.h);
    let k = kx.min(ky);
    each_obj(deck, &mut |o| {
        let r = o.r;
        let n = rect(r.x * kx, r.y * ky, r.w * kx, r.h * ky);
        if matches!(o.kind, Kind::Picture(_)) {
            // Pictures and charts keep their proportions.
            let c = n.center();
            let (w, h) = (r.w * k, r.h * k);
            o.set_frame(rect(c.x - w / 2., c.y - h / 2., w, h))
        } else {
            o.set_frame(n)
        }
        if (k - 1.).abs() > 0.01 {
            o.scale_text(k)
        }
    });
    if (k - 1.).abs() > 0.01 {
        scale_levels(deck, k)
    }
    (deck.w, deck.h) = (w, h);
    for s in &mut deck.slides {
        Arc::make_mut(s).reconnect()
    }
}
fn scale_levels(deck: &mut Deck, k: f32) {
    // Shared tables stay shared, so inherited text is still recognised as inherited.
    let mut seen: Vec<(Arc<Levels>, Arc<Levels>)> = vec![];
    each_obj(deck, &mut |o| {
        if let Some(l) = o.body_mut().and_then(|b| b.levels.as_mut()) {
            if let Some(s) = seen.iter().find(|s| Arc::ptr_eq(&s.0, l)) {
                *l = s.1.clone();
                return;
            }
            let mut n = (**l).clone();
            for x in &mut n {
                x.0.size = (x.0.size * k * 2.).round().max(2.) / 2.
            }
            let n = Arc::new(n);
            seen.push((l.clone(), n.clone()));
            *l = n
        }
    })
}
/// Mirrors every slide and layout, so a title on the left moves to the right.
pub fn set_direction(deck: &mut Deck, rtl: bool) {
    if deck.rtl == rtl {
        return;
    }
    let w = deck.w;
    fn mirror(o: &mut Obj, w: f32) {
        o.r.x = w - o.r.right();
        o.rot = (360. - o.rot).rem_euclid(360.);
        match &mut o.kind {
            Kind::Wire(x) => {
                o.flip_h = !o.flip_h;
                for j in [&mut x.from, &mut x.to].into_iter().flatten() {
                    j.site = match j.site {
                        1 => 3,
                        3 => 1,
                        s => s,
                    }
                }
            }
            Kind::Table(t) => t.rtl = !t.rtl,
            Kind::Group(v) => v.iter_mut().for_each(|c| mirror(Arc::make_mut(c), w)),
            _ => {}
        }
    }
    each_obj(deck, &mut |o| mirror(o, w));
    deck.rtl = rtl
}
