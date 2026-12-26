//! Vẽ PDF (và EPS, sau khi Ghostscript đổi sang PDF) ở tiến trình phụ. File nặng có thể mất chục giây và Windows không cho
//! dừng giữa chừng; ở tiến trình riêng thì chỉ cần tắt nó khi người dùng xem file khác.
use crate::lang::{self, tr};
use super::{gs, win};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Vòng lặp của tiến trình phụ: mỗi dòng JSON một yêu cầu.
pub fn serve() {
    win::init(false);
    let (inp, mut out) = (std::io::stdin().lock(), std::io::stdout().lock());
    for l in inp.lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        let p = v["p"].as_str().unwrap_or("");
        let r = match v["i"].as_u64() {
            _ if p.is_empty() => {
                win::pdf_release(Duration::ZERO);
                Ok(Vec::new())
            }
            Some(i) => win::pdf_page(p, i as u32, v["w"].as_u64().unwrap_or(800) as u32, serde_json::from_value(v["r"].clone()).ok())
                .map_err(|_| tr("Không vẽ được trang này", "Could not render this page").to_string()),
            None => win::pdf_pages(p, 400).map(|(n, s)| json!({"count": n, "pages": s}).to_string().into_bytes()),
        };
        let (ok, b) = match r {
            Ok(b) => (0u8, b),
            Err(e) => (1, e.into_bytes()),
        };
        let mut head = vec![ok];
        head.extend((b.len() as u32).to_le_bytes());
        if out.write_all(&head).and_then(|_| out.write_all(&b)).and_then(|_| out.flush()).is_err() {
            return;
        }
    }
}

struct Pipe {
    child: Arc<Mutex<Child>>,
    inp: ChildStdin,
    out: BufReader<ChildStdout>,
}

#[derive(Default)]
pub struct Pdf {
    pipe: Mutex<Option<Pipe>>,
    /// Việc đang chạy: (đường dẫn, bắt đầu lúc nào, tiến trình đang làm)
    busy: Mutex<Option<(String, Instant, Arc<Mutex<Child>>)>>,
}

impl Pdf {
    /// Người dùng đã chuyển sang xem `path`: bỏ việc nặng của file khác.
    pub fn focus(&self, path: &str) {
        if let Some((p, since, child)) = &*self.busy.lock().unwrap() {
            if p != path && since.elapsed() > Duration::from_millis(120) {
                let _ = child.lock().unwrap().kill();
            }
        }
    }

    fn call(&self, path: &str, mut req: Value) -> Result<Vec<u8>, String> {
        if gs::is_postscript(path) {
            let r = gs::to_pdf(path, |c| *self.busy.lock().unwrap() = Some((path.to_string(), Instant::now(), c)));
            *self.busy.lock().unwrap() = None;
            req["p"] = r?.into();
        }
        let mut slot = self.pipe.lock().unwrap();
        if slot.is_none() {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let mut c = Command::new(exe)
                .args(["--pdf-worker", if lang::en() { "--lang=en" } else { "--lang=vi" }])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000)
                .spawn()
                .map_err(|e| e.to_string())?;
            let (inp, out) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
            *slot = Some(Pipe { child: Arc::new(Mutex::new(c)), inp, out });
        }
        let p = slot.as_mut().unwrap();
        *self.busy.lock().unwrap() = Some((path.to_string(), Instant::now(), p.child.clone()));
        let mut go = || -> std::io::Result<(u8, Vec<u8>)> {
            p.inp.write_all(format!("{req}\n").as_bytes())?;
            let mut h = [0u8; 5];
            p.out.read_exact(&mut h)?;
            let mut b = vec![0; u32::from_le_bytes([h[1], h[2], h[3], h[4]]) as usize];
            p.out.read_exact(&mut b)?;
            Ok((h[0], b))
        };
        let r = go();
        *self.busy.lock().unwrap() = None;
        match r {
            Ok((0, b)) => Ok(b),
            Ok((_, e)) => Err(String::from_utf8_lossy(&e).into_owned()),
            Err(_) => {
                // Đã bị bỏ giữa chừng, hoặc file làm hỏng bộ vẽ: lần sau mở tiến trình mới.
                *slot = None;
                Err(tr("Không vẽ được file này", "Could not render this file").into())
            }
        }
    }

    pub fn pages(&self, path: &str) -> Result<Vec<u8>, String> {
        self.call(path, json!({"p": path}))
    }
    pub fn page(&self, path: &str, i: u64, w: u64, area: Option<[f64; 4]>) -> Result<Vec<u8>, String> {
        self.call(path, json!({"p": path, "i": i, "w": w, "r": area}))
    }
    /// Đóng file đang mở để người dùng có thể sửa/xoá nó.
    pub fn release(&self) {
        if let Ok(mut s) = self.pipe.try_lock() {
            *s = None;
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}
