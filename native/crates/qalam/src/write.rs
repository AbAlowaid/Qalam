//! Writes documents. Starts from the source file, so everything unknown stays as it was.
use crate::{
    draw,
    font::{num, shape, Book, Shaped},
    model::*,
    picture, raster,
    read::{
        self, form_box, inherited, name, numbers, shown_bounds, string, Field, FieldKind, Source,
    },
    scan::{self, dict, MAX_STREAM},
};
use lopdf::{
    dictionary, Dictionary, Document, Object, ObjectId, SaveOptions, Stream, StringFormat,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write,
    hash::{Hash, Hasher},
    sync::Arc,
};
use warraq_ui::{
    gfx::{scale, then, translate, Image, Matrix3x2},
    path::Seg,
    text::Align,
    theme::*,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

type Res<T> = Result<T, String>;
type Map = HashMap<ObjectId, ObjectId>;
/// Dots per inch of pages that become a picture because of redaction.
const REDACT_DPI: f32 = 200.;

#[derive(Clone, Default)]
pub struct Options {
    /// Page indexes to write. `None` writes all.
    pub pages: Option<Vec<usize>>,
    /// Turns annotations and form fields into plain page content.
    pub flatten: bool,
    /// Longest side and quality for pictures.
    pub compress: Option<(u32, f32)>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Pages turned into pictures by redaction.
    pub pictures: usize,
    /// Replaced texts whose original stays under a cover.
    pub covered: usize,
    /// Compressed pictures.
    pub smaller: usize,
}
/// Changes to a source page that its raster must show.
#[derive(Clone, Debug, Default)]
pub struct PageEdit {
    strip: Vec<ObjectId>,
    gone: Vec<Rect2>,
    forms: Vec<(ObjectId, String)>,
}
impl PageEdit {
    /// `None` when the source page can be shown as it is.
    pub fn of(state: &State, p: &Page) -> Option<(u64, Arc<PageEdit>)> {
        let (src, index) = p.src.as_ref()?;
        let mut e = PageEdit {
            strip: p.strip.clone(),
            ..Default::default()
        };
        for o in &p.objs {
            if let Some(r) = o.replaces.as_ref().filter(|r| !r.covered) {
                e.gone.extend(&r.regions)
            }
        }
        if !state.forms.is_empty() {
            for f in src.fields.iter().filter(|f| f.page == *index) {
                if let Some(v) = state.forms.get(&(src.uid, f.field)) {
                    if !e.forms.iter().any(|x| x.0 == f.field) {
                        e.forms.push((f.field, v.clone()))
                    }
                }
            }
        }
        if e.strip.is_empty() && e.gone.is_empty() && e.forms.is_empty() {
            return None;
        }
        let mut h = std::hash::DefaultHasher::new();
        (src.uid, index, &e.strip, &e.forms).hash(&mut h);
        for r in &e.gone {
            [r.0, r.1, r.2, r.3].map(f32::to_bits).hash(&mut h)
        }
        Some((h.finish() | 1 << 63, Arc::new(e)))
    }
}
/// A page in the file being written and how source objects are numbered there.
struct Placed {
    id: ObjectId,
    over: Map,
    /// `None` when numbers are the source's own.
    base: Option<Arc<Map>>,
}
impl Placed {
    fn get(&self, id: ObjectId) -> Option<ObjectId> {
        self.over.get(&id).copied().or_else(|| match &self.base {
            Some(m) => m.get(&id).copied(),
            None => Some(id),
        })
    }
}
struct Writer {
    doc: Document,
    book: Book,
    prefix: String,
    images: HashMap<usize, ObjectId>,
    /// Field names in use.
    names: HashSet<String>,
    report: Report,
    /// Old objects may still be in the document and must go.
    prune: bool,
}
fn real(v: f32) -> Object {
    let v = if v.is_finite() { v as f64 } else { 0. };
    Object::Real((v * 1e5).round() / 1e5)
}
fn reals(v: &[f32]) -> Object {
    Object::Array(v.iter().map(|v| real(*v)).collect())
}
fn text(s: &str) -> Object {
    lopdf::text_string(s)
}
fn rgb3(c: Color) -> Object {
    reals(&[c.r, c.g, c.b])
}
fn cm(m: &Matrix3x2) -> String {
    let f = |v: f32| {
        let s = format!("{v:.5}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!(
        "{} {} {} {} {} {} cm ",
        f(m.M11),
        f(m.M12),
        f(m.M21),
        f(m.M22),
        f(m.M31),
        f(m.M32)
    )
}
fn mat(m: &Matrix3x2) -> Object {
    reals(&[m.M11, m.M12, m.M21, m.M22, m.M31, m.M32])
}
/// Rectangle array from a y-down area.
fn user_rect(m: &Matrix3x2, r: Rect) -> Object {
    let r = map_rect(m, r);
    reals(&[r.x, r.y, r.right(), r.bottom()])
}
fn segs(s: &[Seg], out: &mut String) {
    let p = |a: &Point| format!("{} {}", num(a.x), num(a.y));
    for s in s {
        let _ = match s {
            Seg::Move(a) => write!(out, "{} m ", p(a)),
            Seg::Line(a) => write!(out, "{} l ", p(a)),
            Seg::Cubic(a, b, c) => write!(out, "{} {} {} c ", p(a), p(b), p(c)),
            Seg::Close => write!(out, "h "),
        };
    }
}
fn ink(c: Color, op: &str) -> String {
    format!("{} {} {} {op} ", num(c.r), num(c.g), num(c.b))
}
fn stream(d: Dictionary, b: Vec<u8>) -> Stream {
    let mut s = Stream::new(d, b);
    let _ = s.compress();
    s
}
fn date() -> String {
    let (t, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let min = |t: &windows::Win32::Foundation::SYSTEMTIME| t.wHour as i32 * 60 + t.wMinute as i32;
    let mut z = min(&t) - min(&u);
    if t.wDay != u.wDay {
        let ahead = t.wDay == u.wDay + 1 || (t.wDay == 1 && u.wDay > 1);
        z += if ahead { 1440 } else { -1440 }
    }
    format!(
        "D:{:04}{:02}{:02}{:02}{:02}{:02}{}{:02}'{:02}'",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        if z < 0 { '-' } else { '+' },
        z.abs() / 60,
        z.abs() % 60
    )
}
fn date_obj() -> Object {
    Object::String(date().into_bytes(), StringFormat::Literal)
}
/// Calls `f` for every reference inside an object.
fn refs(o: &mut Object, f: &mut dyn FnMut(ObjectId) -> Option<ObjectId>) {
    match o {
        Object::Reference(r) => match f(*r) {
            Some(n) => *r = n,
            None => *o = Object::Null,
        },
        Object::Array(a) => a.iter_mut().for_each(|o| refs(o, f)),
        Object::Dictionary(d) => d.iter_mut().for_each(|x| refs(x.1, f)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|x| refs(x.1, f)),
        _ => {}
    }
}
/// Copies attributes from the page tree onto the page itself.
fn own_attributes(doc: &Document, id: ObjectId, d: &mut Dictionary) {
    for k in [&b"MediaBox"[..], b"CropBox", b"Resources", b"Rotate"] {
        if !d.has(k) {
            if let Some(o) = inherited(doc, id, k) {
                d.set(k, o.clone())
            }
        }
    }
}
fn flipped(h: f32) -> Matrix3x2 {
    then(scale(1., -1.), translate(0., h))
}
fn meets(a: Rect, b: Rect) -> bool {
    let i = a.intersect(&b);
    i.w > 0.3 && i.h > 0.3
}
fn inside(a: Rect, b: Rect) -> bool {
    a.x >= b.x - 0.5
        && a.y >= b.y - 0.5
        && a.right() <= b.right() + 0.5
        && a.bottom() <= b.bottom() + 0.5
}
/// The part of a glyph box that holds ink, so boxes do not take the lines next to them.
fn core(r: Rect) -> Rect {
    rect(r.x + r.w * 0.1, r.y + r.h * 0.2, r.w * 0.8, r.h * 0.6)
}
fn hidden(d: &Dictionary) -> bool {
    d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) & 0x22 != 0
}

/// What a redaction can do with a page.
enum Plan {
    Remove(HashSet<(u32, u32)>),
    Picture,
}
fn plan(p: &Page, boxes: &[Rect]) -> Plan {
    let hit = |r: Rect| boxes.iter().any(|b| meets(*b, r));
    for o in &p.objs {
        let b = o.bounds();
        let whole = boxes.iter().any(|r| inside(b, *r));
        if o.kind != Kind::Redact && o.kind != Kind::Link && hit(b) && !whole {
            return Plan::Picture;
        }
    }
    let Some((src, i)) = &p.src else {
        return Plan::Remove(HashSet::new());
    };
    let t = src.text(*i);
    let mut gone = HashSet::new();
    for g in &t.scan.glyphs {
        if hit(core(g.rect)) {
            match g.op {
                Some(o) => gone.insert(o),
                None => return Plan::Picture,
            };
        }
    }
    let drawn = t.scan.paints.iter().any(|x| match x {
        scan::Paint::Rects(_) => false,
        scan::Paint::Path(r) | scan::Paint::Image(r) => hit(*r),
    });
    // Appearances of annotations we do not know may reach under the box in part.
    let part = read::annots(&src.doc, src.pages[*i].id).iter().any(|id| {
        let known = p.objs.iter().any(|o| o.origin == Some(*id)) || p.strip.contains(id);
        !known
            && src.doc.get_dictionary(*id).is_ok_and(|d| {
                let r = numbers(&src.doc, d, b"Rect");
                let sub = name(&src.doc, d, b"Subtype");
                r.len() == 4 && sub != b"Link" && sub != b"Popup" && sub != b"Widget" && {
                    let r = bounds(&[pt(r[0], r[1]), pt(r[2], r[3])]);
                    let b = map_rect(&src.pages[*i].to_base, r);
                    hit(b) && !boxes.iter().any(|x| inside(b, *x))
                }
            })
    });
    if drawn || part {
        Plan::Picture
    } else {
        Plan::Remove(gone)
    }
}
/// Pages that redaction will turn into pictures when saved.
pub fn picture_pages(s: &State) -> usize {
    s.pages
        .iter()
        .filter(|p| {
            let b: Vec<Rect> = redactions(p);
            !b.is_empty() && matches!(plan(p, &b), Plan::Picture)
        })
        .count()
}
fn redactions(p: &Page) -> Vec<Rect> {
    p.objs
        .iter()
        .filter(|o| o.kind == Kind::Redact)
        .map(|o| o.rect())
        .collect()
}
impl Writer {
    fn new(doc: Document) -> Writer {
        let mut h = std::hash::DefaultHasher::new();
        (
            uid(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        )
            .hash(&mut h);
        let prefix = format!("Wq{:06x}", h.finish() & 0xff_ffff);
        Writer {
            doc,
            book: Book::new(prefix.clone()),
            prefix,
            images: HashMap::new(),
            names: HashSet::new(),
            report: Report::default(),
            prune: false,
        }
    }
    fn empty() -> Writer {
        let mut doc = Document::with_version("1.7");
        let pages = doc.add_object(
            dictionary! {"Type" => "Pages", "Kids" => Vec::<Object>::new(), "Count" => 0},
        );
        let cat = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages});
        doc.trailer.set("Root", cat);
        Writer::new(doc)
    }
    fn asset(&mut self, a: &Arc<Asset>) -> Res<ObjectId> {
        let key = Arc::as_ptr(a) as usize;
        if let Some(id) = self.images.get(&key) {
            return Ok(*id);
        }
        let base = |w: u32, h: u32, space: &str| {
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64,
                "BitsPerComponent" => 8, "ColorSpace" => space
            }
        };
        let img = if a.jpeg {
            // The third byte group of the frame header tells grey from colour.
            let gray = a
                .bytes
                .windows(10)
                .take(1 << 20)
                .find(|w| w[0] == 0xff && matches!(w[1], 0xc0..=0xc2) && w[2] == 0)
                .is_some_and(|w| w[9] == 1);
            let mut d = base(a.w, a.h, if gray { "DeviceGray" } else { "DeviceRGB" });
            d.set("Filter", "DCTDecode");
            Stream::new(d, a.bytes.clone()).with_compression(false)
        } else {
            let i = Image::decode(&a.bytes, 16384).ok_or("image")?;
            let (w, h) = (i.size().0 as u32, i.size().1 as u32);
            let (mut rgb, mut alpha) = (vec![], vec![]);
            for c in i.pixels().as_chunks::<4>().0 {
                let k = |v: u8| (v as u32 * 255 / (c[3] as u32).max(1)).min(255) as u8;
                rgb.extend([k(c[2]), k(c[1]), k(c[0])]);
                alpha.push(c[3])
            }
            let mut d = base(w, h, "DeviceRGB");
            if alpha.iter().any(|a| *a != 255) {
                let m = stream(base(w, h, "DeviceGray"), alpha);
                d.set("SMask", self.doc.add_object(m))
            }
            stream(d, rgb)
        };
        let id = self.doc.add_object(img);
        self.images.insert(key, id);
        Ok(id)
    }
    /// Shaped text and its lines at a place in y-down space.
    fn shaped(
        &mut self,
        s: &Shaped,
        at: Point,
        c: Color,
        fonts: &mut BTreeMap<String, ObjectId>,
        out: &mut String,
    ) {
        out.push_str("q ");
        out.push_str(&cm(&translate(at.x, at.y)));
        out.push_str(&ink(c, "rg"));
        out.push_str(&ink(c, "RG"));
        self.book.show(&mut self.doc, s, fonts, out);
        for r in &s.rules {
            let _ = write!(
                out,
                "{} {} {} {} re f ",
                num(r.x),
                num(r.y),
                num(r.w),
                num(r.h)
            );
        }
        out.push_str("Q\n")
    }
    /// Operators for an object in its local space.
    fn paint(
        &mut self,
        o: &Obj,
        fonts: &mut BTreeMap<String, ObjectId>,
        xo: &mut Dictionary,
    ) -> Res<String> {
        let mut out = String::from("1 J 1 j ");
        for op in draw::ops(o) {
            match op {
                draw::Op::Path {
                    segs: s,
                    fill,
                    stroke,
                } => {
                    if let Some(c) = fill {
                        out.push_str(&ink(c, "rg"))
                    }
                    if let Some((c, w)) = stroke {
                        out.push_str(&ink(c, "RG"));
                        let _ = write!(out, "{} w ", num(w));
                    }
                    segs(&s, &mut out);
                    out.push_str(match (fill.is_some(), stroke.is_some()) {
                        (true, true) => "B\n",
                        (true, _) => "f\n",
                        (_, true) => "S\n",
                        _ => "n\n",
                    })
                }
                draw::Op::Text { layout, at, color } => {
                    self.shaped(&shape(&layout), at, color, fonts, &mut out)
                }
                draw::Op::Image(a, r) => {
                    let id = self.asset(&a)?;
                    let n = format!("Im{}", xo.len());
                    xo.set(n.as_bytes(), id);
                    let _ = writeln!(
                        out,
                        "q {} 0 0 {} {} {} cm /{n} Do Q",
                        num(r.w),
                        num(-r.h),
                        num(r.x),
                        num(r.bottom())
                    );
                }
            }
        }
        Ok(out)
    }
    fn fonts(f: BTreeMap<String, ObjectId>) -> Dictionary {
        let mut d = Dictionary::new();
        for (k, v) in f {
            d.set(k, v)
        }
        d
    }
    /// Appearance form of an object. `to_user` maps base space to PDF space.
    fn form(&mut self, o: &Obj, to_user: &Matrix3x2) -> Res<ObjectId> {
        let (mut fonts, mut xo) = (BTreeMap::new(), Dictionary::new());
        let mut body = self.paint(o, &mut fonts, &mut xo)?;
        let b = form_box(o);
        let bbox = reals(&[b.x, b.y, b.right(), b.bottom()]);
        let mut res = dictionary! {};
        let a = draw::opacity(o);
        if o.kind == Kind::Highlight || a < 0.999 {
            let mut g = dictionary! {"Type" => "ExtGState", "ca" => real(a), "CA" => real(a), "AIS" => false};
            if o.kind == Kind::Highlight {
                g.set("BM", "Multiply")
            } else if o.kind != Kind::Image {
                // Fade fill, outline and text together instead of one through the other.
                let inner = dictionary! {
                    "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox.clone(),
                    "Group" => dictionary! {"S" => "Transparency", "CS" => "DeviceRGB"},
                    "Resources" => dictionary! {
                        "Font" => Self::fonts(std::mem::take(&mut fonts)),
                        "XObject" => std::mem::take(&mut xo)
                    }
                };
                xo.set("Fm0", self.doc.add_object(stream(inner, body.into_bytes())));
                body = "/Fm0 Do".into()
            }
            body = format!("/G0 gs {body}");
            res.set("ExtGState", dictionary! {"G0" => g})
        }
        if !fonts.is_empty() {
            res.set("Font", Self::fonts(fonts))
        }
        if !xo.is_empty() {
            res.set("XObject", xo)
        }
        let d = dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox,
            "Matrix" => mat(&then(o.matrix(), *to_user)), "Resources" => res
        };
        Ok(self.doc.add_object(stream(d, body.into_bytes())))
    }
    /// Annotation dictionary for an object, on top of the one it came from.
    fn annot(
        &mut self,
        o: &Obj,
        page: ObjectId,
        to_user: &Matrix3x2,
        old: Option<Dictionary>,
    ) -> Res<Dictionary> {
        let mut d = old.unwrap_or_default();
        let at = |p: Point| apply(to_user, p);
        let local = |p: Point| at(apply(&o.matrix(), p));
        let sub = match o.kind {
            Kind::Text => "FreeText",
            Kind::Ink => "Ink",
            Kind::Rect | Kind::Whiteout => "Square",
            Kind::Ellipse => "Circle",
            Kind::Triangle => "Polygon",
            Kind::Line | Kind::Arrow => "Line",
            Kind::Highlight => "Highlight",
            Kind::Underline => "Underline",
            Kind::Strike => "StrikeOut",
            Kind::Note => "Text",
            Kind::Link => "Link",
            _ => "Stamp",
        };
        for k in [
            &b"AP"[..],
            b"AS",
            b"RC",
            b"DS",
            b"RD",
            b"BE",
            b"IC",
            b"C",
            b"CA",
            b"BS",
            b"Border",
            b"QuadPoints",
            b"InkList",
            b"L",
            b"LE",
            b"Vertices",
            b"CL",
            b"IT",
            b"Measure",
            b"Path",
        ] {
            d.remove(k);
        }
        d.set("Type", "Annot");
        d.set("Subtype", sub);
        d.set("P", page);
        d.set("F", 4);
        d.set("M", date_obj());
        d.set("Rect", user_rect(to_user, shown_bounds(o)));
        if !d.has(b"NM") {
            d.set("NM", text(&format!("{}-{}", self.prefix, o.id)))
        }
        if o.kind == Kind::Link {
            d.set("Border", vec![0.into(), 0.into(), 0.into()]);
            d.set(
                "A",
                dictionary! {"S" => "URI", "URI" => Object::String(o.url.as_bytes().to_vec(), StringFormat::Literal)},
            );
            return Ok(d);
        }
        if !o.text.is_empty() || d.has(b"Contents") || o.kind == Kind::Text {
            d.set("Contents", text(&o.text))
        }
        d.set("CA", real(o.opacity));
        d.set("C", rgb3(o.color));
        let bs = dictionary! {"W" => real(o.width), "S" => "S"};
        match o.kind {
            Kind::Text => {
                let c = o.style.color;
                d.remove(b"C");
                d.set("BS", dictionary! {"W" => 0});
                d.set(
                    "DA",
                    Object::string_literal(format!(
                        "{}/Helv {} Tf",
                        ink(c, "rg"),
                        num(o.style.size)
                    )),
                );
                let end = match o.style.align {
                    Align::Center => 1,
                    Align::Right => 2,
                    Align::Left => 0,
                    Align::End => 2 * !o.rtl() as i64,
                    _ => 2 * o.rtl() as i64,
                };
                d.set("Q", end)
            }
            Kind::Ink => {
                let list = o
                    .paths
                    .iter()
                    .map(|s| {
                        let v: Vec<f32> = s
                            .iter()
                            .flat_map(|p| {
                                let q = local(pt(p.0 * o.w, p.1 * o.h));
                                [q.x, q.y]
                            })
                            .collect();
                        reals(&v)
                    })
                    .collect::<Vec<_>>();
                d.set("InkList", list);
                d.set("BS", bs)
            }
            Kind::Rect | Kind::Ellipse | Kind::Triangle => {
                if let Some(f) = o.fill {
                    d.set("IC", rgb3(f))
                }
                if o.kind == Kind::Triangle {
                    let v = [pt(o.w / 2., 0.), pt(o.w, o.h), pt(0., o.h)].map(local);
                    d.set("Vertices", reals(&v.map(|p| [p.x, p.y]).concat()))
                }
                d.set("BS", bs)
            }
            Kind::Line | Kind::Arrow => {
                let (a, b) = o.ends().ok_or("line")?;
                let (a, b) = (local(a), local(b));
                d.set("L", reals(&[a.x, a.y, b.x, b.y]));
                if o.kind == Kind::Arrow {
                    d.set("LE", vec!["None".into(), "ClosedArrow".into()]);
                    d.set("IC", rgb3(o.color))
                }
                d.set("BS", bs)
            }
            Kind::Highlight | Kind::Underline | Kind::Strike => {
                let mut v = vec![];
                for r in &o.rects {
                    let r = Rect::from(*r);
                    for p in [
                        pt(r.x, r.y),
                        pt(r.right(), r.y),
                        pt(r.x, r.bottom()),
                        pt(r.right(), r.bottom()),
                    ] {
                        let p = local(p);
                        v.extend([p.x, p.y])
                    }
                }
                d.set("QuadPoints", reals(&v))
            }
            Kind::Note => {
                d.set("Name", "Note");
                d.set("F", 28)
            }
            Kind::Whiteout => {
                d.set("IC", rgb3(o.fill.unwrap_or(Color::WHITE)));
                d.set("C", Vec::<Object>::new());
                d.set("BS", dictionary! {"W" => 0})
            }
            _ => d.set(
                "Name",
                Object::Name(format!("Warraq{:?}", o.kind).into_bytes()),
            ),
        }
        let n = self.form(o, to_user)?;
        d.set("AP", dictionary! {"N" => n});
        let json = serde_json::to_string(o).map_err(|e| e.to_string())?;
        // Drawn strokes make long strings, which packs well as a stream.
        d.set(
            "WarraqObj",
            self.doc.add_object(stream(dictionary! {}, utf16(&json))),
        );
        Ok(d)
    }
    fn page_dict(&mut self, id: ObjectId) -> Res<&mut Dictionary> {
        self.doc.get_dictionary_mut(id).map_err(|_| "page".into())
    }
    /// Replaces the page's drawing: glyphs removed, then `extra` on top in base space.
    fn content(
        &mut self,
        page: ObjectId,
        source: Option<(&Source, usize)>,
        gone: &HashSet<(u32, u32)>,
        extra: &str,
        res: Dictionary,
        to_user: &Matrix3x2,
    ) -> Res<()> {
        let mut parts: Vec<Object> = vec![];
        if let Some((src, i)) = source {
            let mut body = src.content(i);
            if !gone.is_empty() {
                body = scan::without(&body, &src.text(i).scan, gone);
                self.prune = true
            }
            // Leave the graphics state as we found it even when the page does not.
            let (mut depth, mut low) = (0i32, 0i32);
            for o in scan::ops(&body) {
                match &o.name[..] {
                    b"q" => depth += 1,
                    b"Q" => {
                        depth -= 1;
                        low = low.min(depth)
                    }
                    _ => {}
                }
            }
            let mut b = "q ".repeat(1 + (-low) as usize).into_bytes();
            b.extend(body);
            b.push(b'\n');
            b.extend("Q ".repeat((depth - low + 1) as usize).into_bytes());
            let id = self.doc.add_object(stream(dictionary! {}, b));
            parts.push(id.into())
        }
        if !extra.is_empty() {
            let b = format!("q {}{extra}Q\n", cm(to_user));
            let id = self.doc.add_object(stream(dictionary! {}, b.into_bytes()));
            parts.push(id.into())
        }
        self.resources(page, res)?;
        self.page_dict(page)?.set("Contents", parts);
        Ok(())
    }
    /// Adds resources to a page without touching dictionaries shared with other pages.
    fn resources(&mut self, page: ObjectId, add: Dictionary) -> Res<()> {
        if add.is_empty() {
            return Ok(());
        }
        let mut res = inherited(&self.doc, page, b"Resources")
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default();
        for (k, v) in add {
            let mut all = dict(&self.doc, &res, &k).cloned().unwrap_or_default();
            if let Object::Dictionary(v) = v {
                all.extend(&v)
            }
            res.set(k, all)
        }
        self.page_dict(page)?.set("Resources", res);
        Ok(())
    }
    /// Copies pages of another file with everything they use. Returns the new numbers.
    fn import(&mut self, src: &Source, pages: &[usize]) -> Map {
        let doc = &src.doc;
        let want: HashSet<usize> = pages.iter().copied().collect();
        let mut skip = HashSet::new();
        for (i, p) in src.pages.iter().enumerate() {
            if !want.contains(&i) {
                skip.insert(p.id);
                skip.extend(read::annots(doc, p.id))
            }
        }
        let mut todo: Vec<ObjectId> = pages.iter().map(|i| src.pages[*i].id).collect();
        let is_page: HashSet<ObjectId> = todo.iter().copied().collect();
        let mut map = Map::new();
        let mut out: Vec<(ObjectId, Object)> = vec![];
        while let Some(id) = todo.pop() {
            if map.contains_key(&id) || skip.contains(&id) {
                continue;
            }
            let Some(o) = doc.objects.get(&id) else {
                continue;
            };
            let mut o = o.clone();
            if let Object::Dictionary(d) = &mut o {
                if is_page.contains(&id) {
                    own_attributes(doc, id, d);
                    for k in [&b"Parent"[..], b"B", b"StructParents"] {
                        d.remove(k);
                    }
                } else if d.has_type(b"Pages") || d.has_type(b"Catalog") || d.has_type(b"Page") {
                    continue;
                }
                d.remove(b"StructParent");
            }
            refs(&mut o, &mut |r| {
                todo.push(r);
                Some(r)
            });
            let new = self.doc.new_object_id();
            map.insert(id, new);
            out.push((new, o))
        }
        for (id, mut o) in out {
            refs(&mut o, &mut |r| map.get(&r).copied());
            if let Object::Dictionary(d) = &mut o {
                for k in [&b"Kids"[..], b"Annots"] {
                    if let Ok(Object::Array(a)) = d.get_mut(k) {
                        a.retain(|o| !o.is_null())
                    }
                }
            }
            self.doc.objects.insert(id, o);
        }
        self.adopt_fields(src, &want, &map);
        map
    }
    fn acro(&mut self) -> Res<ObjectId> {
        let cat = self.doc.catalog().map_err(|_| "catalog")?;
        let form = match cat.get(b"AcroForm") {
            Ok(Object::Reference(r)) if self.doc.get_dictionary(*r).is_ok() => return Ok(*r),
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => dictionary! {"Fields" => Vec::<Object>::new()},
        };
        let id = self.doc.add_object(form);
        self.doc
            .catalog_mut()
            .map_err(|_| "catalog")?
            .set("AcroForm", id);
        Ok(id)
    }
    fn unique(&mut self, name: String) -> String {
        if self.names.is_empty() {
            let form = self
                .doc
                .catalog()
                .ok()
                .and_then(|c| dict(&self.doc, c, b"AcroForm"));
            if let Some(Ok(Object::Array(a))) = form.map(|f| f.get_deref(b"Fields", &self.doc)) {
                self.names = a
                    .iter()
                    .filter_map(|o| {
                        let d = self.doc.dereference(o).ok()?.1.as_dict().ok()?;
                        string(&self.doc, d, b"T")
                    })
                    .collect()
            }
        }
        let mut n = name.clone();
        let mut i = 2;
        while !self.names.insert(n.clone()) {
            n = format!("{name}_{i}");
            i += 1
        }
        n
    }
    fn add_field(&mut self, id: ObjectId) -> Res<()> {
        let f = self.acro()?;
        let mut list = match self
            .doc
            .get_dictionary(f)
            .map(|d| d.get_deref(b"Fields", &self.doc))
        {
            Ok(Ok(Object::Array(a))) => a.clone(),
            _ => vec![],
        };
        list.push(id.into());
        self.page_dict(f)?.set("Fields", list);
        Ok(())
    }
    /// Puts imported form fields into this file's form.
    fn adopt_fields(&mut self, src: &Source, want: &HashSet<usize>, map: &Map) {
        let mut seen = HashSet::new();
        for f in src.fields.iter().filter(|f| want.contains(&f.page)) {
            let mut top = f.widget;
            for _ in 0..32 {
                match src
                    .doc
                    .get_dictionary(top)
                    .ok()
                    .and_then(|d| d.get(b"Parent").ok()?.as_reference().ok())
                {
                    Some(p) => top = p,
                    None => break,
                }
            }
            let Some(id) = map.get(&top).copied().filter(|i| seen.insert(*i)) else {
                continue;
            };
            let t = self
                .doc
                .get_dictionary(id)
                .ok()
                .and_then(|d| string(&self.doc, d, b"T"))
                .unwrap_or_else(|| "field".into());
            let t = self.unique(t);
            let da = src
                .doc
                .catalog()
                .ok()
                .and_then(|c| dict(&src.doc, c, b"AcroForm"))
                .and_then(|a| string(&src.doc, a, b"DA"));
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                d.set("T", text(&t));
                if let Some(da) = da.filter(|_| !d.has(b"DA")) {
                    d.set("DA", Object::string_literal(da))
                }
            }
            let _ = self.add_field(id);
        }
    }
    /// A second copy of a page that is already in this file.
    fn duplicate(&mut self, page: ObjectId) -> Res<(ObjectId, Map)> {
        let mut d = self.page_dict(page)?.clone();
        own_attributes(&self.doc, page, &mut d);
        for k in [&b"B"[..], b"StructParents"] {
            d.remove(k);
        }
        let id = self.doc.new_object_id();
        let list = read::annots(&self.doc, page);
        let mut map: Map = list.iter().map(|a| (*a, (0, 0))).collect();
        for v in map.values_mut() {
            *v = self.doc.new_object_id()
        }
        map.insert(page, id);
        for a in &list {
            let Ok(mut o) = self.doc.get_object(*a).cloned() else {
                continue;
            };
            refs(&mut o, &mut |r| Some(map.get(&r).copied().unwrap_or(r)));
            let new = map[a];
            if let Object::Dictionary(d) = &mut o {
                d.remove(b"StructParent");
                d.remove(b"NM");
                if name(&self.doc, d, b"Subtype") == b"Widget" {
                    if d.has(b"T") {
                        // A field of its own, or the form would hold two fields with one name.
                        let t = string(&self.doc, d, b"T").unwrap_or_default();
                        let t = self.unique(t);
                        d.set("T", text(&t));
                    }
                    match d.get(b"Parent").ok().and_then(|o| o.as_reference().ok()) {
                        Some(p) => {
                            if let Ok(Object::Array(k)) = self
                                .doc
                                .get_dictionary_mut(p)
                                .and_then(|d| d.get_mut(b"Kids"))
                            {
                                k.push(new.into())
                            }
                        }
                        None => self.add_field(new)?,
                    }
                }
            }
            self.doc.objects.insert(new, o);
        }
        let direct = match d.get_deref(b"Annots", &self.doc) {
            Ok(Object::Array(a)) => Some(a.clone()),
            _ => None,
        };
        if let Some(a) = direct {
            let mut a = Object::Array(a);
            refs(&mut a, &mut |r| Some(map.get(&r).copied().unwrap_or(r)));
            d.set("Annots", a)
        }
        self.doc.objects.insert(id, Object::Dictionary(d));
        Ok((id, map))
    }
    /// Takes a widget out of the form. Its value goes with the last widget.
    fn drop_widget(&mut self, id: ObjectId) {
        let mut id = id;
        for _ in 0..32 {
            let up = self
                .doc
                .get_dictionary(id)
                .ok()
                .and_then(|d| d.get(b"Parent").ok()?.as_reference().ok());
            self.doc.objects.remove(&id);
            let gone = |o: &Object| o.as_reference().is_ok_and(|r| r == id);
            let Some(p) = up else {
                let Ok(f) = self.acro() else { return };
                let list = match self
                    .doc
                    .get_dictionary(f)
                    .map(|d| d.get_deref(b"Fields", &self.doc))
                {
                    Ok(Ok(Object::Array(a))) => a.iter().filter(|o| !gone(o)).cloned().collect(),
                    _ => vec![],
                };
                if let Ok(d) = self.doc.get_dictionary_mut(f) {
                    d.set("Fields", Object::Array(list))
                }
                return;
            };
            let kids = match self
                .doc
                .get_dictionary(p)
                .map(|d| d.get_deref(b"Kids", &self.doc))
            {
                Ok(Ok(Object::Array(a))) => a.iter().filter(|o| !gone(o)).cloned().collect(),
                _ => vec![],
            };
            let empty = kids.is_empty();
            if let Ok(d) = self.doc.get_dictionary_mut(p) {
                d.set("Kids", Object::Array(kids))
            }
            if !empty {
                return;
            }
            id = p
        }
    }
    /// Applies everything the user did to one page.
    fn page(&mut self, at: &Placed, p: &Page, state: &State) -> Res<()> {
        let to_base = p
            .src
            .as_ref()
            .map_or_else(|| flipped(p.h), |(s, i)| s.pages[*i].to_base);
        let to_user = invert(&to_base);
        if p.rot % 360 != 0 {
            let r = inherited(&self.doc, at.id, b"Rotate")
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0);
            self.page_dict(at.id)?
                .set("Rotate", (r + p.rot as i64).rem_euclid(360))
        }
        if let Some(c) = p.crop {
            let d = self.page_dict(at.id)?;
            d.set("CropBox", user_rect(&to_user, c));
            for k in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
                d.remove(k);
            }
        }
        let boxes = redactions(p);
        let mut gone = HashSet::new();
        if !boxes.is_empty() {
            self.prune = true;
            match plan(p, &boxes) {
                Plan::Remove(g) => gone = g,
                Plan::Picture => return self.picture(at, p, state, &boxes, &to_user),
            }
        }
        let under = |o: &Obj| {
            o.kind != Kind::Redact
                && !boxes.is_empty()
                && boxes.iter().any(|b| meets(*b, o.bounds()))
        };
        // Text that becomes part of the page.
        let (mut extra, mut fonts, mut xo) = (String::new(), BTreeMap::new(), Dictionary::new());
        for o in p.objs.iter().filter(|o| !under(o)) {
            let Some(r) = &o.replaces else { continue };
            if r.covered {
                self.report.covered += 1;
                extra.push_str(&ink(r.cover, "rg"));
                for q in &r.regions {
                    let _ = writeln!(
                        extra,
                        "{} {} {} {} re f",
                        num(q.0),
                        num(q.1),
                        num(q.2),
                        num(q.3)
                    );
                }
            } else if let Some((src, i)) = &p.src {
                gone.extend(glyphs(src, *i, &r.regions))
            }
            extra.push_str("q ");
            extra.push_str(&cm(&o.matrix()));
            extra.push_str(&self.paint(o, &mut fonts, &mut xo)?);
            extra.push_str("Q\n")
        }
        for b in &boxes {
            let _ = writeln!(
                extra,
                "0 0 0 rg {} {} {} {} re f",
                num(b.x),
                num(b.y),
                num(b.w),
                num(b.h)
            );
        }
        if !gone.is_empty() || !extra.is_empty() {
            let mut res = dictionary! {};
            if !fonts.is_empty() {
                res.set("Font", Self::fonts(fonts))
            }
            let src = p.src.as_ref().map(|(s, i)| (&**s, *i));
            self.content(at.id, src, &gone, &extra, res, &to_user)?
        }
        if !boxes.is_empty() {
            let d = self.page_dict(at.id)?;
            for k in [&b"Thumb"[..], b"PieceInfo"] {
                d.remove(k);
            }
        }
        // Annotations: untouched ones stay as they are.
        let mut ours = vec![];
        let mut kept = HashSet::new();
        for o in &p.objs {
            if o.replaces.is_some() || o.kind == Kind::Redact || under(o) {
                continue;
            }
            let from = o.origin.and_then(|a| at.get(a));
            if let Some(id) = from {
                kept.insert(id);
                if o.native {
                    ours.push(id);
                    continue;
                }
            }
            let old = from.and_then(|id| self.doc.get_dictionary(id).ok().cloned());
            let d = self.annot(o, at.id, &to_user, old)?;
            let id = from.unwrap_or_else(|| self.doc.new_object_id());
            self.doc.objects.insert(id, d.into());
            ours.push(id)
        }
        let changed = !p.strip.is_empty()
            || !boxes.is_empty()
            || p.objs
                .iter()
                .any(|o| !o.native && o.replaces.is_none() && o.kind != Kind::Redact);
        if !changed {
            return Ok(());
        }
        let mut lost: HashSet<ObjectId> = p
            .strip
            .iter()
            .chain(
                p.objs
                    .iter()
                    .filter(|o| under(o))
                    .filter_map(|o| o.origin.as_ref()),
            )
            .filter_map(|a| at.get(*a))
            .filter(|a| !kept.contains(a))
            .collect();
        let all = match self.page_dict(at.id)?.get(b"Annots").cloned() {
            Ok(o) => match self.doc.dereference(&o) {
                Ok((_, Object::Array(a))) => a.clone(),
                _ => vec![],
            },
            _ => vec![],
        };
        let mut widgets = vec![];
        for o in &all {
            let (Ok(id), Ok((_, Object::Dictionary(d)))) =
                (o.as_reference(), self.doc.dereference(o))
            else {
                continue;
            };
            let r = numbers(&self.doc, d, b"Rect");
            if !kept.contains(&id) && r.len() == 4 {
                let r = map_rect(&to_base, bounds(&[pt(r[0], r[1]), pt(r[2], r[3])]));
                if boxes.iter().any(|b| meets(*b, r)) {
                    lost.insert(id);
                    if name(&self.doc, d, b"Subtype") == b"Widget" {
                        widgets.push(id)
                    }
                }
            }
        }
        // Pop-ups and replies go with their annotation.
        let mut list = vec![];
        for o in all {
            let id = o.as_reference().ok();
            if id.is_some_and(|i| kept.contains(&i)) {
                continue;
            }
            let follows = self
                .doc
                .dereference(&o)
                .ok()
                .and_then(|x| x.1.as_dict().ok())
                .is_some_and(|d| {
                    [&b"IRT"[..], b"Parent"].iter().any(|k| {
                        d.get(k)
                            .ok()
                            .and_then(|o| o.as_reference().ok())
                            .is_some_and(|r| lost.contains(&r))
                    })
                });
            match id {
                Some(i) if follows || lost.contains(&i) => {
                    lost.insert(i);
                }
                _ => list.push(o),
            }
        }
        for w in widgets {
            self.drop_widget(w)
        }
        for l in &lost {
            self.doc.objects.remove(l);
            self.prune = true
        }
        list.extend(ours.into_iter().map(Object::from));
        self.page_dict(at.id)?.set("Annots", list);
        Ok(())
    }
    /// Replaces a page by a picture of itself with the boxes painted in.
    fn picture(
        &mut self,
        at: &Placed,
        p: &Page,
        state: &State,
        boxes: &[Rect],
        to_user: &Matrix3x2,
    ) -> Res<()> {
        let mut q = Page {
            rot: 0,
            crop: None,
            ..p.clone()
        };
        let whole = |o: &Obj| boxes.iter().any(|r| inside(o.bounds(), *r));
        for o in q.objs.clone() {
            if o.kind == Kind::Redact || whole(&o) {
                q.objs.retain(|x| x.id != o.id);
                q.strip.extend(o.origin)
            }
        }
        let one = State {
            pages: Arc::new(vec![Arc::new(q)]),
            forms: state.forms.clone(),
            rev: 0,
        };
        let opt = Options {
            flatten: true,
            ..Default::default()
        };
        let (bytes, r) = save(&one, None, &opt)?;
        self.report.covered += r.covered;
        let k = REDACT_DPI / 72.;
        // Loading a CropBox larger than the media box is harmless, so the size is the page's own.
        let mut shot = raster::render_file(Arc::new(bytes), vec![(0, (p.w, p.h))], k)?
            .pop()
            .ok_or("render")?;
        let (sx, sy) = (shot.w as f32 / p.w, shot.h as f32 / p.h);
        for b in boxes {
            let x0 = (b.x * sx).floor().clamp(0., shot.w as f32) as usize;
            let x1 = (b.right() * sx).ceil().clamp(0., shot.w as f32) as usize;
            let y0 = (b.y * sy).floor().clamp(0., shot.h as f32) as usize;
            let y1 = (b.bottom() * sy).ceil().clamp(0., shot.h as f32) as usize;
            for y in y0..y1 {
                let row = y * shot.w as usize;
                for c in shot.px[(row + x0) * 4..(row + x1) * 4]
                    .as_chunks_mut::<4>()
                    .0
                {
                    c.copy_from_slice(&[0, 0, 0, 255])
                }
            }
        }
        let bytes = picture::jpeg(shot.w, shot.h, &shot.px, 0.9).map_err(|e| e.message())?;
        let img = self.asset(&Arc::new(Asset {
            bytes,
            jpeg: true,
            w: shot.w,
            h: shot.h,
        }))?;
        // The picture's address may be reused by the next one.
        self.images.clear();
        for a in read::annots(&self.doc, at.id) {
            let sub = self
                .doc
                .get_dictionary(a)
                .map(|d| name(&self.doc, d, b"Subtype"));
            if sub.is_ok_and(|s| s == b"Widget") {
                self.drop_widget(a)
            }
            self.doc.objects.remove(&a);
        }
        let body = format!(
            "q {}{} 0 0 {} 0 {} cm /Im0 Do Q",
            cm(to_user),
            num(p.w),
            num(-p.h),
            num(p.h)
        );
        let c = self
            .doc
            .add_object(stream(dictionary! {}, body.into_bytes()));
        let d = self.page_dict(at.id)?;
        d.set("Contents", c);
        d.set(
            "Resources",
            dictionary! {"XObject" => dictionary! {"Im0" => img}},
        );
        for k in [
            &b"Annots"[..],
            b"Thumb",
            b"PieceInfo",
            b"Metadata",
            b"StructParents",
            b"Group",
            b"AA",
        ] {
            d.remove(k);
        }
        self.report.pictures += 1;
        Ok(())
    }
    /// Draws the appearances of annotations into the page and removes them. Links stay.
    fn flatten(&mut self, page: ObjectId) -> Res<()> {
        let mut list = vec![];
        let (mut body, mut xo) = (String::new(), Dictionary::new());
        let all = match self.page_dict(page)?.get(b"Annots").cloned() {
            Ok(o) => match self.doc.dereference(&o) {
                Ok((_, Object::Array(a))) => a.clone(),
                _ => vec![],
            },
            _ => return Ok(()),
        };
        for o in all {
            let Ok((_, Object::Dictionary(d))) = self.doc.dereference(&o) else {
                continue;
            };
            let sub = name(&self.doc, d, b"Subtype");
            if sub == b"Link" || hidden(d) && sub != b"Widget" {
                list.push(o);
                continue;
            }
            if hidden(d) || sub == b"Popup" {
                continue;
            }
            let Some(n) = dict(&self.doc, d, b"AP").and_then(|a| a.get(b"N").ok()) else {
                continue;
            };
            let mut form = n.clone();
            if let Ok((_, Object::Dictionary(states))) = self.doc.dereference(n) {
                match states.get(&name(&self.doc, d, b"AS")) {
                    Ok(o) => form = o.clone(),
                    Err(_) => continue,
                }
            }
            let Ok((Some(id), Object::Stream(s))) = self.doc.dereference(&form) else {
                continue;
            };
            let (b, r) = (
                numbers(&self.doc, &s.dict, b"BBox"),
                numbers(&self.doc, d, b"Rect"),
            );
            let m = numbers(&self.doc, &s.dict, b"Matrix");
            if b.len() != 4 || r.len() != 4 {
                continue;
            }
            let m = match m[..] {
                [a, b, c, d, e, f] => Matrix3x2 {
                    M11: a,
                    M12: b,
                    M21: c,
                    M22: d,
                    M31: e,
                    M32: f,
                },
                _ => translate(0., 0.),
            };
            let from = map_rect(&m, bounds(&[pt(b[0], b[1]), pt(b[2], b[3])]));
            let to = bounds(&[pt(r[0], r[1]), pt(r[2], r[3])]);
            if from.w <= 0. || from.h <= 0. {
                continue;
            }
            let (kx, ky) = (to.w / from.w, to.h / from.h);
            let a = then(
                scale(kx, ky),
                translate(to.x - from.x * kx, to.y - from.y * ky),
            );
            let n = format!("{}A{}", self.prefix, xo.len());
            let _ = writeln!(body, "q {}/{n} Do Q", cm(&a));
            xo.set(n, id)
        }
        // Forms of annotations often leave out their type.
        for (_, id) in xo.iter() {
            if let Ok(id) = id.as_reference() {
                if let Ok(Object::Stream(s)) = self.doc.get_object_mut(id) {
                    s.dict.set("Type", "XObject");
                    s.dict.set("Subtype", "Form")
                }
            }
        }
        if !body.is_empty() {
            let old = self
                .doc
                .get_page_content_with_limit(page, MAX_STREAM)
                .unwrap_or_default();
            let (mut depth, mut low) = (0i32, 0i32);
            for o in scan::ops(&old) {
                match &o.name[..] {
                    b"q" => depth += 1,
                    b"Q" => {
                        depth -= 1;
                        low = low.min(depth)
                    }
                    _ => {}
                }
            }
            let mut b = "q ".repeat(1 + (-low) as usize).into_bytes();
            b.extend(old);
            b.push(b'\n');
            b.extend("Q ".repeat((depth - low + 1) as usize).into_bytes());
            b.extend(body.into_bytes());
            let id = self.doc.add_object(stream(dictionary! {}, b));
            self.resources(page, dictionary! {"XObject" => xo})?;
            self.page_dict(page)?.set("Contents", id)
        }
        self.page_dict(page)?.set("Annots", list);
        self.prune = true;
        Ok(())
    }
    /// Sets a field's value and redraws the given widget.
    fn fill(&mut self, f: &Field, field: ObjectId, widget: ObjectId, v: &str) -> Res<()> {
        if matches!(f.kind, FieldKind::Check | FieldKind::Radio) {
            let on = v == f.on && !v.is_empty();
            let has = |w: &Writer, k: &str| {
                w.doc
                    .get_dictionary(widget)
                    .ok()
                    .and_then(|d| dict(&w.doc, d, b"AP"))
                    .and_then(|a| dict(&w.doc, a, b"N"))
                    .is_some_and(|n| n.has(k.as_bytes()))
            };
            if on && !has(self, &f.on) {
                let n = self.tick(f)?;
                let off = self.doc.add_object(stream(
                    dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => reals(&[0., 0., 1., 1.])},
                    vec![],
                ));
                let mut s = dictionary! {"Off" => off};
                s.set(f.on.as_bytes(), n);
                self.page_dict(widget)?.set("AP", dictionary! {"N" => s})
            }
            let state = if on { f.on.as_str() } else { "Off" };
            self.page_dict(widget)?
                .set("AS", Object::Name(state.as_bytes().to_vec()));
            let val = if v.is_empty() { "Off" } else { v };
            self.page_dict(field)?
                .set("V", Object::Name(val.as_bytes().to_vec()));
            return Ok(());
        }
        let d = self.page_dict(field)?;
        d.set("V", text(v));
        for k in [&b"RV"[..], b"I"] {
            d.remove(k);
        }
        let n = self.field_form(f, widget, v)?;
        let d = self.page_dict(widget)?;
        d.remove(b"AS");
        d.set("AP", dictionary! {"N" => n});
        Ok(())
    }
    fn tick(&mut self, f: &Field) -> Res<ObjectId> {
        let (w, h) = (f.rect.w, f.rect.h);
        let mut o = Obj::new(
            if f.kind == FieldKind::Radio {
                Kind::Dot
            } else {
                Kind::Check
            },
            rect(0., 0., w, h),
        );
        if f.kind == FieldKind::Radio {
            o.set_rect(rect(w * 0.25, h * 0.25, w * 0.5, h * 0.5))
        }
        o.color = f.color;
        self.form(&o, &flipped(h))
    }
    fn field_form(&mut self, f: &Field, widget: ObjectId, v: &str) -> Res<ObjectId> {
        let d = self.doc.get_dictionary(widget).map_err(|_| "field")?;
        let r = numbers(&self.doc, d, b"Rect");
        let r = match r[..] {
            [a, b, c, e] => bounds(&[pt(a, b), pt(c, e)]),
            _ => return Err("field".into()),
        };
        let mk = dict(&self.doc, d, b"MK").cloned().unwrap_or_default();
        let color = |k: &[u8]| match numbers(&self.doc, &mk, k)[..] {
            [g] => Some(Color {
                r: g,
                g,
                b: g,
                a: 1.,
            }),
            [r, g, b] => Some(Color { r, g, b, a: 1. }),
            _ => None,
        };
        let (bg, bc) = (color(b"BG"), color(b"BC"));
        let bw = dict(&self.doc, d, b"BS")
            .and_then(|b| read::num(&self.doc, b.get(b"W").ok()))
            .unwrap_or(1.);
        let turn = read::num(&self.doc, mk.get(b"R").ok()).unwrap_or(0.) as i32;
        let turn = turn.rem_euclid(360) / 90 * 90;
        let (w, h) = if turn % 180 == 0 {
            (r.w, r.h)
        } else {
            (r.h, r.w)
        };
        let m = match turn {
            90 => [0., 1., -1., 0., r.w, 0.],
            180 => [-1., 0., 0., -1., r.w, r.h],
            270 => [0., -1., 1., 0., 0., r.h],
            _ => [1., 0., 0., 1., 0., 0.],
        };
        let mut out = format!("q {}", cm(&flipped(h)));
        if let Some(c) = bg {
            let _ = write!(out, "{}0 0 {} {} re f ", ink(c, "rg"), num(w), num(h));
        }
        if let Some(c) = bc.filter(|_| bw > 0.) {
            let _ = write!(
                out,
                "{}{} w {} {} {} {} re S ",
                ink(c, "RG"),
                num(bw),
                num(bw / 2.),
                num(bw / 2.),
                num(w - bw),
                num(h - bw)
            );
        }
        let mut fonts = BTreeMap::new();
        out.push_str("/Tx BMC\n");
        let area = rect(bw, bw, (w - bw * 2.).max(1.), (h - bw * 2.).max(1.));
        let _ = write!(
            out,
            "q {} {} {} {} re W n ",
            num(area.x),
            num(area.y),
            num(area.w),
            num(area.h)
        );
        for (layout, at, c) in field_text(f, v, w, h) {
            if let FieldMark::Row(r) = c {
                let _ = write!(
                    out,
                    "0.6 0.75 0.86 rg {} {} {} {} re f ",
                    num(r.x),
                    num(r.y),
                    num(r.w),
                    num(r.h)
                );
            }
            self.shaped(&shape(&layout), at, f.color, &mut fonts, &mut out)
        }
        out.push_str("Q EMC Q");
        let d = dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => reals(&[0., 0., w, h]),
            "Matrix" => reals(&m), "Resources" => dictionary! {"Font" => Self::fonts(fonts)}
        };
        Ok(self.doc.add_object(stream(d, out.into_bytes())))
    }
    fn fill_page(
        &mut self,
        at: &Placed,
        src: &Source,
        index: usize,
        get: &dyn Fn(ObjectId) -> Option<String>,
    ) -> Res<()> {
        for f in src.fields.iter().filter(|f| f.page == index) {
            let Some(v) = get(f.field) else { continue };
            if let (Some(field), Some(widget)) = (at.get(f.field), at.get(f.widget)) {
                self.fill(f, field, widget, &v)?
            }
        }
        Ok(())
    }
    /// Lossy picture compression. Skips anything that could change its look in odd ways.
    fn compress(&mut self, side: u32, quality: f32) {
        let ids: Vec<ObjectId> = self
            .doc
            .objects
            .iter()
            .filter(|(_, o)| {
                o.as_stream().is_ok_and(|s| {
                    s.dict
                        .get(b"Subtype")
                        .and_then(Object::as_name)
                        .is_ok_and(|n| n == b"Image")
                        && s.content.len() > 30_000
                        && ![&b"SMask"[..], b"Mask", b"ImageMask", b"Decode"]
                            .iter()
                            .any(|k| s.dict.has(k))
                })
            })
            .map(|x| *x.0)
            .collect();
        for id in ids {
            if let Some((b, w, h)) = self.smaller(id, side, quality) {
                if let Ok(Object::Stream(s)) = self.doc.get_object_mut(id) {
                    let mut d = s.dict.clone();
                    d.remove(b"DecodeParms");
                    d.set("Filter", "DCTDecode");
                    d.set("ColorSpace", "DeviceRGB");
                    d.set("BitsPerComponent", 8);
                    d.set("Width", w as i64);
                    d.set("Height", h as i64);
                    *s = Stream::new(d, b).with_compression(false);
                    self.report.smaller += 1
                }
            }
        }
    }
    fn smaller(&self, id: ObjectId, side: u32, quality: f32) -> Option<(Vec<u8>, u32, u32)> {
        let doc = &self.doc;
        let s = doc.get_object(id).ok()?.as_stream().ok()?;
        let dim = |k: &[u8]| read::num(doc, s.dict.get(k).ok()).map(|v| v as u32);
        let (w, h) = (dim(b"Width")?, dim(b"Height")?);
        if w == 0 || h == 0 || w as u64 * h as u64 > 80_000_000 {
            return None;
        }
        let comps = match s.dict.get_deref(b"ColorSpace", doc).ok()? {
            Object::Name(n) if n == b"DeviceRGB" => 3,
            Object::Name(n) if n == b"DeviceGray" => 1,
            Object::Array(a) if a.first()?.as_name().ok()? == b"ICCBased" => {
                let p = doc.dereference(a.get(1)?).ok()?.1.as_stream().ok()?;
                read::num(doc, p.dict.get(b"N").ok())? as usize
            }
            _ => return None,
        };
        if comps != 1 && comps != 3 {
            return None;
        }
        let (mut iw, mut ih) = (w, h);
        let px = if s.filters().ok()? == [&b"DCTDecode"[..]] {
            let i = Image::decode(&s.content, 16384)?;
            (iw, ih) = (i.size().0 as u32, i.size().1 as u32);
            i.pixels().to_vec()
        } else {
            if dim(b"BitsPerComponent")? != 8 {
                return None;
            }
            let b = s.get_plain_content_with_limit(1 << 29).ok()?;
            let n = w as usize * h as usize;
            if b.len() < n * comps {
                return None;
            }
            b.chunks_exact(comps)
                .take(n)
                .flat_map(|c| [c[comps - 1], c[comps / 2], c[0], 255])
                .collect()
        };
        let k = (side as f32 / iw.max(ih) as f32).min(1.);
        let (nw, nh) = (
            ((iw as f32 * k).round() as u32).max(1),
            ((ih as f32 * k).round() as u32).max(1),
        );
        let px = if k < 1. {
            picture::shrink(iw, ih, &px, nw, nh)
        } else {
            px
        };
        let b = picture::jpeg(nw, nh, &px, quality).ok()?;
        ((b.len() as f32) < s.content.len() as f32 * 0.9).then_some((b, nw, nh))
    }
    fn finish(mut self, modern: bool) -> Res<(Vec<u8>, Report)> {
        let book = std::mem::replace(&mut self.book, Book::new(String::new()));
        book.finish(&mut self.doc)?;
        if self.prune {
            self.doc.prune_objects();
        }
        let info = match self.doc.trailer.get(b"Info") {
            Ok(Object::Reference(r)) if self.doc.get_dictionary(*r).is_ok() => *r,
            Ok(Object::Dictionary(d)) => {
                let d = d.clone();
                self.doc.add_object(d)
            }
            _ => self.doc.add_object(
                dictionary! {"Producer" => Object::string_literal("Warraq"), "CreationDate" => date_obj()},
            ),
        };
        self.doc.trailer.set("Info", info);
        self.page_dict(info)?.set("ModDate", date_obj());
        let mut out = vec![];
        if modern {
            let o = SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build();
            self.doc
                .save_with_options(&mut out, o)
                .map_err(|e| e.to_string())?
        } else {
            self.doc.save_to(&mut out).map_err(|e| e.to_string())?
        }
        Ok((out, self.report))
    }
}
fn utf16(s: &str) -> Vec<u8> {
    let mut b = vec![0xfe, 0xff];
    b.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
    b
}
/// Glyphs whose middle lies in one of the regions.
pub fn glyphs(src: &Source, page: usize, regions: &[Rect2]) -> Vec<(u32, u32)> {
    src.text(page)
        .scan
        .glyphs
        .iter()
        .filter(|g| {
            regions
                .iter()
                .any(|r| Rect::from(*r).contains(g.rect.center()))
        })
        .filter_map(|g| g.op)
        .collect()
}
pub enum FieldMark {
    None,
    /// Selected list row.
    Row(Rect),
}
/// Lines of a text or choice field in its own y-down space.
pub fn field_text(
    f: &Field,
    v: &str,
    w: f32,
    h: f32,
) -> Vec<(warraq_ui::text::TextLayout, Point, FieldMark)> {
    let label = |v: &str| {
        f.options
            .iter()
            .find(|o| o.0 == v)
            .map_or(v.to_owned(), |o| o.1.clone())
    };
    let mut style = TextStyle {
        size: f.size,
        align: f.align,
        color: f.color,
        line: 1.2,
        ..Default::default()
    };
    if style.size <= 0. {
        style.size = if f.multiline || f.kind == FieldKind::List {
            12f32.min(h * 0.7)
        } else {
            (h * 0.66).clamp(4., 12.)
        };
    }
    let rtl = |s: &str| warraq_ui::text::first_strong(s).unwrap_or(false);
    let pad = 2.;
    if f.kind == FieldKind::List {
        let step = style.size * 1.25;
        let rows = ((h / step) as usize).max(1);
        let at = f.options.iter().position(|o| o.0 == v || o.1 == v);
        let top = at.map_or(0, |a| a.saturating_sub(rows - 1));
        return f
            .options
            .iter()
            .enumerate()
            .skip(top)
            .take(rows)
            .map(|(i, o)| {
                let y = 1. + (i - top) as f32 * step;
                let l = draw::layout(&o.1, &style, rtl(&o.1), Some((w - pad * 2.).max(4.)));
                let m = if Some(i) == at {
                    FieldMark::Row(rect(1., y, w - 2., step))
                } else {
                    FieldMark::None
                };
                (l, pt(pad, y), m)
            })
            .collect();
    }
    let mut s = label(v);
    if f.password {
        s = "*".repeat(s.chars().count())
    }
    if s.is_empty() {
        return vec![];
    }
    if f.comb && f.max > 0 && !f.multiline {
        style.align = Align::Center;
        let cell = w / f.max as f32;
        return s
            .chars()
            .take(f.max)
            .enumerate()
            .map(|(i, c)| {
                let l = draw::layout(&c.to_string(), &style, false, Some(cell));
                let y = (h - l.height) / 2.;
                (l, pt(i as f32 * cell, y), FieldMark::None)
            })
            .collect();
    }
    let r = rtl(&s);
    if f.multiline {
        let l = draw::layout(&s, &style, r, Some((w - pad * 2.).max(4.)));
        return vec![(l, pt(pad, pad), FieldMark::None)];
    }
    let s = s.replace(['\n', '\r'], " ");
    let mut free = draw::layout(&s, &style, r, None);
    if f.size <= 0. && free.width > w - pad * 2. {
        style.size = (style.size * (w - pad * 2.) / free.width).max(4.);
        free = draw::layout(&s, &style, r, None)
    }
    let room = w - pad * 2. - free.width;
    let x = pad
        + match f.align {
            Align::Center => room / 2.,
            Align::Right => room,
            _ if r => room,
            _ => 0.,
        };
    let y = (h - free.height) / 2.;
    vec![(free, pt(x, y), FieldMark::None)]
}
/// A file with one source page after `edit`, for the raster.
pub fn page_file(src: &Source, index: usize, edit: &PageEdit) -> Res<Vec<u8>> {
    let mut w = Writer::empty();
    let map = Arc::new(w.import(src, &[index]));
    let id = *map.get(&src.pages[index].id).ok_or("page")?;
    let at = Placed {
        id,
        over: Map::new(),
        base: Some(map),
    };
    w.fill_page(&at, src, index, &|f| {
        edit.forms.iter().find(|x| x.0 == f).map(|x| x.1.clone())
    })?;
    if !edit.gone.is_empty() {
        let gone: HashSet<_> = glyphs(src, index, &edit.gone).into_iter().collect();
        let to_user = invert(&src.pages[index].to_base);
        w.content(id, Some((src, index)), &gone, "", dictionary! {}, &to_user)?
    }
    let strip: HashSet<ObjectId> = edit.strip.iter().filter_map(|a| at.get(*a)).collect();
    if !strip.is_empty() {
        let list: Vec<Object> = read::annots(&w.doc, id)
            .into_iter()
            .filter(|a| !strip.contains(a))
            .map(Object::from)
            .collect();
        w.page_dict(id)?.set("Annots", list)
    }
    w.tree(&[id])?;
    w.finish(false).map(|x| x.0)
}
impl Writer {
    /// One flat list of pages.
    fn tree(&mut self, pages: &[ObjectId]) -> Res<()> {
        let root = self
            .doc
            .catalog()
            .and_then(|c| c.get(b"Pages"))
            .and_then(Object::as_reference)
            .map_err(|_| "pages")?;
        for id in pages {
            let mut d = self.page_dict(*id)?.clone();
            own_attributes(&self.doc, *id, &mut d);
            d.set("Parent", root);
            self.doc.objects.insert(*id, d.into());
        }
        let d = self.page_dict(root)?;
        d.set("Count", pages.len() as i64);
        d.set(
            "Kids",
            pages
                .iter()
                .map(|p| Object::Reference(*p))
                .collect::<Vec<_>>(),
        );
        for k in [&b"MediaBox"[..], b"CropBox", b"Resources", b"Rotate"] {
            d.remove(k);
        }
        Ok(())
    }
}
/// Writes the document. `main` is the file the user opened, whose metadata and structure stay.
pub fn save(state: &State, main: Option<&Arc<Source>>, opt: &Options) -> Res<(Vec<u8>, Report)> {
    let list: Vec<&Arc<Page>> = match &opt.pages {
        Some(v) => v.iter().filter_map(|i| state.pages.get(*i)).collect(),
        None => state.pages.iter().collect(),
    };
    if list.is_empty() {
        return Err("empty".into());
    }
    let (mut w, modern) = match main {
        Some(s) => {
            let modern = matches!(
                s.doc.reference_table.cross_reference_type,
                lopdf::xref::XrefType::CrossReferenceStream
            );
            (Writer::new(s.doc.clone()), modern)
        }
        None => (Writer::empty(), false),
    };
    let main_uid = main.map_or(0, |m| m.uid);
    // Pages from other files, each file once.
    let mut foreign: Vec<(&Arc<Source>, Vec<usize>)> = vec![];
    for p in &list {
        if let Some((s, i)) = p.src.as_ref().filter(|s| s.0.uid != main_uid) {
            match foreign.iter_mut().find(|f| f.0.uid == s.uid) {
                Some(f) if f.1.contains(i) => {}
                Some(f) => f.1.push(*i),
                None => foreign.push((s, vec![*i])),
            }
        }
    }
    let maps: HashMap<u64, Arc<Map>> = foreign
        .iter()
        .map(|(s, v)| (s.uid, Arc::new(w.import(s, v))))
        .collect();
    let mut used = HashSet::new();
    let mut placed = vec![];
    for p in &list {
        placed.push(match &p.src {
            None => {
                let d = dictionary! {
                    "Type" => "Page", "MediaBox" => reals(&[0., 0., p.w, p.h]),
                    "Resources" => dictionary! {}, "Contents" => Vec::<Object>::new()
                };
                Placed {
                    id: w.doc.add_object(d),
                    over: Map::new(),
                    base: Some(Arc::default()),
                }
            }
            Some((s, i)) => {
                let base = maps.get(&s.uid).cloned();
                let own = s.pages[*i].id;
                let id = match &base {
                    Some(m) => *m.get(&own).ok_or("page")?,
                    None => own,
                };
                let (id, over) = if used.insert(id) {
                    (id, Map::new())
                } else {
                    let (new, m) = w.duplicate(id)?;
                    // Numbers in `m` are this file's; objects ask with the source's.
                    let m = match &base {
                        Some(b) => b
                            .iter()
                            .filter_map(|(a, b)| Some((*a, *m.get(b)?)))
                            .collect(),
                        None => m,
                    };
                    (new, m)
                };
                Placed { id, over, base }
            }
        })
    }
    let ids: Vec<ObjectId> = placed.iter().map(|p| p.id).collect();
    let same = main.is_some_and(|m| {
        m.pages.len() == ids.len() && m.pages.iter().zip(&ids).all(|(a, b)| a.id == *b)
    });
    if !same {
        if let Some(m) = main {
            let keep: HashSet<ObjectId> = ids.iter().copied().collect();
            let gone: HashSet<ObjectId> = m
                .pages
                .iter()
                .map(|p| p.id)
                .filter(|p| !keep.contains(p))
                .collect();
            if !gone.is_empty() {
                for id in &gone {
                    for a in read::annots(&w.doc, *id) {
                        let sub = w.doc.get_dictionary(a).map(|d| name(&w.doc, d, b"Subtype"));
                        if sub.is_ok_and(|s| s == b"Widget") {
                            w.drop_widget(a)
                        }
                        w.doc.objects.remove(&a);
                    }
                }
                w.tree(&ids)?;
                for id in &gone {
                    w.doc.objects.remove(id);
                }
                // Bookmarks and links to missing pages lead nowhere instead of to a hidden copy.
                for o in w.doc.objects.values_mut() {
                    refs(o, &mut |r| (!gone.contains(&r)).then_some(r))
                }
                w.prune = true
            } else {
                w.tree(&ids)?
            }
            // Labels count by position and would name the wrong pages.
            if let Ok(c) = w.doc.catalog_mut() {
                c.remove(b"PageLabels");
            }
        } else {
            w.tree(&ids)?
        }
    }
    if !state.forms.is_empty() {
        for (at, p) in placed.iter().zip(&list) {
            if let Some((s, i)) = &p.src {
                let uid = s.uid;
                w.fill_page(at, s, *i, &|f| state.forms.get(&(uid, f)).cloned())?
            }
        }
        // The XML copy of the form would still hold the old values.
        let f = w.acro()?;
        let d = w.page_dict(f)?;
        d.remove(b"XFA");
        d.remove(b"NeedAppearances");
    }
    for (at, p) in placed.iter().zip(&list) {
        w.page(at, p, state)?
    }
    let redacted = list
        .iter()
        .any(|p| p.objs.iter().any(|o| o.kind == Kind::Redact));
    if redacted {
        // Reading-order data can repeat the removed words.
        if let Ok(c) = w.doc.catalog_mut() {
            c.remove(b"StructTreeRoot");
            c.remove(b"MarkInfo");
        }
    }
    if opt.flatten {
        for id in &ids {
            w.flatten(*id)?
        }
        if let Ok(c) = w.doc.catalog_mut() {
            c.remove(b"AcroForm");
        }
    }
    if let Some((side, q)) = opt.compress {
        w.compress(side, q)
    }
    w.finish(modern)
}
