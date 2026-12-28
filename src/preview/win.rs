//! Những gì Windows làm sẵn: ảnh thu nhỏ, biểu tượng, giải mã ảnh, vẽ PDF, thuộc tính file.
use crate::lang::tr;
use super::Pixels;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::cell::RefCell;
use std::time::Instant;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::BitmapEncoder;
use windows::Storage::Streams::{DataReader, IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Foundation::Rect;
use windows::Win32::Foundation::{GENERIC_READ, PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream};
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Interface};

type Res<T> = windows::core::Result<T>;

/// Mỗi luồng nền gọi một lần trước khi dùng các hàm dưới đây.
pub fn init(apartment: bool) {
    let mode = if apartment { COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE } else { COINIT_MULTITHREADED };
    unsafe {
        let _ = CoInitializeEx(None, mode);
    }
}

/// Luồng làm việc nặng nhường máy cho giao diện và các ứng dụng khác.
pub fn yielding() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

fn bitmap(h: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut b = BITMAP::default();
        GetObjectW(h.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        let (w, hh) = (b.bmWidth, b.bmHeight.abs());
        let mut out = None;
        if w > 0 && hh > 0 && w <= 4096 && hh <= 4096 {
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -hh,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let mut px = vec![0u8; (w * hh * 4) as usize];
            let dc = GetDC(None);
            let n = GetDIBits(dc, h, 0, hh as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            if n > 0 {
                let alpha = b.bmBitsPixel == 32 && px.chunks_exact(4).any(|p| p[3] != 0);
                for p in px.chunks_exact_mut(4) {
                    if !alpha {
                        p[3] = 255;
                    } else if p[3] != 0 && p[3] != 255 {
                        // Shell trả màu đã nhân sẵn độ trong; trình duyệt cần màu gốc.
                        let a = p[3] as u32;
                        for c in &mut p[..3] {
                            *c = (*c as u32 * 255 / a).min(255) as u8;
                        }
                    }
                }
                out = Some(Pixels { w: w as u32, h: hh as u32, bgra: px });
            }
        }
        let _ = DeleteObject(h.into());
        out
    }
}

fn item<T: Interface>(path: &str) -> Res<T> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

/// Ảnh thu nhỏ do Windows tạo. Không ghi vào bộ đệm của Explorer trên ổ C.
pub fn thumbnail(path: &str, size: u32) -> Option<Pixels> {
    unsafe {
        let it: IShellItem = item(path).ok()?;
        let cache: IThumbnailCache = CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut shared = None;
        cache.GetThumbnail(&it, size, WTS_EXTRACT | WTS_EXTRACTDONOTCACHE | WTS_SCALETOREQUESTEDSIZE, Some(&mut shared), None, None).ok()?;
        bitmap(shared?.Detach().ok()?)
    }
}

/// Biểu tượng của file như trong Explorer.
pub fn icon(path: &str, size: u32) -> Option<Pixels> {
    unsafe {
        icon_of(&item(path).ok()?, size)
    }
}

/// Ngay lúc mới mở app, Windows có thể từ chối lần hỏi biểu tượng đầu tiên: hỏi lại là được.
unsafe fn icon_of(f: &IShellItemImageFactory, size: u32) -> Option<Pixels> {
    for wait in [0, 60, 200, 500] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        match unsafe { f.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) } {
            Ok(h) => return bitmap(h),
            Err(e) if cfg!(debug_assertions) || std::env::var_os("FASTFIND_UI").is_some() => eprintln!("icon {size} {wait}: {e}"),
            Err(_) => {}
        }
    }
    None
}

/// Biểu tượng chung của một loại file, không cần file đó có thật: không đụng tới ổ mạng.
pub fn type_icon(ext: &str, size: u32) -> Option<Pixels> {
    unsafe {
        let name = if ext == "folder" { std::env::var("SystemRoot").ok()? } else { format!(r"C:\x.{ext}") };
        if ext == "folder" {
            return icon(&name, size);
        }
        let id = SHSimpleIDListFromPath(&HSTRING::from(name));
        if id.is_null() {
            return None;
        }
        let f = SHCreateItemFromIDList::<IShellItemImageFactory>(id);
        windows::Win32::System::Com::CoTaskMemFree(Some(id as *const _));
        icon_of(&f.ok()?, size)
    }
}

