// Chuyển động của nước: lò xo, giọt nước chọn dòng, màu nền theo file, khung nổi.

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

export class Spring {
  constructor(x = 0, k = 300, z = 0.86) { this.x = x; this.to = x; this.v = 0; this.k = k; this.z = z; }
  step(dt) {
    // Chia nhỏ bước để lò xo cứng vẫn ổn định ở màn hình chậm.
    const n = Math.ceil(dt / 0.006), h = dt / n, c = 2 * this.z * Math.sqrt(this.k);
    for (let i = 0; i < n; i++) {
      this.v += (this.k * (this.to - this.x) - c * this.v) * h;
      this.x += this.v * h;
    }
    if (Math.abs(this.to - this.x) < 0.08 && Math.abs(this.v) < 2) { this.x = this.to; this.v = 0; return false; }
    return true;
  }
  jump(x) { this.x = this.to = x; this.v = 0; }
}

// ---------- Giọt nước ----------
const NS = 'http://www.w3.org/2000/svg';
let ids = 0;

/** Hình giọt nước trong khung l,t,r,b; càng bị kéo dài thì eo càng thắt lại. */
export function dropPath(l, t, r, b, rad, wx, wy) {
  const w = r - l, h = b - t;
  const q = Math.max(0, Math.min(rad, w / 2, h / 2));
  const cx = (l + r) / 2, cy = (t + b) / 2;
  wx = Math.min(wx, w * 0.34); wy = Math.min(wy, h * 0.34);
  const f = n => n.toFixed(1);
  const p = (...a) => a.map(f).join(' ');
  const kx = Math.max(0, w / 2 - q), ky = Math.max(0, h / 2 - q);
  return `M${p(l + q, t)}C${p(l + q + kx * .55, t, cx - kx * .4, t + wy, cx, t + wy)}S${p(r - q - kx * .55, t, r - q, t)}` +
    `Q${p(r, t, r, t + q)}C${p(r, t + q + ky * .55, r - wx, cy - ky * .4, r - wx, cy)}S${p(r, b - q - ky * .55, r, b - q)}` +
    `Q${p(r, b, r - q, b)}C${p(r - q - kx * .55, b, cx + kx * .4, b - wy, cx, b - wy)}S${p(l + q + kx * .55, b, l + q, b)}` +
    `Q${p(l, b, l, b - q)}C${p(l, b - q - ky * .55, l + wx, cy + ky * .4, l + wx, cy)}S${p(l, t + q + ky * .55, l, t + q)}` +
    `Q${p(l, t, l + q, t)}Z`;
}

