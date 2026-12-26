//! Ảnh ghép sẵn trong file Photoshop (PSD/PSB). Chỉ đọc những dòng ảnh cần dùng,
//! nên file vài GB trên ổ mạng vẫn xem được nhanh.
use crate::lang::tr;
use super::Pixels;
use image::{RgbaImage, imageops};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

pub type R = BufReader<File>;

pub struct Header {
    pub big: bool,
    pub channels: usize,
    pub h: usize,
    pub w: usize,
    pub depth: usize,
    pub mode: u16,
}

pub fn num(r: &mut R, n: usize) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b[8 - n..])?;
    Ok(u64::from_be_bytes(b))
}

pub fn header(r: &mut R) -> io::Result<Header> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut sig = [0; 4];
    r.read_exact(&mut sig)?;
    let ver = num(r, 2)?;
    if &sig != b"8BPS" || !(ver == 1 || ver == 2) {
        return Err(bad(tr("Không phải file Photoshop", "Not a Photoshop file")));
    }
    r.seek_relative(6)?;
    let h = Header {
        channels: num(r, 2)? as usize,
        h: num(r, 4)? as usize,
        w: num(r, 4)? as usize,
        depth: num(r, 2)? as usize,
        mode: num(r, 2)? as u16,
        big: ver == 2,
    };
    if h.w == 0 || h.h == 0 || h.w > 300_000 || h.h > 300_000 || h.channels == 0 || h.channels > 56 {
        return Err(bad(tr("Kích thước ảnh không hợp lệ", "Invalid image size")));
    }
    Ok(h)
}

pub fn open(path: &str) -> io::Result<R> {
    Ok(BufReader::with_capacity(1 << 16, File::open(path)?))
}

/// Ảnh JPEG nhỏ (cạnh dài ~160) mà Photoshop nhúng sẵn.
pub fn thumbnail(path: &str) -> Option<Vec<u8>> {
    let r = &mut open(path).ok()?;
    header(r).ok()?;
    let n = num(r, 4).ok()?;
    r.seek_relative(n as i64).ok()?;
    let mut left = num(r, 4).ok()? as i64;
    while left > 12 {
        let _sig = num(r, 4).ok()?;
        let id = num(r, 2).ok()?;
        let name = num(r, 1).ok()? as i64;
        r.seek_relative(name + (name + 1) % 2).ok()?;
        let size = num(r, 4).ok()? as i64;
        if id == 1036 && size > 28 && size < 4 << 20 {
            r.seek_relative(28).ok()?;
            let mut v = vec![0; size as usize - 28];
            r.read_exact(&mut v).ok()?;
            return v.starts_with(&[0xff, 0xd8]).then_some(v);
        }
        r.seek_relative(size + size % 2).ok()?;
        left -= 4 + 2 + 1 + name + (name + 1) % 2 + 4 + size + size % 2;
    }
    None
}

pub fn size(path: &str) -> Option<(usize, usize, &'static str)> {
    let h = header(&mut open(path).ok()?).ok()?;
    let mode = match h.mode {
        0 | 1 | 8 => tr("Xám", "Grayscale"),
        2 => tr("Bảng màu", "Indexed"),
        3 => "RGB",
        4 => "CMYK",
        9 => "Lab",
        _ => "",
    };
    Some((h.w, h.h, mode))
}

pub fn unpack(src: &[u8], out: &mut [u8]) {
    let (mut i, mut o) = (0, 0);
    while i < src.len() && o < out.len() {
        let n = src[i] as i8 as i32;
        i += 1;
        if n >= 0 {
            let k = (n as usize + 1).min(src.len() - i).min(out.len() - o);
            out[o..o + k].copy_from_slice(&src[i..i + k]);
            i += n as usize + 1;
            o += k;
        } else if n != -128 && i < src.len() {
            let k = ((1 - n) as usize).min(out.len() - o);
            out[o..o + k].fill(src[i]);
            i += 1;
            o += k;
        }
    }
}

