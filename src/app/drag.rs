//! Kéo file từ app sang nơi khác.
//!
//! Ảnh đi theo con trỏ do app tự vẽ trên luồng riêng. Cách sẵn có của Windows là để ứng dụng nằm dưới con trỏ
//! dời ảnh giúp, nên ứng dụng đó bận chút nào thì ảnh khựng chút đó, còn ứng dụng không hỗ trợ thì ảnh biến mất.
use fastfind::preview::{Pixels, base64, win::image_bytes};
use fastfind::search::Row;
use fastfind::volume::wide;
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, FILETIME, HWND, LPARAM, POINT, POINTL, S_OK};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, GetDriveTypeW, WIN32_FIND_DATAW};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, IDC_ARROW, LoadCursorW, SetCursor};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

thread_local! {
    /// Con trỏ đang kéo gì đó ngay trên cửa sổ của app.
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

// ---------- Ô nhận thả: không nhận gì, chỉ để ảnh của file từ nơi khác kéo ngang qua không bị mất ----------

#[implement(IDropTarget)]
struct Door {
    win: HWND,
    helper: IDropTargetHelper,
}

fn at(p: &POINTL) -> POINT {
    POINT { x: p.x, y: p.y }
}

impl IDropTarget_Impl for Door_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        INSIDE.set(true);
        unsafe {
            *effect = DROPEFFECT_NONE;
            if let Some(d) = data.as_ref() {
                let _ = self.helper.DragEnter(self.win, d, &at(p), DROPEFFECT_NONE);
            }
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = DROPEFFECT_NONE;
            let _ = self.helper.DragOver(&at(p), DROPEFFECT_NONE);
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        INSIDE.set(false);
        unsafe {
            let _ = self.helper.DragLeave();
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        INSIDE.set(false);
        unsafe {
            *effect = DROPEFFECT_NONE;
            if let Some(d) = data.as_ref() {
                let _ = self.helper.Drop(d, &at(p), DROPEFFECT_NONE);
            }
        }
        Ok(())
    }
}

/// Đặt ô nhận thả cho cửa sổ và mọi cửa sổ con của trang web.
pub fn accept(win: isize) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    unsafe {
        let win = HWND(win as _);
        let Ok(helper) = CoCreateInstance::<_, IDropTargetHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) else { return };
        let door: IDropTarget = Door { win, helper }.into();
        let mut all = vec![win];
        let _ = EnumChildWindows(Some(win), Some(each), LPARAM(&raw mut all as isize));
        for h in all {
            let _ = RevokeDragDrop(h);
            let _ = RegisterDragDrop(h, &door);
        }
    }
}

// ---------- Kéo ra ngoài ----------

/// Cho Windows biết sẵn loại, cỡ và ngày của file, để không phải đọc đĩa hay hỏi ổ mạng từng file một.
#[implement(IFileSystemBindData)]
struct Known(Cell<WIN32_FIND_DATAW>);

impl IFileSystemBindData_Impl for Known_Impl {
    fn SetFindData(&self, d: *const WIN32_FIND_DATAW) -> Result<()> {
        self.0.set(unsafe { *d });
        Ok(())
    }
    fn GetFindData(&self, d: *mut WIN32_FIND_DATAW) -> Result<()> {
        unsafe { *d = self.0.get() };
        Ok(())
    }
}

/// File trên ổ trong máy thì hỏi lại đĩa, đã bị xoá thì bỏ qua (None). Ổ mạng thì tin danh sách, vì mỗi lần hỏi có thể mất cả trăm mili giây.
fn facts(f: &Row, far: &mut HashMap<String, bool>) -> Option<WIN32_FIND_DATAW> {
    let root = f.path.get(..3).unwrap_or(&f.path);
    let far = f.path.starts_with(r"\\") || *far.entry(root.to_string()).or_insert_with(|| unsafe { GetDriveTypeW(PCWSTR(wide(root).as_ptr())) } == DRIVE_REMOTE);
    let (attr, size, time) = if far {
        (if f.dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL }.0, f.size, (f.mtime as u64 + 11_644_473_600) * 10_000_000)
    } else {
        let m = std::fs::symlink_metadata(&f.path).ok()?;
        (m.file_attributes(), m.file_size(), m.last_write_time())
    };
    let time = FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 };
    Some(WIN32_FIND_DATAW { dwFileAttributes: attr, nFileSizeLow: size as u32, nFileSizeHigh: (size >> 32) as u32, ftLastWriteTime: time, ..Default::default() })
}
const DRIVE_REMOTE: u32 = 4;

fn bundle(files: &[Row]) -> Result<IDataObject> {
    unsafe {
        let ctx = CreateBindCtx(0)?;
        let o = BIND_OPTS { cbStruct: size_of::<BIND_OPTS>() as u32, grfMode: STGM_CREATE.0, ..Default::default() };
        ctx.SetBindOptions(&o)?;
        let known: IFileSystemBindData = Known(Cell::new(WIN32_FIND_DATAW::default())).into();
        ctx.RegisterObjectParam(STR_FILE_SYS_BIND_DATA, &known)?;
        let (mut ids, mut far) = (Vec::<*const ITEMIDLIST>::with_capacity(files.len()), HashMap::new());
        for f in files {
            let Some(d) = facts(f, &mut far) else { continue };
            known.SetFindData(&d)?;
            let (name, mut id) = (HSTRING::from(&f.path), std::ptr::null_mut());
            if SHParseDisplayName(&name, &ctx, &mut id, 0, None).is_ok() || SHParseDisplayName(&name, None, &mut id, 0, None).is_ok() {
                ids.push(id);
            }
        }
        let r = SHCreateShellItemArrayFromIDLists(&ids).and_then(|a| a.BindToHandler(None, &BHID_DataObject));
        for id in ids {
            ILFree(Some(id));
        }
        r
    }
}

