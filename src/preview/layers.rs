//! Ghép ảnh từ các layer của file Photoshop, dùng khi file được lưu không kèm ảnh gộp.
//! Có: nhóm, độ mờ, chế độ hoà trộn, mặt nạ, layer cắt theo layer dưới, layer màu trơn và hình vẽ.
//! Chưa có: hiệu ứng layer (bóng, viền...) và layer chỉnh màu.
use crate::lang::tr;
use super::Pixels;
use super::psd::{self, Header, R, num};
use rayon::prelude::*;
use std::io::{self, Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

/// Trong PSB, các khối này ghi độ dài bằng 8 byte.
pub fn long_key(k: &[u8; 4]) -> bool {
    matches!(
        k,
        b"LMsk" | b"Lr16" | b"Lr32" | b"Layr" | b"Mt16" | b"Mt32" | b"Mtrn" | b"Alph" | b"FMsk" | b"lnk2" | b"FEid" | b"FXid" | b"PxSD"
    )
}

/// Trái, trên, phải, dưới; có thể nằm ngoài khung ảnh.
#[derive(Clone, Copy, Default, Debug)]
struct Area {
    l: i64,
    t: i64,
    r: i64,
    b: i64,
}

impl Area {
    fn read(r: &mut R) -> io::Result<Area> {
        let mut n = || num(r, 4).map(|v| v as u32 as i32 as i64);
        let (t, l, b, rr) = (n()?, n()?, n()?, n()?);
        Ok(Area { l, t, r: rr, b })
    }
    fn w(&self) -> usize {
        (self.r - self.l).max(0) as usize
    }
    fn h(&self) -> usize {
        (self.b - self.t).max(0) as usize
    }
}

#[derive(Default)]
struct Layer {
    area: Area,
    /// (số hiệu kênh, vị trí trong file, độ dài)
    chans: Vec<(i16, u64, u64)>,
    blend: [u8; 4],
    alpha: f32,
    clip: bool,
    hidden: bool,
    /// 1, 2: đầu nhóm; 3: đáy nhóm.
    section: u32,
    mask: Option<(Area, u8)>,
    fill: Option<Fill>,
    shape: Option<Vec<Vec<[f32; 2]>>>,
}

enum Fill {
    Solid([f32; 3]),
    /// (vị trí 0..1, màu)..., góc tính bằng radian
    Blend(Vec<(f32, [f32; 3])>, f32),
}

struct Node {
    layer: usize,
    /// Từ dưới lên trên.
    kids: Option<Vec<Node>>,
}

/// Mặt vẽ: đỏ, lục, lam, đục; từ 0 tới 1, màu chưa nhân với độ đục.
#[derive(Clone)]
struct Sheet {
    w: usize,
    px: Vec<[f32; 4]>,
}

// ---------- Đọc danh sách layer ----------

fn records(r: &mut R, hd: &Header) -> io::Result<Vec<Layer>> {
    let wide = if hd.big { 8 } else { 4 };
    let count = (num(r, 2)? as u16 as i16).unsigned_abs() as usize;
    let mut v = Vec::with_capacity(count);
    for _ in 0..count {
        let mut l = Layer { area: Area::read(r)?, ..Default::default() };
        for _ in 0..num(r, 2)?.min(60) {
            let id = num(r, 2)? as u16 as i16;
            l.chans.push((id, 0, num(r, wide)?));
        }
        num(r, 4)?;
        l.blend = (num(r, 4)? as u32).to_be_bytes();
        l.alpha = num(r, 1)? as f32 / 255.;
        l.clip = num(r, 1)? != 0;
        l.hidden = num(r, 1)? & 2 != 0;
        num(r, 1)?;
        let end = num(r, 4)? + r.stream_position()?;
        // Mặt nạ.
        let n = num(r, 4)?;
        let next = r.stream_position()? + n;
        if n >= 18 {
            let a = Area::read(r)?;
            let outside = num(r, 1)? as u8;
            if num(r, 1)? & 2 == 0 {
                l.mask = Some((a, outside));
            }
        }
        r.seek(SeekFrom::Start(next))?;
        let n = num(r, 4)?;
        r.seek_relative(n as i64)?;
        let n = num(r, 1)?;
        r.seek_relative((n + 4 & !3) as i64 - 1)?;
        while r.stream_position()? + 12 <= end {
            num(r, 4)?;
            let key = (num(r, 4)? as u32).to_be_bytes();
            let n = num(r, if hd.big && long_key(&key) { 8 } else { 4 })?;
            let next = r.stream_position()? + n;
            if next > end {
                break;
            }
            let body = |r: &mut R| -> io::Result<Vec<u8>> {
                let mut b = vec![0; n.min(4 << 20) as usize];
                r.read_exact(&mut b)?;
                Ok(b)
            };
            match &key {
                b"lsct" | b"lsdk" if n >= 4 => {
                    l.section = num(r, 4)? as u32;
                    if n >= 12 {
                        num(r, 4)?;
                        l.blend = (num(r, 4)? as u32).to_be_bytes();
                    }
                }
                b"iOpa" if n >= 1 => l.alpha *= num(r, 1)? as f32 / 255.,
                b"SoCo" => l.fill = colors(&body(r)?).first().map(|c| Fill::Solid(c.1)),
                b"GdFl" => l.fill = gradient(&body(r)?),
                b"vmsk" | b"vsms" => l.shape = outline(&body(r)?, hd),
                _ => {}
            }
            r.seek(SeekFrom::Start(next))?;
        }
        r.seek(SeekFrom::Start(end))?;
        v.push(l);
    }
    // Dữ liệu ảnh của mọi kênh nằm nối tiếp ngay sau danh sách.
    let mut at = r.stream_position()?;
    for l in &mut v {
        for c in &mut l.chans {
            c.1 = at;
            at += c.2;
        }
    }
    Ok(v)
}

fn layers(r: &mut R, hd: &Header) -> io::Result<Vec<Layer>> {
    for _ in 0..2 {
        let n = num(r, 4)?;
        r.seek_relative(n as i64)?;
    }
    let wide = if hd.big { 8 } else { 4 };
    let end = num(r, wide)? + r.stream_position()?;
    if num(r, wide)? > 0 {
        return records(r, hd);
    }
    // Ảnh 16 và 32 bit để danh sách layer trong một khối riêng phía sau.
    let n = num(r, 4)?;
    r.seek_relative(n as i64)?;
    while r.stream_position()? + 12 < end {
        num(r, 4)?;
        let key = (num(r, 4)? as u32).to_be_bytes();
        let n = num(r, if hd.big && long_key(&key) { 8 } else { 4 })?;
        if matches!(&key, b"Lr16" | b"Lr32" | b"Layr") && n > 2 {
            return records(r, hd);
        }
        r.seek_relative((n + 3 & !3) as i64)?;
    }
    Ok(Vec::new())
}

/// Các màu ghi trong khối mô tả của Photoshop: (vị trí ngay sau màu, màu).
fn colors(b: &[u8]) -> Vec<(usize, [f32; 3])> {
    let real = |key: &[u8], from: usize| {
        let i = from + memchr::memmem::find(b.get(from..from + 400).unwrap_or(&b[from.min(b.len())..]), key)? + key.len();
        Some((i + 8, f64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?) as f32))
    };
    memchr::memmem::find_iter(b, b"Rd  doub")
        .filter_map(|i| {
            let (_, r) = real(b"Rd  doub", i)?;
            let (_, g) = real(b"Grn doub", i)?;
            let (end, bl) = real(b"Bl  doub", i)?;
            Some((end, [r / 255., g / 255., bl / 255.]))
        })
        .collect()
}

