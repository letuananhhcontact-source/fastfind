//! Định dạng Office đời cũ: .doc (chỉ chữ), .xls/.xlsb/.ods (giá trị ô).
use crate::lang::tr;
use super::xlsx::{Locale, format_value};
use super::xml::esc;
use calamine::{Data, Reader, open_workbook_auto};
use serde_json::{Value, json};
use std::io::Read;

pub fn sheet(path: &str, want: Option<usize>, loc: &Locale) -> Result<Value, String> {
    let mut wb = open_workbook_auto(path).map_err(|_| tr("File có mật khẩu hoặc bị hỏng", "The file is password protected or damaged"))?;
    let names = wb.sheet_names().to_vec();
    let active = want.unwrap_or(0).min(names.len().saturating_sub(1));
    let r = wb.worksheet_range(names.get(active).ok_or(tr("Không thấy trang tính nào", "No sheets found"))?).map_err(|_| tr("Không đọc được trang tính", "Could not read the sheet"))?;
    let (top, left) = r.start().map_or((0, 0), |s| (s.0 as usize, s.1 as usize));
    let cols = r.width().min(80);
    let mut widths = vec![5usize; cols];
    let mut body = String::new();
    for (i, row) in r.rows().take(500).enumerate() {
        body += &format!("<tr><th>{}</th>", top + i + 1);
        for (c, v) in row.iter().take(cols).enumerate() {
            let (t, n) = match v {
                Data::Empty => (String::new(), false),
                Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => (s.to_string(), false),
                Data::Int(i) => (i.to_string(), true),
                Data::Float(f) => (format_value(*f, "General", loc, false), true),
                Data::Bool(b) => (if *b { "TRUE" } else { "FALSE" }.into(), false),
                Data::DateTime(d) => {
                    let code = if d.as_f64().fract() == 0. { loc.date.clone() } else { format!("{} h:mm", loc.date) };
                    (format_value(d.as_f64(), &code, loc, false), true)
                }
                v => (v.to_string(), false),
            };
            widths[c] = widths[c].max(t.chars().count().min(42));
            body += &format!("<td{}>{}</td>", if n { " class=\"n\"" } else { "" }, esc(&t));
        }
        body += "</tr>";
    }
    let px: Vec<usize> = widths.iter().map(|w| w * 7 + 14).collect();
    let mut h = format!("<table class=\"xl grid\" style=\"width:{}px;font-size:10pt\"><colgroup><col style=\"width:40px\">", px.iter().sum::<usize>() + 40);
    for w in &px {
        h += &format!("<col style=\"width:{w}px\">");
    }
    h += "</colgroup><thead><tr><th></th>";
    for c in 0..cols {
        h += &format!("<th>{}</th>", super::xlsx::col_name(left + c));
    }
    h += &format!("</tr></thead><tbody>{body}</tbody></table>");
    Ok(json!({"sheets": names, "active": active, "html": h, "cut": r.height() > 500}))
}

/// Chữ trong file .doc: đọc "bảng mảnh" của Word 97–2003.
pub fn doc(path: &str) -> Result<Value, String> {
    let text = doc_text(path).ok_or(tr("Không đọc được file Word đời cũ này", "Could not read this old Word file"))?;
    let pages: Vec<String> = text
        .split('\u{c}')
        .map(|p| {
            p.split('\r')
                .map(|l| if l.trim().is_empty() { "<p><br></p>".into() } else { format!("<p>{}</p>", esc(l).replace('\u{b}', "<br>")) })
                .collect()
        })
        .collect();
    Ok(json!({"pages": pages, "width": 794, "height": 1123, "padding": "76px 76px 76px 76px", "plain": true, "cut": false}))
}

fn doc_text(path: &str) -> Option<String> {
    let mut c = cfb::open(path).ok()?;
    let mut stream = |n: &str| -> Option<Vec<u8>> {
        let mut v = Vec::new();
        c.open_stream(n).ok()?.take(200 << 20).read_to_end(&mut v).ok()?;
        Some(v)
    };
    let w = stream("/WordDocument")?;
    let u32_at = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let flags = u16::from_le_bytes([*w.get(10)?, *w.get(11)?]);
    if flags & 0x100 != 0 {
        return None; // có mật khẩu
    }
    let t = stream(if flags & 0x200 != 0 { "/1Table" } else { "/0Table" })?;
    let (mut p, main) = (u32_at(&w, 0x1a2)? as usize, u32_at(&w, 0x4c)?);
    while *t.get(p)? == 1 {
        p += 3 + u16::from_le_bytes([*t.get(p + 1)?, *t.get(p + 2)?]) as usize;
    }
    let n = (u32_at(&t, p + 1)? as usize - 4) / 12;
    let p = p + 5;
    let mut raw = String::new();
    for i in 0..n {
        let (a, b) = (u32_at(&t, p + i * 4)?, u32_at(&t, p + i * 4 + 4)?.min(main));
        if a >= b {
            break;
        }
        let fc = u32_at(&t, p + (n + 1) * 4 + i * 8 + 2)?;
        let len = (b - a) as usize;
        if fc & 0x4000_0000 != 0 {
            let at = (fc & 0x3fff_ffff) as usize / 2;
            raw += &super::text::decode_ansi(w.get(at..at + len)?);
        } else {
            let at = fc as usize;
            let u: Vec<u16> = w.get(at..at + len * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            raw += &String::from_utf16_lossy(&u);
        }
    }
    // Mã trường (liên kết, số trang): bỏ phần lệnh, giữ phần kết quả.
    let (mut out, mut depth) = (String::new(), 0u32);
    for c in raw.chars() {
        match c {
            '\u{13}' => depth += 1,
            '\u{14}' | '\u{15}' => depth = depth.saturating_sub((c == '\u{14}' || depth > 0) as u32),
            _ if depth > 0 => {}
            '\u{7}' => out.push('\t'),
            c if (c as u32) < 32 && !matches!(c, '\r' | '\t' | '\u{b}' | '\u{c}') => {}
            c => out.push(c),
        }
    }
    Some(out)
}
