//! Bản dòng lệnh để kiểm thử và đo tốc độ: tim <gốc;gốc|*> <chỉ mục|-> <câu tìm>...
use std::sync::RwLock;
use std::time::Instant;
use fastfind::engine::{Engine, drives, load_index};
use fastfind::search::{Query, Sort, search};
use fastfind::volume::{Progress, Volume, scan_into};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [roots, index, queries @ ..] = &a[..] else {
        eprintln!("tim <gốc;gốc|*|cache> <file chỉ mục|-> <câu tìm>...");
        return;
    };
    let e = Engine::empty((index != "-").then(|| index.into()));
    if roots == "cache" {
        let t = Instant::now();
        for v in load_index(index.as_ref()).expect("đọc chỉ mục") {
            println!("nạp {}: {} mục", v.root, v.alive);
            e.open_static(v);
        }
        println!("nạp chỉ mục: {:.2}s", t.elapsed().as_secs_f32());
    } else {
        let roots = if roots == "*" { drives() } else { roots.split(';').map(String::from).collect() };
        std::thread::scope(|s| {
            for r in &roots {
                let e = &e;
                s.spawn(move || {
                    let (t, p) = (Instant::now(), Progress::default());
                    let v = RwLock::new(Volume::new(r));
                    let res = scan_into(&v, 0, 8, &p);
                    let v = v.into_inner().unwrap();
                    println!(
                        "quét {}: {} mục, {:.2}s, {} thư mục không đọc được, {} MB RAM, {res:?}",
                        v.root,
                        v.alive,
                        t.elapsed().as_secs_f32(),
                        p.denied.into_inner(),
                        (v.entries.len() * 48 + v.names.len()) >> 20
                    );
                    e.open_static(v);
                });
            }
        });
        println!("lưu: {:?}", e.save_now());
    }
    for q in queries {
        let mut ms: Vec<f64> = Vec::new();
        let mut last = None;
        for _ in 0..7 {
            let r = search(&e, &Query::parse(q), Sort::Relevance, true, &|| false).unwrap();
            ms.push(r.millis);
            last = Some(r);
        }
        ms.sort_by(f64::total_cmp);
        let r = last.unwrap();
        println!("\n[{q}] {} kết quả, trung vị {:.1} ms (chậm nhất {:.1})", r.hits.len(), ms[3], ms[6]);
        for i in 0..r.hits.len().min(5) {
            println!("  {:>5}  {}", r.hits[i].score, r.row(i).path);
        }
    }
}