fn gradient(b: &[u8]) -> Option<Fill> {
    let mut stops: Vec<(f32, [f32; 3])> = colors(b)
        .into_iter()
        .filter_map(|(end, c)| {
            let tag = b"Lctnlong";
            let i = end + memchr::memmem::find(b.get(end..(end + 120).min(b.len()))?, tag)? + tag.len();
            Some((u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as f32 / 4096., c))
        })
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let tag = b"AnglUntF#Ang";
    let angle = memchr::memmem::find(b, tag).and_then(|i| Some(f64::from_be_bytes(b.get(i + 12..i + 20)?.try_into().ok()?))).unwrap_or(90.);
    (!stops.is_empty()).then(|| Fill::Blend(stops, angle.to_radians() as f32))
}

/// Đường viền của hình vẽ, đã chia nhỏ thành đoạn thẳng, tính theo điểm ảnh.
fn outline(b: &[u8], hd: &Header) -> Option<Vec<Vec<[f32; 2]>>> {
    if b.len() < 8 || b[7] & 4 != 0 {
        return None;
    }
    let (w, h) = (hd.w as f32, hd.h as f32);
    // Mỗi điểm: tay nắm vào, neo, tay nắm ra.
    let mut paths: Vec<(bool, Vec<[[f32; 2]; 3]>)> = Vec::new();
    for rec in b[8..].chunks_exact(26) {
        match rec[1] {
            0 | 3 => paths.push((rec[1] == 0, Vec::new())),
            1 | 2 | 4 | 5 => {
                let at = |i: usize| i32::from_be_bytes(rec[2 + i * 4..6 + i * 4].try_into().unwrap()) as f32 / (1 << 24) as f32;
                let p = [[at(1) * w, at(0) * h], [at(3) * w, at(2) * h], [at(5) * w, at(4) * h]];
                paths.last_mut()?.1.push(p);
            }
            _ => {}
        }
    }
    let lines: Vec<Vec<[f32; 2]>> = paths
        .into_iter()
        .filter(|p| p.1.len() > 1)
        .map(|(_, k)| {
            let mut out = Vec::new();
            for i in 0..k.len() {
                let (a, b) = (k[i], k[(i + 1) % k.len()]);
                for s in 0..16 {
                    let t = s as f32 / 16.;
                    let u = 1. - t;
                    let f = |j: usize| u * u * u * a[1][j] + 3. * u * u * t * a[2][j] + 3. * u * t * t * b[0][j] + t * t * t * b[1][j];
                    out.push([f(0), f(1)]);
                }
            }
            out
        })
        .collect();
    (!lines.is_empty()).then_some(lines)
}

