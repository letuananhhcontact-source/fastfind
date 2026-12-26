//! PowerPoint: dựng từng slide bằng các khối đặt theo toạ độ, có kế thừa bố cục và chủ đề.
use crate::lang::tr;
use super::color::{Rgba, Theme};
use super::docx::ordinal;
use super::xml::{self, EMPTY, Node, css_font, esc};
use super::zipx::{self, Zip};
use serde_json::{Value, json};
use std::collections::HashMap;

type Rels = HashMap<String, String>;

struct Deck {
    slides: Vec<String>,
    w: f64,
    h: f64,
    text: Node,
}

fn load(z: &mut Zip, name: &str) -> Node {
    zipx::text(z, name).map(|t| xml::parse(&t)).unwrap_or_default()
}

fn deck(z: &mut Zip) -> Result<Deck, String> {
    let p = xml::parse(&zipx::text(z, "ppt/presentation.xml").ok_or(tr("File PowerPoint này có mật khẩu hoặc bị hỏng", "This PowerPoint file is password protected or damaged"))?);
    let rels = zipx::rels(z, "ppt/presentation.xml");
    let size = p.get("sldSz").unwrap_or(&EMPTY);
    Ok(Deck {
        slides: p
            .get("sldIdLst")
            .unwrap_or(&EMPTY)
            .kids
            .iter()
            .filter_map(|s| rels.get(s.attrs.iter().find(|a| a.0.ends_with(":id"))?.1.as_str()).cloned())
            .collect(),
        w: size.num("cx").unwrap_or(9_144_000.) / 9525.,
        h: size.num("cy").unwrap_or(6_858_000.) / 9525.,
        text: p.get("defaultTextStyle").cloned().unwrap_or_default(),
    })
}

/// {count, width, height}
pub fn info(path: &str) -> Result<Value, String> {
    let d = deck(&mut zipx::open(path)?)?;
    Ok(json!({"count": d.slides.len(), "width": d.w, "height": d.h}))
}

/// Phép biến đổi của nhóm: toạ độ con -> toạ độ slide.
#[derive(Clone, Copy)]
struct Frame {
    sx: f64,
    sy: f64,
    dx: f64,
    dy: f64,
}

struct Slide<'a> {
    theme: Theme,
    map: Option<Node>,
    layout: Node,
    master: Node,
    deck: &'a Deck,
}

fn ph(n: &Node) -> Option<&Node> {
    n.kids.iter().find(|k| k.name.starts_with("nv")).and_then(|v| v.at("nvPr/ph"))
}