pub fn type_name(path: &str, dir: bool) -> String {
    let mut i = SHFILEINFOW::default();
    let attr = if dir { 16 } else { 128 };
    unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(attr),
            Some(&mut i),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        );
    }
    let n = i.szTypeName.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&i.szTypeName[..n])
}

// ---------- Giải mã ảnh (WIC) ----------

fn wic() -> Res<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Ảnh mang hồ sơ màu riêng (điện thoại, máy ảnh, ảnh in CMYK) thì đổi về sRGB, để màu giống như khi mở bằng trình duyệt.
fn srgb(f: &IWICImagingFactory, fr: &IWICBitmapFrameDecode, src: &IWICBitmapSource) -> Option<IWICColorTransform> {
    unsafe {
        let mut n = 0;
        fr.GetColorContexts(&mut [], &mut n).ok()?;
        let mut all: Vec<_> = (0..n.min(8)).map(|_| f.CreateColorContext().ok()).collect();
        fr.GetColorContexts(&mut all, &mut n).ok()?;
        let from = all.into_iter().flatten().find(|c| c.GetType() == Ok(WICColorContextProfile))?;
        // Lượt hỏi độ dài luôn báo thiếu chỗ chứa, chỉ cần con số trả về.
        let _ = from.GetProfileBytes(&mut [], &mut n);
        let mut b = vec![0u8; n as usize];
        from.GetProfileBytes(&mut b, &mut n).ok()?;
        if b.windows(4).any(|w| w == b"sRGB") || b.windows(8).any(|w| w == b"\0s\0R\0G\0B") {
            return None;
        }
        let to = f.CreateColorContext().ok()?;
        to.InitializeFromExifColorSpace(1).ok()?;
        let t = f.CreateColorTransformer().ok()?;
        t.Initialize(src, &from, &to, &GUID_WICPixelFormat32bppBGRA).ok()?;
        Some(t)
    }
}

/// Máy ảnh và điện thoại ghi hướng xoay vào thẻ EXIF chứ không xoay ảnh. 1: không xoay.
fn turned(fr: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let mut v = PROPVARIANT::default();
        let read = fr.GetMetadataQueryReader().and_then(|m| m.GetMetadataByName(windows::core::w!("System.Photo.Orientation"), &mut v));
        read.ok().and_then(|_| u16::try_from(&v).ok()).unwrap_or(1)
    }
}

/// `area`: chỉ lấy một vùng (trái, trên, phải, dưới; tính theo phần của ảnh), để phóng to vẫn nét.
fn decode(f: &IWICImagingFactory, d: &IWICBitmapDecoder, max: u32, area: Option<[f64; 4]>) -> Res<Pixels> {
    unsafe {
        let fr = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        let turn = turned(&fr);
        let mut src: IWICBitmapSource = fr.cast()?;
        if let Some(a) = area {
            let [x, y, x1, y1] = super::cells(super::unturn(a, turn), w, h);
            let c = f.CreateBitmapClipper()?;
            c.Initialize(&src, &WICRect { X: x as i32, Y: y as i32, Width: (x1 - x) as i32, Height: (y1 - y) as i32 })?;
            src = c.cast()?;
            (w, h) = (x1 - x, y1 - y);
        }
        let k = (max as f64 / w.max(h) as f64).min(1.);
        let (sw, sh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
        if k < 1. {
            // Đặt ngay sau khung hình để JPEG được giải mã thẳng ở cỡ nhỏ.
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, sw, sh, WICBitmapInterpolationModeFant)?;
            src = s.cast()?;
        }
        let mut px = vec![0u8; (sw * sh * 4) as usize];
        if srgb(f, &fr, &src).is_none_or(|c| c.CopyPixels(std::ptr::null(), sw * 4, &mut px).is_err()) {
            let c = f.CreateFormatConverter()?;
            c.Initialize(&src, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
            c.CopyPixels(std::ptr::null(), sw * 4, &mut px)?;
        }
        Ok(Pixels { w: sw, h: sh, bgra: px }.turn(turn))
    }
}

/// Bộ đọc HEIC/AVIF/WebP của Windows giữ file rất lâu sau khi đọc xong, làm người dùng
/// không xoá hay đổi tên được: chép vào RAM rồi mới giải mã.
fn sticky(path: &str) -> Option<Vec<u8>> {
    let e = super::ext(path);
    let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 200 << 20);
    (small && matches!(e.as_str(), "heic" | "heif" | "avif" | "webp" | "jxr" | "wdp" | "dds")).then(|| std::fs::read(path).ok()).flatten()
}

