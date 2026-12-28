import { $, $$, el, icon, animate, calm, setCalm, SOFT, Thumb, segment, glaze, float, closeFloat, floating } from '/water.js';
import * as preview from '/preview.js';
import { L, en } from '/lang.js';

export const boot = window.boot || { prefs: {}, hotkey: '' };
// Đổi ngôn ngữ là nạp lại trang: mang theo cài đặt và chữ đang tìm.
const kept = JSON.parse(sessionStorage.kept || '{}');
delete sessionStorage.kept;
Object.assign(boot, kept.boot);
export const ipc = (op, more = {}) => window.ipc?.postMessage(JSON.stringify({ op, ...more }));
export const api = async (path, q = {}) => {
  const s = Object.entries(q).map(([k, v]) => k + '=' + encodeURIComponent(v)).join('&');
  const r = await fetch('/api/' + path + (s ? '?' + s : ''));
  if (!r.ok) throw new Error((await r.text()) || L('Không đọc được', 'Could not read this'));
  return r.json();
};
export const url = (path, q) => '/api/' + path + '?' + Object.entries(q).map(([k, v]) => k + '=' + encodeURIComponent(v)).join('&');

// ---------- Cách viết số, ngày, dung lượng ----------
export const LANG = en ? 'en-US' : 'vi-VN';
const nf = new Intl.NumberFormat(LANG);
export const num = n => nf.format(n);
export function bytes(n) {
  if (n < 1000) return num(n) + ' byte';
  const u = ['KB', 'MB', 'GB', 'TB'];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 999.5 && i < 3);
  return new Intl.NumberFormat(LANG, { maximumFractionDigits: n < 10 ? 1 : 0 }).format(n) + ' ' + u[i];
}
const two = n => String(n).padStart(2, '0');
const midnight = (back = 0) => { const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - back); return d / 1000; };
export const clock = d => two(d.getHours()) + ':' + two(d.getMinutes());
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ');
// Tiếng Anh ghi tên tháng, vì 03/04 mỗi nước hiểu một kiểu.
export const dmy = d => en ? `${d.getDate()} ${MONTHS[d.getMonth()]} ${d.getFullYear()}` : two(d.getDate()) + '/' + two(d.getMonth() + 1) + '/' + d.getFullYear();
export function when(s) {
  if (!s) return '';
  const d = new Date(s * 1000);
  if (s >= midnight() && s < midnight(-1)) return L('Hôm nay ', 'Today ') + clock(d);
  if (s >= midnight(1) && s < midnight()) return L('Hôm qua ', 'Yesterday ') + clock(d);
  return dmy(d);
}
export const extOf = r => r.dir ? '' : (/\.([^.\\]+)$/.exec(r.name)?.[1] || '').toLowerCase();
export const parentOf = p => p.replace(/\\[^\\]*$/, '') || p;

const KINDS = [
  ['all', L('Tất cả', 'All')],
  ['dir', L('Thư mục', 'Folders')],
  ['doc', L('Tài liệu', 'Documents'), 'pdf doc docx docm xls xlsx xlsm xlsb csv ppt pptx txt md rtf odt ods odp'],
  ['img', L('Ảnh', 'Images'), 'jpg jpeg jfif png gif webp heic heif avif bmp tif tiff cr2 cr3 nef arw dng raf rw2 orf'],
  ['art', L('Thiết kế', 'Design'), 'psd psb ai eps cdr indd svg fig xd sketch afdesign afphoto ttf otf'],
  ['vid', 'Video', 'mp4 mov mkv avi wmv webm m4v flv 3gp mts prproj aep'],
  ['aud', L('Âm thanh', 'Audio'), 'mp3 wav m4a aac flac ogg opus wma'],
  ['zip', L('File nén', 'Archives'), 'zip rar 7z tar gz tgz iso cab'],
  ['app', L('Ứng dụng', 'Apps'), 'exe msi lnk bat cmd ps1 appx msix']
];
const TYPE = {
  pdf: 'PDF', doc: 'Word', docx: 'Word', docm: 'Word', xls: 'Excel', xlsx: 'Excel', xlsm: 'Excel', xlsb: 'Excel', csv: L('Bảng CSV', 'CSV table'), ppt: 'PowerPoint',
  pptx: 'PowerPoint', txt: L('Văn bản', 'Text'), md: 'Markdown', psd: 'Photoshop', psb: 'Photoshop', ai: 'Illustrator', cdr: 'CorelDRAW', indd: 'InDesign',
  exe: L('Ứng dụng', 'App'), lnk: L('Lối tắt', 'Shortcut'), cr2: L('Ảnh thô CR2', 'CR2 raw photo'), dng: L('Ảnh thô DNG', 'DNG raw photo'), nef: L('Ảnh thô NEF', 'NEF raw photo'), arw: L('Ảnh thô ARW', 'ARW raw photo'), ttf: L('Phông chữ', 'Font'), otf: L('Phông chữ', 'Font')
};
export const named = x => x in TYPE;
export const typeOf = r => r.dir ? L('Thư mục', 'Folder') : TYPE[extOf(r)] || extOf(r).toUpperCase() || 'File';

const SORTS = [
  ['relevance', L('Phù hợp nhất', 'Best match'), true], ['name', L('Tên', 'Name'), true], ['date', L('Ngày sửa', 'Modified'), false], ['created', L('Ngày tạo', 'Created'), false],
  ['size', L('Dung lượng', 'Size'), false], ['type', L('Loại', 'Type'), true], ['path', L('Vị trí', 'Location'), true]
];
const SIZES = [[L('Trống', 'Empty'), 0, 0], [L('Dưới 100 KB', 'Under 100 KB'), 1, 102399], [L('100 KB đến 1 MB', '100 KB to 1 MB'), 102400, 1048575], [L('1 đến 10 MB', '1 to 10 MB'), 1048576, 10485759],
  [L('10 đến 100 MB', '10 to 100 MB'), 10485760, 104857599], [L('100 MB đến 1 GB', '100 MB to 1 GB'), 104857600, 1073741823], [L('Trên 1 GB', 'Over 1 GB'), 1073741824, 2 ** 53]];
const DATES = [[L('Hôm nay', 'Today'), 0], [L('7 ngày qua', 'Last 7 days'), 6], [L('30 ngày qua', 'Last 30 days'), 29], [L('3 tháng qua', 'Last 3 months'), 90], [L('12 tháng qua', 'Last 12 months'), 364], [L('Cũ hơn 12 tháng', 'Older than 12 months'), -364]];

// ---------- Trạng thái ----------
const pref = Object.assign({ view: 'details', sort: 'relevance', asc: true, pane: 0.42, show: true, side: true, hover: true, motion: true }, boot.prefs);
setCalm(!pref.motion);
const st = {
  text: '', scope: null, kind: 'all', exts: new Set(), sizes: new Set(), modified: null, created: null, roots: new Set(),
  seq: 0, count: 0, recent: true, terms: [], generation: -1, drives: []
};
let saveTimer;
function savePrefs() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => ipc('prefs', { prefs: pref }), 400);
}
export const getPref = k => pref[k];
export const setPref = (k, v) => { pref[k] = v; savePrefs(); };

// ---------- Bỏ dấu để tô đậm phần chữ khớp ----------
const plain = c => c.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[đĐ]/g, 'd').toLowerCase();
function mark(name) {
  if (!st.terms.length) return [name];
  let f = '';
  const at = [];
  for (let i = 0; i < name.length; i++) for (const c of plain(name[i])) { f += c; at.push(i); }
  const hit = new Uint8Array(name.length);
  for (const t of st.terms) {
    const all = [];
    for (let i = f.indexOf(t); i >= 0; i = f.indexOf(t, i + t.length)) all.push(i);
    // Có chỗ khớp đúng đầu từ thì chỉ tô những chỗ đó.
    const edge = all.filter(i => !i || !/[a-z0-9]/.test(f[i - 1]));
    for (const i of edge.length ? edge : all) hit.fill(1, at[i], (at[i + t.length - 1] ?? name.length - 1) + 1);
  }
  const out = [];
  for (let i = 0; i < name.length;) {
    let j = i;
    while (j < name.length && hit[j] === hit[i]) j++;
    out.push(hit[i] ? el('b', {}, name.slice(i, j)) : name.slice(i, j));
    i = j;
  }
  return out;
}