/// Nơi kéo đi: thả khi nhả chuột trái, bỏ khi bấm Esc hoặc nhấn thêm chuột phải.
#[implement(IDropSource)]
struct Hand(Arc<AtomicBool>);

impl IDropSource_Impl for Hand_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        let stop = esc.as_bool() || keys.contains(MK_RBUTTON);
        if !stop && keys.contains(MK_LBUTTON) {
            return S_OK;
        }
        // Cất ảnh ngay lúc này: nơi nhận có thể xử lý rất lâu hoặc hiện hộp thoại hỏi.
        self.0.store(true, Relaxed);
        if stop { DRAGDROP_S_CANCEL } else { DRAGDROP_S_DROP }
    }
    fn GiveFeedback(&self, effect: DROPEFFECT) -> HRESULT {
        // Kéo ngay trên app thì không cần hiện dấu cấm.
        if effect == DROPEFFECT_NONE && INSIDE.get() {
            unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
            return S_OK;
        }
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Ảnh bay theo con trỏ cho tới khi `done`. `hot`: con trỏ nằm ở điểm nào của ảnh.
/// Chờ đúng nhịp màn hình rồi mới dời, nên ứng dụng bên dưới bận tới đâu ảnh vẫn đi đều.
fn fly(p: Pixels, hot: (i32, i32), done: &AtomicBool) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{POINT, SIZE};
    use windows_sys::Win32::Graphics::{Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo}, Gdi::*};
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let place = || {
            let mut c = POINT { x: 0, y: 0 };
            GetCursorPos(&mut c);
            (c.x - hot.0, c.y - hot.1)
        };
        let (w, h) = (p.w as i32, p.h as i32);
        // LAYERED + TRANSPARENT: con trỏ xuyên qua ảnh, Windows vẫn thấy ứng dụng bên dưới.
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let win = CreateWindowExW(style, windows_sys::w!("STATIC"), windows_sys::w!("DragImage"), WS_POPUP, 0, 0, w, h, null_mut(), null_mut(), null_mut(), null());
        if win.is_null() {
            return;
        }
        let dc = CreateCompatibleDC(null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut now = place();
        if !bits.is_null() {
            let to = std::slice::from_raw_parts_mut(bits as *mut u8, p.bgra.len());
            for (t, s) in to.chunks_exact_mut(4).zip(p.bgra.chunks_exact(4)) {
                let a = s[3] as u32;
                t.copy_from_slice(&[(s[0] as u32 * a / 255) as u8, (s[1] as u32 * a / 255) as u8, (s[2] as u32 * a / 255) as u8, s[3]]);
            }
            let old = SelectObject(dc, bmp);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(win, null_mut(), &POINT { x: now.0, y: now.1 }, &SIZE { cx: w, cy: h }, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
            SelectObject(dc, old);
            ShowWindow(win, SW_SHOWNOACTIVATE);
        }
        DeleteObject(bmp);
        DeleteDC(dc);
        let mut step = || {
            let next = place();
            if next != now {
                now = next;
                SetWindowPos(win, null_mut(), now.0, now.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        };
        let mut screen: DWM_TIMING_INFO = std::mem::zeroed();
        screen.cbSize = size_of::<DWM_TIMING_INFO>() as u32;
        DwmGetCompositionTimingInfo(null_mut(), &mut screen);
        let rate = screen.rateRefresh;
        let frame = Duration::from_secs_f64((rate.uiDenominator as f64 / rate.uiNumerator.max(1) as f64).clamp(0.002, 0.04));
        let mut m: MSG = std::mem::zeroed();
        while !done.load(Relaxed) {
            // Hai lần mỗi khung hình: đầu khung để không khung nào lỡ, cuối khung để ảnh bám sát con trỏ.
            step();
            std::thread::sleep(frame.saturating_sub(Duration::from_millis(4)));
            step();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
            let t = Instant::now();
            if DwmFlush() != 0 || t.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(4));
            }
        }
        DestroyWindow(win);
    }
}

/// Kéo các file ra ngoài. Chỉ cho sao chép hoặc tạo lối tắt, không bao giờ di chuyển file gốc.
/// `ghost`: ảnh đi theo con trỏ do giao diện vẽ sẵn, {png, x, y}.
pub fn out(owner: isize, files: &[Row], ghost: &Value) {
    let done = Arc::new(AtomicBool::new(false));
    let png = ghost["png"].as_str().and_then(|s| base64(s.split_once(',')?.1.as_bytes()));
    if let Some(p) = png.and_then(|b| image_bytes(&b, 2000).ok()) {
        let hot = (ghost["x"].as_i64().unwrap_or(0) as i32, ghost["y"].as_i64().unwrap_or(0) as i32);
        let done = done.clone();
        std::thread::spawn(move || fly(p, hot, &done));
    }
    if let Ok(d) = bundle(files) {
        // Trang web có thể vừa tạo thêm cửa sổ con.
        accept(owner);
        let hand: IDropSource = Hand(done.clone()).into();
        let mut effect = DROPEFFECT_NONE;
        let _ = unsafe { DoDragDrop(&d, &hand, DROPEFFECT_COPY | DROPEFFECT_LINK, &mut effect) };
    }
    done.store(true, Relaxed);
}