export class Drop {
  /** host: phần tử chứa (position khác static). */
  constructor(host, { radius = 12, cls = '' } = {}) {
    this.radius = radius;
    this.s = { l: new Spring(), t: new Spring(), r: new Spring(), b: new Spring() };
    this.on = false;
    const id = 'w' + ++ids;
    this.svg = document.createElementNS(NS, 'svg');
    this.svg.setAttribute('class', 'drop ' + cls);
    this.svg.innerHTML = `<defs>
      <linearGradient id="${id}f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" class="d1"/><stop offset=".5" class="d2"/><stop offset="1" class="d3"/></linearGradient>
      <linearGradient id="${id}r" x1="0" y1="0" x2="1" y2="1"><stop offset="0" class="r1"/><stop offset=".3" class="r2"/><stop offset=".72" class="r2"/><stop offset="1" class="r3"/></linearGradient>
    </defs><path class="body" fill="url(#${id}f)"/><path class="rim" fill="none" stroke="url(#${id}r)"/>`;
    this.paths = this.svg.querySelectorAll('path');
    this.offset = 0;
    host.prepend(this.svg);
    this.run = dt => this.step(dt);
  }
  to(rect, { instant = false } = {}) {
    const { l, t, r, b } = this.s;
    const [L, T, R, B] = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
    if (!this.on || instant || calm.matches) {
      if (!this.on && !instant && !calm.matches) {
        // Lần đầu: giọt nước rơi xuống giữa ô rồi loang ra.
        const cx = L + Math.min(rect.w / 2, 40), cy = (T + B) / 2;
        l.jump(cx - 2); r.jump(cx + 2); t.jump(cy - 2); b.jump(cy + 2);
      } else { l.jump(L); t.jump(T); r.jump(R); b.jump(B); }
      this.on = true;
      this.svg.classList.add('on');
    }
    // Mép đi trước cứng hơn mép theo sau nên giọt nước bị kéo dài khi di chuyển.
    const lead = 560, lag = 190;
    const dx = (L + R) / 2 - (l.x + r.x) / 2, dy = (T + B) / 2 - (t.x + b.x) / 2;
    l.k = dx < -1 ? lead : dx > 1 ? lag : 380;
    r.k = dx > 1 ? lead : dx < -1 ? lag : 380;
    t.k = dy < -1 ? lead : dy > 1 ? lag : 380;
    b.k = dy > 1 ? lead : dy < -1 ? lag : 380;
    l.to = L; t.to = T; r.to = R; b.to = B;
    this.w = rect.w; this.h = rect.h;
    animate(this.run);
    this.draw();
  }
  step(dt) {
    let on = false;
    for (const k in this.s) on = this.s[k].step(dt) || on;
    this.draw();
    return on;
  }
  draw() {
    const { l, t, r, b } = this.s;
    const sx = Math.max(0, r.x - l.x - this.w), sy = Math.max(0, b.x - t.x - this.h);
    // Sức căng mặt nước: kéo dài ra thì thân thon lại, góc tròn hẳn đi, eo thắt theo đúng một chiều.
    const small = Math.min(this.w, this.h), pull = Math.min(1, (sx + sy) / (small * 1.1 + 40));
    const thin = small * .07 * pull, ix = sy >= sx ? thin : 0, iy = sx > sy ? thin : 0;
    const L = Math.min(l.x, r.x - 4) + ix, T = Math.min(t.x, b.x - 4) + iy, R = r.x - ix, B = b.x - iy;
    const d = dropPath(L + .5, T + .5 + this.offset, R - .5, B - .5 + this.offset, this.radius + (Math.max(small * .42, this.radius) - this.radius) * pull,
      sy >= sx ? Math.min(small * .3, sy * .2) : 0, sx > sy ? Math.min(small * .2, sx * .2) : 0);
    this.paths[0].setAttribute('d', d);
    this.paths[1].setAttribute('d', d);
  }
  /** Dịch theo cuộn trang mà không làm giọt nước đổi hình. */
  shift(y) { if (y !== this.offset) { this.offset = y; if (this.on) this.draw(); } }
  hide() { this.on = false; this.svg.classList.remove('on'); }
}

/** Nhóm nút có một giọt nước chảy tới nút đang chọn. */
export function segment(box, radius = 11) {
  const d = new Drop(box, { radius, cls: 'thumb' });
  let cur;
  const place = instant => {
    if (!cur?.isConnected || !cur.offsetWidth) return;
    d.to({ x: cur.offsetLeft, y: cur.offsetTop, w: cur.offsetWidth, h: cur.offsetHeight }, { instant });
  };
  new ResizeObserver(() => place(true)).observe(box);
  return {
    pick(b, instant) {
      for (const x of $$('button', box)) { x.setAttribute('aria-checked', x === b); x.setAttribute('role', 'radio'); }
      cur = b;
      place(instant);
    },
    none() { cur = null; d.hide(); for (const x of $$('button', box)) x.setAttribute('aria-checked', 'false'); }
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
export function tint(c) {
  const [a, b] = c || [[196, 72], [214, 66]];
  const st = document.documentElement.style;
  st.setProperty('--h1', a[0]); st.setProperty('--s1', a[1] + '%');
  st.setProperty('--h2', b[0]); st.setProperty('--s2', b[1] + '%');
}

// ---------- Khung nổi: nhỏ ra từ nút bấm như một giọt nước ----------
let open;
export function closeFloat() {
  if (!open) return;
  const f = open;
  open = null;
  f.anchor?.classList?.remove('held');
  if (document.activeElement === f.anchor) f.anchor.blur();
  document.documentElement.classList.remove('floating');
  f.box.classList.add('out');
  setTimeout(() => f.box.remove(), calm.matches ? 0 : 200);
  f.closed?.();
}
/** anchor: nút bấm, hoặc {x, y} cho menu chuột phải. */
export function float(anchor, content, { cls = '', closed } = {}) {
  const same = open && open.anchor === anchor && anchor.nodeType;
  closeFloat();
  if (same) return null;
  const box = el('div', { class: 'glass deep pop ' + cls });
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
  open = { box, anchor, closed };
  if (anchor.nodeType) anchor.classList.add('held');
  document.documentElement.classList.add('floating');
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