/// CMYK -> RGB gần giống bản in (đa thức xấp xỉ hồ sơ màu SWOP, như pdf.js dùng).
fn cmyk(c: f32, m: f32, y: f32, k: f32) -> [u8; 3] {
    let r = 255.
        + c * (-4.387332384609988 * c + 54.48615194189176 * m + 18.82290502165302 * y + 212.25662451639585 * k - 285.2331026137004)
        + m * (1.7149763477362134 * m - 5.6096736904047315 * y - 17.873870861415444 * k - 5.497006427196366)
        + y * (-2.5217340131683033 * y - 21.248923337353073 * k + 17.5119270841813)
        + k * (-21.86122147463605 * k - 189.48180835922747);
    let g = 255.
        + c * (8.841041422036149 * c + 60.118027045597366 * m + 6.871425592049007 * y + 31.159100130055922 * k - 79.2970844816548)
        + m * (-15.310361306967817 * m + 17.575251261109482 * y + 131.35250912493976 * k - 190.9453302588951)
        + y * (4.444339102852739 * y + 9.8632861493405 * k - 24.86741582555878)
        + k * (-20.737325471181034 * k - 187.80453709719578);
    let b = 255.
        + c * (0.8842522430003296 * c + 8.078677503112928 * m + 30.89978309703729 * y - 0.23883238689178934 * k - 14.183576799673286)
        + m * (10.49593273432072 * m + 63.02378494754052 * y + 50.606957656360734 * k - 112.23884253719248)
        + y * (0.03296041114873217 * y + 115.60384449646641 * k - 193.58209356861505)
        + k * (-22.33816807309886 * k - 180.12613974708367);
    [r, g, b].map(|v| v.clamp(0., 255.) as u8)
}

fn lab(l: f32, a: f32, b: f32) -> [u8; 3] {
    let fy = (l + 16.) / 116.;
    let f = |t: f32| if t > 6. / 29. { t * t * t } else { (t - 4. / 29.) * 108. / 841. };
    let (x, y, z) = (0.9642 * f(fy + a / 500.), f(fy), 0.8249 * f(fy - b / 200.));
    // D50 -> sRGB
    let rgb = [
        3.1339 * x - 1.6169 * y - 0.4906 * z,
        -0.9788 * x + 1.9161 * y + 0.0335 * z,
        0.0719 * x - 0.2290 * y + 1.4052 * z,
    ];
    rgb.map(|v| {
        let v = v.clamp(0., 1.);
        ((if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 }) * 255.) as u8
    })
}

/// Số kênh màu của từng hệ màu.
pub fn inks(mode: u16) -> usize {
    match mode {
        3 | 9 => 3,
        4 => 4,
        _ => 1,
    }
}

/// Giá trị các kênh (0..255) thành đỏ, lục, lam.
pub fn paint(mode: u16, v: [u8; 4], palette: &[u8]) -> [u8; 3] {
    match mode {
        3 => [v[0], v[1], v[2]],
        // Photoshop lưu mực đảo ngược: 255 là không có mực.
        4 => {
            let [c, m, y, k] = v.map(|v| 1. - v as f32 / 255.);
            cmyk(c, m, y, k)
        }
        9 => lab(v[0] as f32 / 2.55, v[1] as f32 - 128., v[2] as f32 - 128.),
        2 if palette.len() == 768 => [0, 256, 512].map(|o| palette[o + v[0] as usize]),
        _ => [v[0]; 3],
    }
}

