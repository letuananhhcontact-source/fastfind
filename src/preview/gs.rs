//! EPS và PostScript: nhờ Ghostscript có sẵn trên máy (đi kèm PDF24, hoặc cài riêng) đổi sang PDF.
//! PDF vẫn là nét vector nên phóng to bao nhiêu cũng sắc. Bản đã đổi được giữ lại trong thư mục
//! tạm để lần sau mở ngay.
use crate::lang::tr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Tổng dung lượng bản đã đổi được phép giữ lại.
const KEEP: u64 = 300 << 20;
const PATIENCE: Duration = Duration::from_secs(120);

pub fn is_postscript(path: &str) -> bool {
    match super::ext(path).as_str() {
        "eps" | "epsf" | "epsi" => true,
        // ".ps" còn là đuôi của mã đổ bóng và vài thứ khác.
        "ps" | "ai" => super::head(path, 4).is_some_and(|b| b.starts_with(b"%!PS") || b.starts_with(&[0xc5, 0xd0, 0xd3, 0xc6])),
        _ => false,
    }
}

/// Đọc một chuỗi trong HKEY_LOCAL_MACHINE.
fn registry(key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    let (key, name) = (crate::volume::wide(key), crate::volume::wide(name));
    let mut b = [0u16; 520];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n)
    };
    let end = b.iter().position(|&c| c == 0)?;
    (r == 0 && end > 0).then(|| String::from_utf16_lossy(&b[..end]))
}

/// Chỉ dùng bản đã cài đàng hoàng trên máy, không chạy file cùng tên nằm rải rác nơi khác.
fn program() -> Option<PathBuf> {
    static FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut slot = FOUND.lock().unwrap();
    if let Some(p) = slot.as_ref().filter(|p| p.is_file()) {
        return Some(p.clone());
    }
    let mut tries = Vec::new();
    let mut under = |root: PathBuf| {
        // C:\Program Files\gs\gs10.05.1\bin hoặc C:\Program Files\PDF24\gs\bin: lấy bản mới nhất.
        let mut v: Vec<PathBuf> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
        v.sort();
        tries.extend(v.into_iter().rev());
    };
    for k in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(d) = std::env::var_os(k) {
            under(Path::new(&d).join("gs"));
            under(Path::new(&d).join("PDF24"));
        }
    }
    if let Some(d) = registry(r"SOFTWARE\PDF24", "InstallDir") {
        tries.push(Path::new(&d).join(r"gs\bin"));
    }
    *slot = tries.iter().flat_map(|d| ["gswin64c.exe", "gswin32c.exe"].map(|n| d.join(n))).find(|p| p.is_file());
    slot.clone()
}

fn shelf() -> PathBuf {
    std::env::temp_dir().join("FastFind-xem")
}

