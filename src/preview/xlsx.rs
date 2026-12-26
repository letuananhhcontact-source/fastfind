//! Excel: đọc tuần tự và dừng sớm, nên bảng tính vài chục MB vẫn hiện ngay.
use crate::lang::{en, tr};
use super::color::{Rgba, Theme};
use super::xml::{self, EMPTY, Node, css_font, esc};
use super::zipx::{self, Zip};
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read};

const ROWS: usize = 500;
const COLS: usize = 80;

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Cách viết số/ngày theo cài đặt vùng của Windows.
pub struct Locale {
    pub dec: String,
    pub tho: String,
    pub date: String,
}

struct Style {
    fmt: String,
    css: String,
    /// Ô có nền hoặc viền riêng thì không cho chữ bên cạnh tràn qua.
    plain: bool,
}

#[derive(Default, Clone)]
struct Cell {
    text: String,
    style: usize,
    numeric: bool,
    span: (usize, usize),
    covered: bool,
}

fn col_index(r: &str) -> usize {
    r.bytes().take_while(u8::is_ascii_uppercase).fold(0, |n, b| n * 26 + (b - b'A') as usize + 1).wrapping_sub(1)
}
pub fn col_name(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return s;
        }
        i = i / 26 - 1;
    }
}
fn cell_ref(r: &str) -> Option<(usize, usize)> {
    let row: usize = r.trim_start_matches(|c: char| c.is_ascii_uppercase()).parse().ok()?;
    Some((row.checked_sub(1)?, col_index(r)))
}

fn builtin(id: u32, loc: &Locale) -> String {
    match id {
        1 => "0",
        2 => "0.00",
        3 | 37 | 38 | 41 | 42 => "#,##0",
        4 | 39 | 40 | 43 | 44 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        14 => return loc.date.clone(),
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => return format!("{} h:mm", loc.date),
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        49 => "@",
        _ => "General",
    }
    .to_string()
}

fn group(int: &str, sep: &str) -> String {
    let mut o = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            o.push_str(sep);
        }
        o.push(c);
    }
    o
}

fn general(v: f64, loc: &Locale) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{v:.0}");
    }
    let digits = (10 - (v.abs().max(1.).log10().floor() as i32 + 1)).clamp(0, 10) as usize;
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    s.replace('.', &loc.dec)
}

fn civil(days: i64) -> (i64, u32, u32) {
    // Số ngày kể từ 1970-01-01 -> năm, tháng, ngày.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

fn date(v: f64, code: &str, d1904: bool) -> String {
    let v = v + if d1904 { 1462. } else { 0. };
    let secs = (v * 86400.).round() as i64;
    // Excel tính nhầm năm 1900 là năm nhuận nên trước 1/3/1900 lệch một ngày.
    let days = secs.div_euclid(86400) - if v < 60. { 25568 } else { 25569 };
    let (y, mo, d) = civil(days);
    let s = secs.rem_euclid(86400);
    let (h, mi, se) = (s / 3600, s / 60 % 60, s % 60);
    let wd = (days + 4).rem_euclid(7);
    let low = code.to_lowercase();
    let pm = low.contains("am/pm") || low.contains("a/p");
    let c: Vec<char> = code.chars().collect();
    let (mut o, mut i, mut after_hour) = (String::new(), 0, false);
    while i < c.len() {
        let k = c[i].to_ascii_lowercase();
        let n = c[i..].iter().take_while(|x| x.to_ascii_lowercase() == k).count();
        match k {
            'y' => o += &if n > 2 { format!("{y:04}") } else { format!("{:02}", y % 100) },
            'd' => {
                o += &match n {
                    1 => d.to_string(),
                    2 => format!("{d:02}"),
                    3 if en() => DAYS[wd as usize][..3].into(),
                    3 => ["CN", "T2", "T3", "T4", "T5", "T6", "T7"][wd as usize].into(),
                    _ if en() => DAYS[wd as usize].into(),
                    _ => ["Chủ nhật", "Thứ hai", "Thứ ba", "Thứ tư", "Thứ năm", "Thứ sáu", "Thứ bảy"][wd as usize].into(),
                }
            }
            'm' => {
                let next = c[i + n..].iter().find(|x| x.is_ascii_alphabetic()).map(|x| x.to_ascii_lowercase());
                o += &if after_hour || next == Some('s') {
                    format!("{mi:0w$}", w = n.min(2))
                } else if n >= 3 && en() {
                    let m = MONTHS[mo as usize - 1];
                    if n == 3 { m[..3].into() } else { m.into() }
                } else if n >= 3 {
                    format!("Thg {mo}")
                } else {
                    format!("{mo:0n$}")
                };
            }
            'h' => {
                let hh = if pm { (h + 11) % 12 + 1 } else { h };
                o += &format!("{hh:0w$}", w = n.min(2));
            }
            's' => o += &format!("{se:0w$}", w = n.min(2)),
            'a' if low[c[..i].iter().collect::<String>().to_lowercase().len()..].starts_with("am/pm") => {
                o += if h < 12 { tr("SA", "AM") } else { tr("CH", "PM") };
                i += 5;
                continue;
            }
            '[' => {
                // [h] đếm tổng số giờ; [$-409] là mã ngôn ngữ.
                let end = c[i..].iter().position(|&x| x == ']').map_or(c.len(), |p| i + p);
                if c.get(i + 1).is_some_and(|x| x.eq_ignore_ascii_case(&'h')) {
                    o += &(secs / 3600).to_string();
                    after_hour = true;
                }
                i = end + 1;
                continue;
            }
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    o.push(c[i]);
                    i += 1;
                }
                i += 1;
                continue;
            }
            '\\' => {
                o.extend(c.get(i + 1));
                i += 2;
                continue;
            }
            '_' | '*' => {
                i += 2;
                continue;
            }
            '@' | ';' => break,
            _ => o.extend(&c[i..i + n]),
        }
        if k.is_ascii_alphabetic() {
            after_hour = k == 'h';
        }
        i += n;
    }
    o.trim().to_string()
}

