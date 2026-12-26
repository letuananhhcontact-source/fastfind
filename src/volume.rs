//! Chỉ mục của một ổ: cây file phẳng trong RAM, bộ quét song song, đọc/ghi bộ nhớ đệm.
use crate::fold::{fold, same_name};
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, RwLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;

pub const NIL: u32 = u32::MAX;
/// Cờ riêng, nằm ở các bit Windows không dùng.
pub const DELETED: u32 = 1 << 31;
pub const NOISE: u32 = 1 << 30;
/// Nằm trong thư mục của phần mềm: vẫn tìm ra, nhưng xếp sau file của người dùng.
pub const MACHINE: u32 = 1 << 28;
const OWN_FLAGS: u32 = DELETED | NOISE | MACHINE;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub size: u64,
    /// Giây kể từ 1970 (UTC).
    pub mtime: u32,
    pub ctime: u32,
    pub parent: u32,
    pub first_child: u32,
    pub next: u32,
    pub name_off: u32,
    pub fold_off: u32,
    pub name_len: u16,
    pub fold_len: u16,
    pub attr: u32,
    /// Lấp đủ 48 byte để không có byte đệm ngẫu nhiên khi ghi ra file.
    pub reserved: u32,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attr & FILE_ATTRIBUTE_DIRECTORY != 0
    }
    pub fn alive(&self) -> bool {
        self.attr & DELETED == 0
    }
}

pub struct Volume {
    /// Luôn kết thúc bằng `\`, ví dụ `C:\`.
    pub root: String,
    pub entries: Vec<Entry>,
    pub names: Vec<u8>,
    pub alive: usize,
}

/// Một mục đọc được từ ổ đĩa.
pub struct Raw {
    pub name: String,
    pub size: u64,
    pub mtime: u32,
    pub ctime: u32,
    pub attr: u32,
    /// Là thư mục thật, không phải liên kết (tránh lặp vô hạn và đếm trùng).
    pub descend: bool,
}

impl Volume {
    pub fn new(root: &str) -> Self {
        let mut root = root.to_string();
        if !root.ends_with('\\') {
            root.push('\\');
        }
        let top = Entry {
            size: 0,
            mtime: 0,
            ctime: 0,
            reserved: 0,
            parent: NIL,
            first_child: NIL,
            next: NIL,
            name_off: 0,
            fold_off: 0,
            name_len: 0,
            fold_len: 0,
            attr: FILE_ATTRIBUTE_DIRECTORY,
        };
        Volume { root, entries: vec![top], names: Vec::new(), alive: 0 }
    }

    fn text(&self, off: u32, len: u16) -> &str {
        // Chỉ `put_text` ghi vào `names`, và `load` kiểm tra lại UTF-8.
        std::str::from_utf8(&self.names[off as usize..off as usize + len as usize]).unwrap_or("")
    }
    pub fn name(&self, id: u32) -> &str {
        let e = &self.entries[id as usize];
        self.text(e.name_off, e.name_len)
    }
    pub fn folded(&self, id: u32) -> &[u8] {
        let e = &self.entries[id as usize];
        &self.names[e.fold_off as usize..e.fold_off as usize + e.fold_len as usize]
    }

    fn put_name(&mut self, name: &str, folded: &str) -> Option<(u32, u16, u32, u16)> {
        let end = self.names.len() + name.len() + folded.len();
        if end > u32::MAX as usize || name.len() > u16::MAX as usize || folded.len() > u16::MAX as usize {
            return None;
        }
        let off = self.names.len() as u32;
        self.names.extend_from_slice(name.as_bytes());
        let foff = if folded == name {
            off
        } else {
            let o = self.names.len() as u32;
            self.names.extend_from_slice(folded.as_bytes());
            o
        };
        Some((off, name.len() as u16, foff, folded.len() as u16))
    }