// ---------- Danh sách kết quả ----------
const box = $('#list'), view = $('#view'), items = $('#items'), bar = $('#scroll'), thumb = $('#scroll i');
const THUMB = new Set(('jpg jpeg jfif png gif webp bmp ico avif heic heif tif tiff cr2 cr3 nef arw dng raf rw2 orf psd psb ai eps cdr indd fig xd sketch ' +
  'pdf mp4 mov mkv avi wmv webm m4v 3gp docx xlsx pptx svg').split(' '));
/** Ở kiểu xem chi tiết, chỉ ảnh và video mới nhận ra được qua hình bé xíu; tài liệu thì để biểu tượng. */
const PAPERY = /^(pdf|docx|xlsx|pptx|avi|wmv|3gp)$/;
const iconUrl = new Map();
const px = n => Math.round(n * Math.max(1, devicePixelRatio));
/** Đặt đúng vào điểm ảnh thật để chữ luôn nét khi cuộn. */
const snap = n => Math.round(n * devicePixelRatio) / devicePixelRatio;
const go2 = (x, y) => `translate(${x}px,${y}px)`;

const list = {
  rows: new Map(), els: new Map(), spare: [], asked: new Set(),
  pos: 0, target: 0, origin: 0, first: 0, last: -1,
  cur: -1, anchor: 0, sel: new Set(), curPath: null,
  mark: new Thumb(items, 'pickd'),

  measure() {
    const W = view.clientWidth, v = pref.view;
    this.H = view.clientHeight;
    // Bên phải chừa chỗ cho thanh trượt, để nó không đè lên góc của dòng.
    // Danh sách nằm dưới thanh công cụ, dòng đầu bắt đầu ngay sau thanh đó.
    this.top = v === 'details' ? 88 : 60;
    if (v === 'details') this.g = { cols: 1, w: W - 22, h: 44, x: 8 };
    else {
      const [w, h] = { small: [250, 30], medium: [124, 128], large: [196, 216] }[v], cols = Math.max(1, Math.floor((W - 22) / w));
      this.g = { cols, w: Math.floor((W - 22) / cols), h, x: 8 };
    }
    const size = this.g.w + 'x' + this.g.h;
    if (this.size !== size) { this.size = size; items.style.setProperty('--rw', this.g.w + 'px'); items.style.setProperty('--rh', this.g.h + 'px'); }
    this.total = this.top + Math.ceil(st.count / this.g.cols) * this.g.h + 8;
    this.max = Math.max(0, this.total - this.H);
  },
  rect(i) {
    const g = this.g;
    return { x: g.x + (i % g.cols) * g.w, y: this.top + Math.floor(i / g.cols) * g.h, w: g.w, h: g.h };
  },
  point(instant) {
    if (this.cur < 0) return this.mark.hide();
    const r = this.rect(this.cur);
    this.mark.to({ x: r.x, y: r.y - this.origin, w: r.w, h: r.h }, { instant, ms: 240 });
  },

  /** Kết quả mới: dòng còn lại trượt tới chỗ mới, các dòng khác thay nội dung tại chỗ. */
  load(r, keep) {
    this.rows = new Map(r.rows.map((x, i) => [i, x]));
    this.asked = new Set([0]);
    const old = this.pos;
    this.measure();
    this.rebase(keep ? Math.min(old, this.max) : 0);
    this.sel.clear();
    this.cur = -1;
    if (keep && this.curPath) for (const [i, x] of this.rows) if (x.path === this.curPath) { this.cur = i; break; }
    this.render(true);
  },
  /** Đổi gốc toạ độ mà mắt không nhận ra: mọi phần tử giữ nguyên chỗ trên màn hình. */
  rebase(pos) {
    pos = snap(pos);
    const d = pos - this.origin - (pos - this.pos);
    for (const e of this.els.values()) { e.y0 -= d; e.style.transform = go2(e.x0, e.y0); }
    this.pos = this.target = this.origin = pos;
    this.shifted = true;
    items.style.transform = '';
  },
  /** Chuyển kiểu xem, giữ nguyên file đang nhìn. */
  relayout() {
    const g0 = this.g, keep = this.cur >= 0 && this.cur >= this.first && this.cur <= this.last ? this.cur : Math.ceil(this.pos / g0.h) * g0.cols;
    const off = this.rect(keep).y - this.pos;
    this.measure();
    const r = this.rect(keep);
    this.rebase(this.pos < 5 ? 0 : Math.max(0, Math.min(this.max, r.y - Math.max(this.top, Math.min(off, this.H - r.h)))));
    this.render();
    if (!calm.matches) view.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 170, easing: 'ease-out' });
  },

  render(flow) {
    const g = this.g, over = 4;
    const a = Math.max(0, (Math.floor((this.pos - this.top) / g.h) - over) * g.cols);
    const b = Math.min(st.count - 1, (Math.ceil((this.pos + this.H - this.top) / g.h) + over) * g.cols - 1);
    this.first = a; this.last = b;
    const next = new Map(), fresh = [];
    for (let i = a; i <= b; i++) {
      const row = this.rows.get(i), key = row ? row.path : '#' + i;
      if (!row) this.fetch(i);
      const e = this.els.get(key);
      if (e) { this.els.delete(key); e.idx = i; next.set(key, e); } else fresh.push([i, row, key]);
    }
    // Dòng đã ra khỏi màn hình được dùng lại cho dòng mới, không phải tạo thêm phần tử.
    for (const e of this.els.values()) this.spare.push(e);
    const move = flow && !calm.matches && fresh.length < next.size;
    for (const [i, row, key] of fresh) {
      const e = this.spare.pop() || this.make();
      this.fill(e, row);
      e.idx = i;
      e.x0 = null;
      if (e.off) { e.off = false; e.style.display = ''; }
      next.set(key, e);
    }
    for (const e of this.spare) if (!e.off) { e.off = true; e.style.display = 'none'; }
    while (this.spare.length > 60) this.spare.pop().remove();
    this.els = next;
    const seen = preview.seen(), many = this.sel.size > 1;
    for (const e of next.values()) {
      const r = this.rect(e.idx), x = r.x, y = r.y - this.origin, row = this.rows.get(e.idx);
      if (row) this.dress(e, row);
      if (e.x0 !== x || e.y0 !== y) {
        if (move) e.animate(e.x0 === null ? [{ opacity: 0 }, { opacity: 1 }] : [{ transform: go2(e.x0, e.y0) }, { transform: go2(x, y) }], { duration: e.x0 === null ? 140 : 260, easing: SOFT });
        e.x0 = x; e.y0 = y;
        e.style.transform = go2(x, y);
      }
      this.paint(e, seen, many);
    }
    items.style.transform = go2(0, this.origin - this.pos);
    this.point(!flow || this.shifted);
    this.shifted = false;
    this.scrollbar();
  },
  /** Trạng thái chọn của một dòng; chỉ ghi khi có thay đổi. */
  paint(e, seen = preview.seen(), many = this.sel.size > 1) {
    const cur = e.idx === this.cur, on = many && this.sel.has(e.idx), peek = !cur && pref.show && e.path === seen, k = cur + 2 * on + 4 * peek;
    if (e.look === k) return;
    e.look = k;
    e.classList.toggle('cur', cur); e.classList.toggle('on', on); e.classList.toggle('peek', peek);
    e.setAttribute('aria-selected', cur || on);
  },
  make() {
    const e = el('div', { class: 'it', role: 'option' },
      el('span', { class: 'ic' }, el('img', { alt: '', draggable: false, decoding: 'async' })),
      el('span', { class: 'tx' }, el('span', { class: 'nm' }), el('span', { class: 'pt' })),
      el('span', { class: 'c c1' }), el('span', { class: 'c c2' }), el('span', { class: 'c c3' }), el('span', { class: 'c c4' }));
    items.append(e);
    return e;
  },
  fill(e, row) {
    const c = e.children, img = e.firstChild.firstChild;
    e.path = row?.path;
    e.art = e.mk = null;
    e.classList.toggle('blank', !row);
    img.onerror = null;
    img.removeAttribute('src');
    if (!row) c[1].firstChild.textContent = '';
    c[1].lastChild.textContent = row ? parentOf(row.path) : '';
    c[2].textContent = row ? when(row.mtime) : '';
    c[3].textContent = row ? when(row.ctime) : '';
    c[4].textContent = row ? typeOf(row) : '';
    c[5].textContent = row && !row.dir ? bytes(row.size) : '';
  },
  dress(e, row) {
    const mk = st.terms.join('|');
    if (e.mk !== mk) { e.mk = mk; e.children[1].firstChild.replaceChildren(...mark(row.name)); }
    const v = pref.view, x = extOf(row), big = v === 'medium' || v === 'large';
    const art = THUMB.has(x) && (big || v === 'details' && !PAPERY.test(x)) ? v : v === 'details' ? 'i32' : v === 'small' ? 'i20' : 'i' + (v === 'large' ? 128 : 64);
    if (e.art === art) return;
    e.art = art;
    const img = e.firstChild.firstChild, w = art[0] === 'i' ? px(+art.slice(1)) : px({ large: 176, medium: 100, details: 40 }[art]);
    const asIcon = () => {
      const k = row.dir ? 'folder' : /^(exe|lnk|ico|url|msi|)$/.test(x) ? '' : x, id = w + k;
      const u = k && iconUrl.get(id) || url('icon', { p: row.path, e: k, w: art[0] === 'i' ? w : px(v === 'large' ? 128 : v === 'medium' ? 64 : 32) });
      if (k) iconUrl.set(id, u);
      img.onerror = () => { if (k) iconUrl.delete(id); img.onerror = null; img.removeAttribute('src'); };
      e.firstChild.classList.remove('photo');
      img.src = u;
    };
    if (art[0] === 'i') return asIcon();
    const same = () => e.path === row.path && e.art === art;
    // Đang có biểu tượng thì giữ nguyên cho tới khi ảnh thu nhỏ tải xong.
    const t = new Image();
    t.onload = () => { if (same()) { img.onerror = null; img.src = t.src; e.firstChild.classList.add('photo'); } };
    t.onerror = () => same() && asIcon();
    t.src = x === 'svg' && row.size < 400000 ? url('raw', { p: row.path }) : url('thumb', { p: row.path, w, t: row.mtime });
    if (!img.getAttribute('src')) asIcon();
  },
  async fetch(i) {
    const from = Math.floor(i / 100) * 100, seq = st.seq;
    if (this.asked.has(from)) return;
    this.asked.add(from);
    try {
      const r = await api('rows', { s: seq, from });
      if (seq !== st.seq) return;
      if (r.gone) return search({ keep: true });
      r.rows.forEach((x, k) => this.rows.set(from + k, x));
      this.render();
    } catch { this.asked.delete(from); }
  },
  async row(i) {
    if (!this.rows.has(i)) {
      const from = Math.floor(i / 100) * 100, r = await api('rows', { s: st.seq, from });
      r.rows?.forEach((x, k) => this.rows.set(from + k, x));
    }
    return this.rows.get(i);
  },

  // ----- cuộn -----
  scrollTo(y, soft = true) {
    this.target = Math.max(0, Math.min(this.max, y));
    if (!soft || calm.matches) { this.pos = this.target; return this.scrolled(); }
    if (this.gliding) return;
    this.gliding = true;
    animate(dt => {
      const d = this.target - this.pos;
      const done = Math.abs(d) < .8;
      this.real = done ? this.target : (Math.abs((this.real ?? this.pos) - this.pos) < 1 ? this.real ?? this.pos : this.pos) + d * (1 - Math.exp(-dt / .058));
      this.pos = this.real;
      this.scrolled();
      return this.gliding = !done;
    });
  },
  scrolled() {
    this.pos = snap(this.pos);
    if (Math.abs(this.pos - this.origin) > 60000) this.rebase2();
    const g = this.g, a = Math.floor((this.pos - this.top) / g.h) * g.cols, b = Math.ceil((this.pos + this.H - this.top) / g.h) * g.cols - 1;
    if (a < this.first || (b > this.last && this.last < st.count - 1) || !this.els.size) return this.render();
    items.style.transform = go2(0, this.origin - this.pos);
    this.scrollbar();
  },
  /** Cuộn rất xa thì dời gốc toạ độ, giữ nguyên đích đang cuộn tới. */
  rebase2() { const t = this.target; this.rebase(this.pos); this.target = t; this.point(true); },
  scrollbar() {
    const on = this.max > 4;
    bar.hidden = !on;
    if (!on) return;
    const H = this.H - this.top - 3, h = Math.max(36, H * this.H / this.total), y = (H - h) * (this.pos / this.max);
    if (this.barH !== h) { this.barH = h; thumb.style.height = h + 'px'; }
    thumb.style.transform = `translateY(${y}px)`;
  },
  ensure(i) {
    const r = this.rect(i);
    if (r.y - this.top < this.target) this.scrollTo(r.y - this.top);
    else if (r.y + r.h + 8 > this.target + this.H) this.scrollTo(r.y + r.h + 8 - this.H);
  },

  // ----- chọn -----
  async go(i, { shift, ctrl, quiet, hold } = {}) {
    if (!st.count) return;
    this.waiting = null;
    i = Math.max(0, Math.min(st.count - 1, i));
    if (shift) {
      const [a, b] = [Math.min(this.anchor, i), Math.max(this.anchor, i)];
      this.sel = new Set();
      for (let k = a; k <= Math.min(b, a + 20000); k++) this.sel.add(k);
    } else if (ctrl) {
      if (!this.sel.size && this.cur >= 0) this.sel.add(this.cur);
      this.sel.has(i) ? this.sel.delete(i) : this.sel.add(i);
      this.anchor = i;
    } else { this.sel = new Set([i]); this.anchor = i; }
    const from = this.cur;
    this.cur = i;
    if (!quiet) this.ensure(i);
    for (const e of this.els.values()) this.paint(e);
    this.point(from < 0 || Math.abs(this.rect(from).y - this.rect(i).y) > this.H);
    const row = await this.row(i);
    if (this.cur !== i || !row) return;
    this.curPath = row.path;
    chosen();
    const open = () => { if (this.cur === i) preview.show(row, { from: this.screenRect(i) }); };
    // Còn đang nhấn hoặc đang kéo thì chưa nạp nội dung, để máy dành sức cho việc kéo.
    hold && (press || this.dragging) ? this.waiting = open : open();
  },
  /** Nhả chuột hoặc kéo xong: giờ mới nạp nội dung file vừa chọn. */
  settle() { const w = this.waiting; this.waiting = null; w?.(); },
  screenRect(i) {
    const v = view.getBoundingClientRect(), r = this.rect(i);
    return { x: v.left + r.x, y: v.top + r.y - this.pos, w: r.w, h: r.h };
  },
  picked() { return this.sel.size ? [...this.sel].sort((a, b) => a - b) : this.cur >= 0 ? [this.cur] : []; }
};

