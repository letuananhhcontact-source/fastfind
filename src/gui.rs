//! Cửa sổ FastFind: khung kính của Windows, bên trong là giao diện vẽ bằng WebView2.
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]

#[path = "app/drag.rs"]
mod drag;
#[path = "app/shell.rs"]
mod shell;

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use serde_json::{Value, json};
use std::cell::{Cell, OnceCell, RefCell};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Duration;
use fastfind::engine::Engine;
use fastfind::lang::{self, tr};
use fastfind::preview::{worker, xlsx::Locale};
use fastfind::server::{Req, Server};
use fastfind::volume::wide;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;
use wry::http::Response;
use wry::{MemoryUsageLevel, ScrollBarStyle, Theme, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

const WM_TRAY: u32 = WM_APP + 2;
const WM_SHOW: u32 = WM_APP + 3;
const WM_TASK: u32 = WM_APP + 4;
const CLASS: *const u16 = w!("FastFindWindow");
const RUN_KEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: *const u16 = w!("FastFind");
const TIMER_HIDE: usize = 1;

struct App {
    server: Arc<Server>,
    win: HWND,
    web: OnceCell<WebView>,
    /// Lệnh từ giao diện, làm sau khi WebView2 gọi xong để không lồng vòng lặp.
    tasks: RefCell<Vec<Value>>,
    light: Option<bool>,
    hotkey: Cell<&'static str>,
    told: Cell<bool>,
    taskbar_created: u32,
}

thread_local! {
    static APP: OnceCell<&'static App> = const { OnceCell::new() };
}

fn app() -> Option<&'static App> {
    APP.with(|a| a.get().copied())
}

struct Frame(HWND);
impl HasWindowHandle for Frame {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
    }
}

fn arg(name: &str) -> Option<String> {
    std::env::args().find_map(|a| a.strip_prefix(name)?.strip_prefix('=').map(String::from))
}
fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

fn main() {
    let chosen = arg("--lang").or_else(|| setting("ngonngu").pop());
    lang::set(chosen.map_or_else(|| !vietnamese(), |l| l == "en"));
    if flag("--pdf-worker") {
        return worker::serve();
    }
    let hidden = flag("--hidden");
    // Bản chạy thử dùng tên riêng để không đụng bản người dùng đang mở.
    let tag = arg("--tag").unwrap_or_default();
    unsafe {
        let class = if tag.is_empty() { None } else { Some(wide(&format!("FastFindWindow{tag}"))) };
        let class = class.as_ref().map_or(CLASS, |c| c.as_ptr());
        let name = wide(&format!("Local\\FastFind.SingleInstance{tag}"));
        let mut tries = 0;
        loop {
            let lock = CreateMutexW(null(), 0, name.as_ptr());
            if GetLastError() != ERROR_ALREADY_EXISTS {
                break;
            }
            let h = FindWindowW(class, null());
            if !h.is_null() {
                if !hidden {
                    let mut pid = 0;
                    GetWindowThreadProcessId(h, &mut pid);
                    AllowSetForegroundWindow(pid);
                    PostMessageW(h, WM_SHOW, 0, 0);
                }
                return;
            }
            // Bản cũ đang lưu chỉ mục để thoát (hoặc vừa khởi động): chờ nó một chút.
            CloseHandle(lock);
            tries += 1;
            if tries > 400 {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        OleInitialize(null());
        run(hidden, class);
    }
}

// ---------- Cài đặt, lưu cạnh file chạy ----------

fn data_file(name: &str) -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| p.with_file_name(name))
}

fn settings() -> Vec<String> {
    let t = data_file("FastFind.ini").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.trim_start_matches('\u{feff}').lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

fn setting(key: &str) -> Vec<String> {
    settings().iter().filter_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string())).filter(|v| !v.is_empty()).collect()
}

/// Thay mọi dòng `key=` bằng các giá trị mới, giữ nguyên các dòng khác.
fn save_setting(key: &str, values: &[String]) {
    let Some(p) = data_file("FastFind.ini") else { return };
    let mut l: Vec<String> = settings().into_iter().filter(|l| l.strip_prefix(key).is_none_or(|r| !r.starts_with('='))).collect();
    l.extend(values.iter().map(|v| format!("{key}={}", v.replace(['\r', '\n'], " "))));
    let _ = std::fs::write(p, l.join("\r\n") + "\r\n");
}

/// Chưa chọn ngôn ngữ: máy để Windows hoặc vùng là tiếng Việt thì dùng tiếng Việt, còn lại dùng tiếng Anh.
fn vietnamese() -> bool {
    const VI: u16 = 0x2A;
    unsafe { GetUserDefaultUILanguage() & 0x3FF == VI || GetUserDefaultLangID() & 0x3FF == VI }
}

