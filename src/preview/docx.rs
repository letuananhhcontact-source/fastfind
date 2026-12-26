//! Word: dựng lại thành trang giấy HTML, giữ phông, cỡ, màu, danh sách, bảng và ảnh.
use crate::lang::tr;
use super::xml::{self, EMPTY, Node, css_font, esc};
use super::zipx::{self, Zip};
use serde_json::{Value, json};
use std::collections::HashMap;

const BLOCKS: usize = 2500;

struct Doc {
    styles: HashMap<String, Node>,
    defaults: Node,
    lists: HashMap<String, Node>,
    counters: HashMap<String, [i64; 9]>,
    rels: HashMap<String, String>,
    left: usize,
    fonts: (String, String),
}

fn on(n: Option<&Node>) -> Option<bool> {
    n.map(|n| !matches!(n.any("val"), Some("0" | "false" | "none")))
}

impl Doc {
    /// Các khối thuộc tính áp dụng, từ ưu tiên cao xuống thấp: trực tiếp, rồi chuỗi style cha.
    fn chain<'a>(&'a self, direct: Option<&'a Node>, style: Option<&'a str>, key: &'a str) -> Vec<&'a Node> {
        let mut v: Vec<&Node> = direct.into_iter().collect();
        let mut s = style;
        for _ in 0..12 {
            let Some(n) = s.and_then(|s| self.styles.get(s)) else { break };
            v.extend(n.get(key));
            s = n.get("basedOn").and_then(|b| b.any("val"));
        }
        v
    }

    fn run_css(&self, chain: &[&Node]) -> String {
        let first = |k: &str| chain.iter().find_map(|c| c.get(k));
        let mut css = String::new();
        if on(first("b")) == Some(true) {
            css += "font-weight:700;";
        }
        if on(first("i")) == Some(true) {
            css += "font-style:italic;";
        }
        let (u, s) = (on(first("u")) == Some(true), on(first("strike")) == Some(true));
        if u || s {
            css += &format!("text-decoration:{}{};", if u { "underline " } else { "" }, if s { "line-through" } else { "" });
        }
        if on(first("caps")) == Some(true) {
            css += "text-transform:uppercase;";
        }
        if let Some(z) = first("sz").and_then(|n| n.num("val")) {
            css += &format!("font-size:{}pt;", z / 2.);
        }
        if let Some(c) = first("color").and_then(|n| n.any("val")).filter(|c| c.len() == 6) {
            css += &format!("color:#{};", css_font(c));
        }
        if let Some(f) = first("rFonts") {
            let name = f.any("ascii").or(f.any("hAnsi")).or(match f.any("asciiTheme") {
                Some(t) if t.starts_with("major") => Some(&self.fonts.0),
                Some(_) => Some(&self.fonts.1),
                None => None,
            });
            if let Some(n) = name {
                css += &format!("font-family:'{}','Segoe UI',sans-serif;", css_font(n));
            }
        }
        if let Some(h) = first("highlight").and_then(|n| n.any("val")).filter(|h| *h != "none") {
            css += &format!("background:{};", css_font(&h.to_lowercase()));
        } else if let Some(f) = first("shd").and_then(|n| n.any("fill")).filter(|f| f.len() == 6) {
            css += &format!("background:#{};", css_font(f));
        }
        match first("vertAlign").and_then(|n| n.any("val")) {
            Some("superscript") => css += "vertical-align:super;font-size:.7em;",
            Some("subscript") => css += "vertical-align:sub;font-size:.7em;",
            _ => {}
        }
        css
    }