fn is_date(code: &str) -> bool {
    let (mut quoted, mut bracket, mut skip) = (false, false, false);
    for c in code.chars() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match c {
            '"' => quoted = !quoted,
            '\\' | '_' | '*' if !quoted => skip = true,
            '[' if !quoted => bracket = true,
            ']' if !quoted => bracket = false,
            'h' | 'H' if bracket => return true,
            'y' | 'Y' | 'd' | 'D' | 'm' | 'M' | 'h' | 'H' | 's' | 'S' if !quoted && !bracket => return true,
            _ => {}
        }
    }
    false
}

pub fn format_value(v: f64, code: &str, loc: &Locale, d1904: bool) -> String {
    let parts: Vec<&str> = code.split(';').collect();
    let (code, v) = match parts.len() {
        0 | 1 => (code, v),
        _ if v < 0. => (parts[1], -v),
        n if v == 0. && n > 2 => (parts[2], v),
        _ => (parts[0], v),
    };
    if code.eq_ignore_ascii_case("general") || code == "@" || code.is_empty() {
        return if parts.len() > 1 && code.is_empty() { String::new() } else { general(v, loc) };
    }
    if is_date(code) {
        return date(v, code, d1904);
    }
    // Tách phần chữ cố định trước/sau khỏi khuôn số.
    let (mut pre, mut post, mut pat) = (String::new(), String::new(), String::new());
    let mut it = code.chars().peekable();
    while let Some(c) = it.next() {
        let lit = |s: &str, pre: &mut String, post: &mut String, pat: &str| {
            if pat.is_empty() { pre.push_str(s) } else { post.push_str(s) }
        };
        match c {
            '"' => {
                let s: String = it.by_ref().take_while(|&x| x != '"').collect();
                lit(&s, &mut pre, &mut post, &pat);
            }
            '\\' => {
                let s: String = it.next().into_iter().collect();
                lit(&s, &mut pre, &mut post, &pat);
            }
            '_' => {
                it.next();
                lit(" ", &mut pre, &mut post, &pat);
            }
            '*' => {
                it.next();
            }
            '[' => {
                let s: String = it.by_ref().take_while(|&x| x != ']').collect();
                if let Some(cur) = s.strip_prefix('$') {
                    lit(cur.split('-').next().unwrap_or(""), &mut pre, &mut post, &pat);
                }
            }
            '0' | '#' | '?' | '.' | ',' => pat.push(c),
            '%' => {
                pat.push('%');
                post.push('%');
            }
            'E' | 'e' if matches!(it.peek(), Some('+' | '-')) => return format!("{v:.2E}"),
            '@' => {}
            c => lit(&c.to_string(), &mut pre, &mut post, &pat),
        }
    }
    if pat.is_empty() {
        return format!("{pre}{post}").trim().to_string();
    }
    let mut v = v * 100f64.powi(pat.matches('%').count() as i32);
    let digits = pat.replace('%', "");
    // Dấu phẩy ở cuối khuôn nghĩa là chia cho 1000.
    let core = digits.trim_end_matches(',');
    v /= 1000f64.powi((digits.len() - core.len()) as i32);
    let (int, frac) = core.split_once('.').unwrap_or((core, ""));
    let (max, min) = (frac.len(), frac.matches('0').count());
    let s = format!("{:.max$}", v.abs());
    let (a, b) = s.split_once('.').unwrap_or((&s, ""));
    let mut b = b.to_string();
    while b.len() > min && b.ends_with('0') {
        b.pop();
    }
    let zeros = int.matches('0').count();
    let a = if zeros == 0 && a == "0" && !b.is_empty() { String::new() } else { format!("{a:0>zeros$}") };
    let a = if int.contains(',') { group(&a, &loc.tho) } else { a };
    let minus = if v < 0. && s.bytes().any(|c| (b'1'..=b'9').contains(&c)) { "-" } else { "" };
    let dot = if b.is_empty() { "" } else { loc.dec.as_str() };
    format!("{pre}{minus}{a}{dot}{b}{post}").trim().to_string()
}

