//! Xem trước nội dung file. Mỗi hàm ở đây trả về dữ liệu sẵn sàng cho giao diện.
pub mod archive;
pub mod color;
pub mod docx;
pub mod gs;
pub mod layers;
pub mod old;
pub mod pptx;
pub mod psd;
pub mod rar;
pub mod raw;
pub mod text;
pub mod win;
pub mod worker;
pub mod xlsx;
pub mod xml;
pub mod zipx;

use crate::lang::tr;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;

/// Ảnh điểm: 4 byte mỗi điểm, thứ tự lam-lục-đỏ-trong suốt.
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Pixels {
    /// Trang trắng tinh: Office hay lưu ảnh thu nhỏ rỗng, hiện biểu tượng còn hữu ích hơn.
    fn blank(&self) -> bool {
        let bright = |p: &[u8]| p[3] < 8 || p[..3].iter().all(|&v| v > 244);
        let ink = self.bgra.chunks_exact(4).filter(|p| !bright(p)).count();
        ink * 400 < self.bgra.len() / 4
    }
    /// Xoay/lật theo thẻ Orientation của EXIF.
    pub fn turn(self, o: u16) -> Pixels {
        if !(2..=8).contains(&o) {
            return self;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
        let mut out = vec![0u8; self.bgra.len()];
        for y in 0..nh {
            for x in 0..nw {
                let (sx, sy) = match o {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                let (s, d) = ((sy * w + sx) * 4, (y * nw + x) * 4);
                out[d..d + 4].copy_from_slice(&self.bgra[s..s + 4]);
            }
        }
        Pixels { w: nw as u32, h: nh as u32, bgra: out }
    }

    /// File BMP có kênh trong suốt: không phải nén nên hiện ra nhanh nhất.
    pub fn bmp(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.bgra.len() + 138);
        let n = self.bgra.len() as u32;
        v.extend(b"BM");
        v.extend((138 + n).to_le_bytes());
        v.extend([0; 4]);
        v.extend(138u32.to_le_bytes());
        v.extend(124u32.to_le_bytes());
        v.extend((self.w as i32).to_le_bytes());
        v.extend((-(self.h as i32)).to_le_bytes());
        v.extend([1, 0, 32, 0, 3, 0, 0, 0]);
        v.extend(n.to_le_bytes());
        v.extend([0; 16]);
        for m in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0xff00_0000] {
            v.extend(m.to_le_bytes());
        }
        v.extend(b"BGRs");
        v.resize(138, 0);
        v.extend(&self.bgra);
        v
    }
}

impl From<image::RgbImage> for Pixels {
    fn from(i: image::RgbImage) -> Self {
        let bgra = i.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect();
        Pixels { w: i.width(), h: i.height(), bgra }
    }
}

pub type Blob = (&'static str, Vec<u8>);

pub fn io_message(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(2 | 3) => tr("File không còn ở đây", "The file is no longer here").into(),
        Some(5) => tr("Windows không cho phép đọc file này", "Windows does not allow reading this file").into(),
        Some(32 | 33) => tr("File đang được chương trình khác khoá", "Another program has locked this file").into(),
        Some(53 | 64 | 67 | 121 | 1231) => tr("Không kết nối được ổ mạng", "Could not reach the network drive").into(),
        _ if e.kind() == std::io::ErrorKind::UnexpectedEof => tr("File bị thiếu dữ liệu, có thể chưa chép hoặc tải xong.", "The file is incomplete. It may still be copying or downloading.").into(),
        _ => format!("{} ({e})", tr("Không đọc được file", "Could not read the file")),
    }
}

pub fn ext(path: &str) -> String {
    let name = path.rsplit('\\').next().unwrap_or("");
    name.rsplit_once('.').filter(|x| !x.1.is_empty()).map(|x| x.1.to_lowercase()).unwrap_or_default()
}

const CODE: &str = " txt log ini cfg conf json jsonl xml html htm css scss less js mjs cjs ts tsx jsx vue svelte py rs go java kt c h cpp hpp cs php rb lua sh bash bat cmd ps1 psm1 sql yaml yml toml env gitignore srt vtt ass reg inf jsx jsxbin nfo properties gradle swift dart r tex lock map diff patch ";