fn locale() -> Locale {
    let get = |id: u32| unsafe {
        let mut b = [0u16; 80];
        let n = GetLocaleInfoEx(null(), id, b.as_mut_ptr(), 80);
        String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
    };
    Locale { dec: get(LOCALE_SDECIMAL), tho: get(LOCALE_STHOUSAND), date: get(LOCALE_SSHORTDATE) }
}

unsafe fn reg_dword(key: *const u16, name: *const u16) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, null_mut(), (&raw mut v).cast(), &mut n);
    (r == 0).then_some(v)
}
unsafe fn autostart() -> bool {
    RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0
}
unsafe fn set_autostart(on: bool) {
    if on {
        let Ok(exe) = std::env::current_exe() else { return };
        let v = wide(&format!("\"{}\" --hidden", exe.display()));
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2);
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
    }
}

// ---------- Cửa sổ ----------

unsafe fn run(hidden: bool, class: *const u16) {
    let light = if flag("--light") { Some(true) } else if flag("--dark") { Some(false) } else { None };
    let engine = match arg("--only") {
        Some(o) => Engine::start(None, Vec::new(), Some(o)),
        None => Engine::start(data_file("FastFind.index"), setting("them"), None),
    };
    let server = Server::new(engine, locale());

    let inst = GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: inst,
        hIcon: LoadIconW(inst, 1 as *const u16),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        // Nền đen là chỗ để kính của Windows hiện ra.
        hbrBackground: GetStockObject(BLACK_BRUSH),
        lpszClassName: class,
        ..std::mem::zeroed()
    });
    let dpi = GetDpiForSystem() as i32;
    let mut area: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
    let (sw, sh) = (area.right - area.left, area.bottom - area.top);
    let (w, h) = ((1320 * dpi / 96).min(sw - 40), (780 * dpi / 96).min(sh - 30));
    let win = CreateWindowExW(
        0,
        class,
        w!("FastFind"),
        // Không có WS_SYSMENU: nếu có, Windows vẽ thêm bộ nút của nó phía sau lớp kính, thành hai bộ chồng nhau.
        (WS_OVERLAPPEDWINDOW & !WS_SYSMENU) | WS_CLIPCHILDREN,
        area.left + (sw - w) / 2,
        area.top + (sh - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    // Vị trí lần trước, nếu vẫn nằm trong màn hình.
    if let Some(v) = setting("cuaso").first() {
        let n: Vec<i32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        if let [x, y, w, h, max] = n[..] {
            let r = RECT { left: x + 60, top: y + 10, right: x + w - 60, bottom: y + 40 };
            if w >= 600 && h >= 400 && !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
                SetWindowPos(win, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                if max == 1 {
                    SetWindowLongPtrW(win, GWLP_USERDATA, 1);
                }
            }
        }
    }
    let a: &'static App = Box::leak(Box::new(App {
        server: server.clone(),
        win,
        web: OnceCell::new(),
        tasks: RefCell::default(),
        light,
        hotkey: Cell::new(""),
        told: Cell::new(setting("dabao").first().is_some_and(|v| v == "1")),
        taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
    }));
    APP.with(|c| c.set(a).ok());
    glass(a);
    SetWindowPos(win, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);

    if arg("--tag").is_none() {
        for (m, k, name) in [(MOD_CONTROL | MOD_ALT, b'F' as u32, "Ctrl+Alt+F"), (MOD_CONTROL | MOD_SHIFT, VK_SPACE as u32, "Ctrl+Shift+Space")] {
            if RegisterHotKey(win, 1, m | MOD_NOREPEAT, k) != 0 {
                a.hotkey.set(name);
                break;
            }
        }
        tray(a, NIM_ADD, None);
    }
    if !hidden {
        // Hiện khung kính ngay, nội dung chảy vào sau khi trang nạp xong.
        reveal_window(a);
    }
    if let Err(e) = attach_web(a, !hidden) {
        let m = format!(
            "{}\n\n{e}\n\n{}",
            tr("Không mở được giao diện vì thiếu Microsoft Edge WebView2.", "FastFind needs Microsoft Edge WebView2, which is missing."),
            tr("Cài lại Microsoft Edge hoặc WebView2 Runtime rồi mở lại FastFind.", "Reinstall Microsoft Edge or the WebView2 Runtime, then open FastFind again.")
        );
        MessageBoxW(null_mut(), wide(&m).as_ptr(), w!("FastFind"), MB_ICONERROR);
        return;
    }

    let mut m: MSG = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    a.server.rest();
    let _ = a.server.engine.save();
}