/// Dựng cây nhóm từ danh sách phẳng (dưới lên trên).
fn tree(v: &[Layer]) -> Vec<Node> {
    let mut stack: Vec<Vec<Node>> = vec![Vec::new()];
    for (i, l) in v.iter().enumerate() {
        match l.section {
            3 => stack.push(Vec::new()),
            1 | 2 => {
                let kids = if stack.len() > 1 { stack.pop().unwrap() } else { Vec::new() };
                stack.last_mut().unwrap().push(Node { layer: i, kids: Some(kids) });
            }
            _ => stack.last_mut().unwrap().push(Node { layer: i, kids: None }),
        }
    }
    // File hỏng có thể thiếu đầu nhóm: vẫn vẽ phần đã đọc được.
    stack.into_iter().flatten().collect()
}

// ---------- Đọc điểm ảnh ----------

/// Một kênh, mỗi điểm một byte.
fn channel(r: &mut R, hd: &Header, a: Area, at: u64, len: u64) -> io::Result<Vec<u8>> {
    let (w, h) = (a.w(), a.h());
    let bad = || io::Error::new(io::ErrorKind::InvalidData, tr("layer hỏng", "damaged layer"));
    if len < 2 || w * h == 0 || w * h > 900_000_000 || hd.depth == 1 {
        return Err(bad());
    }
    r.seek(SeekFrom::Start(at))?;
    let packing = num(r, 2)?;
    let mut raw = Vec::new();
    r.take(len - 2).read_to_end(&mut raw)?;
    let row = w * hd.depth / 8;
    let mut out = vec![0u8; w * h];
    let put = |line: &[u8], out: &mut [u8]| {
        if hd.depth == 8 { out.copy_from_slice(line) } else { out.iter_mut().enumerate().for_each(|(x, o)| *o = psd::sample(line, x, hd.depth)) }
    };
    match packing {
        0 => raw.chunks_exact(row).zip(out.chunks_exact_mut(w)).for_each(|(l, o)| put(l, o)),
        1 => {
            let cell = if hd.big { 4 } else { 2 };
            let (sizes, mut data) = raw.split_at_checked(h * cell).ok_or_else(bad)?;
            let mut line = vec![0; row];
            for (c, o) in sizes.chunks_exact(cell).zip(out.chunks_exact_mut(w)) {
                let n = c.iter().fold(0usize, |n, &b| n << 8 | b as usize);
                let (now, rest) = data.split_at(n.min(data.len()));
                data = rest;
                line.fill(0);
                psd::unpack(now, &mut line);
                put(&line, o);
            }
        }
        2 | 3 => {
            let mut z = flate2::read::ZlibDecoder::new(&raw[..]);
            let mut line = vec![0; row];
            for o in out.chunks_exact_mut(w) {
                if z.read_exact(&mut line).is_err() {
                    break;
                }
                if packing == 3 {
                    psd::unpredict(&mut line, w, hd.depth);
                }
                put(&line, o);
            }
        }
        _ => return Err(bad()),
    }
    Ok(out)
}

struct Work<'a> {
    r: R,
    hd: &'a Header,
    layers: &'a [Layer],
    step: usize,
    w: usize,
    h: usize,
    palette: Vec<u8>,
    until: Instant,
}

