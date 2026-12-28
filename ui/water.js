// Kính lỏng và chuyển động: lò xo, khúc xạ ở mép kính, miếng chọn, màu nền theo file, khung nổi.

/** Chuyển động theo công tắc riêng của app, không theo Windows: nhiều máy tắt hiệu ứng của Windows chỉ để chạy nhẹ. */
export const calm = { matches: false };
export function setCalm(on) { calm.matches = on; document.documentElement.classList.toggle('calm', on); }
export const $ = (s, r = document) => r.querySelector(s);
export const $$ = (s, r = document) => [...r.querySelectorAll(s)];
export function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') e.className = v;
    else if (k === 'style') e.style.cssText = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k in e && k !== 'list') e[k] = v;
    else if (v != null) e.setAttribute(k, v);
  }
  e.append(...kids.filter(k => k != null));
  return e;
}
export const icon = n => {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  s.setAttribute('class', 'i');
  const u = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  u.setAttribute('href', '#i-' + n);
  s.append(u);
  return s;
};

// ---------- Nhịp vẽ chung: chỉ chạy khi có thứ đang chuyển động ----------
const moving = new Set();
let last = 0, frame = 0;
function tick(t) {
  const dt = Math.min(32, t - last || 16) / 1000;
  last = t;
  for (const m of [...moving]) if (!m(dt)) moving.delete(m);
  frame = moving.size ? requestAnimationFrame(tick) : 0;
}
/** f(dt) được gọi mỗi khung hình tới khi trả về false. */
export function animate(f) {
  moving.add(f);
  if (!frame) { last = performance.now(); frame = requestAnimationFrame(tick); }
}

/** Lò xo kiểu macOS viết thành đường cong của trình duyệt, để card đồ hoạ tự chạy mà không cần mã lệnh ở từng khung hình. */
function spring(z, n = 28) {
  const w = 1, wd = w * Math.sqrt(1 - z * z), end = 6 / z, p = [];
  for (let i = 0; i <= n; i++) {
    const t = end * i / n;
    p.push(i === n ? 1 : +(1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + z * w / wd * Math.sin(wd * t))).toFixed(4));
  }
  return `linear(${p.join(',')})`;
}
export const SOFT = spring(.92), LIVELY = spring(.74);
document.documentElement.style.setProperty('--soft', SOFT);
document.documentElement.style.setProperty('--lively', LIVELY);

// ---------- Kính lỏng ----------
// Mép kính lồi bẻ cong những gì nằm dưới nó. Bản đồ khúc xạ tính theo định luật Snell cho mặt cong squircle:
// kênh đỏ và xanh lá ghi độ lệch ngang, dọc của từng điểm; giữa mặt kính phẳng nên không lệch.
const bent = new Map(), BEZEL = 14, DEPTH = 26;
const curve = Array.from({ length: 65 }, (_, i) => {
  const t = Math.max(.004, i / 64), f = x => Math.pow(1 - Math.pow(1 - x, 4), .25);
  const tilt = Math.atan((f(Math.min(1, t + .001)) - f(t - .001)) / .002);
  return Math.tan(tilt - Math.asin(Math.sin(tilt) / 1.5)) * (.35 + .65 * f(t));
});
const steepest = Math.max(...curve);

function bend(w, h, r) {
  const id = `bend-${w}-${h}-${r}`;
  if (bent.has(id)) return id;
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  const g = c.getContext('2d'), im = g.createImageData(w, h), d = im.data, edge = Math.min(BEZEL, w / 2, h / 2);
  new Uint32Array(d.buffer).fill(0xff808080);
  for (let y = 0; y < h; y++) {
    const cy = y + .5 - h / 2, sy = Math.sign(cy), qy = Math.abs(cy) - h / 2 + r;
    for (let x = 0; x < w; x++) {
      // Dải giữa của hàng không chạm mép thì bỏ qua.
      if (x === Math.ceil(r + edge) && qy < r - edge && w - x > r + edge) x = Math.floor(w - r - edge);
      const cx = x + .5 - w / 2, sx = Math.sign(cx), qx = Math.abs(cx) - w / 2 + r;
      const out = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)), deep = r - out - Math.min(Math.max(qx, qy), 0);
      if (deep < 0 || deep >= edge) continue;
      let nx, ny;
      if (qx > 0 && qy > 0) { nx = qx / out; ny = qy / out; } else if (qx > qy) { nx = 1; ny = 0; } else { nx = 0; ny = 1; }
      const m = curve[Math.round(deep / edge * 64)] / steepest * 127, i = (y * w + x) * 4;
      d[i] = 128 - nx * sx * m; d[i + 1] = 128 - ny * sy * m;
    }
  }
  g.putImageData(im, 0, 0);
  const box = document.createElementNS(NS, 'svg');
  box.setAttribute('class', 'defs'); box.setAttribute('width', 0); box.setAttribute('height', 0);
  box.innerHTML = `<filter id="${id}" filterUnits="userSpaceOnUse" x="0" y="0" width="${w}" height="${h}" color-interpolation-filters="sRGB">
    <feComponentTransfer in="SourceGraphic" result="s"><feFuncA type="linear" slope="12"/></feComponentTransfer>
    <feImage href="${c.toDataURL()}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="m"/>
    <feDisplacementMap in="s" in2="m" scale="${DEPTH}" xChannelSelector="R" yChannelSelector="G"/></filter>`;
  document.body.append(box);
  bent.set(id, box);
  if (bent.size > 36) { const [old, e] = bent.entries().next().value; bent.delete(old); e.remove(); }
  return id;
}
/** Đặt mặt khúc xạ đúng cỡ cho một miếng kính. */
export function glaze(e) {
  const w = e.offsetWidth, h = e.offsetHeight;
  const fits = w && h && w * h <= 130000;
  e.classList.toggle('bent', !!fits);
  if (e.cut === undefined) sizes.observe(e);
  e.cut = w + 'x' + h;
  if (!fits) return;
  e.style.setProperty('--bend', `url(#${bend(w, h, Math.round(Math.min(parseFloat(getComputedStyle(e).borderTopLeftRadius) || 0, w / 2, h / 2)))})`);
}
// Đang đổi cỡ thì tạm bỏ khúc xạ, chỉ mờ nền; đứng yên mới tính mặt kính mới.
let resized = 0;
const sizes = new ResizeObserver(all => {
  const off = all.filter(({ target: e }) => e.cut !== e.offsetWidth + 'x' + e.offsetHeight);
  if (!off.length) return;
  for (const { target } of off) target.classList.remove('bent');
  clearTimeout(resized);
  resized = setTimeout(() => $$('.glass.bend').forEach(glaze), 90);
});

