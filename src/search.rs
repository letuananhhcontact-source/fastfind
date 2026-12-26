//! Phân tích câu tìm, so khớp song song trên mọi ổ và xếp hạng.
use crate::engine::Engine;
use crate::fold::{Accent, Accented, fold, glob};
use crate::volume::*;
use memchr::memmem::Finder;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

enum Match {
    /// Có trong tên file, hoặc trong tên một thư mục cha.
    Text(Finder<'static>),
    Glob(String),
    /// `a\b`: đường dẫn chứa `a\b`, với `b` là đầu tên của chính mục đó.
    Path,
    /// `a\b\`: mọi thứ nằm trong thư mục có đường dẫn kết thúc bằng `a\b`.
    Inside,
}

struct Term {
    how: Match,
    folded: String,
    accented: Option<Accented>,
}

/// Bộ lọc chọn bằng nút bấm. Khoảng thời gian/kích thước đều gồm cả hai đầu.
#[derive(Default, Clone, Debug, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct Filters {
    /// Rỗng là mọi đuôi. Viết thường, không dấu chấm; "" nghĩa là file không có đuôi.
    pub exts: Vec<String>,
    pub sizes: Vec<(u64, u64)>,
    pub modified: Option<(u32, u32)>,
    pub created: Option<(u32, u32)>,
    pub roots: Vec<String>,
    pub folders_only: bool,
    pub files_only: bool,
}

#[derive(Default)]
pub struct Query {
    terms: Vec<Term>,
    not: Vec<Finder<'static>>,
    inside: bool,
    whole: String,
    pub filters: Filters,
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_lowercase();
    let cut = s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(s.len());
    let n: f64 = s[..cut].replace(',', ".").parse().ok()?;
    let mul = match s[cut..].trim() {
        "" | "b" => 0,
        "k" | "kb" => 10,
        "m" | "mb" => 20,
        "g" | "gb" => 30,
        "t" | "tb" => 40,
        _ => return None,
    };
    Some((n * (1u64 << mul) as f64) as u64)
}

/// Tách theo khoảng trắng, giữ nguyên cụm trong ngoặc kép. (từ, có ngoặc kép)
fn split(s: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let (mut cur, mut quoted, mut inside) = (String::new(), false, false);
    for c in s.chars() {
        if c == '"' {
            inside = !inside;
            quoted = true;
        } else if c.is_whitespace() && !inside {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), quoted));
            }
            quoted = false;
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push((cur, quoted));
    }
    out
}