/// Một điểm trong dòng dữ liệu, đưa về 0..255.
pub fn sample(row: &[u8], x: usize, depth: usize) -> u8 {
    match depth {
        1 => if row[x / 8] >> (7 - x % 8) & 1 == 1 { 0 } else { 255 },
        16 => row[x * 2],
        32 => {
            // Ảnh 32 bit lưu độ sáng thật, màn hình cần đường cong gamma.
            let v = f32::from_be_bytes(row[x * 4..x * 4 + 4].try_into().unwrap());
            (v.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8
        }
        _ => row[x],
    }
}

/// Bỏ phép "lưu phần chênh so với điểm bên trái" của kiểu nén ZIP có dự đoán.
pub fn unpredict(row: &mut [u8], w: usize, depth: usize) {
    match depth {
        16 => {
            for x in 1..w {
                let at = |r: &[u8], x: usize| u16::from_be_bytes([r[x * 2], r[x * 2 + 1]]);
                let v = at(row, x).wrapping_add(at(row, x - 1)).to_be_bytes();
                row[x * 2..x * 2 + 2].copy_from_slice(&v);
            }
        }
        32 => {
            for i in 1..row.len() {
                row[i] = row[i].wrapping_add(row[i - 1]);
            }
            // Bốn byte của mỗi số nằm ở bốn đoạn riêng.
            let flat = row.to_vec();
            for x in 0..w {
                for k in 0..4 {
                    row[x * 4 + k] = flat[k * w + x];
                }
            }
        }
        _ => {
            for i in 1..row.len() {
                row[i] = row[i].wrapping_add(row[i - 1]);
            }
        }
    }
}

/// Đọc phần ghi chú của file: ảnh gộp là thật hay chỉ là khung trắng thế chỗ (mục 1057),
/// và có đặt tên cho kênh chọn vùng nào không (mục 1006, 1045).
fn notes(r: &mut R, mut left: i64) -> io::Result<(bool, bool)> {
    let (mut real, mut named) = (true, false);
    while left > 12 {
        num(r, 4)?;
        let id = num(r, 2)?;
        let name = num(r, 1)? as i64;
        r.seek_relative(name + (name + 1) % 2)?;
        let mut size = num(r, 4)? as i64;
        left -= 4 + 2 + 1 + name + (name + 1) % 2 + 4 + size + size % 2;
        size += size % 2;
        match id {
            1057 if size > 5 => {
                num(r, 4)?;
                real = num(r, 1)? != 0;
                size -= 5;
            }
            1006 | 1045 => named |= size > 0,
            _ => {}
        }
        r.seek_relative(size)?;
    }
    Ok((real, named))
}

fn unsupported(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, m.to_string())
}

/// Số layer; âm nghĩa là ảnh gộp có kênh trong suốt.
fn layer_count(r: &mut R, hd: &Header, len: u64) -> io::Result<i16> {
    let end = r.stream_position()? + len;
    let wide = if hd.big { 8 } else { 4 };
    if len < wide as u64 + 2 {
        return Ok(0);
    }
    if num(r, wide)? > 0 {
        return Ok(num(r, 2)? as u16 as i16);
    }
    let n = num(r, 4)?;
    r.seek_relative(n as i64)?;
    while r.stream_position()? + 12 < end {
        num(r, 4)?;
        let key = (num(r, 4)? as u32).to_be_bytes();
        if matches!(&key, b"Mtrn" | b"Mt16" | b"Mt32") {
            return Ok(-1);
        }
        let n = num(r, if hd.big && super::layers::long_key(&key) { 8 } else { 4 })?;
        if matches!(&key, b"Lr16" | b"Lr32" | b"Layr") {
            return if n >= 2 { Ok(num(r, 2)? as u16 as i16) } else { Ok(0) };
        }
        r.seek_relative((n + 3 & !3) as i64)?;
    }
    Ok(0)
}

/// File có ảnh gộp sẵn hay chỉ có các layer.
pub fn has_merged(path: &str) -> bool {
    let check = || -> io::Result<bool> {
        let r = &mut open(path)?;
        header(r)?;
        let n = num(r, 4)?;
        r.seek_relative(n as i64)?;
        let n = num(r, 4)?;
        Ok(notes(r, n as i64)?.0)
    };
    check().unwrap_or(true)
}

/// Ảnh để xem, thu nhỏ sao cho cạnh dài không quá `max`: lấy ảnh gộp có sẵn, không có thì ghép từ các layer.
pub fn composite(path: &str, max: usize) -> io::Result<Pixels> {
    if has_merged(path) { merged(path, max, None) } else { super::layers::compose(path, max) }
}

