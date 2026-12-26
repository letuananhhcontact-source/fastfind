//! Ngôn ngữ của các câu do phần Rust viết ra. Phần giao diện có bản tương tự ở ui/lang.js.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static EN: AtomicBool = AtomicBool::new(false);

pub fn set(en: bool) {
    EN.store(en, Relaxed);
}
pub fn en() -> bool {
    EN.load(Relaxed)
}
/// Chọn câu theo ngôn ngữ đang dùng.
pub fn tr<'a>(vi: &'a str, other: &'a str) -> &'a str {
    if en() { other } else { vi }
}