function chosen() {
  const n = list.sel.size;
  let text = '';
  if (n > 1) {
    let sum = 0, all = true;
    for (const i of list.sel) { const r = list.rows.get(i); if (r) sum += r.size; else all = false; }
    text = L(`Đang chọn ${num(n)}`, `${num(n)} selected`) + (all && sum ? ', ' + bytes(sum) : '');
  }
  tally(text);
}
/** Cuối ô tìm: số kết quả, hoặc số mục đang chọn. */
let found = '';
function tally(text) {
  const o = $('#count'), t = text || found;
  if (o.textContent !== t) o.textContent = t;
  o.classList.toggle('picked', !!text);
}

/** Làm một việc với các mục đang chọn. */
export function act(op, paths, more) {
  if (paths) return ipc(op, { paths });
  const rows = list.picked();
  if (!rows.length) return;
  ipc(op, { seq: st.seq, rows, ...more });
  if (op === 'copy' || op === 'copypath') note(op === 'copy' ? (rows.length > 1 ? L(`Đã sao chép ${rows.length} mục`, `Copied ${rows.length} items`) : L('Đã sao chép file', 'File copied')) : L('Đã sao chép đường dẫn', 'Path copied'));
}
let noteTimer;
export function note(t) {
  let n = $('#note');
  if (!n) document.body.append(n = el('div', { id: 'note', class: 'glass', role: 'status' }));
  n.textContent = t;
  n.offsetWidth;
  n.classList.add('on');
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => n.classList.remove('on'), 1700);
}

