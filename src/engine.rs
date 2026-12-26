//! Quản lý mọi ổ: phát hiện ổ, quét, theo dõi thay đổi tức thời, lưu chỉ mục.
use crate::fold::fold;
use crate::volume::*;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;

const MAGIC: &[u8; 8] = b"TNIDX003";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Đang quét lần đầu, kết quả còn thiếu.
    Scanning,
    /// Đang quét lại, vẫn tìm được trên chỉ mục cũ.
    Refreshing,
    Ready,
    /// Mất kết nối; vẫn tìm được trên chỉ mục cũ (nếu có).
    Offline,
}

#[derive(Clone)]
pub struct Status {
    pub state: State,
    pub denied: usize,
    pub scan_secs: f32,
}

enum Msg {
    Changed(String),
    /// Windows báo tràn bộ đệm: đã mất một số thay đổi, phải quét lại.
    Lost,
    Rescan,
}

pub struct Slot {
    pub root: String,
    pub network: bool,
    pub data: RwLock<Arc<RwLock<Volume>>>,
    pub status: Mutex<Status>,
    pub progress: RwLock<Arc<Progress>>,
    tx: Mutex<Sender<Msg>>,
    count: AtomicUsize,
}

impl Slot {
    /// Số mục đang có; lúc danh sách đang bận ghi thì trả về số vừa biết, không chờ.
    pub fn items(&self) -> usize {
        if let Ok(v) = self.volume().try_read() {
            self.count.store(v.alive, Relaxed);
        }
        self.count.load(Relaxed)
    }
    pub fn volume(&self) -> Arc<RwLock<Volume>> {
        self.data.read().unwrap().clone()
    }
}

pub struct Engine {
    pub slots: RwLock<Vec<Arc<Slot>>>,
    /// Tăng mỗi khi có thay đổi, để giao diện biết mà làm mới.
    pub generation: AtomicU64,
    index_file: Option<PathBuf>,
    dirty: AtomicBool,
    saving: Mutex<()>,
    /// Đã nạp xong chỉ mục của lần trước chưa.
    loaded: Mutex<bool>,
    arrived: Condvar,
}

impl Engine {
    /// Việc tìm chờ ở đây trong lúc mới mở app; giao diện thì không phải chờ.
    pub fn wait_loaded(&self) {
        drop(self.arrived.wait_while(self.loaded.lock().unwrap(), |l| !*l));
    }
    pub fn is_loaded(&self) -> bool {
        *self.loaded.lock().unwrap()
    }

    /// Mở chỉ mục đã lưu (nếu có) và bắt đầu theo dõi mọi ổ.
    /// `only`: chỉ đọc đúng thư mục này thay cho mọi ổ, dùng khi chạy thử.
    pub fn start(index_file: Option<PathBuf>, extra_roots: Vec<String>, only: Option<String>) -> Arc<Engine> {
        let drives = move || only.clone().map_or_else(drives, |o| vec![o]);
        let e = Self::empty(index_file.clone());
        *e.loaded.lock().unwrap() = false;
        let me = e.clone();
        std::thread::spawn(move || {
            let cached = index_file.as_deref().and_then(|f| load_index(f).ok()).unwrap_or_default();
            for v in cached {
                let root = v.root.clone();
                me.open(&root, Some(v));
            }
            for r in extra_roots {
                me.open(&r, None);
            }
            for r in drives() {
                me.open(&r, None);
            }
            *me.loaded.lock().unwrap() = true;
            me.arrived.notify_all();
            me.bump();
            let mut last_save = Instant::now();
            loop {
                for r in drives() {
                    me.open(&r, None);
                }
                std::thread::sleep(Duration::from_secs(4));
                if last_save.elapsed() > Duration::from_secs(1800) {
                    last_save = Instant::now();
                    let _ = me.save();
                }
            }
        });
        e
    }

    pub fn empty(index_file: Option<PathBuf>) -> Arc<Engine> {
        Arc::new(Engine {
            slots: RwLock::default(),
            generation: AtomicU64::new(0),
            index_file,
            dirty: AtomicBool::new(false),
            saving: Mutex::new(()),
            loaded: Mutex::new(true),
            arrived: Condvar::new(),
        })
    }

