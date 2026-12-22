//! Lossless page-tree operations. Never render page content into the output.
use lopdf::{Document, LoadOptions, Object, ObjectId};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

const LIMIT: usize = 128 << 20;
const MAX_PAGES: usize = 20_000;
const ATTRS: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

struct Output(Vec<u8>);
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(io::Error::other("large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn rewrite(source: &Path, order: &[(usize, i32)]) -> Result<Vec<u8>, String> {
    if order.is_empty() || order.len() > MAX_PAGES {
        return Err("range".into());
    }
    let mut bytes = Vec::new();
    let file = File::open(source).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > LIMIT as u64 {
        return Err("large".into());
    }
    file.take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("large".into());
    }
    let options = LoadOptions {
        strict: true,
        max_decompressed_size: Some(16 << 20),
        ..Default::default()
    };
    let mut doc = Document::load_mem_with_options(&bytes, options).map_err(|_| "invalid")?;
    drop(bytes);
    if doc.was_encrypted()
        || doc.trailer.has(b"Encrypt")
        || doc.objects.len() > 250_000
        || doc.max_id > 1_000_000
    {
        return Err("unsupported".into());
    }
    let catalog = doc.catalog().map_err(|_| "invalid")?;
    // These can encode page indices, reading order or document-level signatures.
    let excluded: &[&[u8]] = &[
        b"AcroForm",
        b"Perms",
        b"StructTreeRoot",
        b"PageLabels",
        b"Threads",
        b"OpenAction",
        b"AA",
        b"Collection",
    ];
    if excluded.iter().any(|k| catalog.has(k))
        || doc.objects.values().any(|o| {
            o.as_dict().is_ok_and(|d| {
                d.has_type(b"Sig") || d.has(b"ByteRange") || d.has_type(b"DocTimeStamp")
            })
        })
    {
        return Err("unsupported".into());
    }
    let root = catalog
        .get(b"Pages")
        .and_then(Object::as_reference)
        .map_err(|_| "invalid")?;
    let mut tree = Tree::default();
    tree.collect(&mut doc, root, None, [None; 4], 0)
        .ok_or("invalid")?;
    let mut kids = Vec::with_capacity(order.len());
    for &(index, delta) in order {
        let &id = tree.pages.get(index).ok_or("range")?;
        if !tree.seen.remove(&id) || delta % 90 != 0 {
            return Err("range".into());
        }
        let page = doc.get_dictionary(id).map_err(|_| "invalid")?;
        let angle = if page.has(b"Rotate") {
            page.get_deref(b"Rotate", &doc)
                .and_then(Object::as_i64)
                .map_err(|_| "invalid")?
                .rem_euclid(360)
        } else {
            0
        };
        if angle % 90 != 0 {
            return Err("invalid".into());
        }
        let page = doc.get_dictionary_mut(id).map_err(|_| "invalid")?;
        page.set("Parent", root);
        page.set("Rotate", (angle + i64::from(delta)).rem_euclid(360));
        kids.push(Object::Reference(id));
    }
    let pages = doc.get_dictionary_mut(root).map_err(|_| "invalid")?;
    pages.set("Count", kids.len() as i64);
    pages.set("Kids", Object::Array(kids));
    tree.seen.remove(&root);
    doc.prune_objects();
    // A bookmark or annotation pointing at a removed page would leave a
    // dangling destination or retain that page's contents. Refuse the copy.
    if tree.seen.iter().any(|id| doc.has_object(*id))
        || doc
            .traverse_objects(|_| {})
            .iter()
            .any(|id| !doc.has_object(*id))
    {
        return Err("unsupported".into());
    }
    let mut output = Output(Vec::new());
    doc.save_to(&mut output).map_err(|e| e.to_string())?;
    Ok(output.0)
}

