//! Opens source files: pages, annotations, form fields, bookmarks and text.
use crate::{
    model::*,
    scan::{self, dict, MAX_STREAM},
    textmap::PageText,
};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};
use warraq_ui::{
    gfx::{rotate, then, translate, Matrix3x2},
    text::Align,
    theme::*,
};

pub const MAX_PAGES: usize = 20_000;
const MAX_FILE: usize = 1 << 30;

pub struct SrcPage {
    pub id: ObjectId,
    pub w: f32,
    pub h: f32,
    /// PDF user space to base space.
    pub to_base: Matrix3x2,
}
pub struct Source {
    pub uid: u64,
    pub doc: Document,
    /// The file as Windows can render it: the original bytes, or a decrypted copy.
    pub bytes: Vec<u8>,
    pub pages: Vec<SrcPage>,
    pub signed: bool,
    pub decrypted: bool,
    pub outline: Vec<Mark>,
    pub fields: Vec<Field>,
    /// Links inside the document: page, area and target page.
    pub jumps: Vec<(usize, Rect, usize)>,
    /// Pages run from right to left.
    pub rtl: bool,
    text: Vec<OnceLock<Arc<PageText>>>,
}
#[derive(Clone, Debug)]
pub struct Mark {
    pub title: String,
    pub depth: usize,
    /// Page index.
    pub page: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Check,
    Radio,
    Combo,
    List,
}
/// One widget on a page.
#[derive(Clone, Debug)]
pub struct Field {
    /// Object that carries the value.
    pub field: ObjectId,
    pub widget: ObjectId,
    pub page: usize,
    pub rect: Rect,
    pub kind: FieldKind,
    pub name: String,
    pub value: String,
    /// Name of the "on" state for check boxes and radio buttons.
    pub on: String,
    /// (export value, label)
    pub options: Vec<(String, String)>,
    pub multiline: bool,
    pub readonly: bool,
    pub password: bool,
    pub editable: bool,
    pub comb: bool,
    pub max: usize,
    /// 0 means automatic.
    pub size: f32,
    pub color: Color,
    pub align: Align,
}
#[derive(Debug)]
pub enum OpenError {
    /// The password is missing or wrong.
    Password,
    Damaged,
    TooLarge,
    Unsupported,
}
pub fn num(doc: &Document, o: Option<&Object>) -> Option<f32> {
    let v = doc.dereference(o?).ok()?.1.as_float().ok()?;
    v.is_finite().then_some(v)
}
pub fn numbers(doc: &Document, d: &Dictionary, k: &[u8]) -> Vec<f32> {
    match d.get_deref(k, doc) {
        Ok(Object::Array(a)) => a
            .iter()
            .take(200_000)
            .map(|o| num(doc, Some(o)).unwrap_or(0.))
            .collect(),
        _ => vec![],
    }
}
pub fn string(doc: &Document, d: &Dictionary, k: &[u8]) -> Option<String> {
    match d.get_deref(k, doc).ok()? {
        Object::String(s, _) => Some(scan::pdf_text(s)),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        Object::Stream(s) => Some(scan::pdf_text(
            &s.get_plain_content_with_limit(1 << 20).ok()?,
        )),
        _ => None,
    }
}
pub fn name(doc: &Document, d: &Dictionary, k: &[u8]) -> Vec<u8> {
    d.get_deref(k, doc)
        .ok()
        .and_then(|o| o.as_name().ok())
        .unwrap_or_default()
        .to_vec()
}
/// An attribute that pages inherit from their parents.
pub fn inherited<'a>(doc: &'a Document, page: ObjectId, k: &[u8]) -> Option<&'a Object> {
    let mut id = page;
    for _ in 0..64 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(o) = d.get_deref(k, doc) {
            if !o.is_null() {
                return Some(o);
            }
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}
/// Rectangle with positive size from a PDF array.
fn boxed(doc: &Document, o: Option<&Object>) -> Option<Rect> {
    let a = o?.as_array().ok()?;
    let v: Vec<f32> = a.iter().filter_map(|o| num(doc, Some(o))).collect();
    let [a, b, c, d] = v[..] else { return None };
    let r = rect(a.min(c), b.min(d), (a - c).abs(), (b - d).abs());
    (r.w > 1. && r.h > 1. && r.w < 2e5 && r.h < 2e5).then_some(r)
}
fn src_page(doc: &Document, id: ObjectId) -> SrcPage {
    let media = boxed(doc, inherited(doc, id, b"MediaBox")).unwrap_or(rect(0., 0., 612., 792.));
    let b = boxed(doc, inherited(doc, id, b"CropBox"))
        .map(|c| c.intersect(&media))
        .filter(|c| c.w > 1. && c.h > 1.)
        .unwrap_or(media);
    let rot = inherited(doc, id, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0)
        .rem_euclid(360)
        / 90
        * 90;
    let flip = Matrix3x2 {
        M11: 1.,
        M12: 0.,
        M21: 0.,
        M22: -1.,
        M31: -b.x - b.w / 2.,
        M32: b.y + b.h / 2.,
    };
    let (w, h) = if rot % 180 == 0 {
        (b.w, b.h)
    } else {
        (b.h, b.w)
    };
    let m = then(
        then(flip, rotate(rot as f32, pt(0., 0.))),
        translate(w / 2., h / 2.),
    );
    SrcPage {
        id,
        w,
        h,
        to_base: m,
    }
}
impl Source {
    pub fn open(bytes: Vec<u8>, password: Option<&str>) -> Result<Source, OpenError> {
        if bytes.len() > MAX_FILE {
            return Err(OpenError::TooLarge);
        }
        let head = &bytes[..bytes.len().min(4096)];
        if !head.windows(5).any(|w| w == b"%PDF-") {
            return Err(OpenError::Damaged);
        }
        let doc = Document::load_mem_with_options(
            &bytes,
            LoadOptions {
                password: password.map(str::to_owned),
                ..Default::default()
            },
        );
        let mut doc = match doc {
            Ok(d) => d,
            Err(lopdf::Error::InvalidPassword | lopdf::Error::Decryption(_)) => {
                return Err(OpenError::Password)
            }
            Err(lopdf::Error::Unimplemented(_)) => return Err(OpenError::Unsupported),
            Err(_) => return Err(OpenError::Damaged),
        };
        if doc.is_encrypted() && !doc.was_encrypted() {
            return Err(OpenError::Password);
        }
        let decrypted = doc.was_encrypted() || doc.trailer.has(b"Encrypt");
        let mut bytes = bytes;
        if decrypted {
            doc.trailer.remove(b"Encrypt");
            doc.encryption_state = None;
            bytes = Vec::new();
            doc.save_to(&mut bytes).map_err(|_| OpenError::Damaged)?;
        }
        let ids: Vec<ObjectId> = doc.page_iter().take(MAX_PAGES).collect();
        if ids.is_empty() {
            return Err(OpenError::Damaged);
        }
        let pages: Vec<SrcPage> = ids.iter().map(|i| src_page(&doc, *i)).collect();
        let index: HashMap<ObjectId, usize> =
            ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let signed = doc.objects.values().any(|o| {
            o.as_dict()
                .is_ok_and(|d| d.has(b"ByteRange") && d.has(b"Contents"))
        });
        let mut s = Source {
            uid: uid(),
            text: pages.iter().map(|_| OnceLock::new()).collect(),
            pages,
            signed,
            decrypted,
            outline: vec![],
            fields: vec![],
            jumps: vec![],
            rtl: false,
            bytes,
            doc,
        };
        s.rtl = s
            .doc
            .catalog()
            .ok()
            .and_then(|c| dict(&s.doc, c, b"ViewerPreferences"))
            .is_some_and(|v| name(&s.doc, v, b"Direction") == b"R2L");
        s.jumps = s.read_jumps(&index);
        s.outline = s.read_outline(&index);
        s.fields = s.read_fields();
        Ok(s)
    }
    pub fn content(&self, page: usize) -> Vec<u8> {
        self.doc
            .get_page_content_with_limit(self.pages[page].id, MAX_STREAM)
            .unwrap_or_default()
    }
    pub fn text(&self, page: usize) -> Arc<PageText> {
        let Some(cell) = self.text.get(page) else {
            return Default::default();
        };
        cell.get_or_init(|| {
            let p = &self.pages[page];
            let none = Dictionary::new();
            let res = inherited(&self.doc, p.id, b"Resources")
                .and_then(|o| o.as_dict().ok())
                .unwrap_or(&none);
            Arc::new(PageText::new(scan::scan(
                &self.doc,
                &self.content(page),
                res,
                p.to_base,
            )))
        })
        .clone()
    }
    fn dest(&self, o: &Object, index: &HashMap<ObjectId, usize>, depth: u32) -> Option<usize> {
        let doc = &self.doc;
        let o = doc.dereference(o).ok()?.1;
        match o {
            Object::Array(a) => match a.first()? {
                Object::Reference(r) => index.get(r).copied(),
                Object::Integer(i) => usize::try_from(*i).ok(),
                _ => None,
            },
            Object::Dictionary(d) if depth < 4 => self.dest(d.get(b"D").ok()?, index, depth + 1),
            Object::Name(n) | Object::String(n, _) if depth < 4 => {
                let cat = doc.catalog().ok()?;
                if let Some(o) = dict(doc, cat, b"Dests").and_then(|d| d.get(n).ok()) {
                    return self.dest(o, index, depth + 1);
                }
                let tree = dict(doc, dict(doc, cat, b"Names")?, b"Dests")?;
                self.dest(name_tree(doc, tree, n, 0)?, index, depth + 1)
            }
            _ => None,
        }
    }
    fn read_jumps(&self, index: &HashMap<ObjectId, usize>) -> Vec<(usize, Rect, usize)> {
        let doc = &self.doc;
        let mut out = vec![];
        for (i, p) in self.pages.iter().enumerate() {
            for id in annots(doc, p.id) {
                let Ok(d) = doc.get_dictionary(id) else {
                    continue;
                };
                if name(doc, d, b"Subtype") != b"Link" || out.len() > 100_000 {
                    continue;
                }
                let to = d.get(b"Dest").ok().or_else(|| {
                    let a = dict(doc, d, b"A")?;
                    (name(doc, a, b"S") == b"GoTo")
                        .then(|| a.get(b"D").ok())
                        .flatten()
                });
                let r = numbers(doc, d, b"Rect");
                if let (Some(to), [a, b, c, e]) = (to.and_then(|o| self.dest(o, index, 0)), &r[..])
                {
                    let r = bounds(&[pt(*a, *b), pt(*c, *e)]);
                    out.push((i, map_rect(&p.to_base, r), to))
                }
            }
        }
        out
    }
    fn read_outline(&self, index: &HashMap<ObjectId, usize>) -> Vec<Mark> {
        let doc = &self.doc;
        let mut out = vec![];
        let root = doc
            .catalog()
            .ok()
            .and_then(|c| dict(doc, c, b"Outlines"))
            .and_then(|o| o.get(b"First").ok()?.as_reference().ok());
        let mut todo: Vec<(ObjectId, usize)> = root.map(|r| (r, 0)).into_iter().collect();
        let mut seen = HashSet::new();
        while let Some((id, depth)) = todo.pop() {
            if !seen.insert(id) || out.len() > 20_000 {
                continue;
            }
            let Ok(d) = doc.get_dictionary(id) else {
                continue;
            };
            let to = d.get(b"Dest").ok().or_else(|| {
                let a = dict(doc, d, b"A")?;
                (name(doc, a, b"S") == b"GoTo")
                    .then(|| a.get(b"D").ok())
                    .flatten()
            });
            out.push(Mark {
                title: string(doc, d, b"Title").unwrap_or_default(),
                depth: depth.min(12),
                page: to.and_then(|o| self.dest(o, index, 0)),
            });
            let link = |k: &[u8]| d.get(k).ok().and_then(|o| o.as_reference().ok());
            if let Some(n) = link(b"Next") {
                todo.push((n, depth))
            }
            if let Some(n) = link(b"First") {
                todo.push((n, depth + 1))
            }
        }
        out
    }
    /// Walks from a widget to its field for inherited keys.
    fn up<'a>(&'a self, d: &'a Dictionary, k: &[u8]) -> Option<&'a Object> {
        let mut d = d;
        for _ in 0..32 {
            if let Ok(o) = d.get_deref(k, &self.doc) {
                return Some(o);
            }
            d = dict(&self.doc, d, b"Parent")?;
        }
        None
    }
    fn read_fields(&self) -> Vec<Field> {
        let doc = &self.doc;
        let mut out = vec![];
        let form = doc.catalog().ok().and_then(|c| dict(doc, c, b"AcroForm"));
        let base_da = form.and_then(|f| string(doc, f, b"DA")).unwrap_or_default();
        for (pi, p) in self.pages.iter().enumerate() {
            for id in annots(doc, p.id) {
                let Ok(d) = doc.get_dictionary(id) else {
                    continue;
                };
                if name(doc, d, b"Subtype") != b"Widget" || out.len() > 50_000 {
                    continue;
                }
                let flags = |o: Option<&Object>| o.and_then(|o| o.as_i64().ok()).unwrap_or(0);
                let ff = flags(self.up(d, b"Ff"));
                let kind = match self.up(d, b"FT").and_then(|o| o.as_name().ok()) {
                    Some(b"Tx") => FieldKind::Text,
                    Some(b"Ch") if ff & 1 << 17 != 0 => FieldKind::Combo,
                    Some(b"Ch") => FieldKind::List,
                    Some(b"Btn") if ff & 1 << 16 != 0 => continue,
                    Some(b"Btn") if ff & 1 << 15 != 0 => FieldKind::Radio,
                    Some(b"Btn") => FieldKind::Check,
                    _ => continue,
                };
                // Kids without a name are widgets of their parent field.
                let mut field = id;
                let mut names = vec![];
                let mut at = id;
                for _ in 0..32 {
                    let Ok(x) = doc.get_dictionary(at) else { break };
                    if let Some(t) = string(doc, x, b"T") {
                        names.push(t);
                    }
                    let Some(up) = x.get(b"Parent").ok().and_then(|o| o.as_reference().ok()) else {
                        break;
                    };
                    if names.is_empty() {
                        field = up
                    }
                    at = up
                }
                names.reverse();
                let r = numbers(doc, d, b"Rect");
                let [a, b, c, e] = r[..] else { continue };
                let area = map_rect(
                    &p.to_base,
                    rect(a.min(c), b.min(e), (c - a).abs(), (e - b).abs()),
                );
                let on = dict(doc, d, b"AP")
                    .and_then(|a| dict(doc, a, b"N"))
                    .and_then(|n| {
                        n.iter()
                            .map(|x| x.0)
                            .find(|k| *k != b"Off")
                            .map(|k| String::from_utf8_lossy(k).into_owned())
                    })
                    .unwrap_or_else(|| "Yes".into());
                let text = |o: &Object| match doc.dereference(o).map(|x| x.1) {
                    Ok(Object::String(s, _)) => scan::pdf_text(s),
                    Ok(Object::Name(s)) => String::from_utf8_lossy(s).into_owned(),
                    Ok(Object::Stream(s)) => s
                        .get_plain_content_with_limit(1 << 20)
                        .map(|b| scan::pdf_text(&b))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let value = match self.up(d, b"V") {
                    Some(Object::Array(a)) => a.first().map(text).unwrap_or_default(),
                    Some(o) => text(o),
                    None => String::new(),
                };
                let options = match self.up(d, b"Opt") {
                    Some(Object::Array(a)) => a
                        .iter()
                        .take(5000)
                        .map(|o| match doc.dereference(o).map(|x| x.1) {
                            Ok(Object::Array(p)) if p.len() >= 2 => (text(&p[0]), text(&p[1])),
                            _ => (text(o), text(o)),
                        })
                        .collect(),
                    _ => vec![],
                };
                let da = match self.up(d, b"DA") {
                    Some(o) => text(o),
                    None => base_da.clone(),
                };
                let (size, color) = appearance(&da);
                out.push(Field {
                    field,
                    widget: id,
                    page: pi,
                    rect: area,
                    kind,
                    name: string(doc, d, b"TU").unwrap_or_else(|| names.join(".")),
                    value,
                    on,
                    options,
                    multiline: ff & 1 << 12 != 0,
                    password: ff & 1 << 13 != 0,
                    readonly: ff & 1 != 0 || flags(d.get(b"F").ok()) & 0x42 != 0,
                    editable: ff & 1 << 18 != 0,
                    comb: ff & 1 << 24 != 0,
                    max: flags(self.up(d, b"MaxLen")).clamp(0, 100_000) as usize,
                    size,
                    color,
                    align: match flags(self.up(d, b"Q")) {
                        1 => Align::Center,
                        2 => Align::Right,
                        _ => Align::Start,
                    },
                })
            }
        }
        out
    }
    /// Pages with the annotations we can edit.
    pub fn state(self: &Arc<Self>) -> Vec<Arc<Page>> {
        (0..self.pages.len())
            .map(|i| {
                let p = &self.pages[i];
                let mut page = Page {
                    src: Some((self.clone(), i)),
                    ..Page::blank(p.w, p.h)
                };
                for id in annots(&self.doc, p.id) {
                    if let Some(o) = self.object(p, id) {
                        if !o.native {
                            page.strip.push(id)
                        }
                        page.objs.push(Arc::new(o))
                    }
                }
                Arc::new(page)
            })
            .collect()
    }
    fn object(&self, p: &SrcPage, id: ObjectId) -> Option<Obj> {
        let doc = &self.doc;
        let d = doc.get_dictionary(id).ok()?;
        // Hidden and no-view annotations keep their state untouched.
        if d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) & 0x22 != 0 {
            return None;
        }
        let r = numbers(doc, d, b"Rect");
        let [a, b, c, e] = r[..] else { return None };
        let user = rect(a.min(c), b.min(e), (c - a).abs(), (e - b).abs());
        let area = map_rect(&p.to_base, user);
        let has_ap = dict(doc, d, b"AP").is_some_and(|a| a.has(b"N"));
        let contents = string(doc, d, b"Contents").unwrap_or_default();
        let mut o = self
            .ours(d, &contents, area)
            .or_else(|| self.foreign(p, d, contents, area))?;
        o.origin = Some(id);
        o.native = has_ap;
        // Links have no look of their own.
        if o.kind == Kind::Link {
            o.native = true
        }
        // A standard note icon is drawn by the viewer.
        if o.kind == Kind::Note {
            o.native = false
        }
        Some(o)
    }
    /// Reads the full object that Warraq stored, unless another program changed the annotation.
    fn ours(&self, d: &Dictionary, contents: &str, area: Rect) -> Option<Obj> {
        let doc = &self.doc;
        let s = string(doc, d, b"WarraqObj")?;
        let mut o: Obj = serde_json::from_str(&s).ok()?;
        let finite = [o.x, o.y, o.w, o.h, o.rot, o.width, o.style.size]
            .iter()
            .all(|v| v.is_finite());
        if !finite || o.style.size <= 0. {
            return None;
        }
        let b = shown_bounds(&o);
        let moved = (b.x - area.x).abs() + (b.y - area.y).abs() + (b.w - area.w).abs() > 3.;
        if moved || (!contents.is_empty() && contents != o.text && o.kind == Kind::Text) {
            return None;
        }
        o.id = uid();
        if o.kind == Kind::Image {
            o.asset = Some(Arc::new(self.asset(d)?))
        }
        Some(o)
    }
    fn asset(&self, d: &Dictionary) -> Option<Asset> {
        let doc = &self.doc;
        let n = dict(doc, d, b"AP")?.get_deref(b"N", doc).ok()?;
        let res = dict(doc, &n.as_stream().ok()?.dict, b"Resources")?;
        let x = dict(doc, res, b"XObject")?;
        let s = x.get_deref(b"Im0", doc).ok()?.as_stream().ok()?;
        let side = |k: &[u8]| num(doc, s.dict.get(k).ok()).map(|v| v as u32);
        let (w, h) = (side(b"Width")?, side(b"Height")?);
        if w == 0 || h == 0 || w as u64 * h as u64 > 100_000_000 {
            return None;
        }
        if s.filters().ok()?.last() == Some(&&b"DCTDecode"[..]) {
            return Some(Asset {
                bytes: s.content.clone(),
                jpeg: true,
                w,
                h,
            });
        }
        let rgb = s.get_plain_content_with_limit(1 << 29).ok()?;
        let alpha = s.dict.get_deref(b"SMask", doc).ok().and_then(|m| {
            m.as_stream()
                .ok()?
                .get_plain_content_with_limit(1 << 28)
                .ok()
        });
        let n = w as usize * h as usize;
        if rgb.len() < n * 3 {
            return None;
        }
        let mut px = Vec::with_capacity(n * 4);
        for i in 0..n {
            let a = alpha
                .as_ref()
                .and_then(|a| a.get(i))
                .copied()
                .unwrap_or(255);
            let k = |v: u8| (v as u32 * a as u32 / 255) as u8;
            px.extend([k(rgb[i * 3 + 2]), k(rgb[i * 3 + 1]), k(rgb[i * 3]), a]);
        }
        let bytes = warraq_ui::gfx::gfx().encode(w, h, &px, false).ok()?;
        Some(Asset {
            bytes,
            jpeg: false,
            w,
            h,
        })
    }
    fn foreign(&self, p: &SrcPage, d: &Dictionary, contents: String, area: Rect) -> Option<Obj> {
        let doc = &self.doc;
        let sub = name(doc, d, b"Subtype");
        let base = |x: f32, y: f32| apply(&p.to_base, pt(x, y));
        let color = |k: &[u8]| match numbers(doc, d, k)[..] {
            [g] => Some(Color {
                r: g,
                g,
                b: g,
                a: 1.,
            }),
            [r, g, b] => Some(Color { r, g, b, a: 1. }),
            _ => None,
        };
        let width = dict(doc, d, b"BS")
            .and_then(|b| num(doc, b.get(b"W").ok()))
            .or_else(|| numbers(doc, d, b"Border").get(2).copied())
            .unwrap_or(1.);
        let mut o = Obj::new(Kind::Rect, area);
        o.color = color(b"C").unwrap_or(Color::BLACK);
        o.width = width;
        o.opacity = num(doc, d.get(b"CA").ok()).unwrap_or(1.).clamp(0., 1.);
        match &sub[..] {
            b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly" => {
                o.kind = match sub[0] {
                    b'H' => Kind::Highlight,
                    b'U' => Kind::Underline,
                    b'S' if sub[1] == b't' => Kind::Strike,
                    _ => return None,
                };
                let q = numbers(doc, d, b"QuadPoints");
                let rects: Vec<Rect> = q
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|q| {
                        bounds(&[
                            base(q[0], q[1]),
                            base(q[2], q[3]),
                            base(q[4], q[5]),
                            base(q[6], q[7]),
                        ])
                    })
                    .collect();
                let b = rects.iter().copied().reduce(|a, b| a.union(&b))?;
                o.set_rect(b);
                o.rects = rects.iter().map(|r| r.offset(-b.x, -b.y).into()).collect();
                o.text = contents
            }
            b"Ink" => {
                o.kind = Kind::Ink;
                let Ok(Object::Array(l)) = d.get_deref(b"InkList", doc) else {
                    return None;
                };
                let strokes: Vec<Vec<Point>> = l
                    .iter()
                    .filter_map(|s| {
                        let a = doc.dereference(s).ok()?.1.as_array().ok()?;
                        let v: Vec<f32> = a.iter().filter_map(|o| num(doc, Some(o))).collect();
                        Some(
                            v.as_chunks::<2>()
                                .0
                                .iter()
                                .map(|q| base(q[0], q[1]))
                                .collect(),
                        )
                    })
                    .filter(|v: &Vec<Point>| !v.is_empty())
                    .collect();
                if strokes.is_empty() {
                    return None;
                }
                o.set_paths(&strokes)
            }
            b"Square" | b"Circle" => {
                o.kind = if sub == b"Square" {
                    Kind::Rect
                } else {
                    Kind::Ellipse
                };
                o.fill = color(b"IC")
            }
            b"Line" => {
                let l = numbers(doc, d, b"L");
                let [a, b, c, e] = l[..] else { return None };
                let ends = match d.get_deref(b"LE", doc) {
                    Ok(Object::Array(a)) => a
                        .iter()
                        .map(|o| o.as_name().is_ok_and(|n| n != b"None"))
                        .collect(),
                    _ => vec![],
                };
                let mut pts = vec![base(a, b), base(c, e)];
                if ends.first() == Some(&true) && ends.get(1) != Some(&true) {
                    pts.reverse()
                }
                o.kind = if ends.iter().any(|e| *e) {
                    Kind::Arrow
                } else {
                    Kind::Line
                };
                o.set_paths(&[pts])
            }
            b"FreeText" => {
                o.kind = Kind::Text;
                let da = string(doc, d, b"DA").unwrap_or_default();
                let (size, c) = appearance(&da);
                o.text = contents.replace("\r\n", "\n").replace('\r', "\n");
                o.style.size = if size > 0. { size } else { 12. };
                o.style.color = c;
                o.style.align = match num(doc, d.get(b"Q").ok()) {
                    Some(1.) => Align::Center,
                    Some(2.) => Align::Right,
                    _ => Align::Start,
                };
                o.color = Color::BLACK
            }
            b"Text" => {
                o.kind = Kind::Note;
                o.text = contents;
                (o.w, o.h) = (20., 20.);
                o.color = color(b"C").unwrap_or(rgb(0xffd54a))
            }
            b"Link" => {
                o.kind = Kind::Link;
                let a = dict(doc, d, b"A")?;
                if name(doc, a, b"S") != b"URI" {
                    return None;
                }
                o.url = string(doc, a, b"URI")?
            }
            _ => return None,
        }
        Some(o)
    }
}
/// The annotation rectangle we write for an object.
pub fn shown_bounds(o: &Obj) -> Rect {
    map_rect(&o.matrix(), form_box(o))
}
/// Appearance box in local space with room for strokes that reach past the object's box.
pub fn form_box(o: &Obj) -> Rect {
    let pad = match o.kind {
        Kind::Arrow => (o.width * 2.5).max(6.),
        Kind::Line | Kind::Ink | Kind::Sign => o.width / 2. + 1.,
        Kind::Text => o.style.size * 0.35,
        _ => 0.,
    };
    rect(-pad, -pad, o.w + pad * 2., o.h + pad * 2.)
}
fn name_tree<'a>(
    doc: &'a Document,
    d: &'a Dictionary,
    key: &[u8],
    depth: u32,
) -> Option<&'a Object> {
    if depth > 24 {
        return None;
    }
    if let Ok(Object::Array(n)) = d.get_deref(b"Names", doc) {
        return n
            .as_chunks::<2>()
            .0
            .iter()
            .find(|c| {
                doc.dereference(&c[0])
                    .is_ok_and(|k| k.1.as_str().is_ok_and(|s| s == key))
            })
            .map(|c| &c[1]);
    }
    let kids = d.get_deref(b"Kids", doc).ok()?.as_array().ok()?;
    kids.iter().find_map(|k| {
        let k = doc.dereference(k).ok()?.1.as_dict().ok()?;
        if let Ok(Object::Array(l)) = k.get_deref(b"Limits", doc) {
            let s = |i: usize| l.get(i).and_then(|o| o.as_str().ok());
            if s(0).is_some_and(|a| key < a) || s(1).is_some_and(|b| key > b) {
                return None;
            }
        }
        name_tree(doc, k, key, depth + 1)
    })
}
/// Indirect annotations of a page.
pub fn annots(doc: &Document, page: ObjectId) -> Vec<ObjectId> {
    let Ok(d) = doc.get_dictionary(page) else {
        return vec![];
    };
    match d.get_deref(b"Annots", doc) {
        Ok(Object::Array(a)) => a
            .iter()
            .take(50_000)
            .filter_map(|o| o.as_reference().ok())
            .collect(),
        _ => vec![],
    }
}
/// Font size and colour from a default appearance string.
fn appearance(da: &str) -> (f32, Color) {
    let (mut size, mut color) = (0., Color::BLACK);
    for op in scan::ops(da.as_bytes()) {
        let v: Vec<f32> = op
            .args
            .iter()
            .filter_map(|t| match t {
                scan::Tok::Num(v) => Some(*v),
                _ => None,
            })
            .collect();
        match (&op.name[..], &v[..]) {
            (b"Tf", [s]) => size = s.clamp(0., 500.),
            (b"g", [g]) => {
                color = Color {
                    r: *g,
                    g: *g,
                    b: *g,
                    a: 1.,
                }
            }
            (b"rg", [r, g, b]) => {
                color = Color {
                    r: *r,
                    g: *g,
                    b: *b,
                    a: 1.,
                }
            }
            _ => {}
        }
    }
    (size, color)
}