    /// Thêm một ổ/thư mục gốc; bỏ qua nếu đã có.
    pub fn open(self: &Arc<Self>, root: &str, cached: Option<Volume>) {
        let vol = cached.unwrap_or_else(|| Volume::new(root));
        let root = vol.root.clone();
        let mut slots = self.slots.write().unwrap();
        if slots.iter().any(|s| s.root.eq_ignore_ascii_case(&root)) {
            return;
        }
        let (tx, rx) = channel();
        let slot = Arc::new(Slot {
            network: is_network(&root),
            status: Mutex::new(Status {
                state: if vol.alive > 0 { State::Refreshing } else { State::Scanning },
                denied: 0,
                scan_secs: 0.0,
            }),
            root,
            data: RwLock::new(Arc::new(RwLock::new(vol))),
            progress: RwLock::default(),
            tx: Mutex::new(tx.clone()),
            count: AtomicUsize::new(0),
        });
        slots.push(slot.clone());
        slots.sort_by(|a, b| a.root.cmp(&b.root));
        drop(slots);
        let (s, e) = (slot.clone(), self.clone());
        std::thread::spawn(move || watch(&s, tx));
        std::thread::spawn(move || e.manage(&slot, rx));
    }

    /// Thêm một chỉ mục có sẵn, không quét và không theo dõi.
    pub fn open_static(&self, vol: Volume) {
        let slot = Slot {
            root: vol.root.clone(),
            network: false,
            data: RwLock::new(Arc::new(RwLock::new(vol))),
            status: Mutex::new(Status { state: State::Ready, denied: 0, scan_secs: 0.0 }),
            progress: RwLock::default(),
            tx: Mutex::new(channel().0),
            count: AtomicUsize::new(0),
        };
        self.slots.write().unwrap().push(Arc::new(slot));
    }

    pub fn rescan_all(&self) {
        for s in self.slots.read().unwrap().iter() {
            let _ = s.tx.lock().unwrap().send(Msg::Rescan);
        }
    }

    pub fn bump(&self) {
        self.generation.fetch_add(1, Relaxed);
    }

    fn manage(&self, slot: &Slot, rx: Receiver<Msg>) {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        let (mut last, mut want) = self.full_scan(slot, &rx);
        loop {
            let ok = slot.status.lock().unwrap().state == State::Ready;
            let took = Duration::from_secs_f32(slot.status.lock().unwrap().scan_secs);
            let wait = if !ok {
                Some(Duration::from_secs(20))
            } else if want {
                Some(Duration::from_secs(120).max(took * 10))
            } else if slot.network {
                // Lưới an toàn: một số máy chủ không gửi đủ thông báo thay đổi.
                Some(Duration::from_secs(600).max(took * 20))
            } else {
                None
            };
            if wait.is_some_and(|w| last.elapsed() >= w) {
                (last, want) = self.full_scan(slot, &rx);
                continue;
            }
            let batch = match gather(&rx, Duration::from_secs(5)) {
                Ok(Some(b)) => b,
                Ok(None) => continue,
                Err(()) => return,
            };
            want |= batch.lost;
            if batch.rescan {
                (last, want) = self.full_scan(slot, &rx);
            } else if ok && !batch.changed.is_empty() {
                apply(&slot.volume(), &slot.root, &batch.changed);
                self.dirty.store(true, Relaxed);
                self.bump();
            }
        }
    }

    /// Trả về lúc quét xong và liệu có mất sự kiện nào trong lúc quét không.
    fn full_scan(&self, slot: &Slot, rx: &Receiver<Msg>) -> (Instant, bool) {
        let t = Instant::now();
        let old = slot.volume();
        let first = old.read().unwrap().alive == 0;
        let prog = Arc::new(Progress::default());
        *slot.progress.write().unwrap() = prog.clone();
        slot.status.lock().unwrap().state = if first { State::Scanning } else { State::Refreshing };
        self.bump();
        let fresh = Arc::new(RwLock::new(Volume::new(&slot.root)));
        if first {
            // Chưa có gì để tìm: cho tìm ngay trên phần đã quét được.
            *slot.data.write().unwrap() = fresh.clone();
        }
        let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
        let (mut missed, mut lost) = (BTreeSet::new(), false);
        let r = std::thread::scope(|s| {
            let scan = s.spawn(|| scan_into(&fresh, 0, if first { cpus.clamp(2, 8) } else { 3 }, &prog));
            // Trong lúc quét vẫn cập nhật bản đang dùng, và nhớ lại để áp vào bản mới.
            while !scan.is_finished() {
                let Ok(Some(batch)) = gather(rx, Duration::from_millis(200)) else { continue };
                if !first {
                    apply(&old, &slot.root, &batch.changed);
                    self.bump();
                }
                missed.extend(batch.changed);
                lost |= batch.lost;
            }
            scan.join().unwrap()
        });
        if r.is_ok() {
            apply(&fresh, &slot.root, &missed);
        }
        if r.is_ok() {
            // Dọn bộ nhớ trước khi giữ khoá trạng thái: lúc máy bận việc này có thể mất vài giây.
            let mut v = fresh.write().unwrap();
            v.entries.shrink_to_fit();
            v.names.shrink_to_fit();
        }
        let mut st = slot.status.lock().unwrap();
        match r {
            Ok(()) => {
                *slot.data.write().unwrap() = fresh;
                *st = Status {
                    state: State::Ready,
                    denied: prog.denied.load(Relaxed),
                    scan_secs: t.elapsed().as_secs_f32(),
                };
                self.dirty.store(true, Relaxed);
            }
            // Mất kết nối giữa chừng: giữ chỉ mục cũ, không thay bằng bản dở dang.
            Err(_) => st.state = State::Offline,
        }
        drop(st);
        self.bump();
        if r.is_ok() && self.slots.read().unwrap().iter().all(|s| s.status.lock().unwrap().state != State::Scanning) {
            let _ = self.save();
        }
        (Instant::now(), lost)
    }

