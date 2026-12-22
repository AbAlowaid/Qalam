use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};
pub const LIMIT: usize = 8 * 1024 * 1024;
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}
pub fn decode(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).ok()?;
    if s.contains('\0') {
        return None;
    }
    Some(s.replace("\r\n", "\n").replace('\r', "\n"))
}
pub fn encode(text: &str, original: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if original.starts_with(&[239, 187, 191]) {
        bytes.extend([239, 187, 191])
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let eol = if original.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else if original.contains(&13) && !original.contains(&10) {
        "\r"
    } else {
        "\n"
    };
    bytes.extend_from_slice(text.replace('\n', eol).as_bytes());
    bytes
}
pub fn save(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> io::Result<()> {
    if bytes.len() > LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Some(old) = expected {
        if read(path)? != old {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}
#[test]
fn mixed_text_and_conflict() {
    let root = tempfile::tempdir().unwrap();
    let p = root.path().join("نص.txt");
    let original = "\u{feff}one\r\nوَرَّاق\r\n".as_bytes();
    save(&p, original, None).unwrap();
    assert_eq!(
        encode(&decode(&read(&p).unwrap()).unwrap(), original),
        original
    );
    assert!(save(&p, b"wrong", None).is_err());
    save(&p, b"new", Some(original)).unwrap();
    assert!(save(&p, b"stale", Some(original)).is_err());
    assert_eq!(read(&p).unwrap(), b"new");
    assert!(decode(&[0]).is_none());
    assert!(decode(&[255]).is_none());
}