// ---------- Miếng chọn ----------
const NS = 'http://www.w3.org/2000/svg';
/** Miếng chọn trượt tới chỗ mới. Đặt một lần rồi để card đồ hoạ chạy, nên máy bận vẫn không giật. */
export class Thumb {
  constructor(host, cls = '') { this.e = el('i', { class: 'thumb ' + cls }); host.prepend(this.e); }
  to({ x, y, w, h }, { instant, ms = 300, ease = SOFT } = {}) {
    const e = this.e, k = [x, y, w, h].join();
    if (this.at === k) return;
    const go = this.at && !instant && !calm.matches;
    let from;
    if (go) {
      const m = new DOMMatrix(getComputedStyle(e).transform);
      from = `translate(${m.e}px,${m.f}px) scale(${m.a * this.w / w},${m.d * this.h / h})`;
    }
    this.run?.cancel();
    this.run = null;
    this.at = k; this.w = w; this.h = h;
    e.style.cssText = `width:${w}px;height:${h}px;transform:translate(${x}px,${y}px)`;
    e.classList.add('on');
    if (go) this.run = e.animate([{ transform: from }, { transform: `translate(${x}px,${y}px)` }], { duration: ms, easing: ease });
  }
  hide() { this.at = null; this.run?.cancel(); this.e.classList.remove('on'); }
}

/** Nhóm nút có một miếng chọn trượt tới nút đang chọn. */
export function segment(box) {
  const d = new Thumb(box);
  let cur;
  const place = instant => {
    if (!cur?.isConnected || !cur.offsetWidth) return;
    d.to({ x: cur.offsetLeft, y: cur.offsetTop, w: cur.offsetWidth, h: cur.offsetHeight }, { instant, ms: 420, ease: LIVELY });
  };
  new ResizeObserver(() => place(true)).observe(box);
  return {
    pick(b, instant) {
      for (const x of $$('button', box)) { x.setAttribute('aria-checked', x === b); x.setAttribute('role', 'radio'); }
      cur = b;
      place(instant);
    }
  };
}

// ---------- Màu nước lấy từ file đang xem ----------
const canvas = document.createElement('canvas');
canvas.width = canvas.height = 24;
const pen = canvas.getContext('2d', { willReadFrequently: true });

function hsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const M = Math.max(r, g, b), m = Math.min(r, g, b), d = M - m, l = (M + m) / 2;
  if (!d) return [0, 0, l];
  const h = M === r ? ((g - b) / d + 6) % 6 : M === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, d / (1 - Math.abs(2 * l - 1)), l];
}