    fn para_css(&self, chain: &[&Node]) -> String {
        let mut css = String::new();
        let first = |k: &str| chain.iter().find_map(|c| c.get(k));
        // Từng thuộc tính của spacing/ind được kế thừa riêng rẽ.
        let val = |k: &str, a: &str| chain.iter().find_map(|c| c.get(k)?.num(a));
        match first("jc").and_then(|n| n.any("val")) {
            Some("center") => css += "text-align:center;",
            Some("right" | "end") => css += "text-align:right;",
            Some("both" | "distribute") => css += "text-align:justify;",
            _ => {}
        }
        css += &format!(
            "margin:{}pt {}pt {}pt {}pt;",
            val("spacing", "before").unwrap_or(0.) / 20.,
            val("ind", "right").or(val("ind", "end")).unwrap_or(0.) / 20.,
            val("spacing", "after").unwrap_or(0.) / 20.,
            val("ind", "left").or(val("ind", "start")).unwrap_or(0.) / 20.
        );
        let indent = val("ind", "firstLine").unwrap_or(0.) - val("ind", "hanging").unwrap_or(0.);
        if indent != 0. {
            css += &format!("text-indent:{}pt;", indent / 20.);
        }
        if let Some(l) = val("spacing", "line") {
            let rule = chain.iter().find_map(|c| c.get("spacing")?.any("lineRule"));
            css += &match rule {
                Some("exact" | "atLeast") => format!("line-height:{}pt;", l / 20.),
                _ => format!("line-height:{:.2};", l / 240. * 1.18),
            };
        }
        if let Some(f) = first("shd").and_then(|n| n.any("fill")).filter(|f| f.len() == 6) {
            css += &format!("background:#{};", css_font(f));
        }
        css
    }

    fn marker(&mut self, chain: &[&Node]) -> Option<String> {
        let num = chain.iter().find_map(|c| c.get("numPr"))?;
        let id = num.get("numId")?.any("val")?.to_string();
        let lvl = num.get("ilvl").and_then(|n| n.num("val")).unwrap_or(0.).clamp(0., 8.) as usize;
        let list = self.lists.get(&id)?;
        let level = |i: usize| list.all("lvl").find(|l| l.num("ilvl") == Some(i as f64));
        let l = level(lvl)?;
        let start = |i: usize| level(i).and_then(|l| l.get("start")?.num("val")).unwrap_or(1.) as i64;
        let c = self.counters.entry(id).or_insert_with(|| std::array::from_fn(|i| start(i) - 1));
        c[lvl] += 1;
        for (i, x) in c.iter_mut().enumerate().skip(lvl + 1) {
            *x = start(i) - 1;
        }
        let fmt = |i: usize| level(i).and_then(|l| l.get("numFmt")?.any("val")).unwrap_or("decimal");
        let text = l.get("lvlText").and_then(|t| t.any("val")).unwrap_or("");
        if fmt(lvl) == "bullet" {
            // Ký hiệu của phông Symbol/Wingdings nằm ở vùng riêng, không hiện được.
            let ok = text.chars().all(|c| !('\u{e000}'..='\u{f8ff}').contains(&c)) && text != "o" && !text.is_empty();
            return Some(if ok { text.into() } else if text == "o" { "○".into() } else { "•".into() });
        }
        let mut out = text.to_string();
        for i in 0..9 {
            let n = c[i].max(start(i));
            out = out.replace(&format!("%{}", i + 1), &ordinal(n, fmt(i)));
        }
        Some(out)
    }

    fn image(&self, n: &Node, out: &mut String) {
        let id = n.find("blip").and_then(|b| b.any("embed")).or(n.find("imagedata").and_then(|b| b.any("id")));
        let Some(part) = id.and_then(|i| self.rels.get(i)) else { return };
        let ext = n.find("extent").and_then(|e| Some((e.num("cx")? / 9525., e.num("cy")? / 9525.)));
        let size = ext.map_or("max-width:100%".into(), |(w, h)| format!("width:{w:.0}px;aspect-ratio:{:.4}", w / h.max(1.)));
        out.push_str(&format!("<img data-part=\"{}\" style=\"{size};max-width:100%\" alt=\"\">", esc(part)));
    }