    pub fn add(&mut self, parent: u32, raw: &Raw, folded: &str) -> Option<u32> {
        if self.entries.len() >= NIL as usize {
            return None;
        }
        let (name_off, name_len, fold_off, fold_len) = self.put_name(&raw.name, folded)?;
        let id = self.entries.len() as u32;
        let p = self.entries[parent as usize];
        let dir = raw.attr & FILE_ATTRIBUTE_DIRECTORY != 0;
        let noise = p.attr & NOISE != 0 || is_noise(parent == 0, folded, dir);
        let machine = p.attr & MACHINE != 0 || dir && is_machine(folded);
        self.entries.push(Entry {
            size: raw.size,
            mtime: raw.mtime,
            ctime: raw.ctime,
            reserved: 0,
            parent,
            first_child: NIL,
            next: p.first_child,
            name_off,
            fold_off,
            name_len,
            fold_len,
            attr: (raw.attr & !OWN_FLAGS) | if noise { NOISE } else { 0 } | if machine { MACHINE } else { 0 },
        });
        self.entries[parent as usize].first_child = id;
        self.alive += 1;
        Some(id)
    }

    pub fn update(&mut self, id: u32, raw: &Raw) {
        if self.name(id) != raw.name {
            if let Some((a, b, c, d)) = self.put_name(&raw.name, &fold(&raw.name)) {
                let e = &mut self.entries[id as usize];
                (e.name_off, e.name_len, e.fold_off, e.fold_len) = (a, b, c, d);
            }
        }
        let e = &mut self.entries[id as usize];
        e.size = raw.size;
        e.mtime = raw.mtime;
        e.ctime = raw.ctime;
        e.attr = (e.attr & OWN_FLAGS) | (raw.attr & !OWN_FLAGS);
    }

    pub fn find_child(&self, parent: u32, name: &str) -> Option<u32> {
        let folded = fold(name);
        let mut loose = None;
        let mut c = self.entries[parent as usize].first_child;
        while c != NIL {
            if self.folded(c) == folded.as_bytes() {
                let n = self.name(c);
                if n == name {
                    return Some(c);
                }
                if loose.is_none() && same_name(n, name) {
                    loose = Some(c);
                }
            }
            c = self.entries[c as usize].next;
        }
        loose
    }

    /// Tìm mục theo đường dẫn tương đối với gốc ổ; chuỗi rỗng là gốc.
    pub fn resolve(&self, rel: &str) -> Option<u32> {
        rel.split('\\').filter(|s| !s.is_empty()).try_fold(0, |id, part| self.find_child(id, part))
    }

    pub fn remove(&mut self, id: u32) {
        if id == 0 || !self.entries[id as usize].alive() {
            return;
        }
        let Entry { parent, next, .. } = self.entries[id as usize];
        let mut c = self.entries[parent as usize].first_child;
        if c == id {
            self.entries[parent as usize].first_child = next;
        } else {
            while c != NIL {
                let n = self.entries[c as usize].next;
                if n == id {
                    self.entries[c as usize].next = next;
                    break;
                }
                c = n;
            }
        }
        let mut stack = vec![id];
        while let Some(i) = stack.pop() {
            self.entries[i as usize].attr |= DELETED;
            self.alive -= 1;
            let mut c = self.entries[i as usize].first_child;
            while c != NIL {
                stack.push(c);
                c = self.entries[c as usize].next;
            }
        }
    }

    pub fn path(&self, id: u32) -> String {
        let mut parts = Vec::with_capacity(12);
        let mut i = id;
        while i != 0 && i != NIL {
            parts.push(self.name(i));
            i = self.entries[i as usize].parent;
        }
        let mut s = self.root.clone();
        for (n, p) in parts.iter().rev().enumerate() {
            if n > 0 {
                s.push('\\');
            }
            s.push_str(p);
        }
        s
    }

    /// Số file, số thư mục và tổng dung lượng bên dưới một thư mục.
    pub fn totals(&self, id: u32) -> (usize, usize, u64) {
        let (mut files, mut dirs, mut bytes) = (0, 0, 0);
        let mut stack = vec![self.entries[id as usize].first_child];
        while let Some(mut c) = stack.pop() {
            while c != NIL {
                let e = &self.entries[c as usize];
                if e.is_dir() {
                    dirs += 1;
                    stack.push(e.first_child);
                } else {
                    files += 1;
                    bytes += e.size;
                }
                c = e.next;
            }
        }
        (files, dirs, bytes)
    }

    pub fn children(&self, id: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut c = self.entries[id as usize].first_child;
        while c != NIL {
            out.push(c);
            c = self.entries[c as usize].next;
        }
        out
    }