fn attach_web(a: &'static App, visible: bool) -> wry::Result<()> {
    // Bộ đệm của WebView2 đặt trong thư mục tạm, không để cạnh file chạy.
    let dir = std::env::temp_dir().join(format!("FastFind-WebView2{}", arg("--tag").unwrap_or_default()));
    let mut ctx = WebContext::new(Some(dir));
    let mut args = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required");
    if let Some(p) = arg("--debug-port") {
        args += &format!(" --remote-debugging-port={p}");
    }
    let boot = json!({
        "prefs": setting("giaodien").first().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(json!({})),
        "hotkey": a.hotkey.get(),
        "autostart": unsafe { autostart() },
    });
    let server = a.server.clone();
    let web = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_transparent(true)
        .with_visible(visible)
        .with_additional_browser_args(args)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_hotkeys_zoom(false)
        .with_devtools(false)
        .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
        .with_theme(match a.light {
            Some(true) => Theme::Light,
            Some(false) => Theme::Dark,
            None => Theme::Auto,
        })
        // Chỉ trang của chính app được mở; mọi liên kết khác bị chặn.
        .with_navigation_handler(|u| u.starts_with("http://tn.localhost/") || u.starts_with("tn://"))
        .with_drag_drop_handler(|_| true)
        .with_initialization_script(format!("window.boot={boot};"))
        .with_asynchronous_custom_protocol("tn".into(), move |_, req, responder| {
            let uri = req.uri();
            let q = uri.path_and_query().map_or("/", |p| p.as_str());
            let range = req.headers().get("range").and_then(|r| r.to_str().ok());
            server.handle(Req::new(q, range), move |r| {
                let mut b = Response::builder().status(r.status).header("Content-Type", r.mime);
                for (k, v) in r.headers {
                    b = b.header(k, v);
                }
                if let Ok(res) = b.body(r.body) {
                    responder.respond(res);
                }
            });
        })
        .with_ipc_handler(move |m| {
            if let Ok(v) = serde_json::from_str(m.body()) {
                a.tasks.borrow_mut().push(v);
                unsafe { PostMessageW(a.win, WM_TASK, 0, 0) };
            }
        })
        .with_url("tn://localhost/")
        .build(Box::leak(Box::new(Frame(a.win))))?;
    std::mem::forget(ctx);
    if visible {
        let _ = web.focus();
    }
    let _ = a.web.set(web);
    Ok(())
}

unsafe fn dark(a: &App) -> bool {
    match a.light {
        Some(l) => !l,
        None => reg_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme")) == Some(0),
    }
}

