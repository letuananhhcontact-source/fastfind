//! Kiểm thử bộ xem trước: xem <thư mục ra|-> <file danh sách đường dẫn>
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use fastfind::preview::{self as p, xlsx::Locale};

/// Chạy cả nghìn file, mỗi file một ảnh nhỏ: xem --loat <thư mục ra> <file danh sách> <số luồng> <số giây tối đa>
fn batch(a: &[String]) {
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let paths: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (next, t0, max) = (AtomicUsize::new(0), Instant::now(), a[3].parse::<u64>().unwrap());
    std::thread::scope(|s| {
        for _ in 0..a[2].parse::<usize>().unwrap() {
            s.spawn(|| {
                p::win::init(false);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(i).filter(|_| t0.elapsed().as_secs() < max) else { break };
                    let t = Instant::now();
                    let px = match p::kind(path, false) {
                        "pdf" => p::win::pdf_page(path, 0, 260, None).map_err(|e| e.to_string()),
                        "eps" => p::gs::to_pdf(path, |_| {}).and_then(|f| p::win::pdf_page(&f, 0, 260, None).map_err(|e| e.to_string())),
                        _ => p::render(path, 260).map(|b| b.1),
                    };
                    let r = px.and_then(|b| p::win::image_bytes(&b, 260).map_err(|e| e.to_string()));
                    let ms = t.elapsed().as_millis();
                    match r {
                        Ok(v) => {
                            // Đặt lên nền caro nhạt để phân biệt trong suốt với trắng.
                            let img = image::RgbImage::from_fn(v.w, v.h, |x, y| {
                                let (o, k) = (((y * v.w + x) * 4) as usize, if (x / 8 + y / 8) % 2 == 0 { 225 } else { 190 });
                                let al = v.bgra[o + 3] as u32;
                                image::Rgb([2, 1, 0].map(|c| ((v.bgra[o + c] as u32 * al + k * (255 - al)) / 255) as u8))
                            });
                            img.save(format!("{}/{i:04}.jpg", a[0])).unwrap();
                            println!("{i:04} {ms:>6} ms {}x{}  {path}", v.w, v.h);
                        }
                        Err(e) => println!("{i:04} {ms:>6} ms HỎNG {e}  {path}"),
                    }
                }
            });
        }
    });
}

/// So ảnh tự ghép từ layer với ảnh gộp Photoshop lưu sẵn: xem --lop <thư mục ra> <danh sách> <số luồng> <số giây tối đa>
fn compare(a: &[String]) {
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let paths: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (next, t0, max) = (AtomicUsize::new(0), Instant::now(), a[3].parse::<u64>().unwrap());
    std::thread::scope(|s| {
        for _ in 0..a[2].parse::<usize>().unwrap() {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(i).filter(|_| t0.elapsed().as_secs() < max) else { break };
                let t = Instant::now();
                let (Ok(m), Ok(c)) = (p::psd::merged(path, 300, None), p::layers::compose(path, 300)) else {
                    println!("{i:04} HỎNG {path}");
                    continue;
                };
                let ms = t.elapsed().as_millis();
                let c = p::psd::shrink(c, 300);
                let on = |v: &p::Pixels, x: u32, y: u32| {
                    let o = ((y.min(v.h - 1) * v.w + x.min(v.w - 1)) * 4) as usize;
                    let al = v.bgra[o + 3] as u32;
                    [2, 1, 0].map(|c| (v.bgra[o + c] as u32 * al + 200 * (255 - al)) / 255)
                };
                let (w, h) = (m.w, m.h);
                let mut sum = 0u64;
                let img = image::RgbImage::from_fn(w * 2 + 4, h, |x, y| {
                    if x < w {
                        let (a, b) = (on(&m, x, y), on(&c, x * c.w / w, y * c.h / h));
                        sum += (0..3).map(|k| a[k].abs_diff(b[k]) as u64).sum::<u64>();
                        image::Rgb(a.map(|v| v as u8))
                    } else if x < w + 4 {
                        image::Rgb([255, 0, 200])
                    } else {
                        image::Rgb(on(&c, (x - w - 4) * c.w / w, y * c.h / h).map(|v| v as u8))
                    }
                });
                img.save(format!("{}/{i:04}.jpg", a[0])).unwrap();
                println!("{i:04} lệch {:>5.1} {ms:>6} ms  {path}", sum as f64 / (w * h * 3) as f64);
            });
        }
    });
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "--lop" {
        return compare(&a[1..]);
    }
    if a[0] == "--loat" {
        return batch(&a[1..]);
    }
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let paths: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let loc = Locale { dec: ".".into(), tho: ",".into(), date: "dd/MM/yyyy".into() };
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                p::win::init(false);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(i) else { break };
                    let t = Instant::now();
                    let info = p::info(path);
                    let kind = info.as_ref().map_or("?".into(), |v| v["kind"].as_str().unwrap().to_string());
                    let t0 = t.elapsed().as_millis();
                    let t = Instant::now();
                    let save = |ext: &str, b: &[u8]| {
                        if a[0] != "-" {
                            std::fs::write(format!("{}/{i:03}.{ext}", a[0]), b).unwrap();
                        }
                        b.len()
                    };
                    let json = |v: serde_json::Value| save("json", v.to_string().as_bytes());
                    let r: Result<usize, String> = match (kind.as_str(), info) {
                        (_, Err(e)) => Err(e),
                        ("render", _) => p::render(path, 1600).map(|b| save(&b.0[6..], &b.1)),
                        ("image", _) => p::win::image(path, 1600).map(|b| b.bgra.len()).map_err(|e| e.to_string()),
                        ("pdf", _) => p::win::pdf_pages(path, 50).and_then(|_| {
                            p::win::pdf_page(path, 0, 1400, None).map(|b| save("bmp", &b)).map_err(|e| e.to_string())
                        }),
                        ("sheet", _) => p::sheet(path, None, &loc).map(json),
                        ("doc", _) => p::doc(path).map(json),
                        ("slides", _) => p::pptx::info(path).and_then(|v| {
                            let n = v["count"].as_u64().unwrap() as usize;
                            (0..n).try_fold(0, |s, k| {
                                let v = p::pptx::slide(path, k)?;
                                if a[0] != "-" {
                                    std::fs::write(format!("{}/{i:03}-{k:02}.html", a[0]), v["html"].as_str().unwrap()).unwrap();
                                }
                                Ok(s + v.to_string().len())
                            })
                        }),
                        ("text" | "md", _) => p::plain(path).map(json),
                        ("csv", _) => p::table(path).map(json),
                        ("archive", _) => p::archive::list(path).map(json),
                        _ => Ok(0),
                    };
                    let ms = t.elapsed().as_millis();
                    let t = Instant::now();
                    let th = p::thumb(path, 256).map_or(0, |b| b.1.len());
                    let tm = t.elapsed().as_millis();
                    out.lock().unwrap().push((i, kind, t0, ms, r, tm, th, path.to_string()));
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|o| o.0);
    for (i, kind, t0, ms, r, tm, th, path) in out {
        println!("{i:03} {kind:8} info {t0:>4}ms  xem {ms:>5}ms  nhỏ {tm:>4}ms{}  {r:?}  {path}", if th == 0 { " (không)" } else { "" });
    }
}