    pub fn save(&self, w: &mut impl Write) -> io::Result<()> {
        let raw = entry_bytes(&self.entries);
        for n in [self.root.len(), self.entries.len(), self.names.len(), self.alive] {
            w.write_all(&(n as u64).to_le_bytes())?;
        }
        w.write_all(&(checksum(raw) ^ checksum(&self.names)).to_le_bytes())?;
        w.write_all(self.root.as_bytes())?;
        w.write_all(raw)?;
        w.write_all(&self.names)
    }

    pub fn load(r: &mut impl Read) -> io::Result<Self> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "chỉ mục hỏng");
        let mut num = || -> io::Result<u64> {
            let mut b = [0; 8];
            r.read_exact(&mut b)?;
            Ok(u64::from_le_bytes(b))
        };
        let (rl, el, nl, alive, sum) = (num()?, num()?, num()?, num()?, num()?);
        if rl > 4096 || el == 0 || el >= NIL as u64 || nl > u32::MAX as u64 {
            return Err(bad());
        }
        let root = read_vec(r, rl as usize)?;
        let raw = read_vec(r, el as usize * size_of::<Entry>())?;
        let names = read_vec(r, nl as usize)?;
        if checksum(&raw) ^ checksum(&names) != sum || std::str::from_utf8(&names).is_err() {
            return Err(bad());
        }
        // SAFETY: Entry là repr(C), chỉ gồm số nguyên nên mọi giá trị byte đều hợp lệ.
        let entries: Vec<Entry> = raw
            .chunks_exact(size_of::<Entry>())
            .map(|c| unsafe { std::ptr::read_unaligned(c.as_ptr().cast()) })
            .collect();
        let inside = |off: u32, len: u16| off as u64 + len as u64 <= nl;
        let link = |i: u32| i == NIL || (i as u64) < el;
        let ok = entries.iter().enumerate().all(|(i, e)| {
            inside(e.name_off, e.name_len)
                && inside(e.fold_off, e.fold_len)
                && link(e.first_child)
                && link(e.next)
                // Cha luôn được thêm trước con, nên không thể có vòng lặp.
                && (if i == 0 { e.parent == NIL } else { (e.parent as usize) < i })
        });
        if !ok {
            return Err(bad());
        }
        let root = String::from_utf8(root).map_err(|_| bad())?;
        Ok(Volume { root, entries, names, alive: alive as usize })
    }
}