    fn runs(&mut self, n: &Node, style: Option<&str>, out: &mut String) {
        for k in &n.kids {
            match k.name.as_str() {
                "r" => {
                    let rpr = k.get("rPr");
                    let rs = rpr.and_then(|r| r.get("rStyle")).and_then(|s| s.any("val"));
                    if rpr.is_some_and(|r| on(r.get("vanish")) == Some(true)) {
                        continue;
                    }
                    let mut chain = self.chain(rpr, rs, "rPr");
                    chain.extend(self.chain(None, style, "rPr"));
                    let css = self.run_css(&chain);
                    let mut t = String::new();
                    for c in &k.kids {
                        match c.name.as_str() {
                            "t" => t += &esc(&c.text),
                            "tab" => t += "<span class=\"tab\"></span>",
                            "br" if c.any("type") != Some("page") => t += "<br>",
                            "cr" => t += "<br>",
                            "noBreakHyphen" => t.push('-'),
                            "sym" => t.push('•'),
                            "drawing" | "pict" | "object" => self.drawing(c, &mut t),
                            "AlternateContent" => {
                                if let Some(ch) = c.get("Choice") {
                                    ch.kids.iter().for_each(|d| self.drawing(d, &mut t));
                                }
                            }
                            _ => {}
                        }
                    }
                    if !t.is_empty() {
                        out.push_str(&if css.is_empty() { t } else { format!("<span style=\"{css}\">{t}</span>") });
                    }
                }
                "hyperlink" => {
                    out.push_str("<span class=\"link\">");
                    self.runs(k, style, out);
                    out.push_str("</span>");
                }
                "ins" | "smartTag" | "fldSimple" | "sdtContent" => self.runs(k, style, out),
                "sdt" => self.runs(k.get("sdtContent").unwrap_or(&EMPTY), style, out),
                _ => {}
            }
        }
    }

    fn drawing(&mut self, n: &Node, out: &mut String) {
        if let Some(t) = n.find("txbxContent") {
            // Hộp chữ: HTML không cho khối nằm trong đoạn văn nên dùng span dạng khối.
            out.push_str("<span class=\"box\">");
            for p in t.all("p") {
                let style = p.at("pPr/pStyle").and_then(|s| s.any("val"));
                out.push_str("<span class=\"line\">");
                self.runs(p, style, out);
                out.push_str("</span>");
            }
            out.push_str("</span>");
        } else {
            self.image(n, out);
        }
    }

    fn paragraph(&mut self, p: &Node, out: &mut String) {
        let ppr = p.get("pPr");
        let style = ppr.and_then(|p| p.get("pStyle")).and_then(|s| s.any("val")).or(Some("\u{0}default"));
        let mut chain: Vec<Node> = self.chain(ppr, style, "pPr").into_iter().cloned().collect();
        chain.extend(self.defaults.at("pPrDefault/pPr").cloned());
        let refs: Vec<&Node> = chain.iter().collect();
        let mark = self.marker(&refs);
        // Thụt lề của cấp danh sách đứng sau thụt lề đặt trực tiếp.
        let level = mark.as_ref().and_then(|_| {
            let num = refs.iter().find_map(|c| c.get("numPr"))?;
            let l = num.get("ilvl").and_then(|n| n.num("val")).unwrap_or(0.);
            self.lists.get(num.get("numId")?.any("val")?)?.all("lvl").find(|x| x.num("ilvl") == Some(l))?.get("pPr").cloned()
        });
        let mut all = refs.clone();
        if let Some(l) = &level {
            all.insert(ppr.is_some() as usize, l);
        }
        let mut base = self.chain(None, style, "rPr");
        base.extend(self.defaults.at("rPrDefault/rPr"));
        let css = self.para_css(&all) + &self.run_css(&base);
        let mut t = String::new();
        self.runs(p, style, &mut t);
        out.push_str(&format!("<p style=\"{css}\">"));
        if let Some(m) = mark {
            out.push_str(&format!("<span class=\"mark\">{}</span>", esc(&m)));
        }
        out.push_str(if t.is_empty() { "<br>" } else { &t });
        out.push_str("</p>");
    }