/// Cách xem trước hợp với file.
pub fn kind(path: &str, dir: bool) -> &'static str {
    if dir {
        return "folder";
    }
    let e = ext(path);
    match e.as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico" => "image",
        "tif" | "tiff" | "heic" | "heif" | "jxr" | "wdp" | "dds" | "psd" | "psb" | "psdt" => "render",
        "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf" | "rw2" | "raf" | "pef" | "srw" => "render",
        "pdf" => "pdf",
        "ai" if head(path, 1024).is_some_and(|b| memchr::memmem::find(&b, b"%PDF-").is_some()) => "pdf",
        "eps" | "epsf" | "epsi" | "ps" | "ai" if gs::is_postscript(path) => "eps",
        "ai" | "cdr" | "indd" | "sketch" | "fig" | "procreate" | "xd" => "render",
        "xlsx" | "xlsm" | "xltx" | "xls" | "xlsb" | "ods" => "sheet",
        "docx" | "docm" | "dotx" | "doc" => "doc",
        "pptx" | "pptm" | "ppsx" | "potx" => "slides",
        "mp4" | "m4v" | "webm" | "mov" | "mkv" | "3gp" => "video",
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "oga" | "opus" => "audio",
        "csv" | "tsv" => "csv",
        "md" | "markdown" => "md",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "zip" | "jar" | "apk" | "xpi" | "nupkg" | "vsix" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "iso" | "cab" => "archive",
        "exe" | "dll" | "msi" | "sys" | "lnk" | "url" | "avi" | "wmv" | "flv" | "wma" | "ppt" | "ttc" | "db" => "none",
        e if CODE.contains(&format!(" {e} ")) => "text",
        // Đuôi lạ: nhìn vào nội dung.
        _ => match head(path, 4096) {
            Some(b) if !b.is_empty() && !text::is_binary(&b) => "text",
            _ => "none",
        },
    }
}

fn head(path: &str, n: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    File::open(path).ok()?.take(n as u64).read_to_end(&mut v).ok()?;
    Some(v)
}

/// Thông tin cơ bản, đọc trực tiếp từ đĩa nên luôn đúng tại thời điểm xem.
pub fn info(path: &str) -> Result<Value, String> {
    let m = std::fs::metadata(path).map_err(|e| io_message(&e))?;
    let secs = |t: u64| (t / 10_000_000) as i64 - 11_644_473_600;
    let a = m.file_attributes();
    let flags: Vec<&str> = [(1, tr("Chỉ đọc", "Read-only")), (2, tr("Ẩn", "Hidden")), (4, tr("Hệ thống", "System")), (0x800, tr("Nén", "Compressed")), (0x4000, tr("Mã hoá", "Encrypted")), (0x1000, tr("Ngoại tuyến", "Offline"))]
        .iter()
        .filter(|f| a & f.0 != 0)
        .map(|f| f.1)
        .collect();
    let e = ext(path);
    let kind = kind(path, m.is_dir());
    let target = (e == "lnk").then(|| win::link_target(path)).flatten();
    // Cỡ thật của ảnh, khi giao diện chỉ nhận bản thu nhỏ: để ghi đúng % và biết còn phóng nét được tới đâu.
    let real = match kind {
        "render" if matches!(e.as_str(), "psd" | "psb" | "psdt") => psd::size(path).map(|s| (s.0 as u32, s.1 as u32)),
        "render" if matches!(e.as_str(), "tif" | "tiff" | "heic" | "heif" | "jxr" | "wdp" | "dds") => win::image_size(path),
        "image" if m.file_size() >= 45_000_000 || matches!(e.as_str(), "jpg" | "jpeg" | "jfif" | "png" | "bmp") && !win::bare_cmyk(path) => win::image_size(path),
        _ => None,
    };
    Ok(json!({
        "path": path,
        "target": target,
        "dir": m.is_dir(),
        "size": m.file_size(),
        "created": secs(m.creation_time()),
        "modified": secs(m.last_write_time()),
        "accessed": secs(m.last_access_time()),
        "attrs": flags,
        "type": win::type_name(path, m.is_dir()),
        "ext": e,
        "kind": kind,
        "real": real,
    }))
}

/// Vùng `a` trên ảnh đã xoay theo thẻ EXIF `o` nằm ở đâu trên ảnh ghi trong file.
pub fn unturn([l, t, r, b]: [f64; 4], o: u16) -> [f64; 4] {
    match o {
        2 => [1. - r, t, 1. - l, b],
        3 => [1. - r, 1. - b, 1. - l, 1. - t],
        4 => [l, 1. - b, r, 1. - t],
        5 => [t, l, b, r],
        6 => [t, 1. - r, b, 1. - l],
        7 => [1. - b, 1. - r, 1. - t, 1. - l],
        8 => [1. - b, l, 1. - t, r],
        _ => [l, t, r, b],
    }
}

