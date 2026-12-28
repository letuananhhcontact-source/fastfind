//! Cầu nối giữa giao diện và phần lõi: nhận yêu cầu dạng đường dẫn, trả dữ liệu.
//! Mọi việc chạy ở luồng nền nên giao diện không bao giờ bị đứng.
use crate::lang::{self, tr};
use crate::engine::{Engine, State};
use crate::fold::fold;
use crate::preview::{self as pv, worker::Pdf, xlsx::Locale};
use crate::search::{Filters, Query, Results, Row, Sort, search};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub struct Req {
    pub path: String,
    pub query: HashMap<String, String>,
    /// Đoạn file cần đọc (tua video): từ byte nào, đến byte nào.
    pub range: Option<(u64, Option<u64>)>,
}

impl Req {
    pub fn new(uri: &str, range: Option<&str>) -> Req {
        let (path, q) = uri.split_once('?').unwrap_or((uri, ""));
        let query = q.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), unescape(v))).collect();
        let range = range.and_then(|r| r.strip_prefix("bytes=")?.split_once('-')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok())));
        Req { path: unescape(path), query, range }
    }
    fn get(&self, k: &str) -> &str {
        self.query.get(k).map_or("", |s| s)
    }
    fn num(&self, k: &str) -> Option<u64> {
        self.get(k).parse().ok()
    }
}

fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(v) => {
                out.push(v);
                i += 2;
            }
            None => out.push(b[i]),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub struct Reply {
    pub status: u16,
    pub mime: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(&'static str, String)>,
}

impl Reply {
    fn new(mime: &'static str, body: Vec<u8>) -> Reply {
        Reply { status: 200, mime, body, headers: Vec::new() }
    }
    fn json(v: Value) -> Reply {
        Reply::new("application/json", v.to_string().into_bytes())
    }
    fn keep(mut self, secs: u32) -> Reply {
        self.headers.push(("Cache-Control", format!("max-age={secs}")));
        self
    }
    fn missing() -> Reply {
        Reply { status: 404, ..Reply::new("text/plain", Vec::new()) }
    }
    fn result(r: Result<Value, String>) -> Reply {
        Reply::json(r.unwrap_or_else(|e| json!({"error": e})))
    }
    fn blob(b: Option<pv::Blob>) -> Reply {
        b.map_or_else(Reply::missing, |(m, b)| Reply::new(m, b).keep(900))
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// Nhóm luồng nền. `heavy`: nhường máy cho việc khác. `newest`: việc mới được làm trước (ảnh thu nhỏ đang hiện trên màn hình).
struct Pool {
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
    newest: bool,
}

impl Pool {
    fn start(threads: usize, newest: bool, apartment: bool, heavy: bool) -> Arc<Pool> {
        let p = Arc::new(Pool { jobs: Mutex::default(), wake: Condvar::new(), newest });
        for _ in 0..threads {
            let p = p.clone();
            std::thread::spawn(move || {
                pv::win::init(apartment);
                if heavy {
                    pv::win::yielding();
                }
                loop {
                    let mut q = p.jobs.lock().unwrap();
                    let job = loop {
                        match if p.newest { q.pop_back() } else { q.pop_front() } {
                            Some(j) => break j,
                            None => q = p.wake.wait(q).unwrap(),
                        }
                    };
                    drop(q);
                    job();
                }
            });
        }
        p
    }
    fn add(&self, j: Job) {
        self.jobs.lock().unwrap().push_back(j);
        self.wake.notify_one();
    }
}

/// Bộ nhớ đệm ảnh nhỏ: vượt giới hạn thì bỏ cái lâu nhất chưa dùng.
#[derive(Default)]
struct Cache {
    map: HashMap<String, (u64, Option<Arc<pv::Blob>>)>,
    bytes: usize,
    clock: u64,
}

impl Cache {
    fn get(&mut self, k: &str) -> Option<Option<Arc<pv::Blob>>> {
        self.clock += 1;
        let e = self.map.get_mut(k)?;
        e.0 = self.clock;
        Some(e.1.clone())
    }
    fn put(&mut self, k: String, b: Option<Arc<pv::Blob>>) {
        self.clock += 1;
        self.bytes += b.as_ref().map_or(0, |b| b.1.len());
        self.map.insert(k, (self.clock, b));
        if self.bytes > 96 << 20 || self.map.len() > 6000 {
            let mut ages: Vec<u64> = self.map.values().map(|v| v.0).collect();
            ages.sort_unstable();
            let cut = ages[ages.len() / 2];
            self.map.retain(|_, v| v.0 > cut);
            self.bytes = self.map.values().map(|v| v.1.as_ref().map_or(0, |b| b.1.len())).sum();
        }
    }
}

pub struct Drive {
    label: String,
    free: u64,
    total: u64,
}

pub struct Server {
    pub engine: Arc<Engine>,
    pdf: Pdf,
    results: Mutex<VecDeque<(u64, Arc<Results>)>>,
    latest: AtomicU64,
    cache: Mutex<Cache>,
    drives: Mutex<HashMap<String, Drive>>,
    locale: Locale,
    ui: Option<std::path::PathBuf>,
    finder: Arc<Pool>,
    quick: Arc<Pool>,
    files: Arc<Pool>,
    heavy: Arc<Pool>,
    small: Arc<Pool>,
    paper: Arc<Pool>,
}

const PAGE: usize = 100;

impl Server {
    pub fn new(engine: Arc<Engine>, locale: Locale) -> Arc<Server> {
        let s = Arc::new(Server {
            engine,
            pdf: Pdf::default(),
            results: Mutex::default(),
            latest: AtomicU64::new(0),
            cache: Mutex::default(),
            drives: Mutex::default(),
            locale,
            ui: std::env::var_os("FASTFIND_UI").map(Into::into),
            finder: Pool::start(2, false, false, false),
            quick: Pool::start(3, false, true, false),
            files: Pool::start(4, true, false, false),
            heavy: Pool::start(3, true, false, true),
            small: Pool::start(6, true, true, true),
            paper: Pool::start(1, true, false, false),
        });
        let w = Arc::downgrade(&s);
        std::thread::spawn(move || {
            while let Some(s) = w.upgrade() {
                s.measure_drives();
                drop(s);
                std::thread::sleep(Duration::from_secs(60));
            }
        });
        s
    }

    /// Tên và chỗ trống của từng ổ. Ổ mạng mất kết nối có thể chậm nên đo ở luồng riêng.
    fn measure_drives(&self) {
        let roots: Vec<String> = self.engine.slots.read().unwrap().iter().map(|s| s.root.clone()).collect();
        for root in roots {
            if let Some(d) = drive(&root) {
                self.drives.lock().unwrap().insert(root, d);
            }
        }
    }

    pub fn handle(self: &Arc<Self>, req: Req, done: impl FnOnce(Reply) + Send + 'static) {
        let me = self.clone();
        let pool = match req.path.as_str() {
            "/api/search" => &self.finder,
            "/api/raw" => &self.files,
            "/api/thumb" | "/api/icon" => &self.small,
            // Vùng phóng to: của trang PDF thì vẽ ở tiến trình phụ, của ảnh thì đọc thẳng từ file.
            "/api/area" if req.num("i").is_none() => &self.heavy,
            "/api/pdf" | "/api/page" | "/api/area" => {
                self.pdf.focus(req.get("p"));
                &self.paper
            }
            "/api/render" | "/api/doc" | "/api/sheet" | "/api/slides" | "/api/slide" | "/api/text" | "/api/table" | "/api/archive"
            | "/api/part" | "/api/props" => &self.heavy,
            _ => &self.quick,
        };
        // Số thứ tự được cấp ngay khi nhận, để lượt gõ mới huỷ lượt cũ đang chạy.
        let turn = if req.path == "/api/search" { self.latest.fetch_add(1, Relaxed) + 1 } else { 0 };
        pool.add(Box::new(move || {
            // File hỏng làm bộ đọc vấp thì chỉ khung xem trước báo lỗi, app vẫn chạy.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.answer(&req, turn)));
            done(r.unwrap_or_else(|_| Reply { status: 422, ..Reply::new("text/plain; charset=utf-8", tr("Không đọc được, có thể file đã bị hỏng.", "Could not read this file. It may be damaged.").into()) }));
        }));
    }

    fn answer(self: &Arc<Self>, r: &Req, turn: u64) -> Reply {
        let p = r.get("p");
        match r.path.as_str() {
            "/api/search" => self.search(r, turn),
            "/api/rows" => {
                let Some(res) = self.found(r.num("s").unwrap_or(0)) else { return Reply::json(json!({"gone": true})) };
                let from = r.num("from").unwrap_or(0) as usize;
                let rows: Vec<_> = (from..(from + PAGE).min(res.hits.len())).map(|i| res.row(i)).collect();
                Reply::json(json!({"from": from, "rows": rows}))
            }
            "/api/facets" => {
                let Some(res) = self.found(r.num("s").unwrap_or(0)) else { return Reply::json(json!({"gone": true})) };
                let list = |k: &str| r.get(k).split(',').filter_map(|v| v.parse::<u64>().ok()).collect::<Vec<_>>();
                let dates: Vec<u32> = list("dates").iter().map(|&d| d as u32).collect();
                Reply::json(serde_json::to_value(res.facets(&list("sizes"), &dates)).unwrap())
            }
            "/api/status" => self.status(),
            "/api/info" => Reply::result(pv::info(p)),
            "/api/props" => Reply::json(json!(pv::props(p))),
            "/api/raw" => raw(p, r.range),
            "/api/thumb" => {
                let size = r.num("w").unwrap_or(256).clamp(16, 1024) as u32;
                let key = format!("{size} {} {p}", r.get("t"));
                self.cached(key, || pv::thumb(p, size))
            }
            "/api/icon" => {
                let size = r.num("w").unwrap_or(32).clamp(16, 256) as u32;
                // Cùng loại file thì cùng biểu tượng, trừ file tự mang biểu tượng riêng.
                let e = r.get("e");
                let key = match e {
                    "exe" | "lnk" | "ico" | "url" | "msi" | "" => format!("i{size} {p}"),
                    e => format!("i{size} .{e}"),
                };
                self.cached(key, || {
                    let own = matches!(e, "exe" | "lnk" | "ico" | "url" | "msi" | "");
                    let ext = if own { p.rsplit(['\\', '.']).next().unwrap_or("") } else { e };
                    let i = if own { pv::win::icon(p, size) } else { None };
                    i.or_else(|| pv::win::type_icon(ext, size)).map(|p| ("image/bmp", p.bmp()))
                })
            }
            "/api/render" => match pv::render(p, r.num("w").unwrap_or(1600).clamp(200, 6000) as u32) {
                Ok((m, b)) => Reply::new(m, b).keep(300),
                Err(e) => Reply { status: 422, ..Reply::new("text/plain; charset=utf-8", e.into_bytes()) },
            },
            "/api/pdf" => match self.pdf.pages(p) {
                Ok(b) => Reply::new("application/json", b),
                Err(e) => Reply::json(json!({"error": e})),
            },
            "/api/page" => match self.pdf.page(p, r.num("i").unwrap_or(0), r.num("w").unwrap_or(900).clamp(100, 4000), None) {
                Ok(b) => Reply::new("image/bmp", b).keep(300),
                Err(_) => Reply::missing(),
            },
            "/api/area" => {
                let v: Vec<f64> = r.get("r").split(',').filter_map(|v| v.parse().ok()).collect();
                let Some(a) = <[f64; 4]>::try_from(v).ok().filter(|a| a[0] < a[2] && a[1] < a[3]) else { return Reply::missing() };
                let w = r.num("w").unwrap_or(1200).clamp(50, 4000);
                let b = match r.num("i") {
                    Some(i) => self.pdf.page(p, i, w, Some(a)).ok().map(|b| ("image/bmp", b)),
                    None => pv::area(p, w as u32, a).ok(),
                };
                b.map_or_else(Reply::missing, |(m, b)| Reply::new(m, b).keep(300))
            }
            "/api/text" => Reply::result(pv::plain(p)),
            "/api/table" => Reply::result(pv::table(p)),
            "/api/sheet" => Reply::result(pv::sheet(p, r.num("i").map(|i| i as usize), &self.locale)),
            "/api/doc" => Reply::result(pv::doc(p)),
            "/api/slides" => Reply::result(pv::unlocked(p).and_then(|_| pv::pptx::info(p))),
            "/api/slide" => Reply::result(pv::pptx::slide(p, r.num("i").unwrap_or(0) as usize)),
            "/api/archive" => Reply::result(pv::archive::list(p)),
            "/api/part" => Reply::blob(pv::part(p, r.get("n"))),
            "/api/folder" => Reply::result(self.folder(p)),
            path => self.page(path),
        }
    }

    fn page(&self, path: &str) -> Reply {
        let (name, mime, built): (_, _, &[u8]) = match path {
            "/" => ("index.html", "text/html; charset=utf-8", include_bytes!("../ui/index.html")),
            "/app.css" => ("app.css", "text/css; charset=utf-8", include_bytes!("../ui/app.css")),
            "/app.js" => ("app.js", "text/javascript; charset=utf-8", include_bytes!("../ui/app.js")),
            "/preview.js" => ("preview.js", "text/javascript; charset=utf-8", include_bytes!("../ui/preview.js")),
            "/lang.js" => ("lang.js", "text/javascript; charset=utf-8", include_bytes!("../ui/lang.js")),
            "/water.js" => ("water.js", "text/javascript; charset=utf-8", include_bytes!("../ui/water.js")),
            "/logo.svg" => ("logo.svg", "image/svg+xml", include_bytes!("../assets/logo.svg")),
            _ => return Reply::missing(),
        };
        // Lúc phát triển: đọc giao diện từ thư mục để khỏi biên dịch lại.
        let live = self.ui.as_ref().and_then(|d| std::fs::read(d.join(name)).ok());
        let mut body = live.unwrap_or_else(|| built.to_vec());
        if name == "index.html" && lang::en() {
            body = String::from_utf8_lossy(&body).replacen("lang=\"vi\"", "lang=\"en\"", 1).into_bytes();
        }
        let mut r = Reply::new(mime, body);
        r.headers.push(("Cache-Control", "no-store".into()));
        if name == "index.html" {
            // Nội dung file xem trước không bao giờ được chạy mã hay gọi ra mạng.
            let csp = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
                       media-src 'self'; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost";
            r.headers.push(("Content-Security-Policy", csp.into()));
        }
        r
    }

    fn cached(&self, key: String, make: impl FnOnce() -> Option<pv::Blob>) -> Reply {
        let hit = self.cache.lock().unwrap().get(&key);
        let b = hit.unwrap_or_else(|| {
            let b = make().map(Arc::new);
            // Biểu tượng dùng chung cho cả loại file: một file hỏng không được làm mất của cả loại.
            if b.is_some() || !key.starts_with('i') {
                self.cache.lock().unwrap().put(key, b.clone());
            }
            b
        });
        b.map_or_else(Reply::missing, |b| Reply::new(b.0, b.1.clone()).keep(3600))
    }

    fn found(&self, seq: u64) -> Option<Arc<Results>> {
        self.results.lock().unwrap().iter().find(|r| r.0 == seq).map(|r| r.1.clone())
    }

    /// Đường dẫn của các dòng đang chọn.
    pub fn paths(&self, seq: u64, rows: &[usize]) -> Vec<String> {
        self.files(seq, rows).into_iter().map(|f| f.path).collect()
    }

    pub fn files(&self, seq: u64, rows: &[usize]) -> Vec<Row> {
        let Some(r) = self.found(seq) else { return Vec::new() };
        rows.iter().filter(|&&i| i < r.hits.len()).map(|&i| r.row(i)).collect()
    }

    fn search(&self, r: &Req, turn: u64) -> Reply {
        #[derive(serde::Deserialize)]
        struct Ask {
            text: String,
            sort: Sort,
            asc: bool,
            #[serde(default)]
            filters: Filters,
        }
        let stale = || self.latest.load(Relaxed) != turn;
        let Ok(a) = serde_json::from_str::<Ask>(r.get("q")) else { return Reply::missing() };
        if stale() {
            return Reply::json(json!({"stale": true}));
        }
        let mut q = Query::parse(&a.text);
        // Điều kiện gõ bằng chữ (ext:, size:, D:) được ưu tiên hơn nút bấm cùng loại.
        let (typed, picked) = (std::mem::take(&mut q.filters), a.filters);
        q.filters = Filters {
            exts: if typed.exts.is_empty() { picked.exts } else { typed.exts },
            sizes: if typed.sizes.is_empty() { picked.sizes } else { typed.sizes },
            roots: if typed.roots.is_empty() { picked.roots } else { typed.roots },
            modified: picked.modified,
            created: picked.created,
            folders_only: typed.folders_only || picked.folders_only,
            files_only: typed.files_only || picked.files_only,
        };
        let Some(res) = search(&self.engine, &q, a.sort, a.asc, &stale) else {
            return Reply::json(json!({"stale": true}));
        };
        let res = Arc::new(res);
        let rows: Vec<_> = (0..res.hits.len().min(PAGE)).map(|i| res.row(i)).collect();
        let out = json!({"seq": turn, "count": res.hits.len(), "ms": res.millis, "rows": rows, "recent": q.is_empty()});
        let mut keep = self.results.lock().unwrap();
        keep.push_front((turn, res));
        // Giữ thêm hai lượt trước đó cho các yêu cầu đang trên đường.
        let n = keep.len().min(3);
        let old: Vec<_> = keep.drain(n..).collect();
        drop(keep);
        drop(old);
        Reply::json(out)
    }

    fn status(&self) -> Reply {
        let extra = self.drives.lock().unwrap();
        let list: Vec<Value> = self
            .engine
            .slots
            .read()
            .unwrap()
            .iter()
            .map(|s| {
                let st = s.status.lock().unwrap();
                let state = match st.state {
                    State::Scanning => "scanning",
                    State::Refreshing => "refreshing",
                    State::Ready => "ready",
                    State::Offline => "offline",
                };
                let items = if st.state == State::Scanning { s.progress.read().unwrap().items.load(Relaxed) } else { s.items() };
                let d = extra.get(&s.root);
                json!({
                    "root": s.root, "network": s.network, "state": state, "items": items, "denied": st.denied,
                    "label": d.map_or("", |d| d.label.as_str()), "free": d.map(|d| d.free), "total": d.map(|d| d.total),
                })
            })
            .collect();
        Reply::json(json!({"drives": list, "loading": !self.engine.is_loaded(), "generation": self.engine.generation.load(Relaxed)}))
    }

    /// Bên trong thư mục, lấy từ chỉ mục nên biết ngay tổng dung lượng.
    fn folder(&self, path: &str) -> Result<Value, String> {
        let slots = self.engine.slots.read().unwrap();
        let low = path.to_lowercase();
        let s = slots.iter().find(|s| low.starts_with(&s.root.to_lowercase())).ok_or(tr("Thư mục này không nằm trong ổ đang theo dõi", "This folder is not on an indexed drive"))?;
        let vol = s.volume();
        let v = vol.read().unwrap();
        let rel = path[s.root.len().min(path.len())..].trim_matches('\\');
        let id = if rel.is_empty() { Some(0) } else { v.resolve(rel) };
        let id = id.ok_or(tr("Thư mục này chưa có trong chỉ mục", "This folder is not in the index yet"))?;
        let (files, dirs, bytes) = v.totals(id);
        let mut kids: Vec<_> = v.children(id).into_iter().filter(|&k| v.entries[k as usize].attr & 2 == 0).collect();
        let n = kids.len();
        let key = |k: &u32| (!v.entries[*k as usize].is_dir(), fold(v.name(*k)));
        kids.sort_by_cached_key(key);
        let items: Vec<Value> = kids
            .iter()
            .take(300)
            .map(|&k| {
                let e = &v.entries[k as usize];
                json!({"name": v.name(k), "dir": e.is_dir(), "size": e.size, "mtime": e.mtime})
            })
            .collect();
        Ok(json!({"files": files, "dirs": dirs, "bytes": bytes, "count": n, "items": items}))
    }

    /// Cửa sổ đã ẩn: buông file đang mở và bộ nhớ đệm.
    pub fn rest(&self) {
        self.pdf.release();
        *self.cache.lock().unwrap() = Cache::default();
    }
}

fn raw(path: &str, range: Option<(u64, Option<u64>)>) -> Reply {
    let Ok(m) = std::fs::metadata(path) else { return Reply::missing() };
    let size = m.len();
    let mime = pv::mime(path);
    match range {
        Some((a, b)) if a < size => {
            // Mỗi lần tối đa 2 MB; trình phát tự xin tiếp phần sau.
            let end = b.unwrap_or(u64::MAX).min(a + (2 << 20) - 1).min(size - 1);
            let Some(body) = pv::read_at(path, a, (end - a + 1) as usize) else { return Reply::missing() };
            let end = a + body.len() as u64 - 1;
            Reply {
                status: 206,
                mime,
                body,
                headers: vec![("Content-Range", format!("bytes {a}-{end}/{size}")), ("Accept-Ranges", "bytes".into())],
            }
        }
        Some(_) => Reply { status: 416, headers: vec![("Content-Range", format!("bytes */{size}"))], ..Reply::missing() },
        None if size > 300 << 20 => Reply::missing(),
        None => {
            let mut r = pv::read_at(path, 0, size as usize).map_or_else(Reply::missing, |b| Reply::new(mime, b).keep(120));
            r.headers.push(("Accept-Ranges", "bytes".into()));
            r
        }
    }
}

fn drive(root: &str) -> Option<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeInformationW};
    let w = crate::volume::wide(&format!("{}\\", root.trim_end_matches('\\')));
    let (mut free, mut total, mut name) = (0, 0, [0u16; 128]);
    unsafe {
        if GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) == 0 {
            return None;
        }
        GetVolumeInformationW(
            w.as_ptr(),
            name.as_mut_ptr(),
            128,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        );
    }
    let n = name.iter().position(|&c| c == 0).unwrap_or(0);
    Some(Drive { label: String::from_utf16_lossy(&name[..n]), free, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let r = Req::new("/api/raw?p=Z%3A%5CTr%C3%A0%20hoa%20%26%20100%25.jpg&w=5", Some("bytes=10-"));
        assert_eq!((r.get("p"), r.num("w"), r.range), ("Z:\\Trà hoa & 100%.jpg", Some(5), Some((10, None))));
        assert_eq!(unescape("50%"), "50%");
    }

    #[test]
    fn ranges() {
        let p = std::env::temp_dir().join(format!("tn-range-{}.mp4", std::process::id()));
        std::fs::write(&p, b"0123456789").unwrap();
        let s = p.to_str().unwrap();
        let r = raw(s, Some((3, Some(5))));
        assert_eq!((r.status, r.body.as_slice(), r.headers[0].1.as_str()), (206, &b"345"[..], "bytes 3-5/10"));
        assert_eq!(raw(s, Some((8, None))).body, b"89");
        assert_eq!(raw(s, Some((10, None))).status, 416);
        assert_eq!(raw(s, None).body.len(), 10);
        std::fs::remove_file(p).unwrap();
    }
}