pub fn image(path: &str, max: u32) -> Res<Pixels> {
    image_area(path, max, None)
}

pub fn image_area(path: &str, max: u32, area: Option<[f64; 4]>) -> Res<Pixels> {
    let f = wic()?;
    unsafe {
        let d = match sticky(path) {
            Some(b) => {
                let s = SHCreateMemStream(Some(&b)).ok_or(windows::core::Error::empty())?;
                f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            }
            None => f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?,
        };
        decode(&f, &d, max, area)
    }
}

pub fn image_bytes(b: &[u8], max: u32) -> Res<Pixels> {
    let f = wic()?;
    unsafe {
        let s = SHCreateMemStream(Some(b)).ok_or(windows::core::Error::empty())?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        decode(&f, &d, max, None)
    }
}

/// Ảnh CMYK không kèm hồ sơ màu: mỗi nơi đoán một kiểu, nên để nguyên cho khung xem tự hiện.
pub fn bare_cmyk(path: &str) -> bool {
    unsafe {
        let mut n = 0;
        let fr = wic().and_then(|f| f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)).and_then(|d| d.GetFrame(0));
        fr.is_ok_and(|fr| fr.GetPixelFormat() == Ok(GUID_WICPixelFormat32bppCMYK) && fr.GetColorContexts(&mut [], &mut n).is_ok() && n == 0)
    }
}

/// Cỡ ảnh như khi nhìn thấy, tức là sau khi đã xoay.
pub fn image_size(path: &str) -> Option<(u32, u32)> {
    unsafe {
        let f = wic().ok()?;
        let d = match sticky(path) {
            Some(b) => f.CreateDecoderFromStream(&SHCreateMemStream(Some(&b))?, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?,
            None => f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?,
        };
        let (mut w, mut h) = (0, 0);
        let fr = d.GetFrame(0).ok()?;
        fr.GetSize(&mut w, &mut h).ok()?;
        Some(if (5..=8).contains(&turned(&fr)) { (h, w) } else { (w, h) })
    }
}

// ---------- PDF ----------

thread_local! {
    /// Tài liệu đang xem, giữ mở để lật trang nhanh.
    static PDF: RefCell<Option<(String, PdfDocument, Instant)>> = const { RefCell::new(None) };
}

pub fn pdf_release(older: std::time::Duration) {
    PDF.with_borrow_mut(|p| {
        if p.as_ref().is_some_and(|p| p.2.elapsed() >= older) {
            *p = None;
        }
    });
}

fn pdf(path: &str) -> Res<PdfDocument> {
    // Xuất lại PDF cùng tên thì phải thấy bản mới.
    let key = std::fs::metadata(path).map_or(String::new(), |m| format!("{path}|{:?}|{}", m.modified().ok(), m.len()));
    if let Some(d) = PDF.with_borrow_mut(|p| {
        let p = p.as_mut().filter(|p| p.0 == key)?;
        p.2 = Instant::now();
        Some(p.1.clone())
    }) {
        return Ok(d);
    }
    PDF.set(None);
    let d = unsafe {
        // File vừa phải thì chép vào RAM: đang xem vẫn đổi tên, xoá, lưu đè được.
        let copy = std::fs::metadata(path).is_ok_and(|m| m.len() < 40 << 20).then(|| std::fs::read(path).ok()).flatten();
        let s = match copy.and_then(|b| SHCreateMemStream(Some(&b))) {
            Some(s) => s,
            // STGM_READ | STGM_SHARE_DENY_NONE
            None => SHCreateStreamOnFileEx(&HSTRING::from(path), 0x40, 0, false, None)?,
        };
        let r: IRandomAccessStream = CreateRandomAccessStreamOverStream(&s, BSOS_DEFAULT)?;
        PdfDocument::LoadFromStreamAsync(&r)?.join()?
    };
    PDF.set(Some((key, d.clone(), Instant::now())));
    Ok(d)
}

/// Kích thước (rộng, cao) của từng trang, tối đa `limit` trang; và tổng số trang.
pub fn pdf_pages(path: &str, limit: u32) -> Result<(u32, Vec<(f32, f32)>), String> {
    let d = pdf(path).map_err(|e| {
        // ERROR_WRONG_PASSWORD
        if e.code().0 as u32 == 0x8007_052B { tr("File PDF này có mật khẩu", "This PDF is password protected").to_string() } else { tr("Không mở được file PDF này", "Could not open this PDF").to_string() }
    })?;
    let n = d.PageCount().map_err(|e| e.message())?;
    let v = (0..n.min(limit)).map(|i| d.GetPage(i).and_then(|p| p.Size()).map_or((595., 842.), |s| (s.Width, s.Height))).collect();
    Ok((n, v))
}

/// Trang `i` dưới dạng file BMP rộng `width`; có `area` thì chỉ vẽ vùng đó của trang.
pub fn pdf_page(path: &str, i: u32, width: u32, area: Option<[f64; 4]>) -> Res<Vec<u8>> {
    // Windows nhân cỡ yêu cầu với tỉ lệ phóng của màn hình (125%, 150%...). Đo ở lần vẽ đầu rồi chia lại,
    // không thì trang nào cũng vẽ thừa điểm ảnh. Đơn vị: phần nghìn.
    static EXTRA: AtomicU32 = AtomicU32::new(1000);
    let extra = EXTRA.load(Relaxed) as f32 / 1000.;
    let page = pdf(path)?.GetPage(i)?;
    let o = PdfPageRenderOptions::new()?;
    let mut s = page.Size()?;
    if let Some([x, y, x1, y1]) = area.map(|a| a.map(|v| v as f32)) {
        let r = Rect { X: x * s.Width, Y: y * s.Height, Width: (x1 - x) * s.Width, Height: (y1 - y) * s.Height };
        o.SetSourceRect(r)?;
        (s.Width, s.Height) = (r.Width, r.Height);
    }
    // Trang rất dài vẫn phải nằm trong giới hạn bộ nhớ.
    let width = ((width as f32).min(9000. * s.Width / s.Height.max(1.)) / extra).round().max(1.);
    o.SetDestinationWidth(width as u32)?;
    o.SetDestinationHeight((width * s.Height / s.Width.max(1.)).round().max(1.) as u32)?;
    o.SetIsIgnoringHighContrast(true)?;
    o.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
    let out = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&out, &o)?.join()?;
    let n = out.Size()? as u32;
    let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
    r.LoadAsync(n)?.join()?;
    let mut v = vec![0; n as usize];
    r.ReadBytes(&mut v)?;
    // Bề rộng nằm ở byte 18 của file BMP.
    if let Some(w) = v.get(18..22).map(|b| i32::from_le_bytes(b.try_into().unwrap()) as f32).filter(|w| width >= 200. && *w > 0.) {
        EXTRA.store((w / width * 1000.).round().clamp(500., 8000.) as u32, Relaxed);
    }
    Ok(v)
}