    fn table(&mut self, t: &Node, out: &mut String) {
        let pr = t.get("tblPr").unwrap_or(&EMPTY);
        let style = pr.get("tblStyle").and_then(|s| s.any("val"));
        let lined = |b: &Node| b.kids.iter().any(|k| !matches!(k.any("val"), None | Some("nil" | "none")));
        let border = pr.get("tblBorders").map(lined).unwrap_or_else(|| {
            self.chain(None, style, "tblPr").iter().find_map(|p| p.get("tblBorders")).is_some_and(lined)
        });
        let grid: Vec<f64> = t.get("tblGrid").map(|g| g.kids.iter().filter_map(|c| c.num("w")).collect()).unwrap_or_default();
        out.push_str(&format!("<table class=\"tbl{}\"><colgroup>", if border { " lined" } else { "" }));
        for w in &grid {
            out.push_str(&format!("<col style=\"width:{}pt\">", w / 20.));
        }
        out.push_str("</colgroup>");
        let rows: Vec<&Node> = t.all("tr").collect();
        // Vị trí cột thật của từng ô, để tính ô gộp dọc.
        let place = |r: &Node| -> Vec<(usize, Node)> {
            let mut at = r.at("trPr/gridBefore").and_then(|g| g.num("val")).unwrap_or(0.) as usize;
            r.all("tc")
                .map(|c| {
                    let i = at;
                    at += c.at("tcPr/gridSpan").and_then(|g| g.num("val")).unwrap_or(1.) as usize;
                    (i, c.get("tcPr").cloned().unwrap_or_default())
                })
                .collect()
        };
        let grid: Vec<Vec<(usize, Node)>> = rows.iter().map(|r| place(r)).collect();
        let continues = |p: &Node| p.get("vMerge").is_some_and(|m| m.any("val") != Some("restart"));
        for (ri, r) in rows.iter().enumerate() {
            out.push_str("<tr>");
            for (c, (col, pr)) in r.all("tc").zip(&grid[ri]) {
                if continues(pr) {
                    continue;
                }
                let mut span = String::new();
                if let Some(g) = pr.get("gridSpan").and_then(|g| g.num("val")).filter(|g| *g > 1.) {
                    span += &format!(" colspan=\"{g}\"");
                }
                if pr.get("vMerge").is_some() {
                    let n = grid[ri + 1..].iter().take_while(|r| r.iter().any(|(i, p)| i == col && continues(p))).count();
                    span += &format!(" rowspan=\"{}\"", n + 1);
                }
                let mut css = String::new();
                if let Some(f) = pr.get("shd").and_then(|s| s.any("fill")).filter(|f| f.len() == 6) {
                    css += &format!("background:#{};", css_font(f));
                }
                match pr.get("vAlign").and_then(|v| v.any("val")) {
                    Some("center") => css += "vertical-align:middle;",
                    Some("bottom") => css += "vertical-align:bottom;",
                    _ => {}
                }
                out.push_str(&format!("<td{span} style=\"{css}\">"));
                self.blocks(c, out, &mut None);
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
    }

    /// `page` có giá trị khi được phép ngắt trang (chỉ ở cấp ngoài cùng).
    fn blocks(&mut self, n: &Node, out: &mut String, page: &mut Option<&str>) {
        for k in &n.kids {
            if self.left == 0 {
                return;
            }
            match k.name.as_str() {
                "p" => {
                    self.left -= 1;
                    if let Some(sep) = page {
                        let own = on(k.at("pPr/pageBreakBefore")) == Some(true);
                        let first_run = k.all("r").next();
                        let lead = first_run.is_some_and(|r| r.kids.iter().take(2).any(|c| c.name == "lastRenderedPageBreak"));
                        if own || lead {
                            out.push_str(sep);
                        }
                        self.paragraph(k, out);
                        let inner = |r: &Node| r.kids.iter().any(|c| c.name == "br" && c.any("type") == Some("page"));
                        if k.all("r").any(inner) || k.at("pPr/sectPr").is_some() {
                            out.push_str(sep);
                        }
                    } else {
                        self.paragraph(k, out);
                    }
                }
                "tbl" => self.table(k, out),
                "sdt" => {
                    if let Some(c) = k.get("sdtContent") {
                        self.blocks(c, out, page);
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn ordinal(n: i64, fmt: &str) -> String {
    let letters = |n: i64| {
        let c = (b'a' + ((n - 1).rem_euclid(26)) as u8) as char;
        c.to_string().repeat(((n - 1) / 26 + 1).clamp(1, 5) as usize)
    };
    let roman = |mut n: i64| {
        let mut s = String::new();
        for (v, r) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
            while n >= v {
                s += r;
                n -= v;
            }
        }
        s
    };
    match fmt {
        "lowerLetter" => letters(n),
        "upperLetter" => letters(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperRoman" => roman(n).to_uppercase(),
        "decimalZero" => format!("{n:02}"),
        "none" => String::new(),
        _ => n.to_string(),
    }
}

fn load(z: &mut Zip, name: &str) -> Node {
    zipx::text(z, name).map(|t| xml::parse(&t)).unwrap_or_default()
}

/// {pages: [html], width: px, cut}
pub fn preview(path: &str) -> Result<Value, String> {
    let z = &mut zipx::open(path)?;
    let doc = xml::parse(&zipx::text(z, "word/document.xml").ok_or(tr("File Word này có mật khẩu hoặc bị hỏng", "This Word file is password protected or damaged"))?);
    let st = load(z, "word/styles.xml");
    let mut styles: HashMap<String, Node> =
        st.all("style").filter_map(|s| Some((s.any("styleId")?.to_string(), s.clone()))).collect();
    if let Some(d) = st.all("style").find(|s| s.any("default") == Some("1") && s.any("type") == Some("paragraph")) {
        styles.insert("\u{0}default".into(), d.clone());
    }
    let nm = load(z, "word/numbering.xml");
    let lists = nm
        .all("num")
        .filter_map(|n| {
            let a = n.get("abstractNumId")?.any("val")?;
            Some((n.any("numId")?.to_string(), nm.all("abstractNum").find(|x| x.any("abstractNumId") == Some(a))?.clone()))
        })
        .collect();
    let theme = super::color::Theme::parse(&load(z, "word/theme/theme1.xml"));
    let mut d = Doc {
        styles,
        defaults: st.get("docDefaults").cloned().unwrap_or_default(),
        lists,
        counters: HashMap::new(),
        rels: zipx::rels(z, "word/document.xml"),
        left: BLOCKS,
        fonts: (theme.major, theme.minor),
    };
    let body = doc.get("body").ok_or(tr("File Word không có nội dung", "This Word file has no content"))?;
    let sect = body.get("sectPr").or_else(|| body.find("sectPr")).unwrap_or(&EMPTY);
    let twips = |n: &str, a: &str, or: f64| sect.get(n).and_then(|p| p.num(a)).unwrap_or(or).abs() / 15.;
    let (w, h) = (twips("pgSz", "w", 11906.), twips("pgSz", "h", 16838.));
    let pad = ["top", "right", "bottom", "left"].map(|s| format!("{:.0}px", twips("pgMar", s, 1440.).min(200.))).join(" ");
    let mut html = String::new();
    d.blocks(body, &mut html, &mut Some("\u{1}"));
    let pages: Vec<&str> = html.split('\u{1}').filter(|p| !p.is_empty() && *p != "<p style=\"\"><br></p>").collect();
    Ok(json!({"pages": pages, "width": w, "height": h, "padding": pad, "cut": d.left == 0}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_numbers() {
        assert_eq!(ordinal(4, "upperRoman"), "IV");
        assert_eq!(ordinal(28, "lowerLetter"), "bb");
    }

    #[test]
    fn styled_paragraph_and_table() {
        let mut d = Doc {
            styles: HashMap::from([(
                "H".to_string(),
                xml::parse(r#"<w:style><w:rPr><w:b/><w:sz w:val="40"/></w:rPr><w:pPr><w:jc w:val="center"/></w:pPr></w:style>"#),
            )]),
            defaults: Node::default(),
            lists: HashMap::new(),
            counters: HashMap::new(),
            rels: HashMap::new(),
            left: 100,
            fonts: Default::default(),
        };
        let n = xml::parse(
            r#"<w:body><w:p><w:pPr><w:pStyle w:val="H"/></w:pPr><w:r><w:t>Trà &amp; &lt;b&gt;</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr>
            <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl></w:body>"#,
        );
        let mut o = String::new();
        d.blocks(&n, &mut o, &mut None);
        assert!(o.contains("text-align:center") && o.contains("font-size:20pt") && o.contains("font-weight:700"), "{o}");
        assert!(o.contains("Trà &amp; &lt;b&gt;") && o.contains("rowspan=\"2\""), "{o}");
        assert_eq!(o.matches("<td").count(), 3);
    }
}