// ---------- Tìm ----------
const q = $('#q'), field = $('#field');
const secs = d => Math.floor(d / 1000);
function dateRange(v) {
  if (!v) return null;
  if (v.from != null) return [v.from, v.to];
  const n = DATES[v.i][1];
  return n < 0 ? [1, midnight(-n) - 1] : [midnight(n), 4294967295];
}
function filters(base) {
  const k = KINDS.find(k => k[0] === st.kind), f = { roots: [...st.roots] };
  if (st.kind === 'dir') f.folders_only = true;
  else if (st.kind !== 'all') { f.exts = k[2].split(' '); f.files_only = true; }
  if (base) return f;
  if (st.exts.size) f.exts = [...st.exts];
  if (st.sizes.size) f.sizes = [...st.sizes].map(i => [SIZES[i][1], SIZES[i][2]]);
  if (st.modified) f.modified = dateRange(st.modified);
  if (st.created) f.created = dateRange(st.created);
  if (st.exts.size || st.sizes.size) f.files_only = true;
  return f;
}
const ask = base => JSON.stringify({ text: (st.scope ? `"${st.scope}\\" ` : '') + st.text, sort: pref.sort, asc: pref.asc, filters: filters(base) });
let turn = 0, busyTimer;
export async function search({ keep = false } = {}) {
  const me = ++turn;
  clearTimeout(busyTimer);
  busyTimer = setTimeout(() => me === turn && field.classList.add('busy'), 160);
  let r;
  try {
    do r = await api('search', { q: ask() }); while (r.stale && me === turn);
  } catch { r = null; }
  if (me !== turn) return;
  clearTimeout(busyTimer);
  field.classList.remove('busy');
  if (!r) return;
  const same = keep && r.count === st.count && r.rows.every((x, i) => { const o = list.rows.get(i); return o && o.path === x.path && o.mtime === x.mtime && o.size === x.size; });
  st.seq = r.seq; st.recent = r.recent;
  if (same) { for (const [i] of list.rows) if (i >= 100) list.rows.delete(i); list.asked = new Set([0]); count(r); list.render(); return; }
  st.count = r.count;
  st.terms = (st.text.match(/"[^"]*"|\S+/g) || []).filter(t => !/^(ext:|size:|file:|folder:|!|[a-z]:$)/i.test(t)).map(t => [...t.replace(/["*?]/g, '')].map(plain).join('')).filter(Boolean);
  list.load(r, keep);
  count(r);
  empty();
  if (!keep) {
    if (r.count) list.go(0, { quiet: true });
    else { list.curPath = null; preview.show(null); }
  }
}
function count(r) {
  found = num(r.count) + (r.recent ? L(' file gần đây', ' recent files') : L(' kết quả', r.count === 1 ? ' result' : ' results'));
  chosen();
  $('#count').dataset.tip = L('Tìm trong ', 'Found in ') + (r.ms < 1 ? L('chưa tới 1', 'under 1') : Math.round(r.ms)) + ' ms';
}
const filtered = () => st.exts.size + st.sizes.size + !!st.modified + !!st.created;
function empty() {
  const e = $('#empty');
  e.hidden = st.count > 0;
  if (st.count) return;
  const scan = st.drives.filter(d => d.state === 'scanning').map(d => d.root.replace(/\\$/, ''));
  const kids = [el('strong', {}, st.text ? L('Không có file nào khớp', 'No matching files') : L('Chưa có gì ở đây', 'Nothing here yet'))];
  if (scan.length) kids.push(el('p', {}, L(`Đang đọc danh sách file trên ${scan.join(', ')}. Kết quả sẽ tự hiện thêm.`, `Reading the file list on ${scan.join(', ')}. More results will appear on their own.`)));
  else if (st.text) kids.push(el('p', {}, L('Thử gõ ít chữ hơn. Không cần gõ dấu và không cần đúng thứ tự.', 'Try fewer words. Accents and word order do not matter.')));
  if (filtered() || st.kind !== 'all' || st.roots.size || st.scope)
    kids.push(el('button', { class: 'pill', onclick: clearFilters }, L('Bỏ hết bộ lọc', 'Clear all filters')));
  e.replaceChildren(...kids);
}
function clearFilters() {
  st.exts.clear(); st.sizes.clear(); st.roots.clear();
  st.modified = st.created = null;
  setScope(null, true);
  setKind('all', true);
  refreshFilters();
}
function setScope(p, quiet) {
  st.scope = p;
  const s = $('#scope');
  s.hidden = !p;
  s.replaceChildren(...(p ? [p.split('\\').filter(Boolean).pop(), el('button', { title: L('Tìm lại ở mọi nơi', 'Search everywhere again'), onclick: e => { e.preventDefault(); setScope(null); } }, icon('x'))] : []));
  if (p) s.dataset.tip = p;
  q.placeholder = p ? L('Tìm trong thư mục này', 'Search in this folder') : L('Tìm theo tên file hoặc thư mục', 'Search files and folders by name');
  if (!quiet) { q.focus(); search(); }
}
export const scopeTo = p => { q.value = st.text = ''; $('#clear').hidden = true; setScope(p); };

let typing;
q.addEventListener('input', () => {
  st.text = q.value;
  $('#clear').hidden = !q.value;
  clearTimeout(typing);
  typing = setTimeout(search, 35);
});
$('#clear').onclick = e => { e.preventDefault(); q.value = st.text = ''; $('#clear').hidden = true; q.focus(); search(); };

// ---------- Loại file ----------
const kindBox = $('#kinds'), kindSeg = segment(kindBox), KINDICON = { all: 'all', dir: 'folder', doc: 'doc', img: 'large', art: 'art', vid: 'vid', aud: 'aud', zip: 'zip', app: 'app' };
for (const [k, name] of KINDS) kindBox.append(el('button', { 'data-k': k, onclick: () => setKind(k) }, icon(KINDICON[k]), name));
$('#places').textContent = L('Tìm trong', 'Search in');
function setKind(k, quiet) {
  st.kind = k;
  st.exts.clear();
  kindSeg.pick($(`[data-k=${k}]`, kindBox), quiet === 'first');
  refreshFilters(quiet);
}

// ---------- Kiểu xem ----------
const viewSeg = segment($('#views')), VIEWS = ['details', 'small', 'medium', 'large'];
function setView(v, first) {
  pref.view = v;
  viewSeg.pick($(`[data-v=${v}]`), first);
  box.dataset.view = v;
  if (first) return;
  savePrefs();
  list.relayout();
}
$('#views').addEventListener('click', e => { const b = e.target.closest('button'); if (b) setView(b.dataset.v); });

