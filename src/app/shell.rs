//! Các thao tác với file nhờ Windows làm: kéo thả, menu của Explorer, mở, sao chép.
use fastfind::lang::tr;
use std::cell::RefCell;
use fastfind::volume::wide;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR, Result};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;

/// Kích hoạt một việc trên luồng riêng có COM, để hộp thoại của Windows không làm đứng cửa sổ.
fn aside(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        fastfind::preview::win::init(true);
        f();
    });
}

pub fn open(file: String, params: Option<String>) {
    aside(move || unsafe {
        let p = params.map(HSTRING::from).unwrap_or_default();
        let r = ShellExecuteW(None, None, &HSTRING::from(&file), &p, None, SW_SHOWNORMAL);
        if r.0 as isize <= 32 {
            let m = format!(
                "{}\n{file}\n\n{}",
                tr("Không mở được:", "Could not open:"),
                tr(
                    "File có thể đã bị xoá, chuyển chỗ, hoặc ổ mạng đang mất kết nối.",
                    "The file may have been deleted or moved, or the network drive is offline."
                )
            );
            MessageBoxW(None, &HSTRING::from(m), &HSTRING::from("FastFind"), MB_ICONWARNING | MB_SETFOREGROUND);
        }
    });
}

pub fn reveal(path: &str) {
    open("explorer.exe".into(), Some(format!("/select,\"{path}\"")));
}

pub fn open_with(owner: isize, path: String) {
    aside(move || unsafe {
        let p = HSTRING::from(path);
        let i = OPENASINFO { pcszFile: PCWSTR(p.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION };
        let _ = SHOpenWithDialog(Some(HWND(owner as _)), &i);
    });
}

pub fn properties(owner: isize, path: &str) {
    unsafe {
        let _ = SHObjectProperties(Some(HWND(owner as _)), SHOP_FILEPATH, &HSTRING::from(path), PCWSTR::null());
    }
}

fn array(paths: &[String]) -> Result<IShellItemArray> {
    unsafe {
        let mut ids: Vec<*const ITEMIDLIST> = Vec::new();
        for p in paths {
            let mut id = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p), None, &mut id, 0, None).is_ok() {
                ids.push(id);
            }
        }
        let r = SHCreateShellItemArrayFromIDLists(&ids);
        for id in ids {
            ILFree(Some(id));
        }
        r
    }
}

/// Kéo file ra ngoài: chỉ cho sao chép hoặc tạo lối tắt, không bao giờ di chuyển file gốc.
pub fn drag(owner: isize, paths: &[String]) {
    unsafe {
        let Ok(d) = array(paths).and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)) else { return };
        let _ = SHDoDragDrop(Some(HWND(owner as _)), &d, None, DROPEFFECT_COPY | DROPEFFECT_LINK);
    }
}

thread_local! {
    static MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

/// Menu chuột phải đầy đủ của Explorer (7-Zip, Gửi tới, Đổi tên...).
pub fn explorer_menu(owner: isize, paths: &[String]) {
    unsafe {
        let h = HWND(owner as _);
        let Ok(cm) = array(paths).and_then(|a| a.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject)) else { return };
        let Ok(m) = CreatePopupMenu() else { return };
        if cm.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).is_ok() {
            MENU.set(Some(cm.clone()));
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(h);
            let id = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, h, None).0;
            MENU.set(None);
            if id > 0 {
                let i = CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    hwnd: h,
                    lpVerb: PCSTR((id - 1) as usize as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                let _ = cm.InvokeCommand(&i);
            }
        }
        let _ = DestroyMenu(m);
    }
}

/// Menu con ("Mở bằng", "Gửi tới") cần được chuyển tiếp thông điệp mới vẽ ra được.
pub fn menu_message(msg: u32, w: usize, l: isize) -> Option<isize> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    MENU.with_borrow(|m| {
        let m = m.as_ref()?;
        unsafe {
            if let Ok(m3) = m.cast::<IContextMenu3>() {
                let mut r = LRESULT(0);
                m3.HandleMenuMsg2(msg, WPARAM(w), LPARAM(l), Some(&mut r)).ok()?;
                return Some(r.0);
            }
            m.cast::<IContextMenu2>().ok()?.HandleMenuMsg(msg, WPARAM(w), LPARAM(l)).ok()?;
            Some(0)
        }
    })
}

unsafe fn put(format: u32, bytes: &[u8]) {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if h.is_null() {
            return;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(h).cast(), bytes.len());
        GlobalUnlock(h);
        if SetClipboardData(format, h).is_null() {
            windows_sys::Win32::Foundation::GlobalFree(h);
        }
    }
}

/// Dán vào Explorer thì ra file, dán vào ô chữ thì ra đường dẫn.
pub fn copy(owner: isize, paths: &[String], files: bool) {
    unsafe {
        if paths.is_empty() || OpenClipboard(owner as _) == 0 {
            return;
        }
        EmptyClipboard();
        let bytes = |v: Vec<u16>| v.into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        put(13, &bytes(wide(&paths.join("\r\n"))));
        if files {
            // DROPFILES: danh sách bắt đầu ở byte 20, chữ Unicode.
            let mut d: Vec<u8> = [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).collect();
            for p in paths {
                d.extend(bytes(wide(p)));
            }
            d.extend([0, 0]);
            put(15, &d);
        }
        CloseClipboard();
    }
}
