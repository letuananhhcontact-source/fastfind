//! Danh sách file bên trong ZIP, RAR, 7z...
use crate::lang::tr;
use super::zipx;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: usize = 3000;

/// {items: [[tên, cỡ, là thư mục]], count, size, cut}
pub fn list(path: &str) -> Result<Value, String> {
    let zip = super::head(path, 4).is_some_and(|b| b.starts_with(b"PK"));
    if zip {
        return list_zip(path);
    }
    match super::rar::list(path) {
        Some(r) => r.map(|v| {
            let (count, size) = v.iter().fold((0, 0), |a, i| (a.0 + !i.2 as usize, a.1 + i.1));
            let items: Vec<Value> = v.iter().take(LIMIT).map(|i| json!([i.0.trim_end_matches('/').replace('\\', "/"), i.1, i.2])).collect();
            json!({"items": items, "count": count, "size": size, "cut": v.len() > LIMIT})
        }),
        None => list_tar(path),
    }
}

fn list_zip(path: &str) -> Result<Value, String> {
    let mut z = zipx::open(path)?;
    let (n, mut items, mut total, mut files) = (z.len(), Vec::new(), 0u64, 0);
    for i in 0..n.min(50_000) {
        let Ok(e) = z.by_index_raw(i) else { continue };
        // Tên không đánh dấu UTF-8: thử UTF-8 trước, sau đó bảng mã của máy.
        let raw = e.name_raw();
        let name = std::str::from_utf8(&raw).map_or_else(|_| super::text::decode_ansi(&raw), String::from);
        let dir = name.ends_with('/');
        total += e.size();
        files += !dir as usize;
        if items.len() < LIMIT {
            items.push(json!([name.trim_end_matches('/'), e.size(), dir]));
        }
    }
    Ok(json!({"items": items, "count": files, "size": total, "cut": n > LIMIT}))
}

/// 7z, ISO, TAR: nhờ `tar.exe` có sẵn trong Windows đọc mục lục.
fn list_tar(path: &str) -> Result<Value, String> {
    let sys = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    let mut p = Command::new(format!("{sys}\\System32\\tar.exe"))
        // Đưa file qua luồng vào vì `tar` không mở được đường dẫn có dấu tiếng Việt.
        .args(["-tvf", "-"])
        .stdin(std::fs::File::open(path).map_err(|e| super::io_message(&e))?)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| super::io_message(&e))?;
    let out = p.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).split(b'\n').map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let (start, mut items, mut total, mut files, mut cut) = (Instant::now(), Vec::new(), 0u64, 0, false);
    while let Ok(l) = rx.recv_timeout(Duration::from_secs(8).saturating_sub(start.elapsed())) {
        let l = std::str::from_utf8(&l).map_or_else(|_| super::text::decode_ansi(&l), String::from);
        let Some((name, size, dir)) = line(l.trim_end()) else { continue };
        total += size;
        files += !dir as usize;
        if items.len() >= LIMIT {
            cut = true;
            break;
        }
        items.push(json!([name.trim_end_matches('/'), size, dir]));
    }
    let _ = p.kill();
    let _ = p.wait();
    if items.is_empty() {
        return Err(tr("Không đọc được mục lục (có thể file nén có mật khẩu)", "Could not read the contents (the archive may be password protected)").into());
    }
    Ok(json!({"items": items, "count": files, "size": total, "cut": cut}))
}

/// `-rw-r--r--  0 0 0   1234 Jan 02  2026 thư mục/tên file.txt`
fn line(l: &str) -> Option<(&str, u64, bool)> {
    let mut rest = l;
    let mut f = Vec::new();
    for _ in 0..8 {
        rest = rest.trim_start();
        let i = rest.find(' ')?;
        f.push(&rest[..i]);
        rest = &rest[i..];
    }
    Some((rest.strip_prefix(' ')?, f[4].parse().ok()?, f[0].starts_with('d')))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tar_line() {
        let l = "-rw-rw-r--  0 0      0      150224 Mar 14  2026 Label sản phẩm/Hộp  Mẫu.ai";
        assert_eq!(line(l), Some(("Label sản phẩm/Hộp  Mẫu.ai", 150224, false)));
    }
}