// ---------- Sắp xếp ----------
function setSort(s, asc) {
  const d = SORTS.find(x => x[0] === s);
  pref.asc = asc ?? (pref.sort === s ? !pref.asc : d[2]);
  pref.sort = s;
  savePrefs();
  sortLabel();
  search();
}
function sortLabel() {
  $('#sort span').textContent = SORTS.find(x => x[0] === pref.sort)[1];
  head();
}
function dirWords(s) {
  return { name: [L('A đến Z', 'A to Z'), L('Z đến A', 'Z to A')], type: [L('A đến Z', 'A to Z'), L('Z đến A', 'Z to A')], path: [L('A đến Z', 'A to Z'), L('Z đến A', 'Z to A')], size: [L('Nhỏ trước', 'Smallest first'), L('Lớn trước', 'Largest first')],
    date: [L('Cũ trước', 'Oldest first'), L('Mới trước', 'Newest first')], created: [L('Cũ trước', 'Oldest first'), L('Mới trước', 'Newest first')], relevance: [L('Khớp nhất trước', 'Best first'), L('Khớp nhất sau', 'Best last')] }[s];
}
$('#sort').onclick = () => {
  const box = el('div', { class: 'menu' });
  const fill = () => {
    box.replaceChildren(
      ...SORTS.map(([s, n]) => el('button', { class: pref.sort === s ? 'sel' : '', onclick: () => { if (pref.sort !== s) setSort(s); fill(); } }, icon('check'), el('span', {}, n))),
      el('hr'),
      ...dirWords(pref.sort).map((n, i) => el('button', { class: pref.asc === !i ? 'sel' : '', onclick: () => { setSort(pref.sort, !i); fill(); } }, icon('check'), el('span', {}, n))));
  };
  fill();
  float($('#sort'), box);
};

// ---------- Tiêu đề cột, bấm để sắp xếp, mũi tên để lọc ----------
const COLS = [['name', L('Tên', 'Name'), 'c0'], ['date', L('Ngày sửa', 'Modified'), 'c1', 'modified'], ['created', L('Ngày tạo', 'Created'), 'c2', 'created'], ['type', L('Loại', 'Type'), 'c3', 'exts'], ['size', L('Dung lượng', 'Size'), 'c4', 'sizes']];
function head() {
  const active = { modified: st.modified, created: st.created, exts: st.exts.size, sizes: st.sizes.size };
  $('#head').replaceChildren(...COLS.map(([s, n, c, f]) => {
    const h = el('div', { class: 'hc ' + c + (pref.sort === s ? ' sorted' + (pref.asc ? '' : ' desc') : '') },
      el('button', { class: 'hs', onclick: () => setSort(s) }, el('span', {}, n), icon('down')));
    if (f) h.append(el('button', { class: 'hf' + (active[f] ? ' has' : ''), 'aria-label': L('Lọc theo ', 'Filter by ') + n.toLowerCase(), onclick: e => filterPanel(e.currentTarget, [f]) }, icon('filter')));
    return h;
  }));
}

// ---------- Bảng lọc ----------
async function facets() {
  let r;
  do r = await api('search', { q: ask(true) }); while (r.stale);
  const dates = DATES.filter(d => d[1] >= 0).map(d => midnight(d[1])).reverse();
  const f = await api('facets', { s: r.seq, sizes: SIZES.slice(1).map(s => s[1]).join(','), dates: dates.join(',') });
  const roll = a => {
    // Máy đếm theo từng khoảng rời; "7 ngày qua" phải gồm cả hôm nay.
    const n = dates.length + 1, v = Array.from({ length: n }, (_, i) => a[i] || 0), out = [];
    let sum = 0;
    for (let i = n - 1; i > 0; i--) out.push(sum += v[i]);
    return [...out, v[0]];
  };
  return { exts: f.exts, sizes: SIZES.map((_, i) => f.sizes[i] || 0), modified: roll(f.modified), created: roll(f.created) };
}
function filterPanel(anchor, only) {
  const box = el('div', { class: 'filters' + (only ? ' one' : '') });
  const pop = float(anchor, box, { cls: only ? 'narrow' : 'wide' });
  if (!pop) return;
  let f = null;
  const row = (n, on, c, max, click) => el('button', { class: 'fr' + (on ? ' sel' : ''), disabled: f && !c && !on, onclick: click, style: `--n:${max ? Math.max(c / max, c ? .015 : 0) : 0}` },
    icon('check'), el('span', {}, n), el('i', {}, f ? num(c) : ''));
  const done = () => { refreshFilters(); fill(); };
  const dateSec = (key, title) => {
    const cur = st[key], c = f?.[key] || [], max = Math.max(...c, 1);
    const inp = (v, name) => el('input', { type: 'date', value: v ? new Date(v * 1000 - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 10) : '', 'aria-label': name });
    const a = inp(cur?.from > 1 && cur.from, L('Từ ngày', 'From date')), b = inp(cur?.to < 4294967295 && cur?.to, L('Đến ngày', 'To date'));
    a.onchange = b.onchange = () => {
      const x = a.value && secs(new Date(a.value + 'T00:00')), y = b.value && secs(new Date(b.value + 'T23:59:59'));
      st[key] = x || y ? { from: x || 1, to: y || 4294967295 } : null;
      refreshFilters();
    };
    return el('section', {}, el('h3', {}, title), ...DATES.map(([n], i) => row(n, cur?.i === i, c[i], max, () => { st[key] = cur?.i === i ? null : { i }; done(); })),
      el('div', { class: 'range' }, el('span', {}, L('Từ', 'From')), a, el('span', {}, L('đến', 'to')), b));
  };
  const parts = {
    exts: () => {
      const l = f ? f.exts.slice(0, only ? 40 : 14) : [];
      for (const x of st.exts) if (!l.some(e => e[0] === x)) l.unshift([x, 0]);
      const max = l[0]?.[1] || 1;
      return el('section', {}, el('h3', {}, L('Loại file', 'File type')), ...l.map(([x, c]) => row(x ? TYPE[x] ? `${TYPE[x]} (.${x})` : '.' + x : L('Không có đuôi', 'No extension'), st.exts.has(x), c, max,
        () => { st.exts.has(x) ? st.exts.delete(x) : st.exts.add(x); done(); })));
    },
    sizes: () => { const max = f && Math.max(...f.sizes, 1); return el('section', {}, el('h3', {}, L('Dung lượng', 'Size')), ...SIZES.map(([n], i) => row(n, st.sizes.has(i), f?.sizes[i], max, () => { st.sizes.has(i) ? st.sizes.delete(i) : st.sizes.add(i); done(); }))); },
    modified: () => dateSec('modified', L('Ngày sửa', 'Modified')),
    created: () => dateSec('created', L('Ngày tạo', 'Created'))
  };
  const fill = () => {
    box.replaceChildren(...(only || ['exts', 'sizes', 'modified', 'created']).map(k => parts[k]()));
    if (!only && filtered()) box.append(el('button', { class: 'reset', onclick: () => { st.exts.clear(); st.sizes.clear(); st.modified = st.created = null; done(); } }, L('Bỏ lọc', 'Clear filters')));
  };
  fill();
  facets().then(x => { f = x; if (box.isConnected) fill(); }).catch(() => {});
}
$('#filter').onclick = () => filterPanel($('#filter'));
function refreshFilters(quiet) {
  const n = filtered();
  $('#filter').classList.toggle('has', n > 0);
  $('#filter span').textContent = L('Lọc', 'Filter') + (n ? ` (${n})` : '');
  head();
  drivesBar();
  if (!quiet) search();
}