/** Hai màu nổi bật của ảnh, đã đưa về độ sáng dùng làm nền được. */
export function colorsOf(img) {
  try {
    pen.clearRect(0, 0, 24, 24);
    pen.drawImage(img, 0, 0, 24, 24);
    const d = pen.getImageData(0, 0, 24, 24).data, bins = new Array(18).fill(0).map(() => [0, 0, 0]);
    for (let i = 0; i < d.length; i += 4) {
      if (d[i + 3] < 120) continue;
      const [h, s, l] = hsl(d[i], d[i + 1], d[i + 2]);
      const w = s * (1 - Math.abs(2 * l - 1));
      if (w < .06) continue;
      const b = bins[Math.floor(h / 20) % 18];
      b[0] += w; b[1] += h * w; b[2] += s * w;
    }
    const top = bins.map((b, i) => [b[0], b[1] / (b[0] || 1), b[2] / (b[0] || 1), i]).sort((a, b) => b[0] - a[0]);
    if (top[0][0] < 3) return null;
    const second = top.find(b => b[0] > top[0][0] * .15 && Math.min(Math.abs(b[3] - top[0][3]), 18 - Math.abs(b[3] - top[0][3])) > 1) || top[0];
    return [top[0], second].map(([, h, s]) => [Math.round(h), Math.round(Math.min(.85, Math.max(.4, s)) * 100)]);
  } catch { return null; }
}
/** Ảnh có vùng trong suốt không (để lót nền ca-rô cho dễ nhìn). */
export function seeThrough(img) {
  try {
    pen.clearRect(0, 0, 24, 24);
    pen.drawImage(img, 0, 0, 24, 24);
    const d = pen.getImageData(0, 0, 24, 24).data;
    let n = 0;
    for (let i = 3; i < d.length; i += 4) n += d[i] < 200;
    return n > 24;
  } catch { return false; }
}
const tides = $$('#page i');
let top = 0, hue = '';
/** Đổi màu nền: tô vào lớp đang ẩn rồi cho nó hiện dần, phần còn lại của trang không phải tính lại. */
export function tint(c) {
  const [a, b] = c || [[212, 60], [228, 52]], k = [a, b].join();
  if (k === hue) return;
  hue = k;
  const e = tides[top ^= 1];
  e.style.cssText = `--h1:${a[0]};--s1:${a[1]}%;--h2:${b[0]};--s2:${b[1]}%`;
  e.classList.add('on');
  tides[top ^ 1].classList.remove('on');
}

// ---------- Khung nổi: mở ra từ nút bấm ----------
let open;
export function closeFloat() {
  if (!open) return;
  const f = open;
  open = null;
  f.anchor?.classList?.remove('held');
  if (document.activeElement === f.anchor) f.anchor.blur();
  f.box.classList.add('out');
  setTimeout(() => f.box.remove(), calm.matches ? 0 : 150);
  f.closed?.();
}
/** anchor: nút bấm, hoặc {x, y} cho menu chuột phải. */
export function float(anchor, content, { cls = '', closed } = {}) {
  const same = open && open.anchor === anchor && anchor.nodeType;
  closeFloat();
  if (same) return null;
  const box = el('div', { class: 'glass bend pop ' + cls });
  box.append(content);
  $('#float').append(box);
  const a = anchor.nodeType ? anchor.getBoundingClientRect() : { left: anchor.x, right: anchor.x, top: anchor.y, bottom: anchor.y, width: 0 };
  const W = innerWidth, H = innerHeight, w = box.offsetWidth, h = box.offsetHeight, gap = anchor.nodeType ? 8 : 2;
  let x = anchor.nodeType && a.left + w > W - 12 ? a.right - w : a.left;
  x = Math.max(12, Math.min(x, W - w - 12));
  const up = a.bottom + gap + h > H - 12 && a.top - gap - h > 12;
  let y = up ? a.top - gap - h : Math.min(a.bottom + gap, H - h - 12);
  y = Math.max(12, y);
  box.style.left = x + 'px';
  box.style.top = y + 'px';
  box.style.maxHeight = H - y - 12 + 'px';
  box.style.transformOrigin = `${a.left + a.width / 2 - x}px ${up ? h : 0}px`;
  glaze(box);
  open = { box, anchor, closed };
  if (anchor.nodeType) anchor.classList.add('held');
  return box;
}
export const floating = () => !!open;
addEventListener('pointerdown', e => {
  if (open && !open.box.contains(e.target) && !(open.anchor.nodeType && open.anchor.contains(e.target))) closeFloat();
}, true);
addEventListener('blur', closeFloat);
addEventListener('resize', closeFloat);

// ---------- Chú thích khi rê chuột, thay cho hộp chú thích thô của trình duyệt ----------
let tipTimer, tipOn;
const tip = $('#tip');
addEventListener('pointerover', e => {
  const b = e.target.closest?.('[title],[data-tip]');
  if (b === tipOn) return;
  clearTimeout(tipTimer);
  tip.classList.remove('on');
  tipOn = b;
  if (!b) return;
  if (b.title) { b.dataset.tip = b.title; if (!b.getAttribute('aria-label') && !b.textContent.trim()) b.setAttribute('aria-label', b.title); b.removeAttribute('title'); }
  tipTimer = setTimeout(() => {
    if (!b.isConnected || b.classList.contains('held')) return;
    tip.textContent = b.dataset.tip;
    const r = b.getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight;
    const below = r.bottom + 8 + h < innerHeight;
    tip.style.left = Math.max(8, Math.min(innerWidth - w - 8, r.left + r.width / 2 - w / 2)) + 'px';
    tip.style.top = (below ? r.bottom + 8 : r.top - h - 8) + 'px';
    tip.classList.add('on');
  }, 550);
});
addEventListener('pointerdown', () => { clearTimeout(tipTimer); tip.classList.remove('on'); }, true);