/// Vùng `a` (phần của ảnh) thành ô điểm ảnh [trái, trên, phải, dưới], luôn có ít nhất một điểm.
pub fn cells(a: [f64; 4], w: u32, h: u32) -> [u32; 4] {
    let at = |v: f64, n: u32| (v.clamp(0., 1.) * n as f64).round() as u32;
    let (x, y) = (at(a[0], w).min(w - 1), at(a[1], h).min(h - 1));
    [x, y, at(a[2], w).clamp(x + 1, w), at(a[3], h).clamp(y + 1, h)]
}

/// (thuộc tính của Windows, nhãn tiếng Việt, nhãn tiếng Anh)
const PROPS: [(&str, &str, &str); 25] = [
    ("System.Image.Dimensions", "Kích thước ảnh", "Image size"),
    ("System.Image.HorizontalResolution", "Độ phân giải in", "Print resolution"),
    ("System.Photo.DateTaken", "Ngày chụp", "Date taken"),
    ("System.Photo.CameraModel", "Máy ảnh", "Camera"),
    ("System.Photo.LensModel", "Ống kính", "Lens"),
    ("System.Photo.FNumber", "Khẩu độ", "Aperture"),
    ("System.Photo.ExposureTime", "Tốc độ", "Shutter speed"),
    ("System.Photo.ISOSpeed", "ISO", "ISO"),
    ("System.Photo.FocalLength", "Tiêu cự", "Focal length"),
    ("System.Media.Duration", "Thời lượng", "Duration"),
    ("System.Video.FrameWidth", "w", "w"),
    ("System.Video.FrameHeight", "h", "h"),
    ("System.Video.FrameRate", "Khung hình", "Frame rate"),
    ("System.Audio.EncodingBitrate", "Tốc độ bit", "Bit rate"),
    ("System.Music.Artist", "Nghệ sĩ", "Artist"),
    ("System.Music.AlbumTitle", "Album", "Album"),
    ("System.Title", "Tiêu đề", "Title"),
    ("System.Author", "Tác giả", "Author"),
    ("System.Document.LastAuthor", "Người sửa cuối", "Last edited by"),
    ("System.Document.PageCount", "Số trang", "Pages"),
    ("System.ApplicationName", "Tạo bằng", "Made with"),
    ("System.FileDescription", "Mô tả", "Description"),
    ("System.FileVersion", "Phiên bản", "Version"),
    ("System.Company", "Công ty", "Company"),
    ("System.Link.TargetParsingPath", "Trỏ tới", "Points to"),
];

/// Thông tin sâu hơn: [[nhãn, giá trị]...]
pub fn props(path: &str) -> Vec<(String, String)> {
    let names: Vec<&str> = PROPS.iter().map(|p| p.0).collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let (mut w, mut h) = (String::new(), String::new());
    for (i, v) in win::properties(path, &names) {
        match PROPS[i].1 {
            "Trỏ tới" => out.push((tr("Trỏ tới", "Points to").into(), win::link_target(path).unwrap_or(v))),
            "w" => w = v,
            "h" => h = v,
            l => out.push((tr(l, PROPS[i].2).into(), v)),
        }
    }
    if !w.is_empty() && !h.is_empty() {
        out.insert(0, (tr("Kích thước hình", "Frame size").into(), format!("{w} × {h}")));
    }
    let dims = tr("Kích thước ảnh", "Image size");
    let size = |a: u32, b: u32| (dims.to_string(), format!("{a} × {b}"));
    match ext(path).as_str() {
        "psd" | "psb" | "psdt" => {
            if let Some((w, h, mode)) = psd::size(path) {
                out.retain(|p| p.0 != dims);
                out.insert(0, size(w as u32, h as u32));
                out.insert(1, (tr("Hệ màu", "Color mode").into(), mode.into()));
                if !psd::has_merged(path) {
                    out.insert(2, (tr("Xem trước", "Preview").into(), tr("Ghép từ layer", "Combined from layers").into()));
                }
            }
        }
        "tif" | "tiff" | "heic" | "webp" | "avif" if !out.iter().any(|p| p.0 == dims) => {
            out.splice(0..0, win::image_size(path).map(|(w, h)| size(w, h)));
        }
        _ => {}
    }
    out
}

