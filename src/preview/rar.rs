//! Mục lục file RAR (cả RAR4 và RAR5), giữ đúng tên tiếng Việt.
use crate::lang::tr;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

pub type Item = (String, u64, bool);

fn vint(b: &[u8], p: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0u64, 0);
    loop {
        let c = *b.get(*p)?;
        *p += 1;
        v |= ((c & 0x7f) as u64) << s;
        if c & 0x80 == 0 {
            return Some(v);
        }
        s += 7;
        if s > 63 {
            return None;
        }
    }
}

/// None nếu không phải RAR; Err nếu mục lục bị khoá bằng mật khẩu.
pub fn list(path: &str) -> Option<Result<Vec<Item>, String>> {
    let mut f = BufReader::new(File::open(path).ok()?);
    let mut sig = [0u8; 8];
    f.read_exact(&mut sig).ok()?;
    if sig == *b"Rar!\x1a\x07\x01\0" {
        Some(rar5(&mut f))
    } else if sig[..7] == *b"Rar!\x1a\x07\0" {
        f.seek(SeekFrom::Start(7)).ok()?;
        Some(rar4(&mut f))
    } else {
        None
    }
}

fn locked() -> String {
    tr("File RAR này có mật khẩu", "This RAR file is password protected").into()
}

fn rar5(f: &mut (impl Read + Seek)) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    while out.len() < 50_000 {
        let mut h = [0u8; 7];
        if f.read_exact(&mut h).is_err() {
            break;
        }
        let mut p = 0;
        let Some(size) = vint(&h[4..], &mut p).filter(|s| *s < 2 << 20) else { break };
        let mut b = h[4 + p..].to_vec();
        let have = b.len();
        if (size as usize) < have {
            // Khối rất ngắn: lùi lại phần đọc dư.
            let _ = f.seek(SeekFrom::Current(size as i64 - have as i64));
            b.truncate(size as usize);
        } else {
            b.resize(size as usize, 0);
            if f.read_exact(&mut b[have..]).is_err() {
                break;
            }
        }
        let mut p = 0;
        let mut step = || -> Option<(u64, u64, Option<Item>)> {
            let kind = vint(&b, &mut p)?;
            let flags = vint(&b, &mut p)?;
            if flags & 1 != 0 {
                vint(&b, &mut p)?;
            }
            let data = if flags & 2 != 0 { vint(&b, &mut p)? } else { 0 };
            if kind != 2 {
                return Some((kind, data, None));
            }
            let ff = vint(&b, &mut p)?;
            let size = vint(&b, &mut p)?;
            vint(&b, &mut p)?;
            p += if ff & 2 != 0 { 4 } else { 0 } + if ff & 4 != 0 { 4 } else { 0 };
            vint(&b, &mut p)?;
            vint(&b, &mut p)?;
            let n = vint(&b, &mut p)? as usize;
            let name = String::from_utf8_lossy(b.get(p..p + n)?).into_owned();
            Some((kind, data, Some((name, size, ff & 1 != 0))))
        };
        let Some((kind, data, item)) = step() else { break };
        out.extend(item);
        match kind {
            4 => return Err(locked()),
            5 => break,
            _ => {
                if f.seek(SeekFrom::Current(data as i64)).is_err() {
                    break;
                }
            }
        }
    }
    Ok(out)
}