/// Bỏ bớt bản lâu không xem tới.
fn tidy(dir: &Path) {
    let mut v: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut sum = 0;
    for (when, size, p) in v {
        sum += size;
        let broken = p.extension().is_some_and(|x| x == "part") && when.elapsed().is_ok_and(|t| t > PATIENCE * 2);
        if sum > KEEP || broken {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Đường dẫn bản PDF của `path`. `started` nhận tiến trình đang đổi, để bên ngoài dừng được nó.
pub fn to_pdf(path: &str, started: impl FnOnce(Arc<Mutex<Child>>)) -> Result<String, String> {
    let m = std::fs::metadata(path).map_err(|e| super::io_message(&e))?;
    let mut h = DefaultHasher::new();
    (path.to_lowercase(), m.modified().ok(), m.len()).hash(&mut h);
    let dir = shelf();
    let out = dir.join(format!("{:016x}.pdf", h.finish()));
    let ready = |p: &Path| p.to_string_lossy().into_owned();
    if let Ok(f) = std::fs::File::options().write(true).open(&out) {
        // Đánh dấu vừa dùng tới.
        let _ = f.set_modified(SystemTime::now());
        return Ok(ready(&out));
    }
    let gs = program().ok_or(tr("Muốn xem trọn file EPS, máy cần có Ghostscript hoặc PDF24 Creator.", "To see the whole EPS file, install Ghostscript or PDF24 Creator."))?;
    std::fs::create_dir_all(&dir).map_err(|e| super::io_message(&e))?;
    tidy(&dir);
    let part = dir.join(format!("{:016x}-{}.part", h.finish(), std::process::id()));
    let child = Command::new(gs)
        .args(["-q", "-dNOPAUSE", "-dBATCH", "-dSAFER", "-dEPSCrop", "-dLastPage=100", "-sDEVICE=pdfwrite", "-dCompatibilityLevel=1.6"])
        // Đổi mực in sang màu màn hình bằng hồ sơ màu của Ghostscript, đúng hơn để bộ vẽ PDF tự đoán.
        .args(["-sColorConversionStrategy=RGB", "-dAutoRotatePages=/None"])
        .args(["-dDownsampleColorImages=false", "-dDownsampleGrayImages=false", "-dDownsampleMonoImages=false"])
        .args(["-dAutoFilterColorImages=false", "-dColorImageFilter=/FlateEncode", "-dAutoFilterGrayImages=false", "-dGrayImageFilter=/FlateEncode"])
        // Dấu % trong đường dẫn là ký hiệu số trang của Ghostscript.
        .arg(format!("-sOutputFile={}", ready(&part).replace('%', "%%")))
        .arg("-f")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Không hiện cửa sổ, nhường CPU cho việc người dùng đang làm.
        .creation_flags(0x0800_0000 | 0x4000)
        .spawn()
        .map_err(|e| format!("{} ({e})", tr("Không chạy được Ghostscript", "Could not run Ghostscript")))?;
    let child = Arc::new(Mutex::new(child));
    started(child.clone());
    let t = Instant::now();
    let done = loop {
        let state = child.lock().unwrap().try_wait();
        match state {
            Ok(Some(s)) => break s.success(),
            Ok(None) if t.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(12)),
            _ => {
                let mut c = child.lock().unwrap();
                let _ = c.kill();
                let _ = c.wait();
                break false;
            }
        }
    };
    // File PDF không có trang nào thì chỉ dài vài trăm byte.
    if done && std::fs::metadata(&part).is_ok_and(|m| m.len() > 600) && std::fs::rename(&part, &out).is_ok() {
        return Ok(ready(&out));
    }
    let _ = std::fs::remove_file(&part);
    Err(if t.elapsed() >= PATIENCE { tr("File này quá nặng để xem trước.", "This file is too heavy to preview.") } else { tr("Không giải mã được file này.", "Could not decode this file.") }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EPS tối giản không có showpage, tên file có dấu và ký tự %: đổi được, lần hai lấy bản đã giữ.
    #[test]
    fn tiny_eps() {
        if program().is_none() {
            return;
        }
        let p = std::env::temp_dir().join(format!("tn-trà 50% sen-{}.eps", std::process::id()));
        std::fs::write(&p, "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 200 100\n1 0 0 setrgbcolor 0 0 100 100 rectfill\n%%EOF\n").unwrap();
        let s = p.to_str().unwrap();
        assert!(is_postscript(s));
        let mut ran = 0;
        let a = to_pdf(s, |_| ran += 1).unwrap();
        assert!(std::fs::read(&a).unwrap().starts_with(b"%PDF-1.6"));
        assert_eq!((to_pdf(s, |_| ran += 1).unwrap(), ran), (a.clone(), 1));
        super::super::win::init(false);
        let (n, size) = super::super::win::pdf_pages(&a, 9).unwrap();
        assert!(n == 1 && (size[0].0 / size[0].1 - 2.).abs() < 0.02, "{n} {size:?}");
        // Nửa trái đỏ, nửa phải trắng; và vẽ riêng góc phải thì chỉ có trắng.
        let px = |r| super::super::win::image_bytes(&super::super::win::pdf_page(&a, 0, 200, r).unwrap(), 400).unwrap();
        let all = px(None);
        assert_eq!((all.w, all.h), (200, 100));
        assert_eq!((&all.bgra[50 * 800 + 200..][..3], &all.bgra[50 * 800 + 600..][..3]), (&[0, 0, 255][..], &[255, 255, 255][..]));
        let part = px(Some([0.25, 0., 0.75, 1.]));
        assert_eq!((part.w, part.h), (200, 200));
        assert_eq!((&part.bgra[100 * 800 + 200..][..3], &part.bgra[100 * 800 + 600..][..3]), (&[0, 0, 255][..], &[255, 255, 255][..]));
        std::fs::remove_file(&p).unwrap();
        std::fs::remove_file(&a).unwrap();
    }

    #[test]
    fn broken_eps() {
        if program().is_none() {
            return;
        }
        let p = std::env::temp_dir().join(format!("tn-hong-{}.eps", std::process::id()));
        std::fs::write(&p, "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 200 100\n1 0 0 setrgbcolor khongcolenhnay\n").unwrap();
        assert!(to_pdf(p.to_str().unwrap(), |_| {}).is_err());
        std::fs::remove_file(&p).unwrap();
    }
}