fn color(n: Option<&Node>, th: &Theme) -> Option<Rgba> {
    let n = n?;
    let base = if let Some(rgb) = n.attr("rgb") {
        Rgba::hex(rgb)?
    } else if let Some(t) = n.num("theme") {
        // Excel đánh số chủ đề với hai cặp đầu đảo chỗ.
        let k = ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"]
            .get(t as usize)?;
        *th.colors.get(*k)?
    } else {
        let hex = match n.num("indexed")? as u32 {
            0 | 8 | 64 => "000000",
            1 | 9 | 65 => "FFFFFF",
            2 | 10 => "FF0000",
            3 | 11 => "00FF00",
            4 | 12 => "0000FF",
            5 | 13 => "FFFF00",
            6 | 14 => "FF00FF",
            7 | 15 => "00FFFF",
            16 => "800000",
            17 => "008000",
            18 => "000080",
            22 => "C0C0C0",
            23 => "808080",
            40 => "00CCFF",
            41 => "CCFFFF",
            42 => "CCFFCC",
            43 => "FFFF99",
            44 => "99CCFF",
            47 => "FFCC99",
            51 => "FFCC00",
            52 => "FF9900",
            53 => "FF6600",
            55 => "969696",
            _ => return None,
        };
        Rgba::hex(hex)?
    };
    Some(n.num("tint").map_or(base, |t| base.tint(t)))
}