    pub fn save_now(&self) -> io::Result<()> {
        self.dirty.store(true, Relaxed);
        self.save()
    }

    /// Lưu chỉ mục để lần mở sau tìm được ngay.
    pub fn save(&self) -> io::Result<()> {
        let Some(file) = &self.index_file else { return Ok(()) };
        if !self.is_loaded() {
            return Ok(());
        }
        let _one = self.saving.lock().unwrap();
        if !self.dirty.swap(false, Relaxed) {
            return Ok(());
        }
        let vols: Vec<_> = self
            .slots
            .read()
            .unwrap()
            .iter()
            .filter(|s| s.status.lock().unwrap().state != State::Scanning)
            .map(|s| s.volume())
            .filter(|v| v.read().unwrap().alive > 0)
            .collect();
        let need: usize = vols
            .iter()
            .map(|v| v.read().unwrap())
            .map(|v| v.entries.len() * size_of::<Entry>() + v.names.len())
            .sum();
        // Không bao giờ làm đầy ổ đĩa vì chỉ mục.
        if free_space(file).is_some_and(|f| f < need as u64 + (300 << 20)) {
            return Err(io::Error::new(io::ErrorKind::StorageFull, "ổ đĩa sắp đầy"));
        }
        let tmp = file.with_extension("index.tmp");
        let write = || -> io::Result<()> {
            let mut w = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
            w.write_all(MAGIC)?;
            w.write_all(&(vols.len() as u32).to_le_bytes())?;
            for v in &vols {
                // Chép ra RAM rồi mới ghi, để ổ chậm không giữ khoá làm khựng việc tìm.
                let mut copy = Vec::new();
                v.read().unwrap().save(&mut copy)?;
                w.write_all(&copy)?;
            }
            w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            std::fs::rename(&tmp, file)
        };
        write().inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

#[derive(Default)]
struct Batch {
    changed: BTreeSet<String>,
    lost: bool,
    rescan: bool,
}

/// Chờ thay đổi đầu tiên, rồi gom thêm trong 0,3 giây để xử lý một lượt.
/// None nếu không có gì; Err nếu không còn ai gửi.
fn gather(rx: &Receiver<Msg>, wait: Duration) -> Result<Option<Batch>, ()> {
    let mut b = Batch::default();
    let mut take = |m| match m {
        Msg::Changed(p) => {
            b.changed.insert(p);
        }
        Msg::Lost => b.lost = true,
        Msg::Rescan => b.rescan = true,
    };
    match rx.recv_timeout(wait) {
        Ok(m) => take(m),
        Err(RecvTimeoutError::Timeout) => return Ok(None),
        Err(RecvTimeoutError::Disconnected) => return Err(()),
    }
    let end = Instant::now() + Duration::from_millis(300);
    while let Ok(m) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        take(m);
    }
    Ok(Some(b))
}

pub fn load_index(file: &Path) -> io::Result<Vec<Volume>> {
    let mut r = BufReader::with_capacity(1 << 20, File::open(file)?);
    let mut head = [0; 12];
    r.read_exact(&mut head)?;
    if &head[..8] != MAGIC {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let n = u32::from_le_bytes(head[8..].try_into().unwrap());
    (0..n.min(256)).map(|_| Volume::load(&mut r)).collect()
}

fn free_space(file: &Path) -> Option<u64> {
    let dir = wide(file.parent()?.to_str()?);
    let mut free = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(dir.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// Mọi ổ có chữ cái: ổ cứng, USB, ổ mạng, ổ RAM (không gồm ổ CD), kể cả ổ mạng
/// đã gắn nhưng đang mất kết nối (Windows chỉ còn ghi nhớ trong Registry).
pub fn drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    let mut all = lettered(mask);
    for i in 0..26u8 {
        let letter = (b'A' + i) as char;
        if mask & (1 << i) == 0 && remembered(letter) {
            all.push(format!("{letter}:\\"));
        }
    }
    all
}

fn remembered(letter: char) -> bool {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::*;
    let (key, name) = (wide(&format!(r"Network\{letter}")), wide("RemotePath"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

fn lettered(mask: u32) -> Vec<String> {
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| matches!(unsafe { GetDriveTypeW(wide(d).as_ptr()) }, 2 | 3 | 4 | 6))
        .collect()
}

fn is_network(root: &str) -> bool {
    root.starts_with(r"\\")
        || unsafe { GetDriveTypeW(wide(root).as_ptr()) } == 4
        || root.chars().next().is_some_and(remembered)
}

/// Áp dụng các thay đổi Windows báo về. Luôn hỏi lại ổ đĩa thay vì tin vào loại
/// sự kiện, nên sự kiện trùng hay sai thứ tự đều cho ra cùng kết quả.
fn apply(vol: &RwLock<Volume>, root: &str, changed: &BTreeSet<String>) {
    let mut parents: HashMap<&str, Option<u32>> = HashMap::new();
    for rel in changed {
        let (dir, name) = rel.rsplit_once('\\').unwrap_or(("", rel));
        let Ok(found) = stat(&format!("{root}{rel}")) else { continue };
        let parent = *parents.entry(dir).or_insert_with(|| vol.read().unwrap().resolve(dir));
        // Cha chưa có trong chỉ mục: sự kiện tạo cha sẽ quét cả nhánh.
        let Some(parent) = parent else { continue };
        let mut v = vol.write().unwrap();
        let old = v.find_child(parent, name);
        let Some(raw) = found else {
            if let Some(id) = old {
                let dir = v.entries[id as usize].is_dir();
                v.remove(id);
                if dir {
                    parents.clear();
                }
            }
            continue;
        };
        let old = v.find_child(parent, &raw.name).or(old);
        if let Some(id) = old {
            if v.entries[id as usize].is_dir() == (raw.attr & FILE_ATTRIBUTE_DIRECTORY != 0) {
                v.update(id, &raw);
                continue;
            }
            v.remove(id);
        }
        let id = v.add(parent, &raw, &fold(&raw.name));
        drop(v);
        parents.clear();
        if let (Some(id), true) = (id, raw.descend) {
            let _ = scan_into(vol, id, 2, &Progress::default());
        }
    }
}

/// Nhận thông báo thay đổi từ Windows cho cả ổ.
fn watch(slot: &Slot, tx: Sender<Msg>) {
    // Giao thức mạng SMB giới hạn bộ đệm 64 KB.
    let bytes = if slot.network { 64 << 10 } else { 1 << 20 };
    let mut buf = vec![0u32; bytes / 4];
    let mut first = true;
    loop {
        let h = unsafe {
            CreateFileW(
                long_path(&slot.root).as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if h != INVALID_HANDLE_VALUE {
            if !first && tx.send(Msg::Rescan).is_err() {
                return; // nối lại sau khi mất kết nối: quét lại
            }
            first = false;
            loop {
                let mut got = 0u32;
                let ok = unsafe {
                    ReadDirectoryChangesW(
                        h,
                        buf.as_mut_ptr().cast(),
                        bytes as u32,
                        1,
                        FILE_NOTIFY_CHANGE_FILE_NAME
                            | FILE_NOTIFY_CHANGE_DIR_NAME
                            | FILE_NOTIFY_CHANGE_SIZE
                            | FILE_NOTIFY_CHANGE_LAST_WRITE,
                        &mut got,
                        std::ptr::null_mut(),
                        None,
                    )
                };
                if ok == 0 && unsafe { GetLastError() } != ERROR_NOTIFY_ENUM_DIR {
                    break;
                }
                if got == 0 || ok == 0 {
                    if tx.send(Msg::Lost).is_err() {
                        return;
                    }
                    continue;
                }
                for name in parse(&buf, got as usize) {
                    if tx.send(Msg::Changed(name)).is_err() {
                        return;
                    }
                }
            }
            unsafe { CloseHandle(h) };
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn parse(buf: &[u32], got: usize) -> Vec<String> {
    // Mỗi bản ghi: [độ lệch tới bản kế][hành động][số byte của tên][tên UTF-16...]
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at + 3 <= buf.len() && at * 4 < got {
        let len = buf[at + 2] as usize / 2;
        let text = &buf[at + 3..(at + 3 + len.div_ceil(2)).min(buf.len())];
        let units: Vec<u16> = text.iter().flat_map(|&w| [w as u16, (w >> 16) as u16]).take(len).collect();
        let name = String::from_utf16_lossy(&units);
        if out.last() != Some(&name) {
            out.push(name);
        }
        match buf[at] {
            0 => break,
            n => at += n as usize / 4,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Query, Sort, search};
    use std::fs;

    fn wait(what: &str, mut f: impl FnMut() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(15), "quá lâu: {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Theo dõi thật trên ổ đĩa: tạo, sửa, đổi tên, chuyển, xoá.
    #[test]
    fn live_updates_match_disk() {
        let dir = std::env::temp_dir().join(format!("fastfind-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(r"Hồ sơ\Cũ")).unwrap();
        fs::write(dir.join(r"Hồ sơ\Cũ\Hoá đơn 1.pdf"), b"x").unwrap();
        let root = dir.to_str().unwrap().to_string();
        let e = Engine::empty(None);
        e.open(&root, None);
        let slot = e.slots.read().unwrap()[0].clone();
        let names = |q: &str| -> Vec<String> {
            let r = search(&e, &Query::parse(q), Sort::Relevance, true, &|| false).unwrap();
            let mut v: Vec<String> =
                (0..r.hits.len()).map(|i| r.row(i).path[root.len() + 1..].to_string()).collect();
            v.sort();
            v
        };
        wait("quét lần đầu", || slot.status.lock().unwrap().state == State::Ready);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(names("hoa don"), [r"Hồ sơ\Cũ\Hoá đơn 1.pdf"]);

        // Tạo cả nhánh lồng nhau rồi ghi ngay.
        fs::create_dir_all(dir.join(r"Mới\a\b")).unwrap();
        for i in 0..200 {
            fs::write(dir.join(format!(r"Mới\a\b\ảnh {i}.png")), b"12345").unwrap();
        }
        wait("tạo", || names("ext:png").len() == 200 && names("anh 199").len() == 1);
        fs::write(dir.join(r"Mới\a\b\ảnh 7.png"), vec![0; 5000]).unwrap();
        wait("sửa", || names("ext:png size:>4kb") == [r"Mới\a\b\ảnh 7.png"]);
        fs::rename(dir.join(r"Hồ sơ\Cũ"), dir.join(r"Mới\Lưu trữ")).unwrap();
        wait("chuyển thư mục", || names("hoa don") == [r"Mới\Lưu trữ\Hoá đơn 1.pdf"]);
        fs::rename(dir.join(r"Mới\Lưu trữ"), dir.join(r"Mới\LƯU TRỮ")).unwrap();
        wait("đổi hoa thường", || names("hoa don") == [r"Mới\LƯU TRỮ\Hoá đơn 1.pdf"]);
        fs::remove_dir_all(dir.join(r"Mới\a")).unwrap();
        wait("xoá", || names("ext:png").is_empty());

        // Sau tất cả, chỉ mục phải trùng khớp với quét lại từ đầu.
        let fresh = RwLock::new(Volume::new(&root));
        scan_into(&fresh, 0, 2, &Progress::default()).unwrap();
        let list = |v: &Volume| {
            let mut p: Vec<String> =
                (1..v.entries.len() as u32).filter(|&i| v.entries[i as usize].alive()).map(|i| v.path(i)).collect();
            p.sort();
            p
        };
        assert_eq!(list(&slot.volume().read().unwrap()), list(&fresh.read().unwrap()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_mapped_drives() {
        let d = drives();
        assert!(d.contains(&"C:\\".to_string()), "{d:?}");
        assert!(!is_network("C:\\"));
    }

    #[test]
    fn missing_root_is_offline() {
        let e = Engine::empty(None);
        e.open(r"\\?\Z_khong_co\x", None);
        let s = e.slots.read().unwrap()[0].clone();
        wait("báo mất kết nối", || s.status.lock().unwrap().state == State::Offline);
    }
}
