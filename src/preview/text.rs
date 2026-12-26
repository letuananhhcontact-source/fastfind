//! File chữ: nhận bảng mã, đọc phần đầu, tách bảng CSV.
use std::fs::File;
use std::io::Read;
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

/// (nội dung, tên bảng mã)
pub fn decode(b: &[u8]) -> (String, &'static str) {
    if let Some(r) = b.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return (String::from_utf8_lossy(r).into_owned(), "UTF-8");
    }
    let utf16 = |r: &[u8], f: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&r.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
    };
    if let Some(r) = b.strip_prefix(&[0xff, 0xfe]) {
        return (utf16(r, u16::from_le_bytes), "UTF-16");
    }
    if let Some(r) = b.strip_prefix(&[0xfe, 0xff]) {
        return (utf16(r, u16::from_be_bytes), "UTF-16");
    }
    match std::str::from_utf8(b) {
        Ok(s) => return (s.to_string(), "UTF-8"),
        // Bị cắt giữa một ký tự ở cuối phần đã đọc.
        Err(e) if b.len() - e.valid_up_to() < 4 => {
            return (String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(), "UTF-8");
        }
        _ => {}
    }
    let odd_zeros = b.iter().skip(1).step_by(2).take(400).filter(|&&x| x == 0).count();
    if odd_zeros * 2 > b.len().min(800) / 2 {
        return (utf16(b, u16::from_le_bytes), "UTF-16");
    }
    (decode_ansi(b), "ANSI")
}

pub fn decode_ansi(b: &[u8]) -> String {
    let mut w = vec![0u16; b.len()];
    let n = unsafe { MultiByteToWideChar(CP_ACP, 0, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), w.len() as i32) };
    String::from_utf16_lossy(&w[..n.max(0) as usize])
}

pub fn head(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    File::open(path).and_then(|f| f.take(limit).read_to_end(&mut v)).map_err(|e| super::io_message(&e))?;
    Ok(v)
}

/// Có phải dữ liệu nhị phân không (để không hiện chữ rác).
pub fn is_binary(b: &[u8]) -> bool {
    let b = &b[..b.len().min(4096)];
    if b.starts_with(&[0xff, 0xfe]) || b.starts_with(&[0xfe, 0xff]) {
        return false;
    }
    let odd = b.iter().filter(|&&c| c == 0 || (c < 32 && !matches!(c, 9 | 10 | 12 | 13 | 27))).count();
    // UTF-16 không BOM có rất nhiều byte 0 nhưng xen kẽ đều.
    let zeros = b.iter().skip(1).step_by(2).filter(|&&c| c == 0).count();
    odd * 20 > b.len() && !(zeros * 2 > b.len() * 4 / 5)
}

pub fn csv(s: &str, rows: usize) -> Vec<Vec<String>> {
    // Dấu phân cách thật là dấu lặp lại đều nhau ở nhiều dòng; vài dòng đầu có thể chỉ là tiêu đề báo cáo.
    let lines: Vec<&str> = s.lines().filter(|l| !l.is_empty()).take(80).collect();
    let score = |c: char| {
        let n: Vec<usize> = lines.iter().map(|l| l.split('"').step_by(2).map(|p| p.matches(c).count()).sum()).collect();
        n.iter().filter(|&&x| x > 0).map(|&x| n.iter().filter(|&&y| y == x).count() * (x + 2)).max().unwrap_or(0)
    };
    let sep = ['|', '\t', ';', ','].into_iter().max_by_key(|&c| score(c)).unwrap_or(',');
    let (mut out, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell).trim_end_matches('\r').to_string());
                out.push(std::mem::take(&mut row));
                if out.len() >= rows {
                    return out;
                }
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        assert_eq!(decode("Báo cáo".as_bytes()).0, "Báo cáo");
        let u: Vec<u8> = "Báo cáo tháng".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&u).0, "Báo cáo tháng");
        assert!(!is_binary(&u) && !is_binary("chữ\r\n\t".as_bytes()));
        assert!(is_binary(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0"));
        // Cắt giữa ký tự "ố".
        assert_eq!(decode(&"số".as_bytes()[..3]).0, "s");
    }

    #[test]
    fn csv_quotes() {
        let r = csv("Tên;Giá\r\n\"Trà; \"\"hoa\"\"\";12\n", 10);
        assert_eq!(r, [vec!["Tên", "Giá"], vec!["Trà; \"hoa\"", "12"]]);
        // Báo cáo Shopee: mấy dòng giới thiệu rồi mới tới bảng.
        let r = csv("Báo cáo Quảng cáo Shop - Shopee\nTên đăng nhập,delta\n\nThứ tự,Từ khóa,Loại,Xem\n1,gạo,rộng,5\n2,trà,rộng,6\n", 10);
        assert_eq!(r[3].len(), 4);
        assert_eq!(csv("a\tb, c\td\n1\t2\t3\n", 9)[1], ["1", "2", "3"]);
    }
}