fn styles(z: &mut Zip, th: &Theme, loc: &Locale) -> (Vec<Style>, f64) {
    let x = zipx::text(z, "xl/styles.xml").map(|t| xml::parse(&t)).unwrap_or_default();
    let list = |n: &str| x.get(n).map(|n| n.kids.iter().collect::<Vec<_>>()).unwrap_or_default();
    let codes: HashMap<u32, &str> =
        list("numFmts").iter().filter_map(|n| Some((n.num("numFmtId")? as u32, n.attr("formatCode")?))).collect();
    let (fonts, fills, borders) = (list("fonts"), list("fills"), list("borders"));
    let base = fonts.first().and_then(|f| f.get("sz")?.num("val")).unwrap_or(11.);
    let of = |v: &[&'_ Node], xf: &Node, k: &str| -> Node {
        v.get(xf.num(k).unwrap_or(0.) as usize).map_or(Node::default(), |n| (*n).clone())
    };
    let out = list("cellXfs")
        .iter()
        .map(|xf| {
            let (font, fill, border) = (of(&fonts, xf, "fontId"), of(&fills, xf, "fillId"), of(&borders, xf, "borderId"));
            let mut css = String::new();
            let on = |n: &str| font.get(n).is_some_and(|b| b.attr("val").is_none_or(|v| v != "0" && v != "none"));
            if on("b") {
                css += "font-weight:700;";
            }
            if on("i") {
                css += "font-style:italic;";
            }
            match (on("u"), on("strike")) {
                (true, _) => css += "text-decoration:underline;",
                (_, true) => css += "text-decoration:line-through;",
                _ => {}
            }
            if let Some(s) = font.get("sz").and_then(|s| s.num("val")).filter(|s| *s != base) {
                css += &format!("font-size:{s}pt;");
            }
            if let Some(f) = font.get("name").and_then(|f| f.attr("val")) {
                css += &format!("font-family:'{}','Segoe UI',sans-serif;", css_font(f));
            }
            if let Some(c) = color(font.get("color"), th) {
                css += &format!("color:{};", c.css());
            }
            let pattern = fill.get("patternFill");
            let solid = pattern.is_some_and(|p| p.attr("patternType") == Some("solid"));
            if let Some(c) = pattern.filter(|_| solid).and_then(|p| color(p.get("fgColor"), th)) {
                css += &format!("background:{};", c.css());
            }
            let mut lined = false;
            for side in ["left", "right", "top", "bottom"] {
                let Some(b) = border.get(side) else { continue };
                let w = match b.attr("style") {
                    None | Some("none") => continue,
                    Some("medium" | "thick" | "double") => 2,
                    _ => 1,
                };
                lined = true;
                let c = color(b.get("color"), th).map_or("#000".into(), |c| c.css());
                css += &format!("border-{side}:{w}px solid {c};");
            }
            if let Some(a) = xf.get("alignment") {
                match a.attr("horizontal") {
                    Some(h @ ("left" | "right" | "center" | "justify")) => css += &format!("text-align:{h};"),
                    Some("centerContinuous") => css += "text-align:center;",
                    _ => {}
                }
                match a.attr("vertical") {
                    Some("center") => css += "vertical-align:middle;",
                    Some("top") => css += "vertical-align:top;",
                    _ => {}
                }
                if a.attr("wrapText") == Some("1") {
                    css += "white-space:pre-wrap;";
                }
                if let Some(i) = a.num("indent") {
                    css += &format!("padding-left:{}px;", i * 9. + 3.);
                }
            }
            let id = xf.num("numFmtId").unwrap_or(0.) as u32;
            let fmt = codes.get(&id).map_or_else(|| builtin(id, loc), |s| s.to_string());
            Style { fmt, css, plain: !solid && !lined }
        })
        .collect();
    (out, base)
}

fn shared(z: &mut Zip) -> Vec<String> {
    let Ok(f) = z.by_name("xl/sharedStrings.xml") else { return Vec::new() };
    let mut r = Reader::from_reader(BufReader::with_capacity(1 << 16, f));
    let (mut buf, mut out, mut cur, mut on, mut phonetic) = (Vec::new(), Vec::new(), String::new(), false, false);
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "si" => cur.clear(),
                "t" => on = !phonetic,
                "rPh" => phonetic = true,
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "si" => out.push(std::mem::take(&mut cur)),
                "t" => on = false,
                "rPh" => phonetic = false,
                _ => {}
            },
            Ok(Event::Empty(e)) if e.local_name().as_ref() == "si" => out.push(String::new()),
            Ok(Event::Text(t)) if on => cur.push_str(&t.xml_content(XmlVersion::Implicit1_0)),
            Ok(Event::GeneralRef(t)) if on => cur.extend(xml::entity(&t)),
            Ok(Event::Eof) | Err(_) => return out,
            _ => {}
        }
        buf.clear();
    }
}

