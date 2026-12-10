//! Чтение ID3v2 (название, артист, альбом, обложка) и картинки рядом с треком.
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Default, Clone, Debug)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<Vec<u8>>,
}

const MAX_TAG: usize = 16 * 1024 * 1024;

pub fn read(path: &Path) -> Tags {
    let mut t = File::open(path).ok().and_then(read_id3).unwrap_or_default();
    if t.title.is_empty() {
        t.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }
    t
}

/// Картинка из папки нужна только текущему треку, поэтому читается отдельно.
pub fn read_full(path: &Path) -> Tags {
    let mut t = read(path);
    if t.cover.is_none() {
        if let Some(dir) = path.parent() {
            for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png"] {
                if let Ok(b) = std::fs::read(dir.join(name)) {
                    t.cover = Some(b);
                    break;
                }
            }
        }
    }
    t
}

fn syncsafe(b: &[u8]) -> usize {
    b.iter().fold(0, |a, &x| (a << 7) | (x & 0x7f) as usize)
}

fn be(b: &[u8]) -> usize {
    b.iter().fold(0, |a, &x| (a << 8) | x as usize)
}

fn read_id3<R: Read>(mut r: R) -> Option<Tags> {
    let mut h = [0u8; 10];
    r.read_exact(&mut h).ok()?;
    if &h[..3] != b"ID3" || !(h[3] == 3 || h[3] == 4) {
        return None;
    }
    let size = syncsafe(&h[6..10]);
    if size > MAX_TAG {
        return None;
    }
    let mut d = Vec::new();
    r.take(size as u64).read_to_end(&mut d).ok()?;
    if h[5] & 0x80 != 0 && h[3] == 3 {
        let mut out = Vec::with_capacity(d.len());
        let mut prev = 0;
        for &b in &d {
            if !(prev == 0xff && b == 0) {
                out.push(b);
            }
            prev = b;
        }
        d = out;
    }
    let mut p = 0;
    if h[5] & 0x40 != 0 && d.len() >= 4 {
        p = if h[3] == 4 { syncsafe(&d[..4]) } else { be(&d[..4]) + 4 };
    }
    let mut t = Tags::default();
    while p + 10 <= d.len() && d[p] != 0 {
        let id = &d[p..p + 4];
        let n = if h[3] == 4 { syncsafe(&d[p + 4..p + 8]) } else { be(&d[p + 4..p + 8]) };
        p += 10;
        if n > d.len() - p {
            break;
        }
        let f = &d[p..p + n];
        p += n;
        if f.is_empty() {
            continue;
        }
        match id {
            b"TIT2" => t.title = decode(f[0], &f[1..]),
            b"TPE1" => t.artist = decode(f[0], &f[1..]),
            b"TALB" => t.album = decode(f[0], &f[1..]),
            b"APIC" => t.cover = apic(f),
            _ => {}
        }
    }
    Some(t)
}

fn apic(f: &[u8]) -> Option<Vec<u8>> {
    let enc = f[0];
    let mime_end = f[1..].iter().position(|&b| b == 0)? + 1;
    let rest = f.get(mime_end + 2..)?; // нуль и тип картинки
    let (_, data) = split_term(enc, rest);
    (!data.is_empty()).then(|| data.to_vec())
}

fn split_term(enc: u8, d: &[u8]) -> (&[u8], &[u8]) {
    if enc == 1 || enc == 2 {
        let mut i = 0;
        while i + 1 < d.len() {
            if d[i] == 0 && d[i + 1] == 0 {
                return (&d[..i], &d[i + 2..]);
            }
            i += 2;
        }
    } else if let Some(i) = d.iter().position(|&b| b == 0) {
        return (&d[..i], &d[i + 1..]);
    }
    (d, &[])
}

fn utf16(d: &[u8], mut big: bool) -> String {
    let mut s = d;
    if s.starts_with(&[0xff, 0xfe]) {
        big = false;
        s = &s[2..];
    } else if s.starts_with(&[0xfe, 0xff]) {
        big = true;
        s = &s[2..];
    }
    let u: Vec<u16> = s
        .chunks_exact(2)
        .map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
        .collect();
    String::from_utf16_lossy(&u)
}

/// В старых русских mp3 под видом Latin-1 обычно лежит Windows-1251.
fn cp1251(d: &[u8]) -> String {
    d.iter()
        .map(|&b| match b {
            0xc0..=0xff => char::from_u32(0x410 + (b - 0xc0) as u32).unwrap_or('?'),
            0xa8 => 'Ё',
            0xb8 => 'ё',
            _ => b as char,
        })
        .collect()
}

pub fn decode_text(d: &[u8]) -> String {
    if d.starts_with(&[0xff, 0xfe]) || d.starts_with(&[0xfe, 0xff]) {
        return utf16(d, false);
    }
    let d = d.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(d);
    match std::str::from_utf8(d) {
        Ok(s) => s.to_string(),
        Err(_) => cp1251(d),
    }
}

fn decode(enc: u8, d: &[u8]) -> String {
    let s = match enc {
        1 => utf16(d, false),
        2 => utf16(d, true),
        3 => String::from_utf8_lossy(d).into_owned(),
        _ => cp1251(d),
    };
    s.trim_matches('\0').trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: &str, body: &[u8]) -> Vec<u8> {
        let mut v = id.as_bytes().to_vec();
        v.extend((body.len() as u32).to_be_bytes());
        v.extend([0, 0]);
        v.extend(body);
        v
    }

    #[test]
    fn parses_tags() {
        let mut body = frame("TIT2", "\u{3}Песня".as_bytes());
        body.extend(frame("TPE1", &[0, 0xca, 0xe8, 0xed, 0xee]));
        body.extend(frame("APIC", b"\0image/png\0\x03\0PNGDATA"));
        let mut f = b"ID3\x03\0\0".to_vec();
        let n = body.len();
        f.extend([0, 0, (n >> 7) as u8, (n & 127) as u8]);
        f.extend(body);
        let t = read_id3(&f[..]).unwrap();
        assert_eq!(t.title, "Песня");
        assert_eq!(t.artist, "Кино");
        assert_eq!(t.cover.unwrap(), b"PNGDATA");
    }

    #[test]
    fn broken_input_is_safe() {
        assert!(read_id3(&b"ID3"[..]).is_none());
        assert!(read_id3(&b"ID3\x03\0\0\0\0\0\x14TIT2\xff\xff\xff\xff\0\0abcdefghij"[..]).is_some());
    }
}