/// Ảnh gộp có sẵn trong file. `area`: chỉ lấy một vùng, tính theo phần của ảnh.
pub fn merged(path: &str, max: usize, area: Option<[f64; 4]>) -> io::Result<Pixels> {
    let r = &mut open(path)?;
    let hd = header(r)?;
    let palette = {
        let n = num(r, 4)?;
        let mut p = vec![0; n.min(768) as usize];
        r.read_exact(&mut p)?;
        r.seek_relative(n as i64 - p.len() as i64)?;
        p
    };
    let n = num(r, 4)?;
    let after = r.stream_position()? + n;
    let (real, named) = notes(r, n as i64).unwrap_or((true, true));
    if !real {
        return Err(unsupported(tr("File này không có ảnh gộp sẵn", "This file has no merged image")));
    }
    r.seek(SeekFrom::Start(after))?;
    let n = num(r, if hd.big { 8 } else { 4 })?;
    let after = r.stream_position()? + n;
    let count = layer_count(r, &hd, n).unwrap_or(0);
    r.seek(SeekFrom::Start(after))?;
    let packing = num(r, 2)?;
    if packing > 3 || !matches!(hd.depth, 1 | 8 | 16 | 32) {
        return Err(unsupported(tr("Kiểu nén hoặc độ sâu màu này chưa hỗ trợ", "This compression or bit depth is not supported yet")));
    }
    let inks = inks(hd.mode);
    if hd.channels < inks {
        return Err(unsupported(tr("Thiếu kênh màu", "Missing color channels")));
    }
    // Kênh ngay sau các kênh màu là độ trong suốt. File do công cụ khác Photoshop tạo hay quên đánh dấu
    // điều này: khi có layer mà kênh thừa duy nhất không có tên thì cũng là nó.
    let marked = count < 0 && hd.channels > inks;
    let want = inks + (marked || (count > 0 && !named && hd.channels == inks + 1)) as usize;
    let row_bytes = if hd.depth == 1 { hd.w.div_ceil(8) } else { hd.w * hd.depth / 8 };
    let [x0, y0, x1, y1] = super::cells(area.unwrap_or([0., 0., 1., 1.]), hd.w as u32, hd.h as u32).map(|v| v as usize);
    let (rw, rh) = (x1 - x0, y1 - y0);
    // Lấy mẫu ở khoảng gấp đôi cỡ cần rồi thu nhỏ mượt.
    let step = (rw.max(rh) / (max * 2).max(1)).max(1);
    let (sw, sh) = (rw.div_ceil(step), rh.div_ceil(step));
    let mut planes = vec![vec![0u8; sw * sh]; want];
    let take = |row: &[u8], line: &mut [u8]| {
        for (sx, px) in line.iter_mut().enumerate() {
            let x = x0 + sx * step;
            *px = if hd.depth == 8 {
                // Trung bình ngang để đỡ răng cưa.
                let s = &row[x..(x + step).min(hd.w)];
                (s.iter().map(|&v| v as u32).sum::<u32>() / s.len() as u32) as u8
            } else {
                sample(row, x, hd.depth)
            };
        }
    };
    let mut row = vec![0u8; row_bytes];
    if packing >= 2 {
        // Nén liền một mạch: phải đọc tuần tự, bỏ qua những dòng không cần.
        let mut z = flate2::read::ZlibDecoder::new(r);
        for plane in &mut planes {
            for y in 0..hd.h {
                z.read_exact(&mut row)?;
                if y >= y0 && y < y1 && (y - y0) % step == 0 {
                    if packing == 3 {
                        unpredict(&mut row, hd.w, hd.depth);
                    }
                    let sy = (y - y0) / step;
                    take(&row, &mut plane[sy * sw..(sy + 1) * sw]);
                }
            }
        }
    } else {
        let base = r.stream_position()?;
        let cell = if hd.big { 4 } else { 2 };
        // Vị trí từng dòng đã nén: cộng dồn độ dài các dòng trước.
        let offsets: Vec<u64> = if packing == 1 {
            let mut raw = vec![0; hd.channels * hd.h * cell];
            r.read_exact(&mut raw)?;
            let mut at = base + raw.len() as u64;
            let mut v = Vec::with_capacity(want * hd.h + 1);
            for c in raw.chunks_exact(cell).take(want * hd.h) {
                v.push(at);
                at += c.iter().fold(0u64, |n, &b| n << 8 | b as u64);
            }
            v.push(at);
            v
        } else {
            Vec::new()
        };
        let mut packed = Vec::new();
        for (c, plane) in planes.iter_mut().enumerate() {
            for sy in 0..sh {
                let y = c * hd.h + y0 + sy * step;
                let (at, len) = match packing {
                    1 => (offsets[y], (offsets[y + 1] - offsets[y]) as usize),
                    _ => (base + (y * row_bytes) as u64, row_bytes),
                };
                let here = r.stream_position()?;
                r.seek_relative(at as i64 - here as i64)?;
                if packing == 1 {
                    packed.resize(len.min(row_bytes * 2 + 1024), 0);
                    r.read_exact(&mut packed)?;
                    row.fill(0);
                    unpack(&packed, &mut row);
                } else {
                    r.read_exact(&mut row)?;
                }
                take(&row, &mut plane[sy * sw..(sy + 1) * sw]);
            }
        }
    }
    let mut out = Vec::with_capacity(sw * sh * 4);
    for i in 0..sw * sh {
        let v = |c: usize| planes.get(c).map_or(0, |p| p[i]);
        let mut rgb = paint(hd.mode, [v(0), v(1), v(2), if inks > 3 { v(3) } else { 0 }], &palette);
        let mut a = 255;
        if want > inks {
            // Photoshop trộn sẵn phần trong suốt với màu trắng: gỡ ra để viền không bị sáng.
            a = v(inks);
            let k = a as f32 / 255.;
            if marked && a > 0 && a < 255 {
                rgb = rgb.map(|c| ((c as f32 - 255. * (1. - k)) / k).clamp(0., 255.) as u8);
            }
        }
        out.extend([rgb[2], rgb[1], rgb[0], a]);
    }
    Ok(shrink(Pixels { w: sw as u32, h: sh as u32, bgra: out }, max as u32))
}