impl Work<'_> {
    fn blank(&self) -> Sheet {
        Sheet { w: self.w, px: vec![[0.; 4]; self.w * self.h] }
    }

    /// Ảnh của một layer trên khung đã thu nhỏ, đã tính mặt nạ, chưa tính độ mờ.
    fn draw(&mut self, l: &Layer) -> Option<Sheet> {
        let inks = psd::inks(self.hd.mode);
        let mut s = self.blank();
        let find = |id: i16| l.chans.iter().find(|c| c.0 == id && c.2 > 2);
        let solid = l.area.w() * l.area.h() > 0 && (0..inks).all(|i| find(i as i16).is_some());
        let step = self.step as i64;
        if solid {
            let planes: Vec<Vec<u8>> = (0..inks).map_while(|i| find(i as i16).and_then(|c| channel(&mut self.r, self.hd, l.area, c.1, c.2).ok())).collect();
            if planes.len() < inks {
                return None;
            }
            let alpha = find(-1).and_then(|c| channel(&mut self.r, self.hd, l.area, c.1, c.2).ok());
            let (a, lw, mode, palette) = (l.area, l.area.w(), self.hd.mode, &self.palette);
            s.px.par_chunks_mut(self.w).enumerate().for_each(|(sy, line)| {
                let (y0, y1) = ((sy as i64 * step).max(a.t), ((sy as i64 + 1) * step).min(a.b));
                if y0 >= y1 {
                    return;
                }
                for (sx, o) in line.iter_mut().enumerate() {
                    let (x0, x1) = ((sx as i64 * step).max(a.l), ((sx as i64 + 1) * step).min(a.r));
                    if x0 >= x1 {
                        continue;
                    }
                    // Trung bình các điểm trong ô, điểm càng đục càng nặng.
                    let (mut sum, mut weight) = ([0f32; 4], 0f32);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let i = (y - a.t) as usize * lw + (x - a.l) as usize;
                            let k = alpha.as_ref().map_or(255, |v| v[i]) as f32;
                            weight += k;
                            for (c, p) in planes.iter().enumerate() {
                                sum[c] += p[i] as f32 * k;
                            }
                        }
                    }
                    if weight > 0. {
                        let rgb = psd::paint(mode, sum.map(|v| (v / weight).round() as u8), palette);
                        *o = [rgb[0] as f32 / 255., rgb[1] as f32 / 255., rgb[2] as f32 / 255., weight / 255. / (step * step) as f32];
                    }
                }
            });
        } else if let Some(f) = &l.fill {
            self.pour(&mut s, f, l.shape.as_deref());
        } else {
            return None;
        }
        self.mask(&mut s, l);
        Some(s)
    }

    /// Đổ màu trơn hoặc dải màu vào trong đường viền (không có đường viền thì cả khung).
    fn pour(&self, s: &mut Sheet, f: &Fill, shape: Option<&[Vec<[f32; 2]>]>) {
        let (w, h, k) = (self.w, self.h, self.step as f32);
        let cover = shape.map(|p| cover(p, w, h, k));
        s.px.par_iter_mut().enumerate().for_each(|(i, o)| {
            let a = cover.as_ref().map_or(1., |c| c[i]);
            let c = match f {
                Fill::Solid(c) => *c,
                Fill::Blend(stops, angle) => {
                    let (x, y) = ((i % w) as f32 / w as f32 - 0.5, 0.5 - (i / w) as f32 / h as f32);
                    let t = 0.5 + (x * angle.cos() + y * angle.sin()) / (angle.cos().abs() + angle.sin().abs());
                    let n = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1);
                    let (a, b) = (stops[n.saturating_sub(1)], stops[n]);
                    let m = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0., 1.) } else { 1. };
                    [0, 1, 2].map(|j| a.1[j] + (b.1[j] - a.1[j]) * m)
                }
            };
            *o = [c[0], c[1], c[2], a];
        });
    }

    fn mask(&mut self, s: &mut Sheet, l: &Layer) {
        let Some((a, outside)) = l.mask else { return };
        let data = l.chans.iter().find(|c| c.0 == -2).and_then(|c| channel(&mut self.r, self.hd, a, c.1, c.2).ok());
        let (step, w, mw) = (self.step as i64, self.w, a.w());
        s.px.par_chunks_mut(w).enumerate().for_each(|(sy, line)| {
            let y = sy as i64 * step + step / 2;
            for (sx, o) in line.iter_mut().enumerate() {
                let x = sx as i64 * step + step / 2;
                let inside = x >= a.l && x < a.r && y >= a.t && y < a.b;
                let v = match &data {
                    Some(d) if inside => d[(y - a.t) as usize * mw + (x - a.l) as usize],
                    _ => outside,
                };
                o[3] *= v as f32 / 255.;
            }
        });
    }

    /// Vẽ các nút lên `to`, từ dưới lên trên.
    fn stack(&mut self, nodes: &[Node], to: &mut Sheet) {
        let mut i = 0;
        while i < nodes.len() {
            let base = &self.layers[nodes[i].layer];
            // Các layer cắt theo layer này nằm liền ngay trên nó.
            let clipped = nodes[i + 1..].iter().take_while(|n| self.layers[n.layer].clip).count();
            let (own, upper) = (&nodes[i], &nodes[i + 1..i + 1 + clipped]);
            i += 1 + clipped;
            if base.hidden || base.alpha <= 0. || Instant::now() > self.until {
                continue;
            }
            let mut s = match &own.kids {
                // Nhóm thường: các layer bên trong trộn thẳng với phần ảnh bên dưới.
                Some(kids) if &base.blend == b"pass" && base.alpha >= 1. && base.mask.is_none() && upper.is_empty() => {
                    self.stack(kids, to);
                    continue;
                }
                Some(kids) => {
                    let mut s = self.blank();
                    self.stack(kids, &mut s);
                    self.mask(&mut s, base);
                    s
                }
                None => match self.draw(base) {
                    Some(s) => s,
                    None => continue,
                },
            };
            for n in upper {
                let l = &self.layers[n.layer];
                if l.hidden || l.alpha <= 0. {
                    continue;
                }
                let top = match &n.kids {
                    Some(kids) => {
                        let mut t = self.blank();
                        self.stack(kids, &mut t);
                        self.mask(&mut t, l);
                        Some(t)
                    }
                    None => self.draw(l),
                };
                if let Some(t) = top {
                    merge(&mut s, &t, &l.blend, l.alpha, true);
                }
            }
            merge(to, &s, &base.blend, base.alpha, false);
        }
    }
}