/// {sheets, active, html, cut}
pub fn preview(path: &str, want: Option<usize>, loc: &Locale) -> Result<Value, String> {
    let z = &mut zipx::open(path)?;
    let wb = xml::parse(&zipx::text(z, "xl/workbook.xml").ok_or(tr("File Excel này có mật khẩu hoặc bị hỏng", "This Excel file is password protected or damaged"))?);
    let rels = zipx::rels(z, "xl/workbook.xml");
    let sheets: Vec<&Node> = wb
        .get("sheets")
        .unwrap_or(&EMPTY)
        .kids
        .iter()
        .filter(|s| !matches!(s.attr("state"), Some("hidden" | "veryHidden")))
        .collect();
    let names: Vec<&str> = sheets.iter().map(|s| s.attr("name").unwrap_or("")).collect();
    // Trang tính đang mở lúc lưu; chỉ số trong file tính cả trang ẩn.
    let active = want.or_else(|| {
        let i = wb.at("bookViews/workbookView")?.num("activeTab")? as usize;
        let name = wb.get("sheets")?.kids.get(i)?.attr("name")?;
        names.iter().position(|n| *n == name)
    });
    let active = active.unwrap_or(0).min(names.len().saturating_sub(1));
    let part = sheets.get(active).and_then(|s| rels.get(s.any("id").unwrap_or("")).cloned().or_else(|| {
        s.attrs.iter().find(|a| a.0.ends_with(":id")).and_then(|a| rels.get(&a.1).cloned())
    }));
    let part = part.ok_or(tr("Không thấy trang tính nào", "No sheets found"))?;
    let d1904 = wb.get("workbookPr").is_some_and(|p| matches!(p.attr("date1904"), Some("1" | "true")));
    let theme = zipx::text(z, "xl/theme/theme1.xml").map(|t| Theme::parse(&xml::parse(&t))).unwrap_or_default();
    let (styles, base) = styles(z, &theme, loc);
    let strings = shared(z);

    let f = z.by_name(&part).map_err(|_| tr("Không đọc được trang tính", "Could not read the sheet"))?;
    let huge = f.size() > 40 << 20;
    let mut r = Reader::from_reader(BufReader::with_capacity(1 << 16, f));
    let (mut rows, mut heights) = (Vec::<Vec<Cell>>::new(), HashMap::<usize, f64>::new());
    let (mut hidden_rows, mut hidden_cols) = (HashSet::new(), HashSet::new());
    let (mut widths, mut default_w, mut merges) = (HashMap::<usize, f64>::new(), 8.43f64, Vec::new());
    let (mut row, mut cell, mut kind, mut style, mut value, mut on) = (0usize, 0usize, String::new(), 0usize, String::new(), false);
    let (mut cut, mut grid) = (false, true);
    let mut buf = Vec::new();
    loop {
        let ev = match r.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(e) => e,
        };
        let empty = matches!(ev, Event::Empty(_));
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let node = || Node { attrs: xml::attrs(e), ..Default::default() };
                match e.local_name().as_ref() {
                    "sheetView" => grid = node().attr("showGridLines") != Some("0"),
                    "sheetFormatPr" => {
                        let n = node();
                        default_w = n.num("defaultColWidth").unwrap_or(default_w);
                    }
                    "col" => {
                        let n = node();
                        let (a, b) = (n.num("min").unwrap_or(1.) as usize, n.num("max").unwrap_or(1.) as usize);
                        for i in a..=b.min(COLS) {
                            if n.attr("hidden") == Some("1") {
                                hidden_cols.insert(i - 1);
                            } else if let Some(w) = n.num("width") {
                                widths.insert(i - 1, w);
                            }
                        }
                    }
                    "row" if !cut => {
                        let n = node();
                        row = n.num("r").map_or(row + 1, |v| v as usize);
                        cell = 0;
                        if row > ROWS {
                            cut = true;
                            // Ô gộp nằm sau toàn bộ dữ liệu; bảng quá lớn thì bỏ qua.
                            if huge {
                                break;
                            }
                        } else {
                            rows.resize(row.max(rows.len()), Vec::new());
                            if n.attr("hidden") == Some("1") {
                                hidden_rows.insert(row - 1);
                            }
                            if let Some(h) = n.num("ht") {
                                heights.insert(row - 1, h);
                            }
                        }
                    }
                    "c" if !cut => {
                        let n = node();
                        let col = n.attr("r").map_or(cell, col_index);
                        cell = col + 1;
                        kind = n.attr("t").unwrap_or("").to_string();
                        style = n.num("s").unwrap_or(0.) as usize;
                        value.clear();
                        if empty && col < COLS && row > 0 {
                            let line = &mut rows[row - 1];
                            line.resize(line.len().max(col + 1), Cell::default());
                            line[col].style = style;
                        }
                    }
                    "v" | "t" => on = !empty,
                    "mergeCell" => {
                        if let Some((a, b)) = node().attr("ref").and_then(|r| r.split_once(':')) {
                            merges.extend(cell_ref(a).zip(cell_ref(b)));
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) if on => value.push_str(&t.xml_content(XmlVersion::Implicit1_0)),
            Event::GeneralRef(t) if on => value.extend(xml::entity(t)),
            Event::End(e) => match e.local_name().as_ref() {
                "v" | "t" => on = false,
                "c" if !cut && row > 0 && (1..=COLS).contains(&cell) => {
                    let line = &mut rows[row - 1];
                    line.resize(line.len().max(cell), Cell::default());
                    let fmt = styles.get(style).map_or("General", |s| s.fmt.as_str());
                    let (text, numeric) = match kind.as_str() {
                        "s" => (value.trim().parse::<usize>().ok().and_then(|i| strings.get(i).cloned()).unwrap_or_default(), false),
                        "b" => (if value.trim() == "1" { "TRUE" } else { "FALSE" }.into(), false),
                        "str" | "inlineStr" | "e" => (value.clone(), false),
                        _ => match value.trim().parse::<f64>() {
                            Ok(v) => (format_value(v, fmt, loc, d1904), true),
                            _ => (value.clone(), false),
                        },
                    };
                    line[cell - 1] = Cell { text, style, numeric, ..Default::default() };
                }
                _ => {}
            },
            _ => {}
        }
        buf.clear();
    }

    // Bỏ các dòng/cột trống ở rìa.
    let used = |c: &Cell| !c.text.is_empty() || styles.get(c.style).is_some_and(|s| !s.plain);
    while rows.last().is_some_and(|r| !r.iter().any(used)) {
        rows.pop();
    }
    let ncols = rows.iter().map(|r| r.iter().rposition(used).map_or(0, |i| i + 1)).max().unwrap_or(0).max(1);
    for r in &mut rows {
        r.resize(ncols, Cell::default());
    }
    for ((r0, c0), (r1, c1)) in merges {
        if r0 >= rows.len() || c0 >= ncols {
            continue;
        }
        let (r1, c1) = (r1.min(rows.len() - 1), c1.min(ncols - 1));
        for r in r0..=r1 {
            for c in c0..=c1 {
                rows[r][c].covered = (r, c) != (r0, c0);
            }
        }
        // Dòng/cột ẩn không được vẽ nên không tính vào độ rộng ô gộp.
        let h = (r0..=r1).filter(|r| !hidden_rows.contains(r)).count();
        let w = (c0..=c1).filter(|c| !hidden_cols.contains(c)).count();
        rows[r0][c0].span = (h, w);
    }
    let px = |c: usize| (widths.get(&c).copied().unwrap_or(default_w) * 7. + 5.).round();
    let shown: Vec<usize> = (0..ncols).filter(|c| !hidden_cols.contains(c)).collect();

    let mut h = String::from("<style>");
    for (i, s) in styles.iter().enumerate() {
        if !s.css.is_empty() {
            h += &format!(".xl .s{i}{{{}}}", s.css);
        }
    }
    let total: f64 = shown.iter().map(|&c| px(c)).sum::<f64>() + 40.;
    h += &format!("</style><table class=\"xl{}\" style=\"width:{total}px;font-size:{base}pt\"><colgroup><col style=\"width:40px\">", if grid { " grid" } else { "" });
    for &c in &shown {
        h += &format!("<col style=\"width:{}px\">", px(c));
    }
    h += "</colgroup><thead><tr><th></th>";
    for &c in &shown {
        h += &format!("<th>{}</th>", col_name(c));
    }
    h += "</tr></thead><tbody>";
    for (ri, line) in rows.iter().enumerate() {
        if hidden_rows.contains(&ri) {
            continue;
        }
        h += &match heights.get(&ri) {
            Some(p) => format!("<tr style=\"height:{:.0}px\"><th>{}</th>", p * 4. / 3., ri + 1),
            None => format!("<tr><th>{}</th>", ri + 1),
        };
        let mut i = 0;
        while i < shown.len() {
            let c = &line[shown[i]];
            i += 1;
            if c.covered {
                continue;
            }
            let (rs, mut cs) = (c.span.0.max(1), c.span.1.max(1));
            let st = styles.get(c.style);
            let css = st.map_or("", |s| s.css.as_str());
            // Chữ dài tràn sang các ô trống bên phải, đúng như Excel.
            if c.span == (0, 0) && !c.numeric && !c.text.is_empty() && !css.contains("pre-wrap") && !css.contains("text-align") {
                let need = c.text.chars().count() as f64 * 6.6;
                let mut have = px(shown[i - 1]);
                while have < need && i < shown.len() {
                    let n = &line[shown[i]];
                    if !n.text.is_empty() || n.covered || n.span != (0, 0) || styles.get(n.style).is_some_and(|s| !s.plain) {
                        break;
                    }
                    have += px(shown[i]);
                    cs += 1;
                    i += 1;
                }
            }
            h += "<td";
            if !css.is_empty() || c.numeric {
                h += &format!(" class=\"s{}{}\"", c.style, if c.numeric { " n" } else { "" });
            }
            if rs > 1 {
                h += &format!(" rowspan=\"{rs}\"");
            }
            if cs > 1 {
                h += &format!(" colspan=\"{cs}\"");
            }
            h.push('>');
            h += &esc(&c.text);
            h += "</td>";
        }
        h += "</tr>";
    }
    h += "</tbody></table>";
    Ok(json!({"sheets": names, "active": active, "html": h, "cut": cut, "rows": rows.len()}))
}