// ---------- Các ổ ----------
const drives = $('#drives');
function drivesBar() {
  const old = new Map($$('.dv[data-r]', drives).map(d => [d.dataset.r, d]));
  for (const d of st.drives) {
    let b = old.get(d.root);
    if (!b) {
      b = el('button', { class: 'dv', 'data-r': d.root, onclick: () => { st.roots.has(d.root) ? st.roots.delete(d.root) : st.roots.add(d.root); refreshFilters(); } },
        icon(d.network ? 'net' : 'disk'), el('b'), el('span', { class: 'dl' }), el('span', { class: 'dn' }));
      drives.insertBefore(b, $('#place'));
    }
    old.delete(d.root);
    const name = d.root.replace(/\\$/, '');
    const [, letter, label, n] = b.children;
    letter.textContent = name;
    label.textContent = d.network && !d.label ? L('Mạng', 'Network') : d.label;
    n.textContent = d.state === 'offline' ? L('mất kết nối', 'offline') : num(d.items);
    b.dataset.state = d.state;
    b.classList.toggle('sel', st.roots.has(d.root));
    b.setAttribute('aria-pressed', st.roots.has(d.root));
    b.dataset.tip = (d.network ? L('Ổ mạng. ', 'Network drive. ') : '') + ({ scanning: L('Đang đọc danh sách file', 'Reading the file list'), refreshing: L('Đang cập nhật thay đổi', 'Catching up with changes'), ready: L('Đã có đủ danh sách file', 'File list is complete'), offline: L('Đang mất kết nối, vẫn tìm được theo danh sách lần trước', 'Offline. You can still search the last known list') })[d.state] +
      (d.total ? L(`. Còn trống ${bytes(d.free)} trên ${bytes(d.total)}`, `. ${bytes(d.free)} free of ${bytes(d.total)}`) : '') + (d.denied ? L(`. ${num(d.denied)} thư mục Windows không cho đọc`, `. Windows denied access to ${num(d.denied)} folders`) : '') + L('. Bấm để chỉ tìm trong ổ này.', '. Click to search only this drive.');
    b.removeAttribute('aria-label');
  }
  for (const d of old.values()) d.remove();
}
drives.append(el('button', { id: 'place', class: 'dv add', title: L('Thêm thư mục mạng để tìm, ví dụ \\\\maychu\\thumuc', 'Add a network folder to search, for example \\\\server\\share'), onclick: e => {
  const i = el('input', { type: 'text', placeholder: L('\\\\maychu\\thumuc', '\\\\server\\share'), spellcheck: false, 'aria-label': L('Đường dẫn thư mục mạng', 'Network folder path') });
  const f = el('form', { class: 'ask', onsubmit: ev => { ev.preventDefault(); if (i.value.trim()) { ipc('place', { path: i.value.trim() }); closeFloat(); note(L('Đang đọc ', 'Reading ') + i.value.trim()); setTimeout(poll, 400); } } },
    el('p', {}, L('Dán đường dẫn một thư mục trên máy chủ hoặc máy khác. Ổ mạng đã gắn chữ cái (như Z:) thì tự có sẵn.', 'Paste the path of a folder on a server or another PC. Network drives with a letter (like Z:) are already included.')), i, el('button', { class: 'pill main' }, L('Thêm', 'Add')));
  if (float(e.currentTarget, f, { cls: 'narrow' })) i.focus();
} }, icon('plus'), el('span', {}, L('Thêm nơi tìm', 'Add location'))));

let polling, visible = true, lastSearch = 0;
async function poll() {
  clearTimeout(polling);
  if (!visible) return;
  let busy = false;
  try {
    const s = await api('status');
    busy = s.loading || s.drives.some(d => d.state === 'scanning');
    const fresh = s.generation !== st.generation || busy;
    st.generation = s.generation; st.drives = s.drives;
    drivesBar();
    // Có file mới/đổi trên đĩa: làm mới danh sách khi người dùng không đang thao tác.
    if (fresh && performance.now() - lastSearch > 1500 && !floating() && !list.gliding && !list.dragging && performance.now() - touched > 900) {
      lastSearch = performance.now();
      const pickless = list.cur < 0;
      await search({ keep: true });
      if (pickless && st.count && !list.curPath) list.go(0, { quiet: true });
    }
  } catch { /* thử lại ở lượt sau */ }
  polling = setTimeout(poll, busy ? 700 : 2000);
}
let touched = 0;
for (const t of ['keydown', 'pointerdown', 'wheel']) addEventListener(t, () => { touched = performance.now(); }, { capture: true, passive: true });

// ---------- Chuột trong danh sách ----------
const at = e => e.target.closest?.('.it')?.idx ?? -1;
let press = null, dwell;
/** Ảnh nhỏ đi theo con trỏ khi kéo ra ngoài: hình của file, thêm số lượng khi kéo nhiều. Con trỏ nằm ở điểm (x, y). */
function ghost({ i, pic }) {
  const ic = list.els.get(list.rows.get(i)?.path)?.firstChild, own = ic?.firstChild, ready = m => m?.complete && m.naturalWidth;
  const img = ready(pic) ? pic : ready(own) ? own : null, photo = !img || img === pic || ic.classList.contains('photo');
  const k = Math.max(1, devicePixelRatio), n = list.sel.size, room = 176, max = photo ? 116 : 64;
  // Chưa có hình nào kịp tải thì là một tờ giấy trắng.
  const iw = img?.naturalWidth ?? 52, ih = img?.naturalHeight ?? 66, s = Math.min(max / iw, max / ih, 1.6 / k), w = iw * s, h = ih * s;
  const c = document.createElement('canvas'), g = c.getContext('2d', { willReadFrequently: true });
  c.width = c.height = Math.round(room * k);
  g.scale(k, k);
  g.translate(room / 2, room / 2);
  g.imageSmoothingQuality = 'high';
  for (const [turn, alpha] of [[.11, .5], [-.07, .7], [0, .94]].slice(3 - Math.min(3, n))) {
    g.save();
    g.rotate(turn);
    g.globalAlpha = alpha;
    if (photo) {
      g.beginPath();
      g.roundRect(-w / 2, -h / 2, w, h, 9);
      g.save();
      g.shadowColor = 'rgb(0 0 0/.35)'; g.shadowBlur = 12 * k; g.shadowOffsetY = 4 * k;
      g.fillStyle = '#fff'; g.fill();
      g.restore();
      g.clip();
    }
    if (img) g.drawImage(img, -w / 2, -h / 2, w, h);
    g.restore();
  }
  if (n > 1) {
    g.font = `600 12.5px ${getComputedStyle(document.body).fontFamily}`;
    const t = num(n), tw = Math.max(22, g.measureText(t).width + 13), x = Math.min(w / 2, room / 2 - tw / 2 - 2), y = -h / 2;
    g.beginPath();
    g.roundRect(x - tw / 2, y - 11, tw, 22, 11);
    g.fillStyle = '#0a6cf0'; g.fill();
    g.lineWidth = 1.5; g.strokeStyle = '#fff'; g.stroke();
    g.fillStyle = '#fff'; g.textAlign = 'center'; g.textBaseline = 'middle';
    g.fillText(t, x, y + .5);
  }
  return { png: c.toDataURL(), x: Math.round(room / 2 * k), y: Math.round((room / 2 + h / 2 - 10) * k) };
}
view.addEventListener('pointerdown', e => {
  if (bar.contains(e.target)) return;
  const i = at(e);
  if (i < 0) { if (e.button === 0) { list.sel.clear(); chosen(); list.render(); } return; }
  if (e.button === 0) {
    press = { i, x: e.clientX, y: e.clientY, late: list.sel.has(i) && list.sel.size > 1 && !e.ctrlKey && !e.shiftKey };
    if (!press.late) list.go(i, { shift: e.shiftKey, ctrl: e.ctrlKey, hold: true });
    // Hình đủ nét để kéo; khung xem trước cũng dùng lại đúng hình này.
    const row = list.rows.get(i);
    if (row && row.size < 3e7 && THUMB.has(extOf(row)) && extOf(row) !== 'svg') {
      press.pic = new Image();
      press.pic.src = url('thumb', { p: row.path, w: Math.round(176 * Math.max(1, devicePixelRatio)), t: row.mtime });
    }
  } else if (e.button === 2 && !(list.sel.has(i) && list.sel.size > 1)) list.go(i);
});
addEventListener('pointermove', e => {
  if (!press || !(e.buttons & 1)) return;
  if (Math.hypot(e.clientX - press.x, e.clientY - press.y) <= 6) return;
  const p = press;
  press = null;
  list.dragging = true;
  clearTimeout(dwell);
  act('drag', null, { ghost: ghost(p) });
});
addEventListener('pointerup', () => { const p = press; press = null; p?.late ? list.go(p.i) : list.settle(); });
view.addEventListener('dblclick', e => { if (at(e) >= 0) act('open'); });
view.addEventListener('contextmenu', e => { const i = at(e); if (i >= 0) menu(e.clientX, e.clientY, i); });
view.addEventListener('pointerover', e => {
  clearTimeout(dwell);
  const i = at(e);
  if (i < 0 || !pref.hover || !pref.show || e.buttons) return;
  dwell = setTimeout(async () => {
    if (floating() || list.gliding || list.sel.size > 1) return;
    const r = list.rows.get(i);
    if (r) { preview.show(r, { from: list.screenRect(i), hover: true }); list.render(); }
  }, 330);
});
// Rời danh sách sang khung xem trước thì giữ file đang xem; đi chỗ khác thì trở về file đang chọn.
view.addEventListener('pointerleave', e => {
  clearTimeout(dwell);
  const r = list.rows.get(list.cur);
  if (!r || !pref.show || !preview.seen() || preview.seen() === r.path || e.relatedTarget?.closest?.('#pane, #split')) return;
  dwell = setTimeout(() => { if (list.rows.get(list.cur) === r && !document.querySelector('#pane:hover')) { preview.show(r, { from: list.screenRect(list.cur), hover: true }); list.render(); } }, 420);
});
view.addEventListener('wheel', e => {
  e.preventDefault();
  clearTimeout(dwell);
  if (e.ctrlKey) {
    const now = performance.now();
    if (now - (view.zoomed || 0) < 180) return;
    view.zoomed = now;
    const i = VIEWS.indexOf(pref.view) + (e.deltaY < 0 ? 1 : -1);
    if (VIEWS[i]) setView(VIEWS[i]);
    return;
  }
  const d = e.deltaMode === 1 ? e.deltaY * 34 : e.deltaMode === 2 ? e.deltaY * list.H : e.deltaY;
  list.scrollTo(list.target + d);
}, { passive: false });
bar.addEventListener('pointerdown', e => {
  e.preventDefault(); e.stopPropagation();
  const h = thumb.offsetHeight, top = bar.getBoundingClientRect().top;
  const grab = e.target === thumb ? e.clientY - thumb.getBoundingClientRect().top : h / 2;
  const move = v => list.scrollTo((v.clientY - top - grab) / (bar.clientHeight - h) * list.max, false);
  bar.setPointerCapture(e.pointerId);
  bar.classList.add('held');
  if (e.target !== thumb) move(e);
  bar.onpointermove = move;
  bar.onpointerup = () => { bar.onpointermove = bar.onpointerup = null; bar.classList.remove('held'); };
});