/// Phần được che của từng ô, theo luật chẵn lẻ, khử răng cưa 4 dòng con mỗi ô.
fn cover(paths: &[Vec<[f32; 2]>], w: usize, h: usize, scale: f32) -> Vec<f32> {
    const SUB: usize = 4;
    let mut out = vec![0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, line)| {
        for s in 0..SUB {
            let yy = (y as f32 + (s as f32 + 0.5) / SUB as f32) * scale;
            let mut xs: Vec<f32> = Vec::new();
            for p in paths {
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    if (a[1] <= yy) != (b[1] <= yy) {
                        xs.push((a[0] + (yy - a[1]) / (b[1] - a[1]) * (b[0] - a[0])) / scale);
                    }
                }
            }
            xs.sort_by(f32::total_cmp);
            for c in xs.chunks_exact(2) {
                let (l, r) = (c[0].clamp(0., w as f32), c[1].clamp(0., w as f32));
                for x in l as usize..(r.ceil() as usize).min(w) {
                    line[x] += ((r.min(x as f32 + 1.) - l.max(x as f32)).max(0.)) / SUB as f32;
                }
            }
        }
    });
    out
}

/// Trộn `top` lên `to`. `clip`: giữ nguyên độ đục của `to`.
fn merge(to: &mut Sheet, top: &Sheet, mode: &[u8; 4], alpha: f32, clip: bool) {
    let w = to.w;
    to.px.par_chunks_mut(w).zip(top.px.par_chunks(w)).for_each(|(d, s)| {
        for (d, s) in d.iter_mut().zip(s) {
            let (a, b) = (s[3] * alpha, d[3]);
            if a <= 0. || (clip && b <= 0.) {
                continue;
            }
            let (cs, cb) = ([s[0], s[1], s[2]], [d[0], d[1], d[2]]);
            let m = mix(mode, cb, cs);
            if clip {
                (0..3).for_each(|i| d[i] = cb[i] + (m[i] - cb[i]) * a);
            } else {
                let o = a + b - a * b;
                (0..3).for_each(|i| d[i] = ((1. - a) * b * cb[i] + (1. - b) * a * cs[i] + a * b * m[i]) / o);
                d[3] = o;
            }
        }
    });
}

