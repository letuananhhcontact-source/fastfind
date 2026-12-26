//! Ảnh máy (CR2, DNG, NEF, ARW...): lấy ảnh JPEG lớn nhất mà máy ảnh nhúng sẵn,
//! nhanh hơn rửa ảnh gốc hàng chục lần và đúng màu như trên máy.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

struct Tiff {
    f: File,
    big: bool,
}

impl Tiff {
    fn at(&mut self, pos: u64, n: usize) -> Option<Vec<u8>> {
        let mut v = vec![0; n];
        self.f.seek(SeekFrom::Start(pos)).ok()?;
        self.f.read_exact(&mut v).ok()?;
        Some(v)
    }
    fn n16(&self, b: &[u8]) -> u32 {
        let a = [b[0], b[1]];
        (if self.big { u16::from_be_bytes(a) } else { u16::from_le_bytes(a) }) as u32
    }
    fn n32(&self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        if self.big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) }
    }
}

/// (chiều xoay EXIF, các ảnh JPEG xếp từ nhỏ đến lớn: vị trí, độ dài)
fn scan(path: &str) -> Option<(Tiff, u16, Vec<(u64, u64)>)> {
    let mut t = Tiff { f: File::open(path).ok()?, big: false };
    let h = t.at(0, 8)?;
    t.big = h.starts_with(b"MM");
    if !t.big && !h.starts_with(b"II") {
        return None;
    }
    let (mut todo, mut found, mut turn, mut seen) = (vec![t.n32(&h[4..]) as u64], Vec::new(), None, 0);
    while let Some(ifd) = todo.pop() {
        seen += 1;
        if ifd == 0 || seen > 24 {
            continue;
        }
        let Some(n) = t.at(ifd, 2).map(|b| t.n16(&b) as usize) else { continue };
        let Some(e) = t.at(ifd + 2, n.min(400) * 12 + 4) else { continue };
        let (mut off, mut len, mut jo, mut jl) = (0, 0, 0, 0);
        for c in e[..n.min(400) * 12].chunks_exact(12) {
            let (tag, kind, count) = (t.n16(c), t.n16(&c[2..]), t.n32(&c[4..]) as usize);
            let v = if kind == 3 { t.n16(&c[8..]) } else { t.n32(&c[8..]) } as u64;
            match tag {
                0x112 if turn.is_none() => turn = Some(v as u16),
                0x111 if count == 1 => off = v,
                0x117 if count == 1 => len = v,
                0x201 => jo = v,
                0x202 => jl = v,
                0x14a if count == 1 => todo.push(v),
                0x14a => {
                    if let Some(b) = t.at(v, count.min(8) * 4) {
                        todo.extend(b.chunks_exact(4).map(|c| t.n32(c) as u64));
                    }
                }
                _ => {}
            }
        }
        found.extend([(off, len), (jo, jl)].into_iter().filter(|x| x.0 > 0 && x.1 > 200));
        todo.insert(0, t.n32(&e[n.min(400) * 12..]) as u64);
    }
    found.sort_by_key(|x| x.1);
    let ok: Vec<_> = found.into_iter().filter(|&(o, _)| viewable(&mut t, o)).collect();
    Some((t, turn.unwrap_or(1), ok))
}

/// JPEG thường; loại dữ liệu cảm biến cũng gói bằng JPEG (kiểu không mất dữ liệu).
fn viewable(t: &mut Tiff, off: u64) -> bool {
    let Some(b) = t.at(off, 4) else { return false };
    if b[..2] != [0xff, 0xd8] {
        return false;
    }
    let mut p = off + 2;
    for _ in 0..40 {
        let Some(m) = t.at(p, 4) else { return false };
        match m[1] {
            _ if m[0] != 0xff => return false,
            0xc0..=0xc2 => return true,
            0xc3 | 0xda => return false,
            _ => p += 2 + u16::from_be_bytes([m[2], m[3]]) as u64,
        }
    }
    false
}

/// Ảnh JPEG đủ lớn cho cạnh `min` (0 = lớn nhất), đã ghi chiều xoay vào EXIF.
pub fn jpeg(path: &str, small: bool) -> Option<Vec<u8>> {
    let (mut t, turn, list) = scan(path)?;
    // Ảnh nhỏ: chọn cái nhỏ nhất trên 20 KB cho nét, không có thì lấy cái lớn nhất.
    let &(o, l) = if small { list.iter().find(|x| x.1 > 20_000).or(list.last())? } else { list.last()? };
    let b = t.at(o, l.min(64 << 20) as usize)?;
    if turn <= 1 {
        return Some(b);
    }
    let mut v = Vec::with_capacity(b.len() + 40);
    v.extend(&b[..2]);
    v.extend([0xff, 0xe1, 0, 34]);
    v.extend(b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01");
    v.extend([0, turn as u8, 0, 0, 0, 0, 0, 0]);
    v.extend(&b[2..]);
    Some(v)
}