function item(name, key, op) { return el('button', { onclick: () => { closeFloat(); op(); } }, el('span', {}, name), key ? el('kbd', {}, key) : null); }
function menu(x, y, i) {
  const r = list.rows.get(i), many = list.sel.size > 1;
  if (!r) return;
  const folder = r.dir ? r.path : parentOf(r.path);
  float({ x, y }, el('div', { class: 'menu' },
    item(many ? L(`Mở ${Math.min(10, list.sel.size)} mục`, `Open ${Math.min(10, list.sel.size)} items`) : L('Mở', 'Open'), 'Enter', () => act('open')),
    !r.dir && !many ? item(L('Mở bằng…', 'Open with…'), '', () => act('openwith')) : null,
    item(L('Mở thư mục chứa', 'Show in folder'), 'Ctrl+Enter', () => act('reveal')),
    many ? null : item(r.dir ? L('Tìm trong thư mục này', 'Search in this folder') : L('Tìm trong cùng thư mục', 'Search in the same folder'), '', () => scopeTo(folder)),
    el('hr'),
    item(many ? L('Sao chép các file', 'Copy files') : r.dir ? L('Sao chép thư mục', 'Copy folder') : L('Sao chép file', 'Copy file'), 'Ctrl+C', () => act('copy')),
    item(L('Sao chép đường dẫn', 'Copy path'), 'Ctrl+Shift+C', () => act('copypath')),
    el('hr'),
    many ? null : item(L('Thuộc tính', 'Properties'), 'Alt+Enter', () => act('properties')),
    item(L('Menu đầy đủ của Windows', 'Full Windows menu'), '', () => act('explorer'))));
}

function speak(lang) {
  if ((lang === 'en') === en) return closeFloat();
  sessionStorage.kept = JSON.stringify({ boot: { prefs: pref, autostart: boot.autostart }, text: q.value });
  ipc('prefs', { prefs: pref });
  ipc('lang', { lang });
}
$('#more').onclick = () => {
  const box = el('div', { class: 'menu' });
  const sw = (name, on, set) => el('button', { class: on ? 'sel' : '', role: 'switch', 'aria-checked': on, onclick: () => { set(!on); fill(); } }, icon('check'), el('span', {}, name));
  const fill = () => box.replaceChildren(
    sw(L('Rê chuột là xem trước', 'Preview on hover'), pref.hover, v => setPref('hover', v)),
    sw(L('Hiệu ứng chuyển động', 'Motion effects'), pref.motion, v => { setPref('motion', v); setCalm(!v); }),
    sw(L('Tự chạy khi bật máy', 'Start with Windows'), boot.autostart, v => { boot.autostart = v; ipc('autostart', { on: v }); }),
    el('hr'),
    ...[['vi', 'Tiếng Việt'], ['en', 'English']].map(([l, n]) => el('button', { class: (l === 'en') === en ? 'sel' : '', role: 'menuitemradio', 'aria-checked': (l === 'en') === en, onclick: () => speak(l) }, icon('check'), el('span', { lang: l }, n))),
    el('hr'),
    el('button', { onclick: () => { closeFloat(); ipc('rescan'); note(L('Đang quét lại các ổ', 'Rescanning drives')); } }, icon('check'), el('span', {}, L('Quét lại các ổ', 'Rescan drives')), el('kbd', {}, 'F5')),
    el('hr'),
    el('dl', { class: 'keys' }, ...[[L('Mở nhanh từ mọi nơi', 'Open from anywhere'), boot.hotkey], [L('Xem toàn màn hình', 'Full screen preview'), L('Phím cách', 'Space')], [L('Phóng to nội dung', 'Zoom the preview'), L('Ctrl+lăn chuột', 'Ctrl+scroll')], [L('Dời nội dung', 'Pan the preview'), L('Kéo chuột, Alt+mũi tên', 'Drag, Alt+arrows')], [L('Đổi cỡ biểu tượng', 'Change icon size'), L('Ctrl+lăn trên danh sách', 'Ctrl+scroll on the list')], [L('Bật/tắt xem trước', 'Toggle preview'), 'Ctrl+P'], [L('Bật/tắt thanh bên', 'Toggle sidebar'), 'Ctrl+B'], [L('Về ô tìm kiếm', 'Go to search box'), 'Ctrl+F']]
      .filter(k => k[1]).flatMap(([a, b]) => [el('dt', {}, a), el('dd', {}, el('kbd', {}, b))])),
    el('hr'),
    el('button', { onclick: () => ipc('quit') }, icon('check'), el('span', {}, L('Thoát hẳn', 'Quit'))));
  fill();
  float($('#more'), box);
};

