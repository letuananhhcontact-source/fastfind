//! Chuẩn hoá chữ để tìm: chữ thường, bỏ dấu tiếng Việt, và so khớp có dấu.
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

fn fold_char(c: char, out: &mut String) {
    if c.is_ascii() {
        out.push(c.to_ascii_lowercase());
        return;
    }
    for d in std::iter::once(c).nfd() {
        for l in d.to_lowercase() {
            match l {
                'đ' => out.push('d'),
                _ if is_combining_mark(l) => {}
                _ => out.push(l),
            }
        }
    }
}

/// Chữ thường, không dấu: "Báo Cáo Đợt 1" -> "bao cao dot 1".
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        fold_char(c, &mut out);
    }
    out
}

/// Chữ thường, giữ dấu, dạng dựng sẵn (NFC).
pub fn lower_nfc(s: &str) -> Vec<char> {
    s.nfc().flat_map(char::to_lowercase).collect()
}

/// So tên file không phân biệt hoa thường (giống Windows).
pub fn same_name(a: &str, b: &str) -> bool {
    a == b || a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// Đưa kiểu đặt dấu mới (hoà, thuỷ, khoẻ) về kiểu cũ (hòa, thủy, khỏe) ở cuối từ.
fn old_tone_style(s: &[char]) -> Vec<char> {
    const TONED: [(&str, char); 3] = [("àáảãạ", 'a'), ("èéẻẽẹ", 'e'), ("ỳýỷỹỵ", 'y')];
    let o: Vec<char> = "òóỏõọ".chars().collect();
    let u: Vec<char> = "ùúủũụ".chars().collect();
    let mut v = s.to_vec();
    for i in 1..v.len() {
        if v.get(i + 1).is_some_and(|c| c.is_alphabetic()) {
            continue;
        }
        for (set, base) in TONED {
            let Some(t) = set.chars().position(|c| c == v[i]) else { continue };
            let head = match (v[i - 1], base) {
                ('o', 'a' | 'e') => o[t],
                // "quý" không đổi: u thuộc phụ âm đầu "qu".
                ('u', 'y') if i < 2 || v[i - 2] != 'q' => u[t],
                _ => continue,
            };
            v[i - 1] = head;
            v[i] = base;
        }
    }
    v
}

/// Kết quả so dấu của một từ khoá với một tên file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Accent {
    /// Tên file có dấu khác hẳn (gõ "bảo", file là "báo").
    Conflict,
    /// Tên file không dấu ở chỗ từ khoá có dấu (gõ "báo", file là "bao").
    Plain,
    Exact,
}

/// Từ khoá có dấu, chuẩn bị sẵn để so nhiều lần.
pub struct Accented {
    variants: Vec<Vec<char>>,
    /// Dạng bỏ dấu.
    plain: String,
}

impl Accented {
    /// None nếu từ khoá không có dấu.
    pub fn new(term: &str) -> Option<Self> {
        let raw = lower_nfc(term);
        let plain: Vec<char> = fold(term).chars().collect();
        if raw == plain {
            return None;
        }
        let old = old_tone_style(&raw);
        let variants = if old == raw { vec![raw] } else { vec![raw, old] };
        Some(Self { variants, plain: plain.into_iter().collect() })
    }

    pub fn check(&self, name: &str) -> Accent {
        if name.is_ascii() {
            // Tên không có chữ nào mang dấu (đại đa số): chỉ có thể là "không dấu" hoặc không khớp.
            let (n, t) = (name.as_bytes(), self.plain.as_bytes());
            let hit = !t.is_empty() && n.windows(t.len()).any(|w| w.eq_ignore_ascii_case(t));
            return if hit { Accent::Plain } else { Accent::Conflict };
        }
        self.compare(name)
    }

    fn compare(&self, name: &str) -> Accent {
        let raw = lower_nfc(name);
        let best = self.check_chars(&raw);
        if best == Accent::Exact {
            return best;
        }
        let old = old_tone_style(&raw);
        if old == raw { best } else { best.max(self.check_chars(&old)) }
    }