fn luma(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn with_luma(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - luma(c);
    let c = c.map(|v| v + d);
    let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let l = luma(c);
    if lo < 0. {
        c.map(|v| l + (v - l) * l / (l - lo))
    } else if hi > 1. {
        c.map(|v| l + (v - l) * (1. - l) / (hi - l))
    } else {
        c
    }
}

fn spread(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn with_spread(c: [f32; 3], s: f32) -> [f32; 3] {
    let lo = c[0].min(c[1]).min(c[2]);
    let d = spread(c);
    if d <= 0. { [0.; 3] } else { c.map(|v| (v - lo) * s / d) }
}

/// Kết quả hoà trộn hai màu: `b` ở dưới, `s` ở trên.
fn mix(mode: &[u8; 4], b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])].map(|v| v.clamp(0., 1.));
    fn dodge(b: f32, s: f32) -> f32 {
        if b <= 0. { 0. } else if s >= 1. { 1. } else { (b / (1. - s)).min(1.) }
    }
    fn burn(b: f32, s: f32) -> f32 {
        if b >= 1. { 1. } else if s <= 0. { 0. } else { 1. - ((1. - b) / s).min(1.) }
    }
    fn hard(b: f32, s: f32) -> f32 {
        if s <= 0.5 { 2. * b * s } else { 1. - 2. * (1. - b) * (1. - s) }
    }
    fn vivid(b: f32, s: f32) -> f32 {
        if s <= 0.5 { burn(b, 2. * s) } else { dodge(b, 2. * s - 1.) }
    }
    match mode {
        b"mul " => each(|b, s| b * s),
        b"scrn" => each(|b, s| b + s - b * s),
        b"over" => each(|b, s| hard(s, b)),
        b"hLit" => each(hard),
        b"sLit" => each(|b, s| {
            if s <= 0.5 {
                b - (1. - 2. * s) * b * (1. - b)
            } else {
                let d = if b <= 0.25 { ((16. * b - 12.) * b + 4.) * b } else { b.sqrt() };
                b + (2. * s - 1.) * (d - b)
            }
        }),
        b"dark" => each(f32::min),
        b"lite" => each(f32::max),
        b"diff" => each(|b, s| (b - s).abs()),
        b"smud" => each(|b, s| b + s - 2. * b * s),
        b"div " => each(dodge),
        b"idiv" => each(burn),
        b"lddg" => each(|b, s| b + s),
        b"lbrn" => each(|b, s| b + s - 1.),
        b"vLit" => each(vivid),
        b"lLit" => each(|b, s| b + 2. * s - 1.),
        b"pLit" => each(|b, s| if s <= 0.5 { b.min(2. * s) } else { b.max(2. * s - 1.) }),
        b"hMix" => each(|b, s| if vivid(b, s) < 0.5 { 0. } else { 1. }),
        b"fsub" => each(|b, s| b - s),
        b"fdiv" => each(|b, s| if s <= 0. { 1. } else { b / s }),
        b"dkCl" => if luma(s) < luma(b) { s } else { b },
        b"lgCl" => if luma(s) > luma(b) { s } else { b },
        b"hue " => with_luma(with_spread(s, spread(b)), luma(b)),
        b"sat " => with_luma(with_spread(b, spread(s)), luma(b)),
        b"colr" => with_luma(s, luma(b)),
        b"lum " => with_luma(b, luma(s)),
        _ => s,
    }
}

/// Ảnh ghép từ các layer, cạnh dài không quá `max`.
pub fn compose(path: &str, max: usize) -> io::Result<Pixels> {
    // Nhóm luồng riêng, ưu tiên thấp: ghép file nặng không làm khựng chuột và các ứng dụng khác.
    static CREW: std::sync::LazyLock<Option<rayon::ThreadPool>> = std::sync::LazyLock::new(|| rayon::ThreadPoolBuilder::new().start_handler(|_| super::win::yielding()).build().ok());
    match &*CREW {
        Some(c) => c.install(|| flatten(path, max)),
        None => flatten(path, max),
    }
}

