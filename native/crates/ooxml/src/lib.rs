//! Office package reading and writing with size limits, plus a small XML tree that keeps what it does not know.
use quick_xml::{
    events::{BytesCData, BytesRef, Event},
    Reader,
};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read, Write},
};
/// Total decompressed bytes accepted from one file.
pub const MAX_TOTAL: u64 = 1 << 30;
pub const MAX_PART: u64 = 512 << 20;
/// Parts by path without a leading slash, for example `word/document.xml`.
#[derive(Clone, Debug, Default)]
pub struct Package {
    pub parts: BTreeMap<String, Vec<u8>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rel {
    pub id: String,
    /// Last segment of the relationship type, for example `image`.
    pub kind: String,
    pub full_kind: String,
    /// Package path for internal targets, the raw URL for external ones.
    pub target: String,
    pub external: bool,
}
impl Package {
    pub fn read(bytes: &[u8]) -> Result<Package, String> {
        if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
            return Err("encrypted or legacy Office file".into());
        }
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        if z.len() > 60_000 {
            return Err("too many parts".into());
        }
        let mut total = 0;
        let mut parts = BTreeMap::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            if f.is_dir() {
                continue;
            }
            let name = f
                .name()
                .map_err(|e| e.to_string())?
                .trim_start_matches('/')
                .replace('\\', "/");
            let mut v = Vec::new();
            (&mut f)
                .take(MAX_PART + 1)
                .read_to_end(&mut v)
                .map_err(|e| e.to_string())?;
            total += v.len() as u64;
            if v.len() as u64 > MAX_PART || total > MAX_TOTAL {
                return Err("file expands beyond the size limit".into());
            }
            parts.insert(name, v);
        }
        Ok(Package { parts })
    }
    pub fn write(&self) -> Result<Vec<u8>, String> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let stored = |n: &str| {
            n == "mimetype"
                || [".png", ".jpg", ".jpeg", ".gif", ".mp4", ".webp"]
                    .iter()
                    .any(|e| n.to_ascii_lowercase().ends_with(e))
        };
        let mut put = |n: &str, d: &[u8]| -> Result<(), String> {
            let o = zip::write::SimpleFileOptions::default().compression_method(if stored(n) {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            });
            z.start_file(n, o).map_err(|e| e.to_string())?;
            z.write_all(d).map_err(|e| e.to_string())
        };
        // Readers expect the content types first, and OpenDocument its type.
        let first = ["mimetype", "[Content_Types].xml"];
        for n in first {
            if let Some(d) = self.parts.get(n) {
                put(n, d)?
            }
        }
        for (n, d) in &self.parts {
            if !first.contains(&n.as_str()) {
                put(n, d)?
            }
        }
        z.finish()
            .map(Cursor::into_inner)
            .map_err(|e| e.to_string())
    }
    /// Case-insensitive lookup, since some producers vary part name case.
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.parts
            .get(path)
            .or_else(|| {
                self.parts
                    .iter()
                    .find(|p| p.0.eq_ignore_ascii_case(path))
                    .map(|p| p.1)
            })
            .map(|v| v.as_slice())
    }
    pub fn xml(&self, path: &str) -> Option<Node> {
        parse(self.get(path)?).ok()
    }
    pub fn set(&mut self, path: &str, data: impl Into<Vec<u8>>) {
        self.parts.insert(path.into(), data.into());
    }
    pub fn rels(&self, part: &str) -> Vec<Rel> {
        let Some(x) = self.xml(&rels_path(part)) else {
            return vec![];
        };
        let dir = part.rsplit_once('/').map_or("", |p| p.0);
        x.elements()
            .filter(|n| n.is("Relationship"))
            .map(|n| {
                let external = n.attr("TargetMode") == Some("External");
                let t = n.attr("Target").unwrap_or("");
                let kind = n.attr("Type").unwrap_or("");
                Rel {
                    id: n.attr("Id").unwrap_or("").into(),
                    kind: kind.rsplit('/').next().unwrap_or("").into(),
                    full_kind: kind.into(),
                    target: if external { t.into() } else { resolve(dir, t) },
                    external,
                }
            })
            .collect()
    }
    /// Path of the main document part.
    pub fn main_part(&self) -> Option<String> {
        self.rels("")
            .into_iter()
            .find(|r| r.kind == "officeDocument")
            .map(|r| r.target)
    }
}
pub fn rels_path(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((d, f)) => format!("{d}/_rels/{f}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}
/// Joins a relationship target to a folder. `..` cannot leave the package.
pub fn resolve(dir: &str, target: &str) -> String {
    let mut v: Vec<&str> = if target.starts_with('/') {
        vec![]
    } else {
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for s in target.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            s => v.push(s),
        }
    }
    v.join("/")
}
/// Relative target from the folder of `part` to `path`.
pub fn relative(part: &str, path: &str) -> String {
    let from: Vec<&str> = part.split('/').collect();
    let to: Vec<&str> = path.split('/').collect();
    let common = from[..from.len() - 1]
        .iter()
        .zip(&to)
        .take_while(|(a, b)| a == b)
        .count();
    let mut v = vec![".."; from.len() - 1 - common];
    v.extend(&to[common..]);
    v.join("/")
}
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Node(Node),
    Text(String),
}
/// An element with its original prefixed name. Match local names with [`Node::is`].
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Content>,
}
pub fn el(name: &str) -> Node {
    Node {
        name: name.into(),
        ..Default::default()
    }
}
fn local(s: &str) -> &str {
    s.rsplit_once(':').map_or(s, |p| p.1)
}
impl Node {
    pub fn local(&self) -> &str {
        local(&self.name)
    }
    pub fn is(&self, name: &str) -> bool {
        local(&self.name) == name
    }
    /// Exact prefixed match first, then by local name.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.0 == name)
            .or_else(|| {
                if name.contains(':') {
                    None
                } else {
                    self.attrs.iter().find(|a| local(&a.0) == name)
                }
            })
            .map(|a| a.1.as_str())
    }
    pub fn num(&self, name: &str) -> Option<f64> {
        self.attr(name)?
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
    }
    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Node> {
        self.children.iter().filter_map(|c| match c {
            Content::Node(n) => Some(n),
            _ => None,
        })
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|n| n.is(name))
    }
    pub fn child_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.children.iter_mut().find_map(|c| match c {
            Content::Node(n) if n.is(name) => Some(n),
            _ => None,
        })
    }
    /// Follows local names, for example `path(&["pPr", "jc"])`.
    pub fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |n, k| n.child(k))
    }
    /// `val` attribute of a child, the usual OOXML property form.
    pub fn val(&self, name: &str) -> Option<&str> {
        self.child(name)?.attr("val")
    }
    /// On/off property: absent = None, present without value = true.
    pub fn flag(&self, name: &str) -> Option<bool> {
        let n = self.child(name)?;
        Some(!matches!(n.attr("val"), Some("0" | "false" | "off")))
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        self.collect_text(&mut s);
        s
    }
    fn collect_text(&self, s: &mut String) {
        for c in &self.children {
            match c {
                Content::Text(t) => s.push_str(t),
                Content::Node(n) => n.collect_text(s),
            }
        }
    }
    /// First descendant with a local name, depth first.
    pub fn find(&self, name: &str) -> Option<&Node> {
        self.elements()
            .find_map(|n| if n.is(name) { Some(n) } else { n.find(name) })
    }
    pub fn with(mut self, k: &str, v: impl std::fmt::Display) -> Node {
        self.set(k, v);
        self
    }
    pub fn set(&mut self, k: &str, v: impl std::fmt::Display) {
        let v = v.to_string();
        match self.attrs.iter_mut().find(|a| a.0 == k) {
            Some(a) => a.1 = v,
            None => self.attrs.push((k.into(), v)),
        }
    }
    pub fn nest(mut self, n: Node) -> Node {
        self.children.push(Content::Node(n));
        self
    }
    pub fn push(&mut self, n: Node) {
        self.children.push(Content::Node(n))
    }
    pub fn nest_text(mut self, s: impl Into<String>) -> Node {
        self.children.push(Content::Text(s.into()));
        self
    }
    pub fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            escape(v, out, true);
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for c in &self.children {
            match c {
                Content::Node(n) => n.write(out),
                Content::Text(t) => escape(t, out, false),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
    /// Complete part with the XML declaration.
    pub fn document(&self) -> Vec<u8> {
        let mut s =
            String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n");
        self.write(&mut s);
        s.into_bytes()
    }
}
/// Escapes markup and drops characters XML 1.0 forbids.
pub fn escape(s: &str, out: &mut String, attr: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' | '\t' | '\r' if attr => out.push_str(&format!("&#{};", c as u32)),
            '\r' => out.push_str("&#13;"),
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}
/// Resolves predefined and numeric references only, so entity expansion is impossible.
pub fn entity(r: &BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    match &r[..] {
        b"amp" => "&",
        b"lt" => "<",
        b"gt" => ">",
        b"quot" => "\"",
        b"apos" => "'",
        _ => "",
    }
    .into()
}
/// Decodes UTF-16 parts, which some producers write.
pub fn utf8(bytes: &[u8]) -> Result<std::borrow::Cow<'_, str>, String> {
    let wide = |f: fn([u8; 2]) -> u16, b: &[u8]| {
        String::from_utf16_lossy(
            &b.as_chunks::<2>()
                .0
                .iter()
                .map(|c| f(*c))
                .collect::<Vec<_>>(),
        )
    };
    match bytes {
        [0xff, 0xfe, b @ ..] => Ok(wide(u16::from_le_bytes, b).into()),
        [0xfe, 0xff, b @ ..] => Ok(wide(u16::from_be_bytes, b).into()),
        [0xef, 0xbb, 0xbf, b @ ..] | b => std::str::from_utf8(b)
            .map(Into::into)
            .map_err(|e| e.to_string()),
    }
}
/// Parses a part. Rejects DTDs and nesting deeper than 512 levels.
/// Whitespace-only text is kept only inside elements named `t`, `delText`, `v`, `f` or with `xml:space="preserve"`.
pub fn parse(bytes: &[u8]) -> Result<Node, String> {
    let s = utf8(bytes)?;
    let mut r = Reader::from_str(&s);
    let mut stack: Vec<Node> = vec![el("")];
    let push_text = |stack: &mut Vec<Node>, t: &str| {
        let n = stack.last_mut().unwrap();
        if let Some(Content::Text(p)) = n.children.last_mut() {
            p.push_str(t)
        } else {
            n.children.push(Content::Text(t.into()))
        }
    };
    let node = |b: &quick_xml::events::BytesStart| -> Result<Node, String> {
        let mut n = el(std::str::from_utf8(b.name().as_ref()).map_err(|e| e.to_string())?);
        for a in b.attributes().with_checks(false) {
            let a = a.map_err(|e| e.to_string())?;
            n.attrs.push((
                String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                a.unescape_value().map_err(|e| e.to_string())?.into_owned(),
            ))
        }
        Ok(n)
    };
    let tidy = |n: &mut Node| {
        let keep = matches!(n.local(), "t" | "delText" | "v" | "f" | "instrText")
            || n.attr("xml:space") == Some("preserve");
        if !keep {
            n.children
                .retain(|c| !matches!(c, Content::Text(t) if t.trim_ascii().is_empty()))
        }
    };
    loop {
        match r.read_event().map_err(|e| e.to_string())? {
            Event::Start(b) => {
                if stack.len() > 512 {
                    return Err("XML is nested too deeply".into());
                }
                stack.push(node(&b)?)
            }
            Event::Empty(b) => {
                let n = node(&b)?;
                stack.last_mut().unwrap().push(n)
            }
            Event::End(_) => {
                let mut n = stack.pop().unwrap();
                tidy(&mut n);
                stack.last_mut().ok_or("unbalanced XML")?.push(n)
            }
            Event::Text(t) => push_text(&mut stack, &t.decode().map_err(|e| e.to_string())?),
            Event::GeneralRef(e) => push_text(&mut stack, &entity(&e)),
            Event::CData(c) => {
                let c: BytesCData = c;
                push_text(&mut stack, &c.decode().map_err(|e| e.to_string())?)
            }
            Event::DocType(_) => return Err("DTDs are not allowed".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if stack.len() != 1 {
        return Err("truncated XML".into());
    }
    stack
        .pop()
        .unwrap()
        .children
        .into_iter()
        .find_map(|c| match c {
            Content::Node(n) => Some(n),
            _ => None,
        })
        .ok_or_else(|| "no root element".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xml_round_trip() {
        let src = "<w:p xmlns:w=\"x\"><w:r w:a=\"1 &amp; &quot;2&quot;\"><w:t xml:space=\"preserve\"> وَ &lt;b&#33; </w:t></w:r><w:b w:val=\"0\"/></w:p>";
        let n = parse(src.as_bytes()).unwrap();
        assert_eq!(n.path(&["r", "t"]).unwrap().text(), " وَ <b! ");
        assert_eq!(n.child("r").unwrap().attr("a"), Some("1 & \"2\""));
        assert_eq!(n.flag("b"), Some(false));
        assert_eq!(parse(&n.document()).unwrap(), n);
        assert!(parse(b"<!DOCTYPE a [<!ENTITY x 'y'>]><a>&x;</a>").is_err());
        assert!(parse("<a>".repeat(600).as_bytes()).is_err());
        assert!(parse(b"<a><b></a>").is_err());
    }
    #[test]
    fn packages_and_paths() {
        assert_eq!(resolve("ppt/slides", "../media/a.png"), "ppt/media/a.png");
        assert_eq!(resolve("ppt", "../../../x"), "x");
        assert_eq!(
            relative("ppt/slides/s.xml", "ppt/media/a.png"),
            "../media/a.png"
        );
        let mut p = Package::default();
        p.set("_rels/.rels", "<Relationships><Relationship Id=\"r1\" Type=\"http://x/officeDocument\" Target=\"/word/document.xml\"/></Relationships>");
        p.set("[Content_Types].xml", "<Types/>");
        p.set("word/document.xml", "<a/>");
        let q = Package::read(&p.write().unwrap()).unwrap();
        assert_eq!(q.main_part().as_deref(), Some("word/document.xml"));
        assert_eq!(q.parts, p.parts);
        assert!(Package::read(b"PK").is_err());
    }
}