/// Ảnh xem trước nằm sẵn trong file của các phần mềm thiết kế.
fn embedded(path: &str) -> Option<Vec<u8>> {
    let e = ext(path);
    let b = head(path, 4)?;
    if b.starts_with(b"PK") {
        let z = &mut zipx::open(path).ok()?;
        return [
            "previews/thumbnail.png",
            "metadata/thumbnails/thumbnail.png",
            "metadata/thumbnails/thumbnail.bmp",
            "previews/preview.png",
            "thumbnail.png",
            "QuickLook/Thumbnail.png",
            "preview.png",
            "docProps/thumbnail.jpeg",
            "docProps/thumbnail.png",
        ]
        .iter()
        .find_map(|n| zipx::bytes(z, n, 32 << 20));
    }
    if b == [0xc5, 0xd0, 0xd3, 0xc6] {
        // EPS kèm ảnh TIFF.
        let h = head(path, 32)?;
        let at = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as u64;
        let (off, len) = (at(20), at(24));
        if len > 0 {
            return read_at(path, off, len.min(200 << 20) as usize);
        }
    }
    if matches!(e.as_str(), "ai" | "eps" | "indd" | "indt") {
        // Ảnh thu nhỏ JPEG mà Adobe ghi trong phần mô tả XMP.
        let tag = b"xmpGImg:image>";
        for span in [1 << 20, 24 << 20] {
            let b = read_at(path, 0, span)?;
            if let Some(a) = memchr::memmem::find(&b, tag).map(|a| a + tag.len()) {
                if let Some(n) = memchr::memchr(b'<', &b[a..]) {
                    return base64(&b[a..a + n]);
                }
            }
        }
    }
    None
}

pub fn base64(s: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    // XMP ngắt dòng bằng "&#xA;".
    let mut skip = false;
    for &c in s {
        let v = match c {
            b'&' => {
                skip = true;
                continue;
            }
            b';' => {
                skip = false;
                continue;
            }
            _ if skip => continue,
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    (out.len() > 100).then_some(out)
}

pub fn read_at(path: &str, off: u64, len: usize) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    f.seek(SeekFrom::Start(off)).ok()?;
    let mut v = Vec::with_capacity(len);
    f.take(len as u64).read_to_end(&mut v).ok()?;
    Some(v)
}

/// Ảnh lớn để xem, cạnh dài không quá `max`.
pub fn render(path: &str, max: u32) -> Result<Blob, String> {
    let bmp = |p: Pixels| ("image/bmp", p.bmp());
    let fail = |_| tr("Không giải mã được ảnh này", "Could not decode this image").to_string();
    match ext(path).as_str() {
        "psd" | "psb" | "psdt" => match psd::composite(path, max as usize) {
            Ok(i) => Ok(bmp(i)),
            Err(e) => psd::thumbnail(path).map(|b| ("image/jpeg", b)).ok_or_else(|| match e.kind() {
                std::io::ErrorKind::Unsupported | std::io::ErrorKind::InvalidData => e.to_string(),
                _ => io_message(&e),
            }),
        },
        "cr2" | "nef" | "arw" | "dng" | "orf" | "rw2" | "pef" | "srw" | "raf" | "cr3" => match raw::jpeg(path, false) {
            Some(b) => Ok(("image/jpeg", b)),
            None => win::image(path, max).map(bmp).map_err(fail),
        },
        "ai" | "eps" | "epsf" | "epsi" | "cdr" | "indd" | "sketch" | "fig" | "procreate" | "xd" => {
            let b = embedded(path).ok_or(tr("File này không kèm ảnh xem trước", "This file has no embedded preview"))?;
            win::image_bytes(&b, max).map(bmp).map_err(fail)
        }
        _ => win::image(path, max).map(bmp).map_err(fail),
    }
}

/// Một vùng của ảnh ở độ nét cao, cạnh dài không quá `max` điểm.
pub fn area(path: &str, max: u32, a: [f64; 4]) -> Result<Blob, String> {
    let bmp = |p: Pixels| ("image/bmp", p.bmp());
    match ext(path).as_str() {
        "psd" | "psb" | "psdt" => psd::merged(path, max as usize, Some(a)).map(bmp).map_err(|e| e.to_string()),
        _ => win::image_area(path, max, Some(a)).map(bmp).map_err(|e| e.message()),
    }
}

/// Ảnh thu nhỏ cho lưới kết quả; None thì giao diện dùng biểu tượng.
pub fn thumb(path: &str, size: u32) -> Option<Blob> {
    let bmp = |p: Pixels| ("image/bmp", p.bmp());
    match ext(path).as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "bmp" | "gif" | "tif" | "tiff" => win::image(path, size).ok().map(bmp),
        "psd" | "psb" | "psdt" => {
            if size <= 170 {
                if let Some(b) = psd::thumbnail(path) {
                    return Some(("image/jpeg", b));
                }
            }
            psd::composite(path, size as usize).ok().map(bmp)
        }
        "cr2" | "nef" | "arw" | "dng" | "orf" | "rw2" | "pef" | "srw" => {
            let small = raw::jpeg(path, size <= 160);
            small.and_then(|b| win::image_bytes(&b, size).ok()).or_else(|| win::thumbnail(path, size)).map(bmp)
        }
        "ai" | "eps" | "cdr" | "indd" | "sketch" | "fig" | "procreate" | "xd" | "docx" | "xlsx" | "pptx" => {
            win::image_bytes(&embedded(path)?, size).ok().filter(|p| !p.blank()).map(bmp)
        }
        _ => win::thumbnail(path, size).map(bmp),
    }
}