#[derive(Default)]
struct Tree {
    seen: HashSet<ObjectId>,
    pages: Vec<ObjectId>,
}
impl Tree {
    fn collect(
        &mut self,
        doc: &mut Document,
        id: ObjectId,
        parent: Option<ObjectId>,
        mut attrs: [Option<ObjectId>; 4],
        depth: usize,
    ) -> Option<()> {
        if depth > 48 || self.seen.len() >= 2 * MAX_PAGES || !self.seen.insert(id) {
            return None;
        }
        let d = doc.objects.get(&id)?.as_dict().ok()?;
        if d.get(b"Parent").and_then(Object::as_reference).ok() != parent {
            return None;
        }
        if d.has_type(b"Page") {
            if parent.is_none() || self.pages.len() >= MAX_PAGES {
                return None;
            }
            let page = doc.get_dictionary_mut(id).ok()?;
            for (key, value) in ATTRS.into_iter().zip(attrs) {
                if let Some(value) = value.filter(|_| !page.has(key)) {
                    page.set(key, value)
                }
            }
            if !page.has(b"MediaBox") {
                return None;
            }
            self.pages.push(id);
            return Some(());
        }
        if !d.has_type(b"Pages") {
            return None;
        }
        let expected = usize::try_from(d.get_deref(b"Count", doc).ok()?.as_i64().ok()?).ok()?;
        let children = d.get_deref(b"Kids", doc).ok()?.as_array().ok()?;
        if expected > MAX_PAGES || children.len() > MAX_PAGES {
            return None;
        }
        let kids = children
            .iter()
            .map(Object::as_reference)
            .collect::<lopdf::Result<Vec<_>>>()
            .ok()?;
        // Share inherited resources via indirect references instead of copying
        // a large resource dictionary once per leaf when flattening the tree.
        for (key, slot) in ATTRS.into_iter().zip(&mut attrs) {
            if let Some(value) = doc.get_dictionary_mut(id).ok()?.remove(key) {
                *slot = Some(match value {
                    Object::Reference(r) => r,
                    other => doc.add_object(other),
                });
            }
        }
        let before = self.pages.len();
        for kid in kids {
            self.collect(doc, kid, Some(id), attrs, depth + 1)?;
        }
        (self.pages.len() - before == expected).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> std::path::PathBuf {
        Path::new(file!())
            .parent()
            .unwrap()
            .join("../../assets/field-notes.pdf")
    }
    #[test]
    fn vector_copy_reopens() {
        let source = sample();
        let original = Document::load(&source).unwrap();
        let bytes = rewrite(&source, &[(2, -90), (0, 180)]).unwrap();
        let copy = Document::load_mem(&bytes).unwrap();
        let pages = copy.get_pages();
        assert_eq!(pages.len(), 2);
        for (dst, src, angle) in [(1, 3, 270), (2, 1, 180)] {
            let id = pages[&dst];
            assert_eq!(
                copy.get_dictionary(id)
                    .unwrap()
                    .get(b"Rotate")
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                angle
            );
            assert_eq!(
                copy.get_page_content(id),
                original.get_page_content(original.get_pages()[&src])
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let output = tmp.path().join("copy.pdf");
        std::fs::write(&output, bytes).unwrap();
        let win = crate::pdf::open(&output).unwrap();
        assert_eq!(win.len(), 2);
        assert!(win.render(0, 400).unwrap().height < 400);
        assert!(win.render(1, 400).unwrap().height > 400);
    }
    #[test]
    fn inherited_rotation_and_unsupported_structures() {
        let mut doc = Document::load(sample()).unwrap();
        let root = doc
            .catalog()
            .unwrap()
            .get(b"Pages")
            .unwrap()
            .as_reference()
            .unwrap();
        doc.get_dictionary_mut(root).unwrap().set("Rotate", 90);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("inherited.pdf");
        doc.save(&path).unwrap();
        let bytes = rewrite(&path, &[(0, -90)]).unwrap();
        let copy = Document::load_mem(&bytes).unwrap();
        let page = copy.get_dictionary(copy.get_pages()[&1]).unwrap();
        assert_eq!(page.get(b"Rotate").unwrap().as_i64().unwrap(), 0);
        let signature =
            doc.add_object(lopdf::dictionary! {"Type"=>"Sig","ByteRange"=>Object::Array(vec![])});
        doc.save(&path).unwrap();
        assert_eq!(rewrite(&path, &[(0, 0)]).unwrap_err(), "unsupported");
        doc.objects.remove(&signature);
        doc.get_dictionary_mut(root)
            .unwrap()
            .set("Kids", Object::Array(vec![root.into()]));
        doc.save(&path).unwrap();
        assert!(rewrite(&path, &[(0, 0)]).is_err());
    }

    #[test]
    fn rejects_bad_operations() {
        let source = sample();
        for bad in [&[][..], &[(0, 0), (0, 90)], &[(0, 45)], &[(3, 0)]] {
            assert!(rewrite(&source, bad).is_err())
        }
    }
}
