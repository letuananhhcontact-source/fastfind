//! Mở file Office/ZIP và lấy từng phần bên trong.
use crate::lang::tr;
use std::fs::File;
use std::io::{BufReader, Read};
use zip::ZipArchive;

pub type Zip = ZipArchive<BufReader<File>>;

pub fn open(path: &str) -> Result<Zip, String> {
    let f = File::open(path).map_err(|e| super::io_message(&e))?;
    ZipArchive::new(BufReader::with_capacity(1 << 16, f)).map_err(|_| tr("File bị hỏng, chưa tải xong, hoặc không đúng loại như phần đuôi ghi.", "The file is damaged, not fully downloaded, or not the type its extension says.").to_string())
}

/// Đọc trọn một phần, từ chối phần lớn bất thường (chống "bom nén").
pub fn bytes(z: &mut Zip, name: &str, limit: u64) -> Option<Vec<u8>> {
    let e = z.by_name(name).ok()?;
    let mut v = Vec::with_capacity(e.size().min(limit) as usize);
    let n = e.take(limit + 1).read_to_end(&mut v).ok()? as u64;
    (n <= limit).then_some(v)
}

pub fn text(z: &mut Zip, name: &str) -> Option<String> {
    let b = bytes(z, name, 120 << 20)?;
    Some(match b {
        _ if b.starts_with(&[0xff, 0xfe]) || b.starts_with(&[0xfe, 0xff]) => super::text::decode(&b).0,
        _ => String::from_utf8_lossy(&b).into_owned(),
    })
}

/// Bảng liên kết của một phần: rId -> đường dẫn tuyệt đối trong ZIP.
pub fn rels(z: &mut Zip, part: &str) -> std::collections::HashMap<String, String> {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    let Some(t) = text(z, &format!("{dir}/_rels/{file}.rels").trim_start_matches('/').to_string()) else {
        return Default::default();
    };
    super::xml::parse(&t)
        .kids
        .iter()
        .filter(|r| r.attr("TargetMode") != Some("External"))
        .filter_map(|r| Some((r.attr("Id")?.to_string(), join(dir, r.attr("Target")?))))
        .collect()
}

fn join(dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_string();
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for p in target.split('/') {
        match p {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}