/// Ảnh nằm trong file Office.
pub fn part(path: &str, name: &str) -> Option<Blob> {
    let b = zipx::bytes(&mut zipx::open(path).ok()?, name, 80 << 20)?;
    let mime = match ext(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "emf" | "wmf" => return None,
        _ => return win::image_bytes(&b, 2400).ok().map(|p| ("image/bmp", p.bmp())),
    };
    Some((mime, b))
}

pub fn mime(path: &str) -> &'static str {
    match ext(path).as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp4" | "m4v" | "mov" | "3gp" => "video/mp4",
        "webm" | "mkv" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// "~$ten.docx": file Office tự tạo lúc đang mở tài liệu, bên trong chỉ có tên người mở.
pub fn unlocked(path: &str) -> Result<(), String> {
    let name = path.rsplit('\\').next().unwrap_or(path);
    if name.starts_with("~$") {
        return Err(tr("File tạm do Office tự tạo khi tài liệu đang mở, không có nội dung để xem.", "A temporary file Office creates while a document is open. There is nothing to preview.").into());
    }
    Ok(())
}

pub fn sheet(path: &str, i: Option<usize>, loc: &xlsx::Locale) -> Result<Value, String> {
    unlocked(path)?;
    let zip = head(path, 2).is_some_and(|b| b == b"PK");
    match ext(path).as_str() {
        "xlsb" | "ods" => old::sheet(path, i, loc),
        // Nhiều sàn TMĐT xuất file .xls mà ruột là .xlsx.
        "xls" if !zip => old::sheet(path, i, loc),
        _ if xlsx::is_ole(path) => Err(tr("File Excel này có mật khẩu", "This Excel file is password protected").into()),
        _ => xlsx::preview(path, i, loc),
    }
}

pub fn doc(path: &str) -> Result<Value, String> {
    unlocked(path)?;
    match ext(path).as_str() {
        _ if head(path, 2).is_some_and(|b| b == b"PK") => docx::preview(path),
        "doc" => old::doc(path),
        _ => Err(tr("File Word này có mật khẩu hoặc bị hỏng", "This Word file is password protected or damaged").into()),
    }
}

/// {text, enc, cut}
pub fn plain(path: &str) -> Result<Value, String> {
    let limit = 400 << 10;
    let b = text::head(path, limit)?;
    if text::is_binary(&b) {
        return Err(tr("Đây không phải file chữ", "This is not a text file").into());
    }
    let (t, enc) = text::decode(&b);
    Ok(json!({"text": t, "enc": enc, "cut": b.len() as u64 == limit}))
}