impl Slide<'_> {
    /// Khung giữ chỗ tương ứng ở bố cục và trang chủ.
    fn inherited(&self, sp: &Node) -> Vec<&Node> {
        let Some(p) = ph(sp) else { return Vec::new() };
        let (kind, idx) = (p.attr("type").unwrap_or("body"), p.attr("idx"));
        let same = |a: &str, b: &str| {
            let n = |t: &str| match t {
                "ctrTitle" => "title".to_string(),
                "subTitle" | "obj" => "body".to_string(),
                t => t.to_string(),
            };
            n(a) == n(b)
        };
        let find = |root: &'_ Node, by_idx: bool| -> Option<*const Node> {
            let tree = root.at("cSld/spTree")?;
            let hit = |k: &&Node| {
                ph(k).is_some_and(|q| if by_idx { q.attr("idx") == idx } else { same(q.attr("type").unwrap_or("body"), kind) })
            };
            tree.kids.iter().find(hit).map(|n| n as *const Node)
        };
        let mut v = Vec::new();
        let l = if idx.is_some() { find(&self.layout, true) } else { None }.or_else(|| find(&self.layout, false));
        v.extend(l);
        v.extend(find(&self.master, false));
        // SAFETY: con trỏ trỏ vào self.layout/self.master, sống lâu bằng &self.
        v.into_iter().map(|p| unsafe { &*p }).collect()
    }

    fn color(&self, n: &Node) -> Option<Rgba> {
        self.theme.pick(n, self.map.as_ref())
    }

    fn fill(&self, pr: &Node, rels: &Rels) -> Option<String> {
        for k in &pr.kids {
            match k.name.as_str() {
                "noFill" => return Some(String::new()),
                "solidFill" => return self.color(k).map(|c| format!("background:{};", c.css())),
                "gradFill" => {
                    let mut stops: Vec<(f64, String)> = k
                        .get("gsLst")?
                        .kids
                        .iter()
                        .filter_map(|g| Some((g.num("pos")? / 1000., self.color(g)?.css())))
                        .collect();
                    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let list: Vec<String> = stops.iter().map(|(p, c)| format!("{c} {p:.0}%")).collect();
                    let kind = match k.get("lin") {
                        Some(l) => format!("linear-gradient({:.0}deg", l.num("ang").unwrap_or(0.) / 60000. + 90.),
                        None => "radial-gradient(circle".into(),
                    };
                    return Some(format!("background:{kind},{});", list.join(",")));
                }
                "blipFill" => {
                    let part = rels.get(k.get("blip")?.any("embed")?)?;
                    return Some(format!("\u{2}{}\u{2}", esc(part)));
                }
                _ => {}
            }
        }
        None
    }

    fn line(&self, pr: &Node, style: Option<&Node>) -> String {
        let ln = pr.get("ln");
        if ln.is_some_and(|l| l.get("noFill").is_some()) {
            return String::new();
        }
        let c = ln.and_then(|l| l.get("solidFill")).and_then(|f| self.color(f)).or_else(|| {
            let r = style?.get("lnRef").filter(|r| r.num("idx") != Some(0.))?;
            self.color(r)
        });
        let w = ln.and_then(|l| l.num("w")).unwrap_or(9525.) / 9525.;
        let dash = if ln.is_some_and(|l| l.get("prstDash").is_some_and(|d| d.attr("val") != Some("solid"))) { "dashed" } else { "solid" };
        c.map_or(String::new(), |c| format!("border:{:.2}px {dash} {};", w.max(0.75), c.css()))
    }

    fn text(&self, sp: &Node, body: &Node, inherit: &[&Node], rels: &Rels, out: &mut String) {
        let _ = rels;
        let kind = ph(sp).map(|p| p.attr("type").unwrap_or("body"));
        let master = self.master.get("txStyles").and_then(|t| {
            t.get(match kind {
                Some("title" | "ctrTitle") => "titleStyle",
                Some("body" | "subTitle" | "obj") => "bodyStyle",
                _ => "otherStyle",
            })
        });
        let mut sources: Vec<&Node> = body.get("lstStyle").into_iter().collect();
        sources.extend(inherit.iter().filter_map(|i| i.at("txBody/lstStyle")));
        sources.extend(master);
        sources.push(&self.deck.text);

        let props: Vec<&Node> =
            body.get("bodyPr").into_iter().chain(inherit.iter().filter_map(|i| i.at("txBody/bodyPr"))).collect();
        let prop = |k: &str| props.iter().find_map(|p| p.attr(k));
        let inset = |k: &str, d: f64| prop(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d) / 9525.;
        let anchor = match prop("anchor") {
            Some("ctr") => "center",
            Some("b") => "flex-end",
            _ => "flex-start",
        };
        let fit = props.iter().find_map(|p| p.get("normAutofit"));
        let scale = fit.and_then(|f| f.num("fontScale")).map_or(1., |v| if v > 1000. { v / 100_000. } else { v / 100. });
        let vert = match prop("vert") {
            Some("vert270") => "writing-mode:vertical-rl;transform:rotate(180deg);",
            Some("vert" | "eaVert") => "writing-mode:vertical-rl;",
            _ => "",
        };
        out.push_str(&format!(
            "<div class=\"tx\"{} style=\"justify-content:{anchor};padding:{:.1}px {:.1}px {:.1}px {:.1}px;{vert}{}\">",
            // Khung mà PowerPoint đảm bảo chữ vừa khít: máy thiếu font thì giao diện co chữ lại cho vừa.
            if props.iter().any(|p| p.get("spAutoFit").or(p.get("normAutofit")).is_some()) { " data-fit" } else { "" },
            inset("tIns", 45720.),
            inset("rIns", 91440.),
            inset("bIns", 45720.),
            inset("lIns", 91440.),
            if prop("wrap") == Some("none") { "white-space:pre;" } else { "" }
        ));
        let mut counters = [0i64; 9];
        for p in body.all("p") {
            let ppr = p.get("pPr").unwrap_or(&EMPTY);
            let lvl = ppr.num("lvl").unwrap_or(0.).clamp(0., 8.) as usize;
            let key = format!("lvl{}pPr", lvl + 1);
            let mut chain: Vec<&Node> = vec![ppr];
            chain.extend(sources.iter().filter_map(|s| s.get(&key).or_else(|| s.get("defPPr"))));
            let attr = |k: &str| chain.iter().find_map(|c| c.attr(k));
            let runs: Vec<&Node> = p.kids.iter().filter(|k| matches!(k.name.as_str(), "r" | "br" | "fld")).collect();
            let run_css = |r: &Node| -> (String, f64) {
                let mut c: Vec<&Node> = r.get("rPr").or(r.get("endParaRPr")).into_iter().collect();
                c.extend(chain.iter().filter_map(|c| c.get("defRPr")));
                let a = |k: &str| c.iter().find_map(|c| c.attr(k));
                let size = a("sz").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1800.) / 100. * scale;
                let mut css = format!("font-size:{size:.1}pt;");
                if a("b") == Some("1") {
                    css += "font-weight:700;";
                }
                if a("i") == Some("1") {
                    css += "font-style:italic;";
                }
                if a("u").is_some_and(|u| u != "none") {
                    css += "text-decoration:underline;";
                }
                if a("strike").is_some_and(|u| u != "noStrike") {
                    css += "text-decoration:line-through;";
                }
                if a("cap") == Some("all") {
                    css += "text-transform:uppercase;";
                }
                if let Some(s) = a("spc").and_then(|s| s.parse::<f64>().ok()).filter(|s| *s != 0.) {
                    css += &format!("letter-spacing:{:.2}pt;", s / 100.);
                }
                match a("baseline").and_then(|s| s.parse::<f64>().ok()) {
                    Some(b) if b > 0. => css += "vertical-align:super;",
                    Some(b) if b < 0. => css += "vertical-align:sub;",
                    _ => {}
                }
                let fill = c.iter().find_map(|c| c.get("solidFill").and_then(|f| self.color(f)).or_else(|| {
                    // Chữ tô chuyển màu: lấy màu đầu.
                    self.color(c.at("gradFill/gsLst/gs")?)
                }));
                let fill = fill.or_else(|| self.color(sp.at("style/fontRef")?));
                if let Some(f) = fill {
                    css += &format!("color:{};", f.css());
                }
                if let Some(f) = c.iter().find_map(|c| c.get("latin")?.attr("typeface")) {
                    let f = match f {
                        "+mj-lt" => &self.theme.major,
                        "+mn-lt" => &self.theme.minor,
                        f => f,
                    };
                    css += &format!("font-family:'{}','Segoe UI',sans-serif;", css_font(f));
                }
                (css, size)
            };
            let first = runs.first().copied().unwrap_or(p);
            let (_, size) = run_css(first);
            let align = match attr("algn") {
                Some("ctr") => "center",
                Some("r") => "right",
                Some("just" | "dist") => "justify",
                _ => "left",
            };
            let emu = |k: &str| attr(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.) / 9525.;
            let gap = |k: &str| {
                let s = chain.iter().find_map(|c| c.get(k));
                s.and_then(|s| s.at("spcPts")?.num("val")).map(|v| v / 100.).or_else(|| {
                    s.and_then(|s| s.at("spcPct")?.num("val")).map(|v| v / 100_000. * size)
                })
            };
            let lh = chain.iter().find_map(|c| c.get("lnSpc"));
            let line = lh
                .and_then(|l| l.at("spcPts")?.num("val"))
                .map(|v| format!("{:.1}pt", v / 100.))
                .unwrap_or_else(|| format!("{:.2}", lh.and_then(|l| l.at("spcPct")?.num("val")).unwrap_or(100_000.) / 100_000. * 1.2));
            // Chỗ đặt dấu đầu dòng, theo thứ tự kế thừa.
            let bullet = chain.iter().find_map(|c| c.kids.iter().find(|k| matches!(k.name.as_str(), "buNone" | "buChar" | "buAutoNum" | "buBlip")));
            let mark = match bullet {
                _ if runs.is_empty() => None,
                Some(b) if b.name == "buChar" => {
                    let c = b.attr("char").unwrap_or("•");
                    let odd = c.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c) || c == '§' || c == 'v' || c == 'Ø' || c == 'ü');
                    Some(if odd { "•".to_string() } else { c.to_string() })
                }
                Some(b) if b.name == "buAutoNum" => {
                    counters[lvl] = counters[lvl].max(b.num("startAt").unwrap_or(1.) as i64 - 1) + 1;
                    let t = b.attr("type").unwrap_or("arabicPeriod");
                    let f = if t.starts_with("alphaLc") { "lowerLetter" } else if t.starts_with("alphaUc") { "upperLetter" } else if t.starts_with("romanLc") { "lowerRoman" } else if t.starts_with("romanUc") { "upperRoman" } else { "decimal" };
                    Some(format!("{}{}", ordinal(counters[lvl], f), if t.ends_with("ParenR") { ")" } else { "." }))
                }
                Some(b) if b.name == "buBlip" => Some("•".into()),
                _ => None,
            };
            if mark.is_none() {
                counters[lvl] = 0;
            }
            for c in counters.iter_mut().skip(lvl + 1) {
                *c = 0;
            }
            out.push_str(&format!(
                "<p style=\"text-align:{align};line-height:{line};margin:{:.1}pt 0 {:.1}pt {:.1}px;text-indent:{:.1}px;font-size:{size:.1}pt\">",
                gap("spcBef").unwrap_or(0.),
                gap("spcAft").unwrap_or(0.),
                emu("marL"),
                emu("indent"),
            ));
            if let Some(m) = mark {
                let (css, _) = run_css(first);
                out.push_str(&format!("<span class=\"mark\" style=\"{css};min-width:{:.1}px\">{}</span>", -emu("indent"), esc(&m)));
            }
            for r in &runs {
                if r.name == "br" {
                    out.push_str("<br>");
                    continue;
                }
                let (css, _) = run_css(r);
                out.push_str(&format!("<span style=\"{css}\">{}</span>", esc(r.get("t").map_or("", |t| &t.text))));
            }
            if runs.is_empty() {
                out.push_str("<br>");
            }
            out.push_str("</p>");
        }
        out.push_str("</div>");
    }

    fn place(&self, x: &Node, f: Frame) -> Option<String> {
        let (o, e) = (x.get("off")?, x.get("ext")?);
        let (px, py) = (o.num("x")? / 9525. * f.sx + f.dx, o.num("y")? / 9525. * f.sy + f.dy);
        let (w, h) = (e.num("cx")? / 9525. * f.sx, e.num("cy")? / 9525. * f.sy);
        let mut t = String::new();
        if let Some(r) = x.num("rot").filter(|r| *r != 0.) {
            t += &format!("rotate({:.2}deg)", r / 60000.);
        }
        if x.attr("flipH") == Some("1") {
            t += " scaleX(-1)";
        }
        if x.attr("flipV") == Some("1") {
            t += " scaleY(-1)";
        }
        let t = if t.is_empty() { t } else { format!("transform:{t};") };
        Some(format!("left:{px:.1}px;top:{py:.1}px;width:{w:.1}px;height:{h:.1}px;{t}"))
    }

    /// `decor`: đang vẽ nền của bố cục/trang chủ, bỏ qua khung giữ chỗ.
    fn tree(&self, tree: &Node, f: Frame, rels: &Rels, decor: bool, out: &mut String) {
        for n in &tree.kids {
            let n = if n.name == "AlternateContent" {
                match n.at("Fallback").or(n.get("Choice")).and_then(|c| c.kids.first()) {
                    Some(k) => k,
                    None => continue,
                }
            } else {
                n
            };
            let hidden = n.kids.iter().find(|k| k.name.starts_with("nv")).and_then(|v| v.get("cNvPr")).is_some_and(|c| c.attr("hidden") == Some("1"));
            if hidden || (decor && ph(n).is_some()) {
                continue;
            }
            match n.name.as_str() {
                "grpSp" => {
                    let Some(x) = n.at("grpSpPr/xfrm") else {
                        self.tree(n, f, rels, decor, out);
                        continue;
                    };
                    let v = |k: &str, a: &str| x.get(k).and_then(|n| n.num(a)).unwrap_or(0.) / 9525.;
                    let (kx, ky) = (v("ext", "cx") / v("chExt", "cx").max(0.01), v("ext", "cy") / v("chExt", "cy").max(0.01));
                    let g = Frame {
                        sx: f.sx * kx,
                        sy: f.sy * ky,
                        dx: f.dx + f.sx * (v("off", "x") - v("chOff", "x") * kx),
                        dy: f.dy + f.sy * (v("off", "y") - v("chOff", "y") * ky),
                    };
                    self.tree(n, g, rels, decor, out);
                }
                "sp" | "cxnSp" => {
                    let inherit = self.inherited(n);
                    let pr = n.get("spPr").unwrap_or(&EMPTY);
                    let x = pr.get("xfrm").or_else(|| inherit.iter().find_map(|i| i.at("spPr/xfrm")));
                    let Some(pos) = x.and_then(|x| self.place(x, f)) else { continue };
                    let style = n.get("style");
                    let fill = self
                        .fill(pr, rels)
                        .or_else(|| inherit.iter().find_map(|i| self.fill(i.get("spPr")?, rels)))
                        .or_else(|| {
                            let r = style?.get("fillRef").filter(|r| r.num("idx") != Some(0.))?;
                            self.color(r).map(|c| format!("background:{};", c.css()))
                        })
                        .unwrap_or_default();
                    let ext = x.and_then(|x| x.get("ext"));
                    let side = ext.map_or(0., |e| e.num("cx").unwrap_or(0.).min(e.num("cy").unwrap_or(0.))) / 9525. * f.sx.min(f.sy);
                    let geom = pr.get("prstGeom").and_then(|g| g.attr("prst")).unwrap_or("rect");
                    let line = self.line(pr, style);
                    let round = match geom {
                        "ellipse" => "border-radius:50%;".to_string(),
                        "roundRect" | "round2SameRect" | "flowChartAlternateProcess" => {
                            let adj = pr.find("gd").and_then(|g| g.attr("fmla")?.strip_prefix("val ")?.parse::<f64>().ok()).unwrap_or(16667.);
                            format!("border-radius:{:.1}px;", side * adj / 100_000.)
                        }
                        "flowChartTerminator" => "border-radius:999px;".into(),
                        "triangle" => "clip-path:polygon(50% 0,100% 100%,0 100%);".into(),
                        "rtTriangle" => "clip-path:polygon(0 0,100% 100%,0 100%);".into(),
                        "diamond" => "clip-path:polygon(50% 0,100% 50%,50% 100%,0 50%);".into(),
                        "parallelogram" => "clip-path:polygon(20% 0,100% 0,80% 100%,0 100%);".into(),
                        "hexagon" => "clip-path:polygon(20% 0,80% 0,100% 50%,80% 100%,20% 100%,0 50%);".into(),
                        "chevron" => "clip-path:polygon(0 0,75% 0,100% 50%,75% 100%,0 100%,25% 50%);".into(),
                        "homePlate" => "clip-path:polygon(0 0,80% 0,100% 50%,80% 100%,0 100%);".into(),
                        "rightArrow" => "clip-path:polygon(0 25%,60% 25%,60% 0,100% 50%,60% 100%,60% 75%,0 75%);".into(),
                        _ => String::new(),
                    };
                    // Hình vẽ tự do không dựng được chính xác: chỉ giữ chữ, bỏ mảng màu sai hình.
                    let custom = pr.get("custGeom").is_some();
                    let (fill, line) = if custom && n.at("txBody").is_none() { (String::new(), String::new()) } else { (fill, line) };
                    let (bg, img) = match fill.strip_prefix('\u{2}') {
                        Some(p) => (String::new(), Some(p.trim_end_matches('\u{2}').to_string())),
                        None => (fill, None),
                    };
                    let straight = n.name == "cxnSp" || geom == "line";
                    out.push_str(&format!("<div class=\"el{}\" style=\"{pos}{}\">", if straight { " ln" } else { "" }, if straight { String::new() } else { format!("{bg}{line}{round}") }));
                    if straight {
                        let c = line.split(' ').nth(2).unwrap_or("#888").trim_end_matches(';').to_string();
                        out.push_str(&format!("<svg preserveAspectRatio=\"none\" viewBox=\"0 0 100 100\"><path d=\"M0 0L100 100\" stroke=\"{c}\" vector-effect=\"non-scaling-stroke\" stroke-width=\"1.5\"/></svg>"));
                    }
                    if let Some(p) = img {
                        out.push_str(&format!("<img class=\"cover\" data-part=\"{p}\" alt=\"\">"));
                    }
                    if let Some(b) = n.get("txBody") {
                        self.text(n, b, &inherit, rels, out);
                    }
                    out.push_str("</div>");
                }
                "pic" => {
                    let inherit = self.inherited(n);
                    let pr = n.get("spPr").unwrap_or(&EMPTY);
                    let x = pr.get("xfrm").or_else(|| inherit.iter().find_map(|i| i.at("spPr/xfrm")));
                    let (Some(pos), Some(b)) = (x.and_then(|x| self.place(x, f)), n.get("blipFill")) else { continue };
                    let Some(part) = b.get("blip").and_then(|b| b.any("embed")).and_then(|i| rels.get(i)) else { continue };
                    let round = match pr.get("prstGeom").and_then(|g| g.attr("prst")) {
                        Some("ellipse") => "border-radius:50%;",
                        Some("roundRect") => "border-radius:8%;",
                        _ => "",
                    };
                    // Phần ảnh bị cắt: phóng ảnh lớn hơn khung rồi giấu phần thừa.
                    let c = |k: &str| b.get("srcRect").and_then(|r| r.num(k)).unwrap_or(0.) / 100_000.;
                    let (l, t, r, bt) = (c("l"), c("t"), c("r"), c("b"));
                    let (kw, kh) = (1. / (1. - l - r).max(0.02), 1. / (1. - t - bt).max(0.02));
                    out.push_str(&format!(
                        "<div class=\"el\" style=\"{pos}{round}{}overflow:hidden\"><img data-part=\"{}\" alt=\"\" style=\"position:absolute;width:{:.2}%;height:{:.2}%;left:{:.2}%;top:{:.2}%\"></div>",
                        self.line(pr, None),
                        esc(part),
                        kw * 100.,
                        kh * 100.,
                        -l * kw * 100.,
                        -t * kh * 100.
                    ));
                }
                "graphicFrame" => {
                    let Some(pos) = n.get("xfrm").and_then(|x| self.place(x, f)) else { continue };
                    if let Some(t) = n.find("tbl") {
                        out.push_str(&format!("<div class=\"el\" style=\"{pos}\">"));
                        self.table(t, rels, out);
                        out.push_str("</div>");
                    } else {
                        let what = if n.find("chart").is_some() { tr("Biểu đồ", "Chart") } else { tr("Đối tượng nhúng", "Embedded object") };
                        out.push_str(&format!("<div class=\"el ghost\" style=\"{pos}\">{what}</div>"));
                    }
                }
                _ => {}
            }
        }
    }

    fn table(&self, t: &Node, rels: &Rels, out: &mut String) {
        out.push_str("<table class=\"pt\"><colgroup>");
        for c in t.get("tblGrid").unwrap_or(&EMPTY).all("gridCol") {
            out.push_str(&format!("<col style=\"width:{:.1}px\">", c.num("w").unwrap_or(0.) / 9525.));
        }
        out.push_str("</colgroup>");
        let head = t.get("tblPr").is_some_and(|p| p.attr("firstRow") == Some("1"));
        for (i, r) in t.all("tr").enumerate() {
            out.push_str(&format!("<tr style=\"height:{:.1}px\">", r.num("h").unwrap_or(0.) / 9525.));
            for c in r.all("tc") {
                if c.attr("hMerge") == Some("1") || c.attr("vMerge") == Some("1") {
                    continue;
                }
                let pr = c.get("tcPr").unwrap_or(&EMPTY);
                let own = self.fill(pr, rels).filter(|f| !f.starts_with('\u{2}'));
                let css = own.unwrap_or_else(|| {
                    // Kiểu bảng mặc định của PowerPoint: dòng đầu tô màu nhấn 1.
                    let a = self.theme.colors.get("accent1").copied();
                    match a {
                        Some(a) if head && i == 0 => format!("background:{};color:#fff;", a.css()),
                        Some(a) if i % 2 == 1 => format!("background:{};", a.tint(0.8).css()),
                        Some(a) => format!("background:{};", a.tint(0.9).css()),
                        None => String::new(),
                    }
                });
                let span = |k: &str, h: &str| c.attr(k).map_or(String::new(), |v| format!(" {h}=\"{}\"", css_font(v)));
                out.push_str(&format!("<td{}{} style=\"{css}\">", span("gridSpan", "colspan"), span("rowSpan", "rowspan")));
                if let Some(b) = c.get("txBody") {
                    self.text(&EMPTY, b, &[], rels, out);
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
    }
}

/// HTML của slide thứ `i` (từ 0).
pub fn slide(path: &str, i: usize) -> Result<Value, String> {
    let z = &mut zipx::open(path)?;
    let d = deck(z)?;
    let part = d.slides.get(i).ok_or(tr("Không có slide này", "No such slide"))?;
    let x = load(z, part);
    let rels = zipx::rels(z, part);
    let by = |r: &Rels, dir: &str| r.values().find(|v| v.contains(dir)).cloned().unwrap_or_default();
    let lp = by(&rels, "/slideLayouts/");
    let (layout, lrels) = (load(z, &lp), zipx::rels(z, &lp));
    let mp = by(&lrels, "/slideMasters/");
    let (master, mrels) = (load(z, &mp), zipx::rels(z, &mp));
    let theme = Theme::parse(&load(z, &by(&mrels, "/theme/")));
    let map = x.at("clrMapOvr/overrideClrMapping").or(layout.at("clrMapOvr/overrideClrMapping")).or(master.get("clrMap")).cloned();
    let s = Slide { theme, map, layout, master, deck: &d };
    let mut out = String::new();
    let mut bg = None;
    for (n, r) in [(&x, &rels), (&s.layout, &lrels), (&s.master, &mrels)] {
        if let Some(b) = n.at("cSld/bg") {
            bg = b.get("bgPr").and_then(|p| s.fill(p, r)).or_else(|| Some(format!("background:{};", s.color(b.get("bgRef")?)?.css())));
            if bg.is_some() {
                break;
            }
        }
    }
    let bg = bg.unwrap_or_default();
    let (css, img) = match bg.strip_prefix('\u{2}') {
        Some(p) => ("", Some(p.trim_end_matches('\u{2}'))),
        None => (bg.as_str(), None),
    };
    out.push_str(&format!("<div class=\"slide\" style=\"width:{:.0}px;height:{:.0}px;{css}\">", d.w, d.h));
    if let Some(p) = img {
        out.push_str(&format!("<img class=\"cover\" data-part=\"{p}\" alt=\"\">"));
    }
    let id = Frame { sx: 1., sy: 1., dx: 0., dy: 0. };
    let shows = |n: &Node| n.attr("showMasterSp") != Some("0");
    if shows(&x) {
        if shows(&s.layout) {
            if let Some(t) = s.master.at("cSld/spTree") {
                s.tree(t, id, &mrels, true, &mut out);
            }
        }
        if let Some(t) = s.layout.at("cSld/spTree") {
            s.tree(t, id, &lrels, true, &mut out);
        }
    }
    if let Some(t) = x.at("cSld/spTree") {
        s.tree(t, id, &rels, false, &mut out);
    }
    out.push_str("</div>");
    Ok(json!({"html": out}))
}