/// Phủ kính mờ của Windows lên cả cửa sổ.
unsafe fn glass(a: &App) {
    let set = |k: u32, v: i32| DwmSetWindowAttribute(a.win, k, (&raw const v).cast(), 4);
    let d = dark(a);
    set(20, d as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE: bo tròn
    set(38, 3); // DWMWA_SYSTEMBACKDROP_TYPE: acrylic
    DwmExtendFrameIntoClientArea(a.win, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
    // Menu chuột phải của Windows cũng theo nền tối (uxtheme, số thứ tự 135 và 136).
    let ux = LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if let Some(f) = GetProcAddress(ux, 135 as *const u8) {
        let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
        f(if d { 2 } else { 3 });
    }
    if let Some(f) = GetProcAddress(ux, 136 as *const u8) {
        let f: unsafe extern "system" fn() = std::mem::transmute(f);
        f();
    }
}

fn js(a: &App, code: &str) {
    if let Some(w) = a.web.get() {
        let _ = w.evaluate_script(code);
    }
}

unsafe fn reveal_window(a: &App) {
    let max = SetWindowLongPtrW(a.win, GWLP_USERDATA, 0) == 1;
    if arg("--tag").is_some() {
        // Bản chạy thử không chen ngang việc người dùng đang làm.
        SetWindowPos(a.win, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    } else {
        ShowWindow(a.win, if IsIconic(a.win) != 0 { SW_RESTORE } else if max { SW_MAXIMIZE } else { SW_SHOW });
        SetForegroundWindow(a.win);
    }
}

unsafe fn show(a: &App) {
    KillTimer(a.win, TIMER_HIDE);
    if let Some(w) = a.web.get() {
        let _ = w.set_memory_usage_level(MemoryUsageLevel::Normal);
        let _ = w.set_visible(true);
    }
    let was = IsWindowVisible(a.win) != 0 && IsIconic(a.win) == 0;
    reveal_window(a);
    if let Some(w) = a.web.get() {
        let _ = w.focus();
    }
    js(a, &format!("window.tn&&tn.show({was})"));
}

unsafe fn hide(a: &App) {
    save_place(a);
    js(a, "window.tn&&tn.hide()");
    SetTimer(a.win, TIMER_HIDE, 190, None);
    if !a.told.replace(true) && arg("--tag").is_none() {
        save_setting("dabao", &["1".into()]);
        let k = a.hotkey.get();
        let m = if lang::en() {
            format!("Press {k} to bring it back. To quit, right-click this icon and choose Quit.")
        } else {
            format!("Nhấn {k} để mở lại. Muốn tắt hẳn: bấm chuột phải vào biểu tượng này, chọn Thoát.")
        };
        tray(a, NIM_MODIFY, Some(&m));
    }
}

unsafe fn hidden_now(a: &App) {
    KillTimer(a.win, TIMER_HIDE);
    ShowWindow(a.win, SW_HIDE);
    if let Some(w) = a.web.get() {
        let _ = w.set_visible(false);
        let _ = w.set_memory_usage_level(MemoryUsageLevel::Low);
    }
    a.server.rest();
}

unsafe fn save_place(a: &App) {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    if GetWindowPlacement(a.win, &mut p) != 0 {
        // Toạ độ của WINDOWPLACEMENT tính từ vùng làm việc; đổi về toạ độ màn hình.
        let mut m: MONITORINFO = std::mem::zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(a.win, MONITOR_DEFAULTTONEAREST), &mut m);
        let (dx, dy) = (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
        let r = p.rcNormalPosition;
        let max = (p.showCmd == SW_SHOWMAXIMIZED as u32) as i32;
        save_setting("cuaso", &[format!("{},{},{},{},{max}", r.left + dx, r.top + dy, r.right - r.left, r.bottom - r.top)]);
    }
}

unsafe fn tray(a: &App, msg: NOTIFY_ICON_MESSAGE, balloon: Option<&str>) {
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = a.win;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
    let put = |dst: &mut [u16], s: &str| {
        for (d, c) in dst.iter_mut().zip(wide(s)) {
            *d = c;
        }
    };
    put(&mut n.szTip, &format!("FastFind  {}", a.hotkey.get()));
    if let Some(b) = balloon {
        n.uFlags |= NIF_INFO;
        put(&mut n.szInfoTitle, tr("FastFind vẫn đang chạy", "FastFind is still running"));
        put(&mut n.szInfo, b);
    }
    Shell_NotifyIconW(msg, &n);
}

unsafe fn tray_menu(a: &App) {
    let m = CreatePopupMenu();
    let add = |id: usize, t: &str, on: bool| {
        let f = if id == 0 { MF_SEPARATOR } else { MF_STRING | if on { MF_CHECKED } else { 0 } };
        AppendMenuW(m, f, id, wide(t).as_ptr());
    };
    add(1, &format!("{}\t{}", tr("Mở FastFind", "Open FastFind"), a.hotkey.get()), false);
    add(2, tr("Quét lại tất cả các ổ", "Rescan all drives"), false);
    add(3, tr("Tự chạy khi bật máy", "Start with Windows"), autostart());
    add(0, "", false);
    add(4, tr("Thoát", "Quit"), false);
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(a.win);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, a.win, null());
    DestroyMenu(m);
    match id {
        1 => show(a),
        2 => a.server.engine.rescan_all(),
        3 => set_autostart(!autostart()),
        4 => {
            DestroyWindow(a.win);
        }
        _ => {}
    }
}

/// Một lệnh từ giao diện: {op, ...}
unsafe fn task(a: &App, v: &Value) {
    let h = a.win as isize;
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let paths = || -> Vec<String> {
        if let Some(l) = v["paths"].as_array() {
            return l.iter().filter_map(|p| p.as_str().map(String::from)).collect();
        }
        let rows: Vec<usize> = v["rows"].as_array().into_iter().flatten().filter_map(|r| r.as_u64().map(|r| r as usize)).take(20_000).collect();
        a.server.paths(v["seq"].as_u64().unwrap_or(0), &rows)
    };
    match v["op"].as_str().unwrap_or("") {
        "open" => paths().into_iter().take(10).for_each(|p| shell::open(p, None)),
        "reveal" => paths().iter().take(5).for_each(|p| shell::reveal(p)),
        "openwith" => paths().into_iter().take(1).for_each(|p| shell::open_with(h, p)),
        "properties" => paths().iter().take(1).for_each(|p| shell::properties(h, p)),
        "copy" => shell::copy(h, &paths(), true),
        "copypath" => shell::copy(h, &paths(), false),
        "drag" => {
            let rows: Vec<usize> = v["rows"].as_array().into_iter().flatten().filter_map(|r| r.as_u64().map(|r| r as usize)).take(20_000).collect();
            drag::out(h, &a.server.files(v["seq"].as_u64().unwrap_or(0), &rows), &v["ghost"]);
            js(a, "tn.dragged()");
        }
        "explorer" => shell::explorer_menu(h, &paths()),
        "rescan" => a.server.engine.rescan_all(),
        "place" => {
            // Thêm một nơi tìm kiếm mới, ví dụ \\maychu\thumuc
            let p = text("path").trim().trim_end_matches('\\').to_string();
            if p.len() > 2 {
                let mut l = setting("them");
                if !l.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
                    l.push(p.clone());
                    save_setting("them", &l);
                }
                a.server.engine.open(&p, None);
            }
        }
        "prefs" => save_setting("giaodien", &[v["prefs"].to_string()]),
        "autostart" => set_autostart(v["on"].as_bool().unwrap_or(false)),
        "lang" => {
            let l = if text("lang") == "en" { "en" } else { "vi" };
            save_setting("ngonngu", &[l.into()]);
            lang::set(l == "en");
            // Tiến trình vẽ PDF mở lại sau sẽ dùng ngôn ngữ mới.
            a.server.rest();
            js(a, "location.reload()");
        }
        "min" => {
            ShowWindow(a.win, SW_MINIMIZE);
        }
        "max" => {
            ShowWindow(a.win, if IsZoomed(a.win) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        }
        "size" => {
            // Kéo mép trên để đổi cỡ (mép này do trang web che mất).
            ReleaseCapture();
            SendMessageW(a.win, WM_NCLBUTTONDOWN, HTTOP as usize, 0);
        }
        "close" => hide(a),
        "hidden" => hidden_now(a),
        "quit" => {
            DestroyWindow(a.win);
        }
        "ready" => {
            drag::accept(h);
            js(a, &format!("tn.state({})", json!({"max": IsZoomed(a.win) != 0})));
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCCALCSIZE && wp != 0 {
        // Bỏ thanh tiêu đề nhưng giữ viền kéo cỡ và bóng đổ của Windows.
        let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
        let top = p.rgrc[0].top;
        DefWindowProcW(h, m, wp, lp);
        p.rgrc[0].top = top;
        if IsZoomed(h) != 0 {
            let dpi = GetDpiForWindow(h);
            p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        }
        return 0;
    }
    let Some(a) = app().filter(|a| a.win == h) else { return DefWindowProcW(h, m, wp, lp) };
    if let Some(r) = shell::menu_message(m, wp, lp) {
        return r;
    }
    match m {
        WM_TASK => {
            let list = a.tasks.take();
            for v in &list {
                task(a, v);
            }
        }
        WM_SHOW => show(a),
        WM_HOTKEY => {
            if IsWindowVisible(h) != 0 && GetForegroundWindow() == h { hide(a) } else { show(a) }
        }
        WM_TRAY => match lp as u32 {
            WM_LBUTTONUP => show(a),
            WM_RBUTTONUP => tray_menu(a),
            _ => {}
        },
        WM_TIMER if wp == TIMER_HIDE => hidden_now(a),
        // Kính luôn trong như khi cửa sổ đang được chọn.
        WM_NCACTIVATE => return DefWindowProcW(h, m, 1, lp),
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(h) as i32;
            let i = &mut *(lp as *mut MINMAXINFO);
            i.ptMinTrackSize = POINT { x: 860 * dpi / 96, y: 520 * dpi / 96 };
        }
        WM_SIZE => {
            js(a, &format!("window.tn&&tn.state({{max:{}}})", wp == SIZE_MAXIMIZED as usize));
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_SETTINGCHANGE => {
            glass(a);
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_SETFOCUS => {
            if let Some(w) = a.web.get() {
                let _ = w.focus();
            }
        }
        WM_CLOSE => hide(a),
        WM_ENDSESSION if wp != 0 => {
            let _ = a.server.engine.save();
        }
        WM_DESTROY => {
            if arg("--tag").is_none() {
                tray(a, NIM_DELETE, None);
            }
            // Lưu chỉ mục sau khi cửa sổ đã mất hẳn: mở lại ngay lúc này thì bản mới biết là phải chờ.
            PostQuitMessage(0);
        }
        _ if m == a.taskbar_created && arg("--tag").is_none() => tray(a, NIM_ADD, None),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