pub fn table(path: &str) -> Result<Value, String> {
    let limit = 2 << 20;
    let b = text::head(path, limit)?;
    let (t, enc) = text::decode(&b);
    let rows = text::csv(&t, 1000);
    Ok(json!({"cut": rows.len() == 1000 || b.len() as u64 == limit, "rows": rows, "enc": enc}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_of_turned_photo() {
        let cut = |p: &Pixels, a: [f64; 4]| {
            let [x, y, x1, y1] = cells(a, p.w, p.h);
            let bgra = (y..y1).flat_map(|y| (x..x1).flat_map(move |x| { let i = ((y * p.w + x) * 4) as usize; p.bgra[i..i + 4].to_vec() })).collect();
            Pixels { w: x1 - x, h: y1 - y, bgra }
        };
        let whole = || Pixels { w: 8, h: 4, bgra: (0..32u8).flat_map(|i| [i; 4]).collect() };
        for o in 1..=8 {
            let seen = whole().turn(o);
            let a = [1. / seen.w as f64, 2. / seen.h as f64, 3. / seen.w as f64, 3. / seen.h as f64];
            let (want, got) = (cut(&seen, a), cut(&whole(), unturn(a, o)).turn(o));
            assert_eq!((want.w, want.h, want.bgra), (got.w, got.h, got.bgra), "{o}");
        }
    }
    use std::io::{Read, Write};

    /// Đọc thử file bị làm hỏng ngẫu nhiên. Chạy: FASTFIND_HONG=<file danh sách> cargo test --lib hong -- --ignored --nocapture
    #[test]
    #[ignore]
    fn hong() {
        let list = std::fs::read_to_string(std::env::var("FASTFIND_HONG").unwrap()).unwrap();
        let dir = std::env::temp_dir().join("fastfind-hong");
        std::fs::create_dir_all(&dir).unwrap();
        win::init(false);
        let loc = xlsx::Locale { dec: ",".into(), tho: ".".into(), date: "dd/MM/yyyy".into() };
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n.max(1) as u64) as usize
        };
        let spoil = move |b: &mut Vec<u8>, rnd: &mut dyn FnMut(usize) -> usize| {
            if b.is_empty() {
                return;
            }
            match rnd(4) {
                0 => b.truncate(rnd(b.len())),
                1 => (0..1 + rnd(20)).for_each(|_| { let i = rnd(b.len()); b[i] = rnd(256) as u8 }),
                2 => { let i = rnd(b.len().min(2048)); let e = (i + 4).min(b.len()); b[i..e].fill(0xff) }
                _ => { let i = rnd(b.len()); let e = (i + 1 + rnd(60)).min(b.len()); b.drain(i..e); }
            }
        };
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|i| if let Some(l) = i.location() { println!("VẤP {}:{} {i}", l.file(), l.line()) }));
        let (mut runs, mut falls, end) = (0, 0, std::time::Instant::now() + std::time::Duration::from_secs(50));
        'all: loop {
            for path in list.lines().filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 3 << 20)) {
                if std::time::Instant::now() > end {
                    break 'all;
                }
                let mut b = std::fs::read(path).unwrap();
                if b.starts_with(b"PK") && rnd(4) > 0 {
                    // Làm hỏng một phần bên trong rồi gói lại.
                    let mut z = zipx::open(path).unwrap();
                    let names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
                    let victims: Vec<&String> = names.iter().filter(|n| n.ends_with(".xml") || n.ends_with(".rels")).collect();
                    let victim = victims.get(rnd(victims.len())).map(|v| v.to_string());
                    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
                    for n in &names {
                        let mut v = Vec::new();
                        if z.by_name(n).is_ok_and(|mut e| e.read_to_end(&mut v).is_err()) {
                            continue;
                        }
                        if victim.as_ref() == Some(n) {
                            spoil(&mut v, &mut rnd);
                        }
                        w.start_file(n.as_str(), zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
                        w.write_all(&v).unwrap();
                    }
                    b = w.finish().unwrap().into_inner();
                } else {
                    spoil(&mut b, &mut rnd);
                }
                let f = dir.join(format!("hong.{}", ext(path)));
                // Đọc xong phải nhả file ngay, để người dùng còn đổi tên hay xoá được.
                if std::fs::write(&f, &b).is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    println!("VẤP file còn bị giữ: .{} (sau 0,4 giây: {})", ext(path), if std::fs::write(&f, &b).is_err() { "vẫn giữ" } else { "đã nhả" });
                    continue;
                }
                let p = f.to_str().unwrap();
                let t = std::time::Instant::now();
                let r = std::panic::catch_unwind(|| match kind(p, false) {
                    "render" => drop(render(p, 800)),
                    "doc" => drop(doc(p)),
                    "sheet" => drop(sheet(p, None, &loc)),
                    "slides" => { let _ = pptx::info(p); let _ = pptx::slide(p, 0); }
                    "archive" => drop(archive::list(p)),
                    "csv" => drop(table(p)),
                    _ => drop(plain(p)),
                });
                runs += 1;
                if r.is_err() || t.elapsed().as_secs() > 4 {
                    falls += 1;
                    println!("  {} s, {path}", t.elapsed().as_secs());
                    let _ = std::fs::copy(p, dir.join(format!("{falls}.{}", ext(path))));
                }
            }
        }
        std::panic::set_hook(quiet);
        println!("đã thử {runs} file hỏng, vấp hoặc chậm: {falls}");
    }
}