impl Query {
    pub fn parse(text: &str) -> Query {
        let text = text.trim();
        let mut q = Query::default();
        let b = text.as_bytes();
        // Dán nguyên một đường dẫn: coi cả chuỗi là một cụm.
        let is_path = text.starts_with(r"\\") || (b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" && b[3] != b' ');
        let words = if is_path { vec![(text.replace('"', ""), true)] } else { split(text) };
        let mut plain = Vec::new();
        for (w, quoted) in words {
            let low = w.to_lowercase();
            if !quoted {
                let wb = low.as_bytes();
                if (wb.len() == 2 || (wb.len() == 3 && wb[2] == b'\\')) && wb[0].is_ascii_alphabetic() && wb[1] == b':' {
                    q.filters.roots.push(format!("{}:\\", (wb[0] as char).to_ascii_uppercase()));
                    continue;
                }
                match low.as_str() {
                    "file:" => {
                        q.filters.files_only = true;
                        continue;
                    }
                    "folder:" => {
                        q.filters.folders_only = true;
                        continue;
                    }
                    _ => {}
                }
                if let Some(x) = low.strip_prefix("ext:") {
                    q.filters.exts.extend(
                        x.split([';', ',']).map(|e| fold(e.trim_start_matches(['*', '.']))).filter(|e| !e.is_empty()),
                    );
                    continue;
                }
                if let Some(x) = low.strip_prefix("size:") {
                    if let Some(n) = x.strip_prefix('>').and_then(|x| parse_size(x.trim_start_matches('='))) {
                        q.filters.sizes.push((n, u64::MAX));
                    } else if let Some(n) = x.strip_prefix('<').and_then(|x| parse_size(x.trim_start_matches('='))) {
                        q.filters.sizes.push((0, n));
                    }
                    continue;
                }
                if let Some(x) = w.strip_prefix('!') {
                    let f = fold(x);
                    if !f.is_empty() {
                        q.not.push(Finder::new(f.as_bytes()).into_owned());
                    }
                    continue;
                }
            }
            let mut folded = fold(&w);
            if folded.is_empty() {
                continue;
            }
            let how = if folded.ends_with('\\') {
                q.inside = true;
                folded.truncate(folded.trim_end_matches('\\').len());
                Match::Inside
            } else if folded.contains('\\') {
                Match::Path
            } else if folded.contains(['*', '?']) {
                Match::Glob(folded.clone())
            } else {
                Match::Text(Finder::new(folded.as_bytes()).into_owned())
            };
            let accented = if matches!(how, Match::Glob(_) | Match::Inside) { None } else { Accented::new(&w) };
            plain.push(folded.clone());
            // Mặt nạ bên dưới có 16 bit; từ thứ 17 trở đi không ai gõ.
            if q.terms.len() < 16 {
                q.terms.push(Term { how, folded, accented });
            }
        }
        q.whole = plain.join(" ");
        q
    }

    pub fn is_empty(&self) -> bool {
        let f = &self.filters;
        self.terms.is_empty() && *f == Filters { roots: f.roots.clone(), ..Filters::default() }
    }

    fn filters_ok(&self, e: &Entry, folded: &[u8]) -> bool {
        let f = &self.filters;
        let within = |r: Option<(u32, u32)>, t: u32| r.is_none_or(|(a, b)| t >= a && t <= b);
        !(f.folders_only && !e.is_dir())
            && !(f.files_only && e.is_dir())
            && (f.sizes.is_empty() || !e.is_dir() && f.sizes.iter().any(|&(a, b)| e.size >= a && e.size <= b))
            && within(f.modified, e.mtime)
            && within(f.created, e.ctime)
            && (f.exts.is_empty() || !e.is_dir() && f.exts.iter().any(|x| extension(folded) == x.as_bytes()))
            && !self.not.iter().any(|n| n.find(folded).is_some())
    }
}

/// Phần sau dấu chấm cuối; rỗng nếu không có (".gitignore" cũng coi là không có).
fn extension(folded: &[u8]) -> &[u8] {
    match memchr::memrchr(b'.', folded) {
        Some(i) if i > 0 => &folded[i + 1..],
        _ => b"",
    }
}

/// Khoá để "anh 2" đứng trước "anh 10": mỗi cụm số được ghi kèm số chữ số.
fn natural_key(folded: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < folded.len() {
        if folded[i].is_ascii_digit() {
            let start = i;
            while i < folded.len() && folded[i].is_ascii_digit() {
                i += 1;
            }
            let run = &folded[start..i];
            let run = &run[run.iter().take_while(|&&d| d == b'0').count().min(run.len() - 1)..];
            out.extend([b'0', run.len().min(255) as u8]);
            out.extend(run);
        } else {
            out.push(folded[i]);
            i += 1;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Relevance,
    Name,
    Path,
    Type,
    Size,
    Date,
    Created,
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub vol: u16,
    pub id: u32,
    pub score: i32,
}

pub struct Results {
    pub vols: Vec<Arc<RwLock<Volume>>>,
    pub hits: Vec<Hit>,
    pub millis: f64,
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct Row {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: u32,
    pub ctime: u32,
    pub dir: bool,
}

/// Đếm theo nhóm để vẽ bảng lọc, giống mũi tên ở tiêu đề cột của Explorer.
#[derive(serde::Serialize, Default)]
pub struct Facets {
    pub folders: usize,
    pub exts: Vec<(String, usize)>,
    /// Theo các mốc `bounds` truyền vào: phần tử i đếm giá trị trong [bounds[i], bounds[i+1]).
    pub sizes: Vec<usize>,
    pub modified: Vec<usize>,
    pub created: Vec<usize>,
}

impl Results {
    pub fn row(&self, i: usize) -> Row {
        let h = self.hits[i];
        let v = self.vols[h.vol as usize].read().unwrap();
        let e = &v.entries[h.id as usize];
        Row { path: v.path(h.id), name: v.name(h.id).into(), size: e.size, mtime: e.mtime, ctime: e.ctime, dir: e.is_dir() }
    }

    pub fn facets(&self, sizes: &[u64], dates: &[u32]) -> Facets {
        let guards: Vec<_> = self.vols.iter().map(|v| v.read().unwrap()).collect();
        let guards = &guards;
        #[derive(Default)]
        struct Acc<'a> {
            folders: usize,
            exts: HashMap<&'a [u8], usize>,
            n: [Vec<usize>; 3],
        }
        let slot = |b: &[u64], x: u64| b.partition_point(|&k| k <= x);
        let dates: Vec<u64> = dates.iter().map(|&d| d as u64).collect();
        let bump = |v: &mut Vec<usize>, i: usize| {
            if v.len() <= i {
                v.resize(i + 1, 0);
            }
            v[i] += 1;
        };
        let acc = self
            .hits
            .par_chunks(1 << 14)
            .fold(Acc::default, |mut a, hits| {
                for h in hits {
                    let v = &guards[h.vol as usize];
                    let e = &v.entries[h.id as usize];
                    bump(&mut a.n[1], slot(&dates, e.mtime as u64));
                    bump(&mut a.n[2], slot(&dates, e.ctime as u64));
                    if e.is_dir() {
                        a.folders += 1;
                    } else {
                        *a.exts.entry(extension(v.folded(h.id))).or_default() += 1;
                        bump(&mut a.n[0], slot(sizes, e.size));
                    }
                }
                a
            })
            .reduce(Acc::default, |mut a, b| {
                a.folders += b.folders;
                for (k, n) in b.exts {
                    *a.exts.entry(k).or_default() += n;
                }
                for (x, y) in a.n.iter_mut().zip(b.n) {
                    if x.len() < y.len() {
                        x.resize(y.len(), 0);
                    }
                    x.iter_mut().zip(y).for_each(|(p, q)| *p += q);
                }
                a
            });
        let mut exts: Vec<(String, usize)> =
            acc.exts.into_iter().map(|(k, n)| (String::from_utf8_lossy(k).into_owned(), n)).collect();
        exts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        exts.truncate(60);
        let [sizes, modified, created] = acc.n;
        Facets { folders: acc.folders, exts, sizes, modified, created }
    }
}

const CHUNK: usize = 1 << 15;
/// Loại file người dùng hay làm việc, dùng cho danh sách "vừa sửa gần đây".
const WORK: &str = " doc docx xls xlsx csv ppt pptx pdf jpg jpeg png gif webp heic svg psd psb ai eps cdr indd \
mp4 mov mkv avi mp3 wav m4a zip rar 7z fig xd ttf otf ";

/// None nếu bị huỷ giữa chừng (người dùng đã gõ tiếp). Trả về đủ mọi kết quả.
pub fn search(
    engine: &Engine,
    q: &Query,
    sort: Sort,
    ascending: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Results> {
    engine.wait_loaded();
    let t = Instant::now();
    let roots = &q.filters.roots;
    let vols: Vec<_> = engine
        .slots
        .read()
        .unwrap()
        .iter()
        .filter(|s| roots.is_empty() || roots.iter().any(|r| s.root.to_lowercase() == r.to_lowercase()))
        .map(|s| s.volume())
        .collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
    let mut hits = Vec::new();
    for (i, v) in vols.iter().enumerate() {
        let v = v.read().unwrap();
        if q.is_empty() {
            recent(&v, i as u16, now, &mut hits);
        } else {
            search_volume(&v, i as u16, q, now, &mut hits, cancelled);
        }
        if cancelled() {
            return None;
        }
    }
    if q.is_empty() {
        // Chưa gõ gì: 300 file vừa sửa gần nhất.
        let guards: Vec<_> = vols.iter().map(|v| v.read().unwrap()).collect();
        let newest = |h: &Hit| std::cmp::Reverse(guards[h.vol as usize].entries[h.id as usize].mtime);
        if hits.len() > 300 {
            hits.select_nth_unstable_by_key(300, newest);
            hits.truncate(300);
        }
    }
    let sort = if q.is_empty() && sort == Sort::Relevance { Sort::Date } else { sort };
    let ascending = ascending && !(q.is_empty() && sort == Sort::Date);
    order(&vols, &mut hits, sort, ascending);
    if cancelled() {
        return None;
    }
    Some(Results { vols, hits, millis: t.elapsed().as_secs_f64() * 1000.0 })
}

/// Sắp xếp song song. Tính khoá trước một lần, vì so sánh trực tiếp phải nhảy
/// khắp bộ nhớ và rất chậm khi có hàng triệu kết quả.
fn order(vols: &[Arc<RwLock<Volume>>], hits: &mut Vec<Hit>, sort: Sort, ascending: bool) {
    let guards: Vec<_> = vols.iter().map(|v| v.read().unwrap()).collect();
    let guards = &guards;
    let entry = |h: &Hit| &guards[h.vol as usize].entries[h.id as usize];
    // Độ khớp cao trước, rồi tới file mới sửa.
    let rank = |h: &Hit| ((i32::MAX as i64 - h.score as i64) as u64) << 32 | (u32::MAX - entry(h).mtime) as u64;
    match sort {
        Sort::Relevance | Sort::Size | Sort::Date | Sort::Created => {
            let mut keyed: Vec<(u64, u64, Hit)> = hits
                .par_iter()
                .map(|h| {
                    let k = match sort {
                        Sort::Relevance => 0,
                        Sort::Size => entry(h).size,
                        Sort::Date => entry(h).mtime as u64,
                        _ => entry(h).ctime as u64,
                    };
                    (if ascending { k } else { !k }, rank(h), *h)
                })
                .collect();
            keyed.par_sort_unstable_by_key(|k| (k.0, k.1, k.2.vol, k.2.id));
            *hits = keyed.into_iter().map(|k| k.2).collect();
        }
        Sort::Name | Sort::Path | Sort::Type => {
            hits.par_sort_by_cached_key(|h| {
                let v = &guards[h.vol as usize];
                let (f, dir) = (v.folded(h.id), entry(h).is_dir());
                let mut k = Vec::with_capacity(f.len() + 8);
                match sort {
                    // Thư mục đứng trước file, như Explorer.
                    Sort::Name => k.push(!dir as u8),
                    Sort::Type => {
                        k.push(!dir as u8);
                        if !dir {
                            k.extend(extension(f));
                        }
                        k.push(0);
                    }
                    _ => {
                        let p = v.path(h.id);
                        natural_key(fold(&p[..p.len() - v.name(h.id).len()]).as_bytes(), &mut k);
                        k.push(0);
                    }
                }
                natural_key(f, &mut k);
                k
            });
            if !ascending {
                hits.reverse();
            }
        }
    }
}

/// File của lập trình và của máy: hiếm khi là thứ cần mở.
const CODE: &[&str] = &[
    "py", "pyc", "pyi", "pys", "exp", "lib", "js", "mjs", "cjs", "ts", "tsx", "jsx", "map", "json", "css", "scss", "rs", "c", "h", "hpp", "cpp", "cc", "cs", "java", "kt",
    "go", "rb", "php", "lua", "swift", "dll", "sys", "mui", "dat", "bin", "pak", "manifest", "lock", "toml", "yml", "yaml", "xml", "ini", "cfg",
    "obj", "o", "a", "pdb", "rlib", "rmeta", "d", "class", "so", "pyd", "cat", "inf", "log", "tmp", "etl", "bak",
];

/// Thư mục do phần mềm tự ghi vào: file mới trong đó không phải việc người dùng vừa làm.
fn machine_made(folded: &[u8]) -> bool {
    let Ok(folded) = std::str::from_utf8(folded) else { return false };
    matches!(
        folded,
        "temp" | "tmp" | "log" | "logs" | "cache" | "caches" | "zalo data" | "test-results" | "artifacts" | "dist" | "build" | "target"
            | "vendor" | "venv" | "lib" | "site-packages" | "work" | "public" | "assets" | "samples" | "steamapps" | "$windows.~ws"
    ) || folded.starts_with("program files")
        || folded.ends_with(".tmp")
        || folded.ends_with("cache")
}

fn recent(v: &Volume, vol: u16, now: u32, out: &mut Vec<Hit>) {
    let since = now.saturating_sub(120 * 86400);
    let hidden = 2 | 4;
    // Thư mục chứa nhiều .dll là chỗ cài phần mềm: file mới bên trong là do phần mềm tự cập nhật.
    let mut homes: Vec<u32> = v
        .entries
        .par_iter()
        .enumerate()
        .with_min_len(CHUNK)
        .filter(|(id, e)| e.alive() && v.folded(*id as u32).ends_with(b".dll"))
        .map(|(_, e)| e.parent)
        .collect();
    homes.par_sort_unstable();
    let personal = |p: u32| matches!(v.folded(p), b"downloads" | b"desktop" | b"documents" | b"pictures" | b"videos");
    let software: HashSet<u32> = homes.chunk_by(|a, b| a == b).filter(|c| c.len() > 1 && !personal(c[0])).map(|c| c[0]).collect();
    let software = &software;
    out.par_extend(v.entries.par_iter().enumerate().with_min_len(CHUNK).skip(1).filter_map(|(id, e)| {
        let ok = e.alive()
            && !e.is_dir()
            && e.attr & (NOISE | hidden) == 0
            && e.mtime >= since
            && e.mtime <= now + 86400
            && std::str::from_utf8(extension(v.folded(id as u32)))
                .is_ok_and(|x| !x.is_empty() && WORK.contains(&format!(" {x} ")))
            && std::iter::successors(Some(e.parent), |&p| (p != 0).then(|| v.entries[p as usize].parent))
                .all(|p| p == 0 || !(machine_made(v.folded(p)) || software.contains(&p)));
        ok.then_some(Hit { vol, id: id as u32, score: 0 })
    }));
}

fn search_volume(v: &Volume, vol: u16, q: &Query, now: u32, out: &mut Vec<Hit>, cancelled: &(dyn Fn() -> bool + Sync)) {
    let n = v.entries.len();
    // Có từ nào được tính nhờ thư mục cha không.
    let climb = q.terms.len() > 1 || q.inside;
    let full: u16 = ((1u32 << q.terms.len()) - 1) as u16;

    // Lượt 1: mỗi mục khớp những từ nào ngay trong tên.
    let mut masks = vec![0u16; if climb { n } else { 0 }];
    masks.par_chunks_mut(CHUNK).enumerate().for_each(|(i, part)| {
        if cancelled() {
            return;
        }
        for (k, m) in part.iter_mut().enumerate() {
            let id = (i * CHUNK + k) as u32;
            if v.entries[id as usize].alive() {
                *m = name_mask(v, id, q);
            }
        }
    });

    // Lượt 2: từ còn thiếu được phép nằm ở thư mục cha; rồi lọc và chấm điểm.
    let masks = &masks;
    out.par_extend((0..n.div_ceil(CHUNK)).into_par_iter().flat_map_iter(|i| {
        let ids = if cancelled() { 0..0 } else { (i * CHUNK).max(1)..((i + 1) * CHUNK).min(n) };
        ids.filter_map(move |id| {
            let e = &v.entries[id];
            if !e.alive() {
                return None;
            }
            let own = if climb { masks[id] } else { name_mask(v, id as u32, q) };
            if own == 0 && full != 0 && !q.inside {
                return None;
            }
            let mut all = own;
            let mut p = e.parent;
            while climb && all != full && p != NIL && p != 0 {
                all |= masks[p as usize];
                p = v.entries[p as usize].parent;
            }
            if all != full || !q.filters_ok(e, v.folded(id as u32)) {
                return None;
            }
            score(v, id as u32, own, full, q, now).map(|score| Hit { vol, id: id as u32, score })
        })
    }));
}

fn name_mask(v: &Volume, id: u32, q: &Query) -> u16 {
    let f = v.folded(id);
    let mut m = 0;
    for (i, t) in q.terms.iter().enumerate() {
        let hit = match &t.how {
            Match::Text(x) => {
                x.find(f).is_some()
                    // Tên thuần chữ không dấu thì không thể sai dấu: khỏi so, vì từ ngắn như "án" khớp cả triệu tên.
                    && t.accented.as_ref().is_none_or(|a| v.name(id).is_ascii() || a.check(v.name(id)) != Accent::Conflict)
            }
            Match::Glob(p) => std::str::from_utf8(f).is_ok_and(|s| glob(p, s)),
            Match::Path => {
                // Lọc nhanh bằng tên trước, chỉ dựng đường dẫn cho số ít còn lại.
                let (dirs, tail) = t.folded.rsplit_once('\\').unwrap_or(("", &t.folded));
                f.starts_with(tail.as_bytes()) && {
                    let path = v.path(id);
                    let p = fold(&path);
                    p[..p.len() - f.len()].trim_end_matches('\\').ends_with(dirs)
                        && t.accented.as_ref().is_none_or(|a| a.check(&path) != Accent::Conflict)
                }
            }
            Match::Inside => {
                let last = t.folded.rsplit('\\').next().unwrap_or("");
                v.entries[id as usize].is_dir()
                    && f.ends_with(last.as_bytes())
                    && fold(&v.path(id)).ends_with(&t.folded)
            }
        };
        if hit {
            m |= 1 << i;
        }
    }
    m
}


fn score(v: &Volume, id: u32, own: u16, full: u16, q: &Query, now: u32) -> Option<i32> {
    let e = &v.entries[id as usize];
    let f = std::str::from_utf8(v.folded(id)).ok()?;
    let mut s = 0i32;
    if own == full {
        s += 1000;
    }
    let stem = if e.is_dir() { f } else { f.rsplit_once('.').map_or(f, |x| x.0) };
    if !q.whole.is_empty() {
        if f == q.whole || stem == q.whole {
            s += 800;
        } else if f.starts_with(&q.whole) {
            // "tra" là cả từ trong "Trà sen", chỉ là nửa từ trong "transport".
            s += if f[q.whole.len()..].starts_with(char::is_alphanumeric) { 100 } else { 400 };
        } else if q.terms.len() > 1 && f.contains(&q.whole) {
            s += 300;
        }
    }
    let count = q.terms.len().max(1) as i32;
    for (i, t) in q.terms.iter().enumerate() {
        if own & (1 << i) == 0 {
            continue;
        }
        if let Match::Text(x) = &t.how {
            // Khớp trọn đầu từ ("cao" trong "bao cao") tốt hơn khớp giữa từ.
            let edge = x.find_iter(f.as_bytes()).any(|p| {
                f[..p].chars().next_back().is_none_or(|c| !c.is_alphanumeric())
            });
            if edge {
                s += 150 / count;
                let n = t.folded.len();
                let word = x.find_iter(f.as_bytes()).any(|p| {
                    !f[..p].ends_with(char::is_alphanumeric) && f.get(p + n..).is_some_and(|r| !r.starts_with(char::is_alphanumeric))
                });
                if word {
                    s += 150 / count;
                }
            }
        }
        if let Some(a) = &t.accented {
            let exact = match t.how {
                Match::Path => a.check(&v.path(id)),
                _ => a.check(v.name(id)),
            };
            if exact == Accent::Exact {
                s += 300 / count;
            }
        }
    }
    let ext = if e.is_dir() { "" } else { f.rsplit_once('.').map_or("", |x| x.1) };
    // Gõ đúng tên phần mềm thì lối tắt và file chạy của nó không bị đẩy xuống.
    let app = matches!(ext, "lnk" | "exe") && !q.whole.is_empty() && stem.starts_with(&q.whole) && v.folded(e.parent) != b"recent";
    if app && stem == q.whole {
        s += 200;
    }
    if e.attr & (NOISE | MACHINE) != 0 && !app {
        s -= if e.attr & NOISE != 0 { 500 } else { 400 };
    }
    if e.is_dir() {
        s += 30;
    } else if CODE.contains(&ext) && f != q.whole {
        s -= 850;
    }
    s += match now.saturating_sub(e.mtime) / 86400 {
        0..=7 => 60,
        8..=30 => 40,
        31..=365 => 20,
        _ => 0,
    };
    Some(s - (e.fold_len as i32).min(120) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Arc<Engine> {
        let mut v = Volume::new("X:");
        let mut add = |p: u32, n: &str, dir: bool, size: u64| {
            v.add(p, &Raw { name: n.into(), size, mtime: 1, ctime: 5, attr: if dir { 16 } else { 32 }, descend: dir }, &fold(n)).unwrap()
        };
        let kt = add(0, "Kế toán", true, 0);
        let y = add(kt, "2026", true, 0);
        add(y, "Báo cáo quý 3.xlsx", false, 2 << 20);
        add(y, "bao_cao_thue.pdf", false, 100);
        add(kt, "Bảo cao su.docx", false, 100);
        let win = add(0, "Windows", true, 0);
        add(win, "report.xlsx", false, 1);
        add(0, "Report 2026 final.xlsx", false, 1);
        add(0, "ảnh sản phẩm.jpg", false, 1);
        let e = Engine::empty(None);
        e.open_static(v);
        e
    }

    fn run(e: &Engine, q: &str) -> Vec<String> {
        let r = search(e, &Query::parse(q), Sort::Relevance, true, &|| false).unwrap();
        (0..r.hits.len()).map(|i| r.row(i).path).collect()
    }
    fn set(e: &Engine, q: &str) -> Vec<String> {
        let mut v = run(e, q);
        v.sort();
        v
    }

    #[test]
    fn finds_what_people_type() {
        let e = engine();
        let (q3, thue, su) =
            (r"X:\Kế toán\2026\Báo cáo quý 3.xlsx", r"X:\Kế toán\2026\bao_cao_thue.pdf", r"X:\Kế toán\Bảo cao su.docx");
        assert_eq!(set(&e, "bao cao"), [thue, q3, su].map(String::from).to_vec().tap_sort());
        // Có dấu: đúng dấu lên đầu, không dấu vẫn có, sai dấu bị loại.
        assert_eq!(run(&e, "báo cáo"), [q3, thue]);
        // Một từ nằm ở thư mục cha.
        assert_eq!(run(&e, "ke toan quy"), [q3]);
        assert_eq!(run(&e, "*.pdf"), [thue]);
        assert_eq!(set(&e, "ext:pdf;docx"), [thue, su].map(String::from).to_vec().tap_sort());
        assert_eq!(run(&e, "size:>1mb"), [q3]);
        assert_eq!(run(&e, "bao cao !thue !su"), [q3]);
        assert_eq!(run(&e, r"X:\Kế toán\2026\Báo"), [q3, thue]);
        assert_eq!(set(&e, r"2026\bao"), [thue, q3].map(String::from).to_vec().tap_sort());
        // Thư mục 2026 và 2 file bên trong.
        assert_eq!(set(&e, "\"kế toán\\2026\\\"").len(), 3);
        assert_eq!(run(&e, r"2026\ thue"), [thue]);
        assert_eq!(run(&e, r"x:\ quy 3"), [q3]);
        assert_eq!(run(&e, "\"cáo quý\""), [q3]);
        assert_eq!(run(&e, "folder: 2026"), [r"X:\Kế toán\2026"]);
        assert_eq!(run(&e, "x: san pham"), [r"X:\ảnh sản phẩm.jpg"]);
        assert!(run(&e, "y: san pham").is_empty());
        // File trong Windows vẫn tìm thấy nhưng nếu khớp trọn tên thì vẫn đứng đầu.
        assert_eq!(run(&e, "report").len(), 2);
        assert!(run(&e, "khong co gi het").is_empty());
    }

    #[test]
    fn sorts_and_filters() {
        let e = engine();
        let get = |f: Filters, s, asc| {
            let mut q = Query::parse("file:");
            q.filters = f;
            let r = search(&e, &q, s, asc, &|| false).unwrap();
            (0..r.hits.len()).map(|i| r.row(i)).collect::<Vec<_>>()
        };
        let files = Filters { files_only: true, ..Default::default() };
        for asc in [true, false] {
            for (s, key) in [
                (Sort::Name, (|r: &Row| fold(&r.name)) as fn(&Row) -> String),
                (Sort::Type, |r| r.name.rsplit('.').next().unwrap().into()),
                (Sort::Size, |r| format!("{:020}", r.size)),
                (Sort::Date, |r| format!("{:020}", r.mtime)),
                (Sort::Created, |r| format!("{:020}", r.ctime)),
            ] {
                let keys: Vec<String> = get(files.clone(), s, asc).iter().map(key).collect();
                assert_eq!(keys.len(), 6);
                assert!(keys.windows(2).all(|w| if asc { w[0] <= w[1] } else { w[0] >= w[1] }), "{s:?} {asc} {keys:?}");
            }
        }
        let count = |f: Filters| get(f, Sort::Name, true).len();
        assert_eq!(count(Filters { exts: vec!["xlsx".into(), "jpg".into()], ..Default::default() }), 4);
        assert_eq!(count(Filters { sizes: vec![(0, 1), (1 << 20, u64::MAX)], ..Default::default() }), 4);
        assert_eq!(count(Filters { folders_only: true, ..Default::default() }), 3);
        assert_eq!(count(Filters { created: Some((5, 5)), ..files.clone() }), 6);
        assert_eq!(count(Filters { modified: Some((2, 9)), ..files.clone() }), 0);

        let mut q = Query::parse("");
        q.filters = files;
        let r = search(&e, &q, Sort::Name, true, &|| false).unwrap();
        let f = r.facets(&[0, 100, 1 << 20], &[1, 5]);
        assert_eq!(f.exts, [("xlsx".into(), 3), ("docx".into(), 1), ("jpg".into(), 1), ("pdf".into(), 1)]);
        assert_eq!((f.sizes, f.modified, f.created), (vec![0, 3, 2, 1], vec![0, 6], vec![0, 0, 6]));
    }

    #[test]
    fn numbers_sort_like_explorer() {
        let mut v = ["anh 10.jpg", "anh 9.jpg", "anh 2.jpg", "anh.jpg", "anh 002b.jpg", "10.2026", "9.2026"];
        v.sort_by_cached_key(|s| {
            let mut k = Vec::new();
            natural_key(s.as_bytes(), &mut k);
            k
        });
        assert_eq!(v, ["9.2026", "10.2026", "anh 2.jpg", "anh 002b.jpg", "anh 9.jpg", "anh 10.jpg", "anh.jpg"]);
    }

    trait TapSort {
        fn tap_sort(self) -> Self;
    }
    impl TapSort for Vec<String> {
        fn tap_sort(mut self) -> Self {
            self.sort();
            self
        }
    }
}