    fn check_chars(&self, name: &[char]) -> Accent {
        let mut best = Accent::Conflict;
        for q in &self.variants {
            for w in name.windows(q.len()) {
                let mut r = Accent::Exact;
                for (&n, &c) in w.iter().zip(q) {
                    if n == c {
                        continue;
                    }
                    let mut f = String::new();
                    fold_char(c, &mut f);
                    if f.chars().eq(std::iter::once(n)) {
                        r = Accent::Plain;
                    } else {
                        r = Accent::Conflict;
                        break;
                    }
                }
                best = best.max(r);
                if best == Accent::Exact {
                    return best;
                }
            }
        }
        best
    }
}

/// So khớp ký tự đại diện: `*` là chuỗi bất kỳ, `?` là một ký tự.
pub fn glob(pat: &str, text: &str) -> bool {
    let (p, t) = (pat.as_bytes(), text.as_bytes());
    // Độ dài ký tự UTF-8 bắt đầu tại i, để `?` luôn nuốt trọn một ký tự.
    let width = |i: usize| 1 + t[i + 1..].iter().take_while(|&&b| b & 0xC0 == 0x80).count();
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < t.len() {
        if i < p.len() && p[i] == b'*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == b'?' {
            i += 1;
            j += width(j);
        } else if i < p.len() && p[i] == t[j] {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + width(sj);
            star = Some((si, j));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese() {
        assert_eq!(fold("Báo Cáo ĐỢT 1.XLSX"), "bao cao dot 1.xlsx");
        // Dạng tổ hợp (NFD), hay gặp ở file chép từ máy Mac.
        assert_eq!(fold("Ba\u{301}o ca\u{301}o"), "bao cao");
        assert_eq!(fold("Ổ Share_Hồng Vân"), "o share_hong van");
    }

    #[test]
    fn accents() {
        assert!(Accented::new("bao cao").is_none());
        let q = Accented::new("báo").unwrap();
        assert_eq!(q.check("Báo cáo.docx"), Accent::Exact);
        assert_eq!(q.check("Ba\u{301}o cao.docx"), Accent::Exact);
        assert_eq!(q.check("BAO CAO.docx"), Accent::Plain);
        assert_eq!(q.check("Bảo hành.docx"), Accent::Conflict);
        assert_eq!(q.check("Bảo hành và báo giá"), Accent::Exact);
    }

    /// Đường tắt cho tên không dấu phải cho đúng kết quả của cách so đầy đủ.
    #[test]
    fn plain_names_shortcut() {
        for t in ["án", "Phương", "quầy", "bà", "đợt", "hoà", "ĐỘI"] {
            let a = Accented::new(t).unwrap();
            for n in ["Phuong an quay Ba Na.psd", "PLAN.exe", "quay", "BaNaNa", "hoa", "dot-1", "DOI", "", "a", "x_an_y"] {
                assert_eq!(a.check(n), a.compare(n), "{t} / {n}");
            }
        }
    }

    #[test]
    fn tone_placement() {
        for (q, n) in [("hoà", "Hòa Bình"), ("hòa", "Hoà Bình"), ("thuỷ", "Lệ Thủy"), ("hoà", "Hoàn tất")] {
            assert_eq!(Accented::new(q).unwrap().check(n), Accent::Exact, "{q} / {n}");
        }
        assert_eq!(Accented::new("quý").unwrap().check("Báo cáo quý 3"), Accent::Exact);
    }

    #[test]
    fn globs() {
        assert!(glob("*.pdf", "hoa don.pdf"));
        assert!(!glob("*.pdf", "hoa don.pdf.exe"));
        assert!(glob("img_????.jpg", "img_0123.jpg"));
        assert!(glob("bao*cao*", "bao gia cao cap.txt"));
        assert!(!glob("a?c", "ac"));
        assert!(glob("?x", "Ωx") && !glob("??x", "Ωx") && glob("*Ω?", "aΩΩb"));
    }
}
