//! Màu trong file Office: bảng màu chủ đề và các phép biến đổi sáng/tối.
use super::xml::Node;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub [f64; 3], pub f64);

impl Rgba {
    pub fn hex(s: &str) -> Option<Rgba> {
        let s = s.trim_start_matches('#');
        // Excel ghi ARGB 8 số; kênh alpha ở đó luôn vô nghĩa.
        let s = if s.len() == 8 { &s[2..] } else { s };
        let n = (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok())??;
        Some(Rgba([n >> 16, n >> 8 & 255, n & 255].map(|v| v as f64 / 255.), 1.))
    }
    pub fn css(&self) -> String {
        let [r, g, b] = self.0.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        if self.1 >= 1. { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("rgba({r},{g},{b},{:.3})", self.1) }
    }
    pub fn luma(&self) -> f64 {
        self.0[0] * 0.3 + self.0[1] * 0.59 + self.0[2] * 0.11
    }
    fn hsl(&self) -> [f64; 3] {
        let [r, g, b] = self.0;
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let (l, d) = ((mx + mn) / 2., mx - mn);
        if d < 1e-9 {
            return [0., 0., l];
        }
        let s = if l > 0.5 { d / (2. - mx - mn) } else { d / (mx + mn) };
        let h = if mx == r {
            (g - b) / d + if g < b { 6. } else { 0. }
        } else if mx == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
        [h / 6., s, l]
    }
    fn from_hsl([h, s, l]: [f64; 3], a: f64) -> Rgba {
        let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
        let p = 2. * l - q;
        let f = |t: f64| {
            let t = t.rem_euclid(1.);
            if t < 1. / 6. {
                p + (q - p) * 6. * t
            } else if t < 0.5 {
                q
            } else if t < 2. / 3. {
                p + (q - p) * (2. / 3. - t) * 6.
            } else {
                p
            }
        };
        Rgba([f(h + 1. / 3.), f(h), f(h - 1. / 3.)], a)
    }
    /// `tint` của Excel: âm là tối đi, dương là sáng lên.
    pub fn tint(self, t: f64) -> Rgba {
        let [h, s, l] = self.hsl();
        Rgba::from_hsl([h, s, if t < 0. { l * (1. + t) } else { l * (1. - t) + t }], self.1)
    }
}

#[derive(Default)]
pub struct Theme {
    pub colors: HashMap<String, Rgba>,
    pub major: String,
    pub minor: String,
}

impl Theme {
    pub fn parse(x: &Node) -> Theme {
        let mut t = Theme::default();
        if let Some(s) = x.find("clrScheme") {
            for k in &s.kids {
                let v = k.kids.first().and_then(|c| c.attr("lastClr").or(c.attr("val"))).and_then(Rgba::hex);
                t.colors.extend(v.map(|v| (k.name.clone(), v)));
            }
        }
        let font = |n: &str| x.find(n).and_then(|f| f.at("latin")).and_then(|l| l.attr("typeface")).unwrap_or("").to_string();
        t.major = font("majorFont");
        t.minor = font("minorFont");
        t
    }

    /// Màu của `srgbClr`, `schemeClr`... nằm ngay trong `n`. `map` là clrMap của slide.
    pub fn pick(&self, n: &Node, map: Option<&Node>) -> Option<Rgba> {
        n.kids.iter().find_map(|c| {
            let val = c.attr("val").unwrap_or("");
            let mut v = match c.name.as_str() {
                "srgbClr" => Rgba::hex(val)?,
                "sysClr" => Rgba::hex(c.attr("lastClr")?)?,
                "schemeClr" => {
                    let k = map.and_then(|m| m.attr(val)).unwrap_or(match val {
                        "tx1" => "dk1",
                        "tx2" => "dk2",
                        "bg1" => "lt1",
                        "bg2" => "lt2",
                        v => v,
                    });
                    *self.colors.get(k)?
                }
                "prstClr" => match val {
                    "white" => Rgba([1.; 3], 1.),
                    "red" => Rgba([1., 0., 0.], 1.),
                    "blue" => Rgba([0., 0., 1.], 1.),
                    "green" => Rgba([0., 0.5, 0.], 1.),
                    "yellow" => Rgba([1., 1., 0.], 1.),
                    _ => Rgba([0.; 3], 1.),
                },
                "scrgbClr" => Rgba(["r", "g", "b"].map(|k| c.num(k).unwrap_or(0.) / 100_000.), 1.),
                _ => return None,
            };
            for m in &c.kids {
                let k = m.num("val").unwrap_or(100_000.) / 100_000.;
                match m.name.as_str() {
                    "alpha" => v.1 *= k,
                    "lumMod" | "lumOff" => {
                        let [h, s, l] = v.hsl();
                        let l = if m.name == "lumMod" { l * k } else { l + k };
                        v = Rgba::from_hsl([h, s, l.clamp(0., 1.)], v.1);
                    }
                    "satMod" => {
                        let [h, s, l] = v.hsl();
                        v = Rgba::from_hsl([h, (s * k).min(1.), l], v.1);
                    }
                    "shade" => v.0 = v.0.map(|x| x * k),
                    "tint" => v.0 = v.0.map(|x| 1. - (1. - x) * k),
                    _ => {}
                }
            }
            Some(v)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn theme_math() {
        let blue = Rgba::hex("FF4472C4").unwrap();
        assert_eq!(blue.css(), "#4472c4");
        // Excel hiển thị "Accent 1, Lighter 80%" là #D9E1F2 (hoặc lệch 1 đơn vị).
        let near = |a: String, b: &str| {
            let (a, b) = (Rgba::hex(&a).unwrap(), Rgba::hex(b).unwrap());
            a.0.iter().zip(b.0).all(|(x, y)| (x - y).abs() < 0.012)
        };
        assert!(near(blue.tint(0.8).css(), "D9E1F2"), "{}", blue.tint(0.8).css());
        assert!(near(blue.tint(-0.25).css(), "305496"), "{}", blue.tint(-0.25).css());
    }
}