fn read_vec(r: &mut impl Read, len: usize) -> io::Result<Vec<u8>> {
    let mut v = Vec::new();
    r.take(len as u64).read_to_end(&mut v)?;
    if v.len() == len { Ok(v) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
}

fn entry_bytes(e: &[Entry]) -> &[u8] {
    // SAFETY: Entry là repr(C), 48 byte, không có byte đệm.
    const { assert!(size_of::<Entry>() == 48) };
    unsafe { std::slice::from_raw_parts(e.as_ptr().cast(), size_of_val(e)) }
}

fn checksum(b: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut it = b.chunks_exact(8);
    for c in &mut it {
        h = (h ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x100_0000_01b3).rotate_left(23);
    }
    for &c in it.remainder() {
        h = (h ^ c as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Thư mục hệ thống/kỹ thuật: vẫn tìm thấy, chỉ xếp xuống dưới.
fn is_noise(at_root: bool, folded: &str, dir: bool) -> bool {
    // "~$ten.xlsx" là file khoá tạm của Office; thư mục ".ten" là dữ liệu của phần mềm.
    folded.starts_with("~$") || (dir && folded.starts_with('.')) || matches!(
        folded,
        "$recycle.bin" | "appdata" | "node_modules" | ".git" | "winsxs" | "__pycache__" | "site-packages"
    ) || (at_root && matches!(folded, "windows" | "programdata" | "system volume information" | "$windows.~bt"))
}

fn is_machine(folded: &str) -> bool {
    matches!(
        folded,
        "temp" | "tmp" | "log" | "logs" | "cache" | "caches" | "dist" | "target" | "vendor" | "venv" | "lib" | "libs" | "registry" | "toolchains"
            | "extensions" | "locales" | "steamapps" | "windowsapps" | "wpsystem" | "test-results" | "$windows.~ws" | "msocache"
    ) || folded.starts_with("program files")
        || folded.ends_with(".tmp")
        || folded.ends_with("cache")
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Đường dẫn dạng dài, vượt giới hạn 260 ký tự.
pub fn long_path(p: &str) -> Vec<u16> {
    if let Some(unc) = p.strip_prefix(r"\\") {
        wide(&format!(r"\\?\UNC\{unc}"))
    } else {
        wide(&format!(r"\\?\{p}"))
    }
}

fn to_raw(d: &WIN32_FIND_DATAW) -> Raw {
    let len = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
    let secs = |t: FILETIME| {
        let ticks = (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        (ticks / 10_000_000).saturating_sub(11_644_473_600).min(u32::MAX as u64) as u32
    };
    let dir = d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    // Bit "name surrogate": liên kết/junction. Thư mục OneDrive cũng là reparse
    // point nhưng không có bit này nên vẫn được quét.
    let link = d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && d.dwReserved0 & 0x2000_0000 != 0;
    Raw {
        name: String::from_utf16_lossy(&d.cFileName[..len]),
        size: if dir { 0 } else { (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64 },
        mtime: secs(d.ftLastWriteTime),
        ctime: secs(d.ftCreationTime),
        attr: d.dwFileAttributes,
        descend: dir && !link,
    }
}

fn find(pattern: &[u16], mut each: impl FnMut(Raw)) -> Result<(), u32> {
    unsafe {
        let mut d: WIN32_FIND_DATAW = std::mem::zeroed();
        let h = FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&raw mut d).cast(),
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(GetLastError());
        }
        let r = loop {
            each(to_raw(&d));
            if FindNextFileW(h, &mut d) == 0 {
                break match GetLastError() {
                    ERROR_NO_MORE_FILES => Ok(()),
                    e => Err(e),
                };
            }
        };
        FindClose(h);
        r
    }
}

pub fn list_dir(path: &str) -> Result<Vec<Raw>, u32> {
    let mut v = Vec::new();
    let r = find(&long_path(&format!(r"{}\*", path.trim_end_matches('\\'))), |x| {
        if x.name != "." && x.name != ".." {
            v.push(x);
        }
    });
    match r {
        // Gốc ổ trống không có cả "." nên Windows báo "không thấy file".
        Ok(()) | Err(ERROR_FILE_NOT_FOUND) => Ok(v),
        Err(e) => Err(e),
    }
}

/// Thông tin một file/thư mục; Ok(None) nếu không còn tồn tại.
pub fn stat(path: &str) -> Result<Option<Raw>, u32> {
    let mut out = None;
    match find(&long_path(path), |x| out = Some(x)) {
        Ok(()) => Ok(out),
        Err(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Lỗi nghĩa là mất kết nối/mất ổ, không phải lỗi của riêng một thư mục.
fn is_disconnect(e: u32) -> bool {
    matches!(
        e,
        ERROR_NOT_READY
            | ERROR_BAD_NETPATH
            | ERROR_NETNAME_DELETED
            | ERROR_BAD_NET_NAME
            | ERROR_UNEXP_NET_ERR
            | ERROR_SEM_TIMEOUT
            | ERROR_NETWORK_UNREACHABLE
            | ERROR_HOST_UNREACHABLE
            | ERROR_CONNECTION_ABORTED
            | ERROR_NO_SUCH_DEVICE
            | ERROR_DEVICE_NOT_CONNECTED
            | ERROR_LOGON_FAILURE
    )
}

#[derive(Default)]
pub struct Progress {
    pub items: AtomicUsize,
    /// Thư mục không đọc được (thường do không có quyền).
    pub denied: AtomicUsize,
}

/// Quét song song cây thư mục từ `start` (đã có trong `vol`), thêm mọi thứ bên dưới.
pub fn scan_into(vol: &RwLock<Volume>, start: u32, threads: usize, prog: &Progress) -> Result<(), u32> {
    struct Queue {
        dirs: Vec<(u32, String)>,
        busy: usize,
    }
    let path = vol.read().unwrap().path(start);
    // Thử thư mục đầu trước: ổ mất kết nối thì báo lỗi ngay, không trả về ổ rỗng.
    if start == 0 {
        list_dir(&path)?;
    }
    let queue = Mutex::new(Queue { dirs: vec![(start, path)], busy: 0 });
    let wake = Condvar::new();
    let stop = AtomicBool::new(false);
    let error = AtomicU32::new(0);

    let work = || loop {
        let (id, path) = {
            let mut q = queue.lock().unwrap();
            loop {
                if stop.load(Relaxed) {
                    return;
                }
                if let Some(d) = q.dirs.pop() {
                    q.busy += 1;
                    break d;
                }
                if q.busy == 0 {
                    return;
                }
                q = wake.wait(q).unwrap();
            }
        };
        let mut subdirs = Vec::new();
        match list_dir(&path) {
            Ok(items) => {
                let folded: Vec<String> = items.iter().map(|r| fold(&r.name)).collect();
                prog.items.fetch_add(items.len(), Relaxed);
                let base = path.trim_end_matches('\\');
                let mut v = vol.write().unwrap();
                for (r, f) in items.iter().zip(&folded) {
                    if let Some(cid) = v.add(id, r, f) {
                        if r.descend {
                            subdirs.push((cid, format!(r"{base}\{}", r.name)));
                        }
                    }
                }
            }
            Err(e) if is_disconnect(e) => {
                error.store(e, Relaxed);
                stop.store(true, Relaxed);
            }
            Err(ERROR_PATH_NOT_FOUND) => {} // vừa bị xoá trong lúc quét
            Err(_) => {
                prog.denied.fetch_add(1, Relaxed);
            }
        }
        let mut q = queue.lock().unwrap();
        q.busy -= 1;
        let more = subdirs.len();
        q.dirs.append(&mut subdirs);
        let done = q.busy == 0 && q.dirs.is_empty();
        drop(q);
        // Thread này tự lấy một việc; chỉ đánh thức thêm khi còn việc cho thread khác.
        if done || more > 2 {
            wake.notify_all();
        } else if more > 1 {
            wake.notify_one();
        }
    };
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(work);
        }
    });
    match error.load(Relaxed) {
        0 => Ok(()),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, dir: bool) -> Raw {
        Raw { name: name.into(), size: 5, mtime: 9, ctime: 8, attr: if dir { 16 } else { 32 }, descend: dir }
    }
    fn add(v: &mut Volume, p: u32, n: &str, dir: bool) -> u32 {
        v.add(p, &raw(n, dir), &fold(n)).unwrap()
    }

    #[test]
    fn tree_edit_save_load() {
        let mut v = Volume::new("X:");
        let a = add(&mut v, 0, "Ảnh", true);
        let b = add(&mut v, a, "Tết 2026", true);
        let c = add(&mut v, b, "Gia Đình.JPG", false);
        let d = add(&mut v, a, "khác.txt", false);
        assert_eq!(v.path(c), r"X:\Ảnh\Tết 2026\Gia Đình.JPG");
        assert_eq!(v.resolve(r"ảnh\TẾT 2026\gia đình.jpg"), Some(c));
        // Khác dấu là file khác.
        assert_eq!(v.resolve(r"anh"), None);
        assert_eq!((v.totals(a), v.children(a).len()), ((2, 1, 10), 2));

        let mut buf = Vec::new();
        v.save(&mut buf).unwrap();
        let w = Volume::load(&mut &buf[..]).unwrap();
        assert_eq!((w.path(c), w.alive, w.folded(c)), (v.path(c), 4, &b"gia dinh.jpg"[..]));
        // Hỏng một byte bất kỳ thì phải bị từ chối.
        for at in [45, buf.len() / 2, buf.len() - 1] {
            let mut x = buf.clone();
            x[at] ^= 1;
            assert!(Volume::load(&mut &x[..]).is_err(), "byte {at}");
        }
        assert!(Volume::load(&mut &buf[..buf.len() - 3]).is_err());

        v.remove(b);
        assert_eq!(v.alive, 2);
        assert!(!v.entries[c as usize].alive());
        assert_eq!(v.resolve(r"Ảnh\khác.txt"), Some(d));
        assert_eq!(v.resolve(r"Ảnh\Tết 2026"), None);
    }
}