/// Đọc nhanh vài byte đầu để biết file có mật khẩu (OLE) hay không.
pub fn is_ole(path: &str) -> bool {
    let mut b = [0; 8];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let vn = Locale { dec: ",".into(), tho: ".".into(), date: "dd/MM/yyyy".into() };
        let f = |v, c: &str| format_value(v, c, &vn, false);
        assert_eq!(f(1234567.0, "#,##0"), "1.234.567");
        assert_eq!(f(1234.5, "#,##0.00\\ \"₫\""), "1.234,50 ₫");
        assert_eq!(f(-1500.0, "_-* #,##0\\ [$₫-42A]_-;\\-* #,##0\\ [$₫-42A]_-"), "-1.500 ₫");
        assert_eq!(f(0.256, "0.0%"), "25,6%");
        assert_eq!(f(0.5, "#.##"), ",5");
        assert_eq!(f(3.0, "0.##"), "3");
        assert_eq!(f(7.0, "000"), "007");
        assert_eq!(f(12345678.0, "#,##0.0,,\"M\""), "12,3M");
        assert_eq!(f(0.1 + 0.2, "General"), "0,3");
        assert_eq!(f(0.0, "#,##0;-#,##0;\"-\""), "-");
    }

    #[test]
    fn dates() {
        let vn = Locale { dec: ",".into(), tho: ".".into(), date: "dd/MM/yyyy".into() };
        let f = |v, c: &str| format_value(v, c, &vn, false);
        assert_eq!(f(46381.0, "dd/MM/yyyy"), "25/12/2026");
        assert_eq!(f(45292.75, "d/m/yy h:mm"), "1/1/24 18:00");
        assert_eq!(f(45292.5208333333, "[$-409]h:mm:ss AM/PM"), "12:30:00 CH");
        assert_eq!(f(1.5, "[h]:mm"), "36:00");
        assert_eq!(f(1.0, "dd/mm/yyyy"), "01/01/1900");
        assert_eq!(f(61.0, "dd/mm/yyyy"), "01/03/1900");
        assert!(!is_date("#,##0\\ \"đồng\"") && !is_date("0.00_);[Red](0.00)"));
    }

    #[test]
    fn columns() {
        assert_eq!((col_name(0), col_name(25), col_name(26), col_name(701)), ("A".into(), "Z".into(), "AA".into(), "ZZ".into()));
        assert_eq!((col_index("AA12"), cell_ref("C5")), (26, Some((4, 2))));
    }
}