// ---------- Khung xem trước: kéo rộng hẹp, bật tắt ----------
const body = $('#body');
function layoutPane() {
  body.style.setProperty('--pane', (pref.pane * 100).toFixed(2) + '%');
  body.classList.toggle('solo', !pref.show);
  $('#toggle').classList.toggle('sel', pref.show);
}
let closing;
$('#toggle').onclick = () => {
  const p = $('#pane'), on = !pref.show, far = Math.min(90, p.offsetWidth || 90);
  setPref('show', on);
  closing?.cancel();
  closing = null;
  if (on || calm.matches) {
    layoutPane();
    if (on && list.cur >= 0) list.go(list.cur, { quiet: true });
    if (on && !calm.matches) p.animate([{ transform: `translateX(${far}px)`, opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 280, easing: SOFT });
    return;
  }
  // Trượt ra xong mới bỏ khỏi bố cục, nên danh sách chỉ phải xếp lại một lần.
  $('#toggle').classList.remove('sel');
  closing = p.animate([{ transform: 'none', opacity: 1 }, { transform: `translateX(${far}px)`, opacity: 0 }], { duration: 170, easing: 'ease-in', fill: 'forwards' });
  closing.onfinish = () => { layoutPane(); closing?.cancel(); closing = null; };
};

// ---------- Thanh bên ----------
const side = $('#side'), narrow = matchMedia('(width < 1000px)');
let peek = false;
const sideOn = () => narrow.matches ? peek : pref.side;
function layoutSide() {
  document.body.classList.toggle('noside', narrow.matches || !pref.side);
  document.body.classList.toggle('peek', narrow.matches && peek);
}
function toggleSide() {
  const was = sideOn(), over = narrow.matches;
  if (over) peek = !peek; else setPref('side', !pref.side);
  const slide = [{ transform: 'translateX(-216px)' }, { transform: 'none' }];
  if (calm.matches) return layoutSide();
  if (was && over) { side.animate(slide.reverse(), { duration: 180, easing: 'ease-in' }).onfinish = layoutSide; return; }
  layoutSide();
  if (!was) side.animate(slide, { duration: 300, easing: SOFT });
  else side.animate([{ transform: 'none', visibility: 'visible' }, { transform: 'translateX(-216px)', visibility: 'visible' }], { duration: 300, easing: SOFT });
  if (!over) $('#main').animate([{ transform: `translateX(${was ? 220 : -220}px)` }, { transform: 'none' }], { duration: 300, easing: SOFT });
}
$('#sidebtn').onclick = toggleSide;
narrow.addEventListener('change', () => { peek = false; layoutSide(); });
addEventListener('pointerdown', e => { if (peek && !e.target.closest('#side, #sidebtn, #lights, #float')) toggleSide(); }, true);

$('#split').addEventListener('pointerdown', e => {
  const s = e.currentTarget, r = body.getBoundingClientRect();
  s.setPointerCapture(e.pointerId);
  body.classList.add('sizing');
  s.onpointermove = v => { pref.pane = Math.max(.26, Math.min(.7, (r.right - v.clientX) / r.width)); layoutPane(); };
  s.onpointerup = () => { s.onpointermove = s.onpointerup = null; body.classList.remove('sizing'); savePrefs(); preview.resized(); };
});
let sizeTimer;
new ResizeObserver(() => {
  if (!list.g) return;
  list.measure();
  if (list.pos > list.max) { list.pos = list.target = list.max; }
  list.render();
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(preview.resized, 160);
}).observe(view);

// ---------- Bàn phím ----------
addEventListener('keydown', e => {
  const inQ = document.activeElement === q, inField = /^(INPUT|TEXTAREA)$/.test(document.activeElement?.tagName) && !inQ;
  const k = e.key, ctrl = e.ctrlKey;
  if (k === 'Escape') {
    if (floating()) return closeFloat();
    if (preview.isFull()) return preview.full(false);
    if (q.value) return $('#clear').onclick(e);
    if (st.scope) return setScope(null);
    return ipc('close');
  }
  if (e.altKey && k === 'F4') { e.preventDefault(); return ipc('close'); }
  if (floating()) return;
  if (ctrl && k.toLowerCase() === 'b') { e.preventDefault(); return toggleSide(); }
  if (ctrl && k.toLowerCase() === 'p') { e.preventDefault(); return $('#toggle').click(); }
  if (ctrl && (k.toLowerCase() === 'f' || k.toLowerCase() === 'l')) { e.preventDefault(); q.focus(); return q.select(); }
  if (k === 'F5') { e.preventDefault(); ipc('rescan'); return note(L('Đang quét lại các ổ', 'Rescanning drives')); }
  if (inField) return;
  // Phóng to và dời nội dung của khung xem trước mà không cần chuột.
  if (ctrl && '+=-_0'.includes(k)) { e.preventDefault(); return preview.zoomKey({ '=': '+', _: '-' }[k] || k); }
  const way = e.altKey && { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[k];
  if (way) { e.preventDefault(); return preview.pan(...way); }
  const g = list.g, page = Math.max(1, Math.floor((list.H - list.top) / g.h) - 1) * g.cols;
  const step = { ArrowDown: g.cols, ArrowUp: -g.cols, PageDown: page, PageUp: -page }[k] ?? (!inQ || preview.isFull() ? { ArrowLeft: -1, ArrowRight: 1, Home: -1e12, End: 1e12 }[k] : undefined);
  if (step && !e.altKey) { e.preventDefault(); return list.go((list.cur < 0 ? -1 : list.cur) + step, { shift: e.shiftKey }); }
  if (k === 'Enter') { e.preventDefault(); return act(e.altKey ? 'properties' : ctrl ? 'reveal' : 'open'); }
  if (k === ' ' && !inQ) { e.preventDefault(); return preview.full(!preview.isFull()); }
  if (ctrl && k.toLowerCase() === 'c') {
    if (e.shiftKey) { e.preventDefault(); return act('copypath'); }
    if (getSelection().toString() || (inQ && q.selectionStart !== q.selectionEnd)) return;
    e.preventDefault();
    return act('copy');
  }
  if (ctrl && k.toLowerCase() === 'a' && !inQ) {
    e.preventDefault();
    list.sel = new Set(Array.from({ length: Math.min(st.count, 20000) }, (_, i) => i));
    chosen();
    return list.render();
  }
  if (ctrl && '1234'.includes(k)) return setView(VIEWS[k - 1]);
  // Gõ chữ ở đâu cũng vào ô tìm kiếm.
  if (!inQ && k.length === 1 && !ctrl && !e.altKey) q.focus();
});
// Phím cách khi vừa tìm xong và con trỏ ở cuối chữ vẫn là gõ chữ; Ctrl+Space xem toàn màn hình ngay từ ô gõ.
q.addEventListener('keydown', e => { if (e.key === ' ' && e.ctrlKey) { e.preventDefault(); preview.full(!preview.isFull()); } });

// ---------- Cửa sổ ----------
$('#lights').addEventListener('click', e => { const b = e.target.closest('button'); if (b) ipc(b.dataset.op); });
$('#grip-top').addEventListener('pointerdown', () => ipc('size'));
addEventListener('contextmenu', e => { if (!/^(INPUT)$/.test(e.target.tagName)) e.preventDefault(); });
addEventListener('dragstart', e => e.preventDefault());
const idle = () => document.documentElement.classList.toggle('idle', !document.hasFocus());
addEventListener('focus', idle); addEventListener('blur', idle);

window.tn = {
  show(was) {
    visible = true;
    document.body.classList.remove('asleep');
    if (!was) { q.focus(); q.select(); }
    poll();
  },
  hide() { visible = false; closeFloat(); document.body.classList.add('asleep'); preview.pause(); },
  dragged() { list.dragging = false; press = null; list.settle(); },
  state({ max }) {
    document.body.classList.toggle('max', max);
    $('[data-op=max] path').setAttribute('d', max ? 'M3.500 6h5' : 'M6 3v6M3 6h6');
    $('[data-op=max]').dataset.tip = max ? L('Thu lại', 'Restore') : L('Phóng to', 'Maximize');
  },
  list, st
};

// ---------- Khởi động ----------
setView(pref.view, true);
setKind('all', 'first');
layoutPane();
layoutSide();
sortLabel();
$$('.glass.bend').forEach(glaze);
list.measure();
preview.start($('#pane'));
if (kept.text) { q.value = st.text = kept.text; $('#clear').hidden = false; }
q.focus();
// Hiện giao diện ngay, danh sách chảy vào khi nạp xong.
requestAnimationFrame(() => { document.body.classList.remove('asleep'); ipc('ready'); });
api('status').then(s => { st.drives = s.drives; st.generation = s.generation; drivesBar(); }).catch(() => {}).finally(() => search().then(poll));
