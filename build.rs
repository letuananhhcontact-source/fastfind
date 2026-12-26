//! Nhúng biểu tượng và manifest bằng rc.exe của Windows SDK.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let rc = std::fs::read_dir(&kits)
        .expect("cần Windows SDK")
        .flatten()
        .map(|d| d.path().join(r"x64\rc.exe"))
        .filter(|p| p.exists())
        .max()
        .expect("không thấy rc.exe trong Windows SDK");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.res");
    let ok = std::process::Command::new(rc).args(["/nologo", "/fo"]).arg(&out).arg("app.rc").current_dir("assets").status();
    assert!(ok.expect("chạy rc.exe").success());
    println!("cargo:rustc-link-arg-bin=FastFind={}", out.display());
    println!("cargo:rustc-link-arg-bin=FastFind=/MANIFEST:NO");
}