// ---------- Thuộc tính ----------

/// Đường dẫn thật mà lối tắt trỏ tới (bản "để hiển thị" của Windows có thể bị giấu đuôi file).
pub fn link_target(path: &str) -> Option<String> {
    unsafe {
        let i: IShellItem2 = item(path).ok()?;
        let mut k = PROPERTYKEY::default();
        PSGetPropertyKeyFromName(&HSTRING::from("System.Link.TargetParsingPath"), &mut k).ok()?;
        let p = i.GetString(&k).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| s.contains('\\') && !s.starts_with("::"))
    }
}

/// Các thuộc tính có giá trị, theo đúng thứ tự `names`.
pub fn properties(path: &str, names: &[&str]) -> Vec<(usize, String)> {
    unsafe {
        let Ok(store) = SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(&HSTRING::from(path), None, GPS_DEFAULT) else {
            return Vec::new();
        };
        names
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let mut k = PROPERTYKEY::default();
                PSGetPropertyKeyFromName(&HSTRING::from(*n), &mut k).ok()?;
                let mut v = store.GetValue(&k).ok()?;
                let text = (!v.is_empty()).then(|| PSFormatForDisplayAlloc(&k, &v, PDFF_DEFAULT).ok()).flatten().map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as _));
                    s
                });
                let _ = PropVariantClear(&mut v);
                // Windows chèn dấu định hướng chữ vào ngày tháng.
                let s: String = text?.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}')).collect();
                let s = s.trim().to_string();
                (!s.is_empty()).then_some((i, s))
            })
            .collect()
    }
}