fn flatten(path: &str, max: usize) -> io::Result<Pixels> {
    let mut r = psd::open(path)?;
    let hd = psd::header(&mut r)?;
    let at = r.stream_position()?;
    let mut palette = vec![0; num(&mut r, 4)?.min(768) as usize];
    r.read_exact(&mut palette)?;
    r.seek(SeekFrom::Start(at))?;
    let layers = layers(&mut r, &hd)?;
    if layers.is_empty() {
        return Err(io::Error::new(io::ErrorKind::Unsupported, tr("File này không có ảnh gộp và cũng không có layer nào để ghép.", "This file has no merged image and no layers to combine.")));
    }
    // Mỗi nhóm lồng nhau cần một mặt vẽ riêng, nên giữ dưới khoảng 4 triệu điểm.
    let mut step = hd.w.max(hd.h).div_ceil(max.max(1)).max(1);
    while (hd.w / step) * (hd.h / step) > 4_400_000 {
        step += 1;
    }
    let (w, h) = (hd.w.div_ceil(step), hd.h.div_ceil(step));
    let nodes = tree(&layers);
    let mut work = Work { r, hd: &hd, layers: &layers, step, w, h, palette, until: Instant::now() + Duration::from_secs(20) };
    let mut s = work.blank();
    work.stack(&nodes, &mut s);
    let bgra = s.px.iter().flat_map(|p| [p[2], p[1], p[0], p[3]].map(|v| (v.clamp(0., 1.) * 255.).round() as u8)).collect();
    Ok(Pixels { w: w as u32, h: h as u32, bgra })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct L {
        name: &'static str,
        area: [i32; 4],
        px: Vec<[u8; 4]>,
        blend: &'static [u8; 4],
        alpha: u8,
        clip: u8,
        section: u32,
        mask: Option<([i32; 4], u8, Vec<u8>)>,
        packing: u16,
        fill: Option<[f64; 3]>,
    }

    fn l(area: [i32; 4], c: [u8; 4]) -> L {
        let n = ((area[2] - area[0]) * (area[3] - area[1])) as usize;
        L { name: "a", area, px: vec![c; n], blend: b"norm", alpha: 255, clip: 0, section: 0, mask: None, packing: 0, fill: None }
    }

    /// PSD có `layers` (dưới lên trên), không kèm ảnh gộp. `area` là trái, trên, phải, dưới.
    fn build(w: u32, h: u32, layers: &[L]) -> Vec<u8> {
        let mut f = b"8BPS\0\x01\0\0\0\0\0\0\0\x03".to_vec();
        f.extend(h.to_be_bytes());
        f.extend(w.to_be_bytes());
        f.extend([0, 8, 0, 3, 0, 0, 0, 0]);
        // Mục 1057: không có ảnh gộp thật.
        f.extend([0, 0, 0, 18]);
        f.extend(b"8BIM\x04\x21\0\0\0\0\0\x05\0\0\0\x01\0\0");
        let (mut rec, mut data) = ((layers.len() as i16).to_be_bytes().to_vec(), Vec::<u8>::new());
        let rect = |v: &mut Vec<u8>, a: [i32; 4]| [a[1], a[0], a[3], a[2]].iter().for_each(|n| v.extend(n.to_be_bytes()));
        for l in layers {
            rect(&mut rec, l.area);
            let mut chans: Vec<(i16, Vec<u8>)> = Vec::new();
            if l.fill.is_none() {
                for (id, c) in [(-1i16, 3), (0, 0), (1, 1), (2, 2)] {
                    let raw: Vec<u8> = l.px.iter().map(|p| p[c]).collect();
                    let w = (l.area[2] - l.area[0]) as usize;
                    let mut b = l.packing.to_be_bytes().to_vec();
                    match l.packing {
                        1 => {
                            let rows = raw.chunks(w.max(1));
                            rows.clone().for_each(|r| b.extend((r.len() as u16 + 1).to_be_bytes()));
                            rows.for_each(|r| { b.push(r.len() as u8 - 1); b.extend(r) });
                        }
                        2 => {
                            let mut z = flate2::write::ZlibEncoder::new(b, flate2::Compression::fast());
                            std::io::Write::write_all(&mut z, &raw).unwrap();
                            b = z.finish().unwrap();
                        }
                        _ => b.extend(raw),
                    }
                    chans.push((id, b));
                }
            }
            if let Some((_, _, m)) = &l.mask {
                chans.push((-2, [&[0, 0][..], m].concat()));
            }
            rec.extend((chans.len() as u16).to_be_bytes());
            for (id, b) in &chans {
                rec.extend(id.to_be_bytes());
                rec.extend((b.len() as u32).to_be_bytes());
                data.extend(b);
            }
            rec.extend(b"8BIM");
            rec.extend(l.blend);
            rec.extend([l.alpha, l.clip, 0, 0]);
            let mut x = Vec::new();
            match &l.mask {
                Some((a, out, _)) => {
                    x.extend(20u32.to_be_bytes());
                    rect(&mut x, *a);
                    x.extend([*out, 0, 0, 0]);
                }
                None => x.extend([0; 4]),
            }
            x.extend([0; 4]);
            x.push(l.name.len() as u8);
            x.extend(l.name.as_bytes());
            while (x.len() - if l.mask.is_some() { 28 } else { 8 }) % 4 != 0 {
                x.push(0);
            }
            if l.section > 0 {
                x.extend(b"8BIMlsct\0\0\0\x0c");
                x.extend(l.section.to_be_bytes());
                x.extend(b"8BIM");
                x.extend(l.blend);
            }
            if let Some(c) = l.fill {
                x.extend(b"8BIMSoCo\0\0\0\x30");
                for (k, v) in [b"Rd  doub", b"Grn doub", b"Bl  doub"].iter().zip(c) {
                    x.extend(*k);
                    x.extend(v.to_be_bytes());
                }
            }
            rec.extend((x.len() as u32).to_be_bytes());
            rec.extend(x);
        }
        rec.extend(data);
        f.extend((rec.len() as u32 + 8).to_be_bytes());
        f.extend((rec.len() as u32).to_be_bytes());
        f.extend(rec);
        f.extend([0; 4]);
        f
    }

    fn see(name: &str, w: u32, h: u32, layers: &[L]) -> Vec<[u8; 4]> {
        let p = std::env::temp_dir().join(format!("tn-lop-{name}-{}.psd", std::process::id()));
        std::fs::write(&p, build(w, h, layers)).unwrap();
        assert!(!psd::has_merged(p.to_str().unwrap()));
        let i = psd::composite(p.to_str().unwrap(), 100);
        std::fs::remove_file(&p).unwrap();
        let i = i.unwrap();
        assert_eq!((i.w, i.h), (w, h));
        i.bgra.chunks_exact(4).map(|c| [c[2], c[1], c[0], c[3]]).collect()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn plain_and_packed() {
        for packing in 0..3 {
            let v = see(&format!("nen{packing}"), 3, 1, &[L { packing, ..l([0, 0, 3, 1], RED) }, L { packing, alpha: 128, ..l([1, 0, 9, 1], BLUE) }]);
            assert_eq!(v[0], RED);
            assert_eq!(v[2], [127, 0, 128, 255]);
        }
        // Phần không có layer nào thì trong suốt.
        assert_eq!(see("trong", 2, 1, &[l([1, 0, 2, 1], RED)]), [[0; 4], RED]);
    }

    #[test]
    fn masks_clips_groups() {
        let m = L { mask: Some(([0, 0, 1, 1], 255, vec![0])), ..l([0, 0, 2, 1], BLUE) };
        assert_eq!(see("matna", 2, 1, &[l([0, 0, 2, 1], RED), m]), [RED, BLUE]);
        // Layer cắt chỉ hiện trong phần của layer dưới nó.
        assert_eq!(see("cat", 2, 1, &[l([0, 0, 1, 1], RED), L { clip: 1, ..l([0, 0, 2, 1], BLUE) }]), [BLUE, [0; 4]]);
        // Nhóm mờ một nửa: hai layer trong nhóm che nhau trước, rồi cả nhóm mới mờ.
        let end = L { section: 3, ..l([0, 0, 0, 0], RED) };
        let head = L { section: 1, alpha: 128, blend: b"norm", ..l([0, 0, 0, 0], RED) };
        let v = see("nhom", 1, 1, &[l([0, 0, 1, 1], [255; 4]), end, l([0, 0, 1, 1], RED), l([0, 0, 1, 1], BLUE), head]);
        assert_eq!(v[0], [127, 127, 255, 255]);
    }

    #[test]
    fn blends_and_fill() {
        let grey = l([0, 0, 1, 1], [128, 128, 128, 255]);
        let mul = L { blend: b"mul ", ..l([0, 0, 1, 1], [128, 255, 0, 255]) };
        assert_eq!(see("nhan", 1, 1, &[grey, mul])[0], [64, 128, 0, 255]);
        let fill = L { fill: Some([10., 200., 30.]), ..l([0, 0, 0, 0], RED) };
        assert_eq!(see("mau", 2, 2, &[fill]), [[10, 200, 30, 255]; 4]);
        for m in [b"over", b"scrn", b"sLit", b"div ", b"idiv", b"vLit", b"hue ", b"sat ", b"colr", b"lum ", b"hMix", b"lbrn"] {
            for c in [mix(m, [0., 0.5, 1.], [1., 0.5, 0.]), mix(m, [0.; 3], [1.; 3]), mix(m, [1.; 3], [0.; 3])] {
                assert!(c.iter().all(|v| (-0.001..=1.001).contains(v)), "{} {c:?}", String::from_utf8_lossy(m));
            }
        }
    }

    /// Hình vuông vẽ bằng đường viền: trong đặc, ngoài rỗng, mép nửa ô thì mờ một nửa.
    #[test]
    fn shapes() {
        let c = cover(&[vec![[1., 1.], [3.5, 1.], [3.5, 3.], [1., 3.]]], 5, 4, 1.);
        assert_eq!((c[5 + 1], c[5 + 3], c[0], c[5 + 4], c[15 + 2]), (1., 0.5, 0., 0., 0.));
    }
}
