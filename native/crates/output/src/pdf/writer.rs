//! PDF syntax: objects, streams, cross-reference table and content buffers.
use flate2::{write::ZlibEncoder, Compression};
use std::{collections::BTreeSet, fmt::Write as _, io::Write as _};

pub struct Writer {
    pub out: Vec<u8>,
    offsets: Vec<usize>,
}
impl Writer {
    pub fn new() -> Writer {
        Writer {
            // The binary comment tells transfer tools that this is not text.
            out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(),
            offsets: vec![0],
        }
    }
    /// Reserves an object number.
    pub fn alloc(&mut self) -> u32 {
        self.offsets.push(0);
        self.offsets.len() as u32 - 1
    }
    pub fn object(&mut self, id: u32, body: &str) {
        self.offsets[id as usize] = self.out.len();
        let _ = write!(self.out, "{id} 0 obj\n{body}\nendobj\n");
    }
    pub fn add(&mut self, body: &str) -> u32 {
        let id = self.alloc();
        self.object(id, body);
        id
    }
    /// `dict` holds the entries other than Length and Filter.
    pub fn stream(&mut self, id: u32, dict: &str, data: &[u8]) {
        let z = deflate(data);
        self.encoded(id, &format!("{dict}/Filter/FlateDecode"), &z)
    }
    pub fn encoded(&mut self, id: u32, dict: &str, data: &[u8]) {
        self.offsets[id as usize] = self.out.len();
        let _ = write!(
            self.out,
            "{id} 0 obj\n<<{dict}/Length {}>>\nstream\n",
            data.len()
        );
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }
    pub fn finish(mut self, root: u32, info: u32, id: u128) -> Vec<u8> {
        let at = self.out.len();
        let n = self.offsets.len();
        let _ = write!(self.out, "xref\n0 {n}\n0000000000 65535 f \n");
        for o in &self.offsets[1..] {
            debug_assert!(*o > 0, "object never written");
            let _ = writeln!(self.out, "{o:010} 00000 n ");
        }
        let _ = write!(
            self.out,
            "trailer\n<</Size {n}/Root {root} 0 R/Info {info} 0 R/ID[<{id:032X}><{id:032X}>]>>\nstartxref\n{at}\n%%EOF\n"
        );
        self.out
    }
}
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::with_capacity(data.len() / 3), Compression::default());
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}
/// Appends a number with up to `places` decimals and a trailing space.
pub fn num_to(s: &mut String, v: f64, places: u32) {
    let k = 10i64.pow(places);
    let v = if v.is_finite() {
        v.clamp(-1e9, 1e9)
    } else {
        0.
    };
    let i = (v * k as f64).round() as i64;
    if i < 0 {
        s.push('-')
    }
    let i = i.abs();
    let _ = write!(s, "{}", i / k);
    let mut f = i % k;
    if f > 0 {
        let mut w = places as usize;
        while f % 10 == 0 {
            f /= 10;
            w -= 1;
        }
        let _ = write!(s, ".{f:0w$}");
    }
    s.push(' ')
}
pub fn num(s: &mut String, v: f32) {
    num_to(s, v as f64, 3)
}
pub fn nums(v: &[f32], places: u32) -> String {
    let mut s = String::new();
    for x in v {
        num_to(&mut s, *x as f64, places)
    }
    s
}
/// Text string as UTF-16 with a byte order mark, readable for every script.
pub fn text(s: &str) -> String {
    let mut o = String::from("<FEFF");
    hex16(&mut o, s);
    o.push('>');
    o
}
pub fn hex16(o: &mut String, s: &str) {
    for u in s.encode_utf16() {
        let _ = write!(o, "{u:04X}");
    }
}
/// Named resources a content stream uses: F font, X object, G state, P pattern.
#[derive(Default)]
pub struct Resources(BTreeSet<(char, u32)>);
impl Resources {
    pub fn add(&mut self, kind: char, id: u32) {
        self.0.insert((kind, id));
    }
    pub fn dict(&self) -> String {
        let mut s = String::from("<<");
        for (k, name) in [
            ('F', "Font"),
            ('G', "ExtGState"),
            ('P', "Pattern"),
            ('X', "XObject"),
        ] {
            let mut any = false;
            for (_, id) in self.0.iter().filter(|r| r.0 == k) {
                if !any {
                    let _ = write!(s, "/{name}<<");
                    any = true
                }
                let _ = write!(s, "/{k}{id} {id} 0 R");
            }
            if any {
                s.push_str(">>")
            }
        }
        s.push_str(">>");
        s
    }
}
/// Graphics state parameters that are only written when they change.
#[derive(Clone, Copy)]
pub enum Slot {
    Fill,
    Stroke,
    State,
    Width,
    Cap,
    Join,
    Miter,
    Dash,
    Font,
}
#[derive(Default)]
pub struct Buffer {
    pub s: String,
    pub res: Resources,
    state: [String; 9],
    saved: Vec<[String; 9]>,
}
impl Buffer {
    pub fn set(&mut self, slot: Slot, op: String) {
        let old = &mut self.state[slot as usize];
        if *old != op {
            self.s.push_str(&op);
            self.s.push('\n');
            *old = op
        }
    }
    /// No transparency state was selected yet, so the PDF default applies.
    pub fn plain(&self) -> bool {
        self.state[Slot::State as usize].is_empty()
    }
    pub fn save(&mut self) {
        self.s.push_str("q\n");
        self.saved.push(self.state.clone())
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.saved.pop() {
            self.s.push_str("Q\n");
            self.state = s
        }
    }
    pub fn finish(mut self) -> (String, Resources) {
        while !self.saved.is_empty() {
            self.restore()
        }
        (self.s, self.res)
    }
}

#[test]
fn numbers() {
    let f = |v, p| {
        let mut s = String::new();
        num_to(&mut s, v, p);
        s
    };
    assert_eq!(f(-1.05, 3), "-1.05 ");
    assert_eq!(f(0.004, 3), "0.004 ");
    assert_eq!(f(12.0, 3), "12 ");
    assert_eq!(f(f64::NAN, 3), "0 ");
    assert_eq!(f(0.99999, 3), "1 ");
}