/// Thu nhỏ có tính tới độ trong suốt, để màu ẩn dưới phần trong suốt không lem ra viền.
pub fn shrink(p: Pixels, max: u32) -> Pixels {
    if p.w.max(p.h) <= max {
        return p;
    }
    let k = max as f64 / p.w.max(p.h) as f64;
    let (w, h) = (((p.w as f64 * k) as u32).max(1), ((p.h as f64 * k) as u32).max(1));
    let mut b = p.bgra;
    let clear = b.chunks_exact(4).any(|c| c[3] < 255);
    if clear {
        b.chunks_exact_mut(4).for_each(|c| (0..3).for_each(|i| c[i] = (c[i] as u32 * c[3] as u32 / 255) as u8));
    }
    let mut b = imageops::thumbnail(&RgbaImage::from_raw(p.w, p.h, b).unwrap(), w, h).into_raw();
    if clear {
        b.chunks_exact_mut(4).filter(|c| c[3] > 0).for_each(|c| (0..3).for_each(|i| c[i] = (c[i] as u32 * 255 / c[3] as u32).min(255) as u8));
    }
    Pixels { w, h, bgra: b }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(cmyk(0., 0., 0., 0.), [255; 3]);
        assert!(cmyk(0., 0., 0., 1.).iter().all(|&v| v < 60));
        let [r, g, b] = cmyk(0., 1., 1., 0.);
        assert!(r > 200 && g < 60 && b < 60, "{r} {g} {b}");
        assert!(lab(100., 0., 0.).iter().all(|&v| v > 248));
    }

    #[test]
    fn packbits() {
        let mut o = [0; 8];
        unpack(&[2, 1, 2, 3, 0xfd, 9, 0, 7], &mut o);
        assert_eq!(o, [1, 2, 3, 9, 9, 9, 9, 7]);
    }

    /// Dựng một PSD RGB nén RLE 4x2 rồi đọc lại.
    #[test]
    fn tiny_file() {
        let mut f = b"8BPS\0\x01\0\0\0\0\0\0\0\x03\0\0\0\x02\0\0\0\x04\0\x08\0\x03".to_vec();
        f.extend([0; 12]);
        f.extend([0, 1]);
        for _ in 0..6 {
            f.extend([0, 2]);
        }
        for v in [10u8, 20, 30, 40, 50, 60] {
            f.extend([0xfd, v]);
        }
        let p = std::env::temp_dir().join(format!("tn-{}.psd", std::process::id()));
        std::fs::write(&p, f).unwrap();
        let i = composite(p.to_str().unwrap(), 100).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!((i.w, i.h), (4, 2));
        assert_eq!((&i.bgra[12..16], &i.bgra[16..20]), (&[50, 30, 10, 255][..], &[60, 40, 20, 255][..]));
    }

    /// Ghi một PSD vào file tạm, đọc bằng `f`, rồi xoá.
    fn with(name: &str, bytes: &[u8], f: impl Fn(&str)) {
        let p = std::env::temp_dir().join(format!("tn-{name}-{}.psd", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        f(p.to_str().unwrap());
        std::fs::remove_file(&p).unwrap();
    }

    /// 4 kênh, số layer âm: kênh thứ tư là trong suốt, màu đã trộn với trắng. Và chỉ đọc nửa phải.
    #[test]
    fn transparent_and_area() {
        let mut f = b"8BPS\0\x01\0\0\0\0\0\0\0\x04\0\0\0\x01\0\0\0\x04\0\x08\0\x03".to_vec();
        f.extend([0; 8]);
        f.extend([0, 0, 0, 6, 0, 0, 0, 2, 0xff, 0xff]);
        f.extend([0, 0]);
        // Đỏ nửa trong suốt trộn trắng là (255, 128, 128).
        f.extend([255, 255, 255, 9, 0, 128, 255, 9, 0, 128, 255, 9, 255, 127, 0, 255]);
        with("trong", &f, |p| {
            let i = merged(p, 100, None).unwrap();
            let px = |x: usize| &i.bgra[x * 4..x * 4 + 4];
            assert_eq!((px(0), px(3)), (&[0, 0, 255, 255][..], &[9, 9, 9, 255][..]));
            assert!(px(1)[0] < 4 && px(1)[2] == 255 && px(1)[3] == 127, "{:?}", px(1));
            assert_eq!(px(2)[3], 0);
            let i = merged(p, 100, Some([0.5, 0., 1., 1.])).unwrap();
            assert_eq!((i.w, i.h, &i.bgra[4..8]), (2, 1, &[9, 9, 9, 255][..]));
        });
    }

    #[test]
    fn predicted_rows() {
        let mut a = [1, 1, 1, 255];
        unpredict(&mut a, 4, 8);
        assert_eq!(a, [1, 2, 3, 2]);
        let mut b = [0, 255, 0, 2];
        unpredict(&mut b, 2, 16);
        assert_eq!(b, [0, 255, 1, 1]);
        // 1.0 và 0.5 dạng số thực, từng byte tách đoạn rồi lưu phần chênh.
        let (x, y) = (1f32.to_be_bytes(), 0.5f32.to_be_bytes());
        let mut c: Vec<u8> = (0..4).flat_map(|k| [x[k], y[k]]).collect();
        for i in (1..8).rev() {
            c[i] = c[i].wrapping_sub(c[i - 1]);
        }
        unpredict(&mut c, 2, 32);
        assert_eq!((sample(&c, 0, 32), sample(&c, 1, 32)), (255, 186));
    }
}