fn rar4(f: &mut (impl Read + Seek)) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    while out.len() < 50_000 {
        let mut h = [0u8; 7];
        if f.read_exact(&mut h).is_err() {
            break;
        }
        let (kind, flags) = (h[2], u16::from_le_bytes([h[3], h[4]]));
        let size = u16::from_le_bytes([h[5], h[6]]) as usize;
        if size < 7 || kind == 0x7b {
            break;
        }
        if kind == 0x73 && flags & 0x80 != 0 {
            return Err(locked());
        }
        let mut b = vec![0; size - 7];
        if f.read_exact(&mut b).is_err() {
            break;
        }
        let at = |i: usize| b.get(i..i + 4).map_or(0, |c| u32::from_le_bytes(c.try_into().unwrap()) as u64);
        let mut data = if flags & 0x8000 != 0 { at(0) } else { 0 };
        if matches!(kind, 0x74 | 0x7a) && b.len() >= 25 {
            let mut unpacked = at(4);
            let n = u16::from_le_bytes([b[19], b[20]]) as usize;
            let mut p = 25;
            if flags & 0x100 != 0 {
                data |= at(25) << 32;
                unpacked |= at(29) << 32;
                p += 8;
            }
            if kind == 0x74 {
                let raw = b.get(p..p + n).unwrap_or_default();
                out.push((name4(raw, flags & 0x200 != 0), unpacked, flags & 0xe0 == 0xe0));
            }
        }
        if f.seek(SeekFrom::Current(data as i64)).is_err() {
            break;
        }
    }
    Ok(out)
}

/// Tên trong RAR4: bản một byte, rồi bản Unicode nén kèm theo.
fn name4(raw: &[u8], unicode: bool) -> String {
    let Some(z) = raw.iter().position(|&c| c == 0).filter(|_| unicode) else {
        return std::str::from_utf8(raw).map_or_else(|_| super::text::decode_ansi(raw), String::from);
    };
    let (plain, enc) = (&raw[..z], &raw[z + 1..]);
    let mut out: Vec<u16> = Vec::new();
    let mut p = 1;
    let high = (enc.first().copied().unwrap_or(0) as u16) << 8;
    let (mut flags, mut bits) = (0u8, 0);
    let next = |p: &mut usize| {
        *p += 1;
        enc.get(*p - 1).copied()
    };
    while p < enc.len() {
        if bits == 0 {
            flags = next(&mut p).unwrap_or(0);
            bits = 8;
        }
        let mode = flags >> 6;
        flags <<= 2;
        bits -= 2;
        match mode {
            0 => out.extend(next(&mut p).map(|c| c as u16)),
            1 => out.extend(next(&mut p).map(|c| c as u16 | high)),
            2 => {
                let (Some(a), Some(b)) = (next(&mut p), next(&mut p)) else { break };
                out.push(a as u16 | (b as u16) << 8);
            }
            _ => {
                let Some(n) = next(&mut p) else { break };
                let fix = if n & 0x80 != 0 { next(&mut p) } else { None };
                for _ in 0..(n & 0x7f) as usize + 2 {
                    let c = plain.get(out.len()).copied().unwrap_or(b'?');
                    out.push(match fix {
                        Some(k) => c.wrapping_add(k) as u16 | high,
                        None => c as u16,
                    });
                }
            }
        }
    }
    String::from_utf16_lossy(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rar5_headers() {
        let name = "Hộp trà/Trà Sen.ai".as_bytes();
        let mut b = vec![2u8, 2, 5, 0, 0x90, 0x4e, 0x20, 0, 1, name.len() as u8];
        b.extend(name);
        let mut f = vec![0u8; 4];
        f.push(b.len() as u8);
        f.extend(&b);
        f.extend([9; 5]); // dữ liệu nén, phải được bỏ qua
        f.extend([0, 0, 0, 0, 3, 5, 0, 0]); // khối kết thúc
        assert_eq!(rar5(&mut Cursor::new(f)).unwrap(), [("Hộp trà/Trà Sen.ai".to_string(), 10000, false)]);
    }

    #[test]
    fn rar4_unicode_name() {
        // "Trà": T r (1 byte), à = U+00E0 (1 byte)
        assert_eq!(name4(b"Tr?\0\x1e\0Tr\xe0", true), "Trà");
        // ộ = U+1ED9 dùng byte cao chung 0x1E.
        assert_eq!(name4(b"H?p\0\x1e\x10H\xd9p", true), "Hộp");
    }
}
