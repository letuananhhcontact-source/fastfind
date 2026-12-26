// Khung xem trước: mỗi loại file một cách hiện, chuyển cảnh loang ra như giọt nước.
import { $, $$, el, icon, calm, animate, segment, tint, colorsOf, seeThrough } from '/water.js';
import { api, url, num, bytes, clock, dmy, extOf, typeOf, named, parentOf, act, ipc, note, scopeTo, getPref, LANG } from '/app.js';
import { L, en } from '/lang.js';

let pane, face, cur = null, shownAt = 0, wide = false, late;
const dpr = () => Math.max(1, devicePixelRatio);

export const isFull = () => wide;
export function start(p) { pane = p; blank(); }
export function pause() { $$('video,audio', pane).forEach(m => m.pause()); }
export const resized = () => face?.fit?.();
/** Phím tắt: '+', '-', '0' để phóng, thu, vừa khung; pan để dời nội dung. */
export const zoomKey = k => face?.zoomKey?.(k);
export const pan = (dx, dy) => face?.pan?.(dx, dy);

function blank() {
  swap(el('div', { class: 'face hollow' }, el('p', {}, L('Rê chuột hoặc chọn một file để xem nội dung ở đây.', 'Hover over or select a file to see what is inside.'))), null, true);
}

/** Thay mặt kính: mặt mới loang ra từ dòng vừa chọn, mặt cũ nằm dưới tới khi bị phủ kín. */
function swap(next, from, quick) {
  const old = $$('.face', pane);
  pane.append(next);
  face = next;
  const gone = () => old.forEach(o => { o.stop?.(); o.remove(); });
  old.forEach(o => { $$('video,audio', o).forEach(m => m.pause()); o.stopped = true; });
  if (!old.length || quick || calm.matches) return gone();
  const r = pane.getBoundingClientRect();
  const y = from ? Math.max(0, Math.min(r.height, from.y + from.h / 2 - r.top)) : r.height / 2;
  const far = Math.hypot(r.width, Math.max(y, r.height - y)) + 40;
  // Bán kính theo hai trục khác nhau một chút để mép loang giống nước hơn hình tròn máy móc.
  const a = next.animate([
    { clipPath: `ellipse(0px 0px at -6px ${y}px)` },
    { clipPath: `ellipse(${far * .34}px ${far * .24}px at ${r.width * .06}px ${y}px)`, offset: .32 },
    { clipPath: `ellipse(${far * 1.08}px ${far * 1.02}px at ${r.width * .1}px ${y}px)` }
  ], { duration: 460, easing: 'cubic-bezier(.3,.05,.2,1)' });
  a.onfinish = gone;
  a.oncancel = gone;
  old.forEach(o => o.animate([{ transform: 'none' }, { transform: 'scale(.985)', opacity: .5 }], { duration: 460, fill: 'forwards' }));
}

// ---------- Hiện một file ----------
export const seen = () => cur?.path;
export function show(row, { from, hover } = {}) {
  if (!row) { cur = null; tint(null); return blank(); }
  if (!getPref('show') && !wide) { cur = null; return; }
  if (cur && cur.path === row.path && cur.mtime === row.mtime) return;
  cur = row;
  const now = performance.now(), rush = now - shownAt < 170;
  shownAt = now;
  const f = el('div', { class: 'face' });
  const stage = el('div', { class: 'stage' });
  f.append(stage, facts(row, f));
  f.stage = stage;
  f.row = row;
  swap(f, from, rush);
  clearTimeout(late);
  // Giữ phím mũi tên để lướt nhanh thì chỉ nạp nội dung khi dừng lại.
  late = setTimeout(() => fillFace(f, row), rush ? 130 : hover ? 0 : 20);
}

const live = f => face === f && !f.stopped;

async function fillFace(f, row) {
  if (!live(f)) return;
  const stage = f.stage, slow = setTimeout(() => stage.classList.add('loading'), 220);
  const wait = setTimeout(() => {
    if (!live(f)) return;
    stage.classList.add('slow');
    stage.append(el('p', { class: 'wait glass deep' }, L('Đang mở file', 'Opening file') + (row.size > 2e7 ? L(' nặng ', ', ') + bytes(row.size) : '')));
  }, 1600);
  tint(BYTYPE[extOf(row)] || null);
  let base = poster(f, row), info;
  try { info = await api('info', { p: row.path }); } catch (e) { info = { error: e.message }; }
  if (!live(f)) return clearTimeout(slow);
  if (info.error) { clearTimeout(slow); clearTimeout(wait); stage.classList.remove('loading'); return plate(f, row, info.error); }
  f.facts(info);
  // Lối tắt: cho xem luôn nội dung của file nó trỏ tới.
  if (info.target && !/\.(exe|msc|bat|cmd|com)$/i.test(info.target)) {
    const t = await api('info', { p: info.target }).catch(() => null);
    if (!live(f)) return clearTimeout(slow), clearTimeout(wait);
    if (t && !t.error && t.kind !== 'none') {
      row = { path: t.path, name: t.path.split('\\').pop(), dir: t.dir, size: t.size, mtime: t.modified, ctime: t.created };
      info = t;
      base = poster(f, row);
    }
  }
  try {
    await (VIEW[info.kind] || VIEW.none)(f, row, info, base);
  } catch (e) {
    if (live(f)) plate(f, row, e.message || L('Không đọc được file này', 'Could not read this file'));
  }
  clearTimeout(slow);
  clearTimeout(wait);
  stage.classList.remove('loading', 'slow');
  const w = $('.wait', stage);
  if (w) w.animate([{ opacity: 1 }, { opacity: 0, transform: 'translate(-50%, 12px) scale(.9)' }], { duration: 260, easing: 'ease-in' }).finished.finally(() => w.remove());
}

const BYTYPE = {
  pdf: [[4, 62], [24, 60]], xls: [[150, 55], [172, 50]], xlsx: [[150, 55], [172, 50]], csv: [[150, 55], [172, 50]],
  doc: [[214, 66], [200, 60]], docx: [[214, 66], [200, 60]], ppt: [[18, 72], [34, 70]], pptx: [[18, 72], [34, 70]],
  zip: [[42, 62], [28, 55]], rar: [[42, 62], [28, 55]], '7z': [[42, 62], [28, 55]]
};

/** Ảnh nhỏ hiện tạm trong lúc nạp bản đầy đủ. */
function poster(f, row) {
  const x = extOf(row);
  if (row.dir || /^(lnk|ttf|otf|ttc|woff2?|txt|md|json|js|csv|log|html|css|zip|rar|7z|exe|docx?|xlsx?|pptx?)$/.test(x)) return null;
  const img = new Image();
  img.draggable = false;
  img.className = 'poster';
  img.src = x === 'svg' ? url('raw', { p: row.path }) : url('thumb', { p: row.path, w: Math.round(176 * dpr()), t: row.mtime });
  const p = { img, ready: img.decode().then(() => true, () => false) };
  p.ready.then(ok => {
    if (!ok || !live(f)) return;
    const c = colorsOf(img);
    if (c) tint(c);
    if (!f.stage.firstElementChild) f.stage.append(img);
  });
  return p;
}
const dropPoster = (f, base) => { if (base) base.img.remove(); };

/** Không xem được nội dung: biểu tượng lớn, lý do, và việc có thể làm tiếp. */
function plate(f, row, text) {
  const s = f.stage;
  $$('.poster', s).forEach(p => p.remove());
  const x = extOf(row);
  s.replaceChildren(el('div', { class: 'plate' },
    el('img', { alt: '', draggable: false, src: url('icon', { p: row.path, e: row.dir ? 'folder' : /^(exe|lnk|ico|url|msi|)$/.test(x) ? '' : x, w: Math.round(112 * dpr()) }), onerror: e => e.target.remove() }),
    text ? el('p', {}, text) : null));
}

// ---------- Thông tin file ----------
const DAYS = en ? ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'] : ['Chủ nhật', 'Thứ hai', 'Thứ ba', 'Thứ tư', 'Thứ năm', 'Thứ sáu', 'Thứ bảy'];
const past = (n, vi, unit) => L(`${n.toLocaleString(LANG)} ${vi} trước`, `${n.toLocaleString(LANG)} ${unit}${n === 1 ? '' : 's'} ago`);
function ago(s) {
  const d = Date.now() / 1000 - s;
  if (d < 0) return '';
  if (d < 90) return L('vừa xong', 'just now');
  if (d < 3600) return L(`${Math.round(d / 60)} phút trước`, `${Math.round(d / 60)} min ago`);
  if (d < 86400) return past(Math.round(d / 3600), 'giờ', 'hour');
  if (d < 86400 * 30) return past(Math.round(d / 86400), 'ngày', 'day');
  if (d < 86400 * 365) return past(Math.round(d / 86400 / 30.4), 'tháng', 'month');
  return past(Math.floor(d / 86400 / 365.25 * 10 + .5) / 10, 'năm', 'year');
}
function stamp(s) {
  if (!s || s <= 0) return [L('Không rõ', 'Unknown'), ''];
  const d = new Date(s * 1000);
  return [`${dmy(d)} ${clock(d)}`, `${DAYS[d.getDay()]}, ${ago(s)}`];
}
const VIDEO = /^(mp4|mov|mkv|avi|wmv|webm|m4v|flv|3gp|mts)$/;
/** Tên loại dễ hiểu; loại lạ thì dùng tên Windows đang ghi. */
function kindOf(row, info) {
  const x = extOf(row), n = typeOf(row);
  if (row.dir) return n;
  if (PHOTO.test(x)) return L('Ảnh ' + n, n + ' image');
  if (/^(zip|rar|7z|tar|gz|cab|iso)$/.test(x)) return L('File nén', 'Archive');
  if (x === 'lnk') return L('Lối tắt', 'Shortcut');
  if (VIDEO.test(x)) return L('Video ' + n, n + ' video');
  return !named(x) && info?.type && !/^\S+ file$/i.test(info.type) ? info.type : n;
}
const TOOLMADE = /^(openpyxl|python-docx|python-pptx|Steve Canny|Apache POI|Un-named)$/i;
const say = v => v.replace(/ frames\/second$/, L(' hình/giây', ' fps')).replace(/ sec\.$/, L(' giây', ' s')).replace(/^(\d+)\.\d\d (hình|fps)/, '$1 $2').replace(/(\d)([kM]bps)$/, '$1 $2').replace(/^ISO-/, '')
  .replace(/ (\d+):(\d\d) (AM|PM)$/, (_, h, m, p) => ` ${String(h % 12 + (p === 'PM' ? 12 : 0)).padStart(2, '0')}:${m}`);
const PHOTO = /^(jpe?g|jfif|png|gif|webp|hei[cf]|avif|bmp|tiff?|svg)$/;
const cell = (label, [v, sub]) => el('div', { class: 'cell' }, el('dt', {}, label), el('dd', {}, v, sub ? el('small', {}, sub) : null));

function facts(row, f) {
  const box = el('div', { class: 'facts' });
  const parts = row.path.split('\\').filter(Boolean);
  const unc = row.path.startsWith('\\\\');
  const crumbs = el('nav', { class: 'crumbs', 'aria-label': L('Vị trí', 'Location') });
  parts.slice(0, -1).forEach((p, i) => {
    const full = (unc ? '\\\\' : '') + parts.slice(0, i + 1).join('\\') + (i === 0 && !unc ? '\\' : '');
    crumbs.append(el('button', { 'data-tip': L('Mở ', 'Open ') + full, onclick: () => act('open', [full]) }, p));
  });
  const size = v => cell(L('Dung lượng', 'Size'), v);
  const grid = el('dl', { class: 'grid' },
    row.dir ? size([L('Đang tính', 'Calculating'), '']) : size([bytes(row.size), row.size >= 1000 ? num(row.size) + L(' byte', ' bytes') : '']),
    cell(L('Loại', 'Type'), [kindOf(row), extOf(row) ? '.' + extOf(row) : '']),
    cell(L('Tạo lúc', 'Created'), stamp(row.ctime)),
    cell(L('Sửa lần cuối', 'Modified'), stamp(row.mtime)));
  const extra = el('dl', { class: 'extra' }), more = el('div', { class: 'more' }, el('div', {}, extra));
  box.append(
    el('div', { class: 'title' }, el('h2', { title: row.name }, row.name),
      el('div', { class: 'acts' },
        el('button', { class: 'pill main', onclick: () => act('open', [row.path]) }, icon('open'), L('Mở', 'Open')),
        el('button', { class: 'pill round', title: L('Mở thư mục chứa file (Ctrl+Enter)', 'Show in folder (Ctrl+Enter)'), onclick: () => act('reveal', [row.path]) }, icon('folder')),
        el('button', { class: 'pill round', title: L('Sao chép đường dẫn', 'Copy path'), onclick: () => { act('copypath', [row.path]); note(L('Đã sao chép đường dẫn', 'Path copied')); } }, icon('copy')),
        el('button', { class: 'pill round', title: L('Xem lớn (phím cách)', 'Full screen (Space)'), onclick: () => full(!wide) }, icon('full')))),
    crumbs, grid, more);
  queueMicrotask(() => crumbs.scrollLeft = 1e5);
  f.setSize = v => grid.firstChild.replaceWith(size(v));
  f.addFacts = (list, first) => {
    for (const [k, v] of list) {
      if (!v || TOOLMADE.test(v) || [...extra.children].some(d => d.firstChild.textContent === k)) continue;
      const d = el('div', {}, el('dt', {}, k), el('dd', v.length > 18 ? { 'data-tip': say(v) } : {}, say(v)));
      first ? extra.prepend(d) : extra.append(d);
    }
    if (extra.children.length) requestAnimationFrame(() => more.classList.add('on'));
  };
  f.facts = info => {
    grid.children[1].replaceWith(cell(L('Loại', 'Type'), [kindOf(row, info), info.ext ? '.' + info.ext : '']));
    grid.children[2].replaceWith(cell(L('Tạo lúc', 'Created'), stamp(info.created)));
    grid.children[3].replaceWith(cell(L('Sửa lần cuối', 'Modified'), stamp(info.modified)));
    if (!info.dir) f.setSize([bytes(info.size), info.size >= 1000 ? num(info.size) + L(' byte', ' bytes') : '']);
    const l = [];
    if (info.attrs.length) l.push([L('Thuộc tính', 'Attributes'), info.attrs.join(', ')]);
    if (!info.dir) api('props', { p: row.path }).then(p => live(f) && f.addFacts([...p, ...l])).catch(() => live(f) && f.addFacts(l));
    else f.addFacts(l);
  };
  return box;
}

// ---------- Thanh công cụ nhỏ nổi trên nội dung ----------
function tools(f, { zoom, one, fits, label, turn }) {
  const t = el('div', { class: 'tools glass deep' });
  const lab = el('button', { class: 'lab', title: L('Xem đúng cỡ thật (100%)', 'Actual size (100%)'), onclick: one });
  const fit = el('button', { title: L('Vừa khung (Ctrl+0)', 'Fit to view (Ctrl+0)'), onclick: fits }, icon('whole'));
  if (label) t.append(el('span', { class: 'where' }));
  t.append(el('button', { title: L('Thu nhỏ (Ctrl và -)', 'Zoom out (Ctrl and -)'), onclick: () => zoom(1 / 1.3) }, icon('minus')), lab, el('button', { title: L('Phóng to (Ctrl và +)', 'Zoom in (Ctrl and +)'), onclick: () => zoom(1.3) }, icon('plus')), fit);
  if (turn) t.append(el('button', { title: L('Xoay', 'Rotate'), onclick: turn }, icon('turn')));
  f.stage.append(t);
  return {
    zoom: v => { const s = v < .0995 ? (v * 100).toLocaleString(LANG, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + '%' : Math.round(v * 100) + '%'; if (lab.textContent !== s) lab.textContent = s; },
    where: v => { const w = $('.where', t); if (w && w.textContent !== v) w.textContent = v; },
    // Nút vừa khung cho biết bấm vào thì sẽ thành kiểu nào.
    next: v => { if (fit.v === v) return; fit.v = v; fit.replaceChildren(icon(v)); fit.dataset.tip = v === 'across' ? L('Vừa chiều ngang', 'Fit to width') : L('Vừa khung (Ctrl+0)', 'Fit to view (Ctrl+0)'); }
  };
}

// ---------- Cuộn, kéo, phóng to: chung cho mọi loại nội dung ----------
let hints = 0, hinted = 0;
function hint() {
  if (hints > 2 || performance.now() - hinted < 9000) return;
  hints++; hinted = performance.now();
  note(L('Giữ Ctrl rồi lăn chuột để phóng to', 'Hold Ctrl and scroll to zoom'));
}
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

/**
 * box là khung cuộn. get/set: mức phóng (1 là vừa khung). seat(x, y): phần tử nằm dưới con trỏ, để điểm
 * đang chỉ vào đứng yên khi phóng. rest: gọi khi đã đứng yên.
 */
function hand(f, box, { get, set, min, max, seat, rest, grab = true, dbl }) {
  let to = 1, zooming = false, cx, cy, fx, fy, at;
  let sx = 0, sy = 0, gx = 0, gy = 0, gliding = false;
  const roomX = () => box.scrollWidth - box.clientWidth, roomY = () => box.scrollHeight - box.clientHeight;
  const loose = () => roomX() > 1 || roomY() > 1;
  const keep = () => {
    const r = at.getBoundingClientRect();
    box.scrollLeft += r.left + fx * r.width - cx;
    box.scrollTop += r.top + fy * r.height - cy;
  };
  const mark = () => box.classList.toggle('grab', grab && loose());
  const land = () => { zooming = false; mark(); rest?.(); };
  const step = dt => {
    if (!zooming || !live(f)) return zooming = false;
    const z = get(), k = Math.log(to / z), n = Math.abs(k) < .004 ? to : z * Math.exp(k * (1 - Math.exp(-dt * 16)));
    set(n);
    keep();
    if (n !== to) return true;
    land();
    return false;
  };
  const zoomTo = (z, x, y) => {
    const b = box.getBoundingClientRect();
    cx = x ?? b.left + box.clientWidth / 2; cy = y ?? b.top + box.clientHeight / 2;
    at = seat(cx, cy);
    const r = at.getBoundingClientRect();
    fx = (cx - r.left) / (r.width || 1); fy = (cy - r.top) / (r.height || 1);
    gliding = false;
    to = clamp(z, min(), max());
    if (Math.abs(to - 1) < .035) to = 1;
    if (calm.matches) { set(to); keep(); return land(); }
    if (!zooming) { zooming = true; animate(step); }
  };
  const zoom = (k, x, y) => zoomTo((zooming ? to : get()) * k, x, y);
  const glideTo = (x, y) => {
    gx = clamp(x, 0, roomX()); gy = clamp(y, 0, roomY());
    if (calm.matches) return box.scrollTo(gx, gy);
    if (gliding) return;
    gliding = true; sx = box.scrollLeft; sy = box.scrollTop;
    animate(dt => {
      if (!gliding || !live(f)) return gliding = false;
      const k = 1 - Math.exp(-dt * 15);
      sx += (gx - sx) * k; sy += (gy - sy) * k;
      const done = Math.abs(gx - sx) < .6 && Math.abs(gy - sy) < .6;
      if (done) { sx = gx; sy = gy; }
      box.scrollLeft = sx; box.scrollTop = sy;
      return gliding = !done;
    });
  };
  const pan = (dx, dy) => glideTo((gliding ? gx : box.scrollLeft) + dx, (gliding ? gy : box.scrollTop) + dy);
  box.addEventListener('wheel', e => {
    e.preventDefault();
    const unit = e.deltaMode === 1 ? 34 : e.deltaMode === 2 ? box.clientHeight : 1;
    let dx = e.deltaX * unit, dy = e.deltaY * unit;
    // Ctrl như trình duyệt, Alt như Photoshop và Illustrator.
    if (e.ctrlKey || e.altKey) return zoom(Math.exp(-clamp(dy || dx, -240, 240) * (Math.abs(dy) < 40 ? .008 : .0022)), e.clientX, e.clientY);
    if (!loose()) return hint();
    if ((e.shiftKey && !dx) || (!dx && roomY() <= 1)) { dx = dy; dy = 0; }
    pan(dx, dy);
  }, { passive: false });
  box.addEventListener('pointerdown', e => {
    gliding = false;
    const b = box.getBoundingClientRect();
    // Nhấn vào thanh trượt thì để trình duyệt lo.
    if (e.clientX - b.left >= box.clientWidth || e.clientY - b.top >= box.clientHeight) return;
    if (!(e.button === 1 || (grab && e.button === 0)) || !loose()) return;
    e.preventDefault();
    box.setPointerCapture(e.pointerId);
    box.classList.add('held');
    let px = e.clientX, py = e.clientY, x = box.scrollLeft, y = box.scrollTop, vx = 0, vy = 0, when = performance.now();
    box.onpointermove = m => {
      const now = performance.now(), dt = Math.max(4, now - when), k = Math.min(1, dt / 50);
      const dx = px - m.clientX, dy = py - m.clientY;
      vx += (dx / dt - vx) * k; vy += (dy / dt - vy) * k;
      x = clamp(x + dx, 0, roomX()); y = clamp(y + dy, 0, roomY());
      box.scrollLeft = x; box.scrollTop = y;
      px = m.clientX; py = m.clientY; when = now;
    };
    box.onpointerup = box.onpointercancel = () => {
      box.onpointermove = box.onpointerup = box.onpointercancel = null;
      box.classList.remove('held');
      // Thả tay lúc đang kéo nhanh thì trôi thêm một đoạn.
      if (performance.now() - when < 60 && Math.hypot(vx, vy) > .25) pan(vx * 190, vy * 190);
    };
  });
  if (dbl) box.addEventListener('dblclick', e => { e.preventDefault(); zoomTo(Math.abs(get() - 1) > .04 ? 1 : dbl(), e.clientX, e.clientY); });
  f.pan = (dx, dy) => { if (loose()) pan(dx * box.clientWidth * .3, dy * box.clientHeight * .3); };
  f.zoomKey = k => k === '0' ? zoomTo(1) : zoom(k === '-' ? 1 / 1.3 : 1.3);
  return { zoom, zoomTo, glideTo, pan, land, mark, loose, get busy() { return zooming; } };
}

/** Nạp ảnh và giải mã ở luồng phụ, để ảnh lớn không làm khựng chuyển động. */
async function fetchImage(src) {
  const img = new Image();
  img.draggable = false;
  img.src = src;
  try { await img.decode(); return img; } catch { /* ảnh SVG hoặc ảnh rất lớn có thể không decode() được mà vẫn hiện được */ }
  if (img.complete && img.naturalWidth) return img;
  const ok = await new Promise(r => { img.onload = () => r(true); img.onerror = () => r(false); img.src = src; });
  if (ok) return img;
  let m = '';
  try { const r = await fetch(src); if (!r.ok) m = await r.text(); } catch { /* giữ thông báo chung */ }
  throw new Error(m || L('Không giải mã được ảnh này', 'Could not decode this image'));
}

// ---------- Bàn xem: ảnh, file thiết kế, trang PDF ----------
/**
 * sheets: [{ w, h, img?, src?(rộng), area?(vùng, rộng, cao), cap }]
 *   w, h: cỡ thật. src: cả tờ ở một bề rộng. area: riêng một vùng, tính theo phần của tờ. cap: số điểm ảnh ngang mà file có.
 */
function board(f, base, sheets, { vector, paper, name, count, tail } = {}) {
  const solo = sheets.length === 1;
  const mat = el('div', { class: 'mat' }), box = el('div', { class: 'board scrolls', tabIndex: -1 }, mat);
  let turned = 0, across = !solo, fit = 1, z = 1, s = 1, busy = false, again = false, timer, ready, first = true;
  const opened = new Promise((ok, bad) => { ready = ok; box.fail = bad; });
  const leaves = sheets.map((v, i) => {
    const core = el('div', { class: 'core' }), l = el('div', { class: 'leaf' + (paper ? ' page' : '') }, core);
    core.style.cssText = `--cw:${v.w};--ch:${v.h}`;
    mat.append(l);
    return Object.assign(l, v, { core, i });
  });
  const dims = l => (turned & 1) ? [l.h, l.w] : [l.w, l.h];
  const shape = () => leaves.forEach(l => { const [w, h] = dims(l); l.style.setProperty('--w', w); l.style.setProperty('--h', h); });
  const quarter = () => ((turned % 4) + 4) % 4;

  const fits = () => {
    const W = box.offsetWidth - 29, H = box.offsetHeight - 29, all = leaves.map(dims);
    const w = Math.max(...all.map(d => d[0])), h = Math.max(...all.map(d => d[1]));
    // Vừa ngang thì chừa chỗ cho thanh trượt dọc.
    const a = W / w * h > H || !solo ? (W - 14) / w : W / w;
    // Ảnh nhỏ không bị kéo vỡ nét.
    const cap = vector ? 1e9 : Math.max(1 / dpr(), 220 / Math.max(w, h));
    return { across: Math.min(a, cap), whole: Math.min(W / w, H / h, cap), slim: W / w > 0 && h / w > 1.7 && Math.min(W / w, H / h) * w < W * .42 };
  };
  const paint = () => {
    s = fit * z;
    mat.style.setProperty('--s', s);
    // Vừa trọn khung thì bỏ hẳn thanh trượt; để trình duyệt tự tính thì hai thanh giữ chỗ của nhau mãi.
    const all = leaves.map(dims), tall = all.reduce((n, d) => n + d[1] * s + 14, 14);
    box.style.overflow = Math.max(...all.map(d => d[0])) * s + 28 <= box.offsetWidth + .5 && tall <= box.offsetHeight + .5 && !tail ? 'hidden' : '';
    mat.classList.toggle('dots', !vector && s * dpr() >= 3);
    const v = fits(), off = Math.abs(z - 1) > .01;
    bar.zoom(vector ? s : s * dpr());
    bar.next(!off && !across && v.across > v.whole * 1.02 ? 'across' : 'whole');
    look();
  };
  const measure = keep => {
    if (box.offsetWidth < 40) return;
    const v = fits(), old = s;
    fit = across ? v.across : v.whole;
    if (keep && z !== 1) z = clamp(old / fit, .1, 1e4);
    paint();
  };

  // Bản đồ nhỏ: thấy cả ảnh và phần đang nhìn, kéo để đi tới chỗ khác.
  const eye = el('i'), ink = el('canvas'), map = el('div', { class: 'map glass deep', title: L('Kéo để tới chỗ khác', 'Drag to move around') }, ink, eye);
  const sketch = () => {
    const l = leaves[0], img = l.img;
    if (!solo || !img) return;
    const [w, h] = dims(l), big = box.offsetHeight > 640 ? 168 : 116, k = big / Math.max(w, h), W = Math.max(26, w * k), H = Math.max(26, h * k), d = dpr();
    ink.width = W * d; ink.height = H * d;
    map.style.width = W + 'px'; map.style.height = H + 'px';
    const c = ink.getContext('2d'), q = quarter();
    c.translate(ink.width / 2, ink.height / 2);
    c.rotate(q * Math.PI / 2);
    const [a, b] = q & 1 ? [ink.height, ink.width] : [ink.width, ink.height];
    c.imageSmoothingQuality = 'high';
    if (paper) { c.fillStyle = '#fff'; c.fillRect(-a / 2, -b / 2, a, b); }
    try { c.drawImage(img, -a / 2, -b / 2, a, b); } catch { /* chưa có ảnh thì chỉ hiện khung */ }
  };
  const seen = l => {
    const b = box.getBoundingClientRect(), r = l.getBoundingClientRect(), p = (v, a, n) => clamp((v - a) / (n || 1), 0, 1);
    return [p(b.left, r.left, r.width), p(b.top, r.top, r.height), p(b.left + box.clientWidth, r.left, r.width), p(b.top + box.clientHeight, r.top, r.height)];
  };
  const look = () => {
    if (solo) {
      const [x, y, x1, y1] = seen(leaves[0]), on = (x1 - x) * (y1 - y) < .97 && box.offsetHeight > 250 && box.offsetWidth > 260;
      map.classList.toggle('on', on);
      eye.style.cssText = `left:${x * 100}%;top:${y * 100}%;width:${(x1 - x) * 100}%;height:${(y1 - y) * 100}%`;
    } else {
      const mid = box.getBoundingClientRect().top + box.clientHeight * .4;
      let i = 0;
      while (i < leaves.length - 1 && leaves[i + 1].getBoundingClientRect().top < mid) i++;
      bar.where(`${name} ${i + 1}/${count || leaves.length}`);
    }
  };
  map.addEventListener('pointerdown', e => {
    e.preventDefault();
    map.setPointerCapture(e.pointerId);
    const go = (v, soft) => {
      const m = map.getBoundingClientRect(), r = leaves[0].getBoundingClientRect(), b = box.getBoundingClientRect();
      const x = box.scrollLeft + r.left - b.left + (v.clientX - m.left) / m.width * r.width - box.clientWidth / 2;
      const y = box.scrollTop + r.top - b.top + (v.clientY - m.top) / m.height * r.height - box.clientHeight / 2;
      soft ? h.glideTo(x, y) : box.scrollTo(x, y);
    };
    go(e, true);
    map.onpointermove = v => { h.pan(0, 0); go(v); };
    map.onpointerup = map.onpointercancel = () => { map.onpointermove = map.onpointerup = map.onpointercancel = null; };
  });

  const h = hand(f, box, {
    get: () => z,
    set: v => { z = v; paint(); },
    min: () => Math.min(.25, fits().whole / fit),
    // Ảnh điểm tới 3200%, nét vector tới 6400%.
    max: () => Math.max(1, (vector ? solo ? 64 : 16 : 32 / dpr()) / fit),
    seat: (x, y) => leaves.length === 1 ? leaves[0] : leaves.find(l => { const r = l.getBoundingClientRect(); return y <= r.bottom + 7; }) || leaves.at(-1),
    rest: () => { look(); soon(60); },
    dbl: () => Math.max(vector ? 2.5 : 2, vector ? 0 : 1 / (fit * dpr()))
  });
  const swapFit = () => {
    if (Math.abs(z - 1) > .01) return h.zoomTo(1);
    const old = s;
    across = !across;
    measure();
    z = old / fit;
    paint();
    h.zoomTo(1);
  };
  const turn = () => {
    const from = turned, old = s;
    turned--;
    shape();
    z = 1;
    measure();
    leaves.forEach(l => {
      l.core.style.setProperty('--t', turned * 90 + 'deg');
      if (calm.matches || (!solo && !l.near)) return;
      const at = (a, k) => ({ transform: `translate(-50%, -50%) rotate(${a * 90}deg) scale(${k})` });
      l.core.animate([at(from, old / s), at(turned, 1)], { duration: 460, easing: getComputedStyle(document.documentElement).getPropertyValue('--water') || 'ease-out' });
    });
    leaves.forEach(l => { l.fine?.img.remove(); l.fine = null; });
    sketch();
    look();
    soon(480);
  };
  const bar = tools(f, { label: !solo, turn, zoom: h.zoom, fits: swapFit, one: () => h.zoomTo((vector ? 1 : 1 / dpr()) / fit) });

  // ---------- Độ nét ----------
  const put = (l, img) => {
    const old = l.img;
    l.img = img;
    img.className = 'base';
    old?.isConnected ? old.replaceWith(img) : l.core.prepend(img);
    if (l.i === 0) { if (!paper) l.classList.toggle('clear', seeThrough(img)); sketch(); }
    if (first) {
      first = false;
      const done = () => base?.img.remove();
      calm.matches ? done() : (img.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 200 }).onfinish = done);
      ready(img);
    }
  };
  const load = async (l, px) => {
    px = Math.round(Math.min(4000, px));
    if (!l.src || (l.asked || 0) >= px * .98) return;
    l.asked = px;
    try {
      const img = await fetchImage(l.src(px));
      if (live(f) && l.asked === px) put(l, img);
    } catch (e) { l.asked = 1e9; if (first) box.fail(e); }
  };
  /** Vùng trên màn hình (đã xoay) về vùng của tờ gốc. */
  const back = ([a, b, c, d]) => {
    const p = [(x, y) => [x, y], (x, y) => [y, 1 - x], (x, y) => [1 - x, 1 - y], (x, y) => [1 - y, x]][quarter()];
    const [m, n] = [p(a, b), p(c, d)];
    return [Math.min(m[0], n[0]), Math.min(m[1], n[1]), Math.max(m[0], n[0]), Math.max(m[1], n[1])];
  };
  const sharpen = async () => {
    if (!live(f) || h.busy) return;
    if (busy) { again = true; return; }
    busy = true;
    const slow = setTimeout(() => f.stage.classList.add('loading'), 260);
    for (const l of leaves) {
      if (!live(f) || h.busy) break;
      if (!solo && !l.near) continue;
      const v = seen(l), part = (v[2] - v[0]) * (v[3] - v[1]);
      if (part <= 0) continue;
      const px = Math.min(l.w * s * dpr(), l.cap || 1e9), have = l.img?.naturalWidth || 0;
      if (px <= have * 1.08) { l.fine?.img.remove(); l.fine = null; continue; }
      if (l.src && (px <= 2000 || part > .85) && have < 3900) { await load(l, px); continue; }
      if (!l.area) continue;
      const mx = (v[2] - v[0]) * .22, my = (v[3] - v[1]) * .22, now = back(v);
      if (l.fine && l.fine.px >= px * .92 && l.fine.q.every((q, i) => i < 2 ? q <= now[i] + 1e-4 : q >= now[i] - 1e-4)) continue;
      const q = back([Math.max(0, v[0] - mx), Math.max(0, v[1] - my), Math.min(1, v[2] + mx), Math.min(1, v[3] + my)]);
      let w = (q[2] - q[0]) * px, t = (q[3] - q[1]) * px * l.h / l.w;
      const k = Math.min(1, 4000 / w, 4000 / t);
      try {
        const img = await fetchImage(l.area(q.map(n => +n.toFixed(6)), Math.max(50, Math.round(w * k)), Math.max(50, Math.round(t * k))));
        if (!live(f)) break;
        img.className = 'fine';
        img.style.cssText = `left:${q[0] * 100}%;top:${q[1] * 100}%;width:${(q[2] - q[0]) * 100}%;height:${(q[3] - q[1]) * 100}%`;
        l.core.append(img);
        const old = l.fine;
        l.fine = { q, px: px * k, img };
        requestAnimationFrame(() => old?.img.remove());
      } catch {
        // Không đọc riêng từng vùng được: xin cả tờ ở cỡ lớn nhất.
        l.area = null;
        if (l.src) { l.asked = 0; await load(l, 4000); }
      }
    }
    clearTimeout(slow);
    f.stage.classList.remove('loading');
    busy = false;
    if (again) { again = false; soon(30); }
  };
  const soon = ms => { clearTimeout(timer); timer = setTimeout(sharpen, ms); };

  box.addEventListener('scroll', () => { look(); soon(130); }, { passive: true });
  f.stage.prepend(box);
  if (solo) f.stage.append(map);
  if (tail) mat.append(el('p', { class: 'cut' }, tail));
  shape();
  across ||= fits().slim;
  measure();
  box.scrollTo((box.scrollWidth - box.clientWidth) / 2, 0);
  let io, far = [], feeding = false;
  /** Mỗi lần xin một trang, luôn là trang gần chỗ đang nhìn nhất; trang đã lướt qua thì thôi. */
  const feed = async () => {
    if (feeding) return;
    feeding = true;
    while (live(f)) {
      const px = l => Math.max(400, Math.min(2000, l.w * s * dpr())), mid = box.getBoundingClientRect().top + box.clientHeight / 2;
      const off = l => { const r = l.getBoundingClientRect(); return Math.max(0, r.top - mid, mid - r.bottom); };
      const l = leaves.filter(l => l.near && (l.asked || 0) < px(l) * .98).sort((a, b) => off(a) - off(b))[0];
      if (!l) break;
      await load(l, px(l));
    }
    feeding = false;
  };
  if (solo) {
    leaves[0].near = true;
    leaves[0].img ? put(leaves[0], leaves[0].img) : load(leaves[0], Math.max(700, leaves[0].w * s * dpr()));
  } else {
    io = new IntersectionObserver(es => es.forEach(e => {
      const l = e.target;
      l.near = e.isIntersecting;
      if (l.near) feed();
      else {
        l.fine?.img.remove(); l.fine = null;
        // Chỉ giữ ảnh của 12 trang vừa xem, để PDF hàng trăm trang không ngốn RAM.
        far = far.filter(o => o !== l && !o.near).concat(l);
        if (far.length > 12) { const o = far.shift(); o.img?.remove(); o.img = null; o.asked = 0; }
      }
    }), { root: box, rootMargin: '600px 0px' });
    leaves.forEach(l => io.observe(l));
  }
  h.land();
  const ro = new ResizeObserver(() => { if (!h.busy) { measure(true); sketch(); h.mark(); soon(160); } });
  ro.observe(f.stage);
  f.fit = () => { measure(true); soon(60); };
  f.stop = () => { ro.disconnect(); io?.disconnect(); clearTimeout(timer); };
  return opened;
}

/** Một tấm ảnh. real: cỡ thật của file khi `src` chỉ là bản thu nhỏ. */
async function picture(f, base, src, { vector, real, more, area } = {}) {
  const img = await fetchImage(src);
  if (!live(f)) return;
  let w = img.naturalWidth || 300, h = img.naturalHeight || 300;
  if (real && Math.max(...real) > Math.max(w, h)) {
    const flip = Math.abs(Math.log(real[0] / real[1] / (w / h))) > Math.abs(Math.log(real[1] / real[0] / (w / h)));
    // Ảnh bị xoay theo thẻ EXIF thì vùng trên file không trùng vùng trên màn hình.
    if (flip) { real = [real[1], real[0]]; area = null; }
    [w, h] = real;
  }
  const paint = () => { const c = colorsOf(img); if (c) tint(c); };
  if (!base) paint(); else base.ready.then(ok => { if (!ok && live(f)) paint(); });
  return board(f, base, [{ w, h, img, src: more, area, cap: vector ? 0 : w }], { vector: !!vector });
}

const stageW = f => Math.round(Math.max(f.stage.clientWidth, 500) * dpr());

// ---------- Nội dung chữ và bảng: Word, Excel, PowerPoint ----------
function scroller(f, base, { css = '', cls = '', label = true, min = .3, max = 6 } = {}) {
  const box = el('div', { class: 'paper scrolls ' + cls, tabIndex: -1 });
  const root = box.attachShadow({ mode: 'open' });
  root.append(el('style', {}, PAPER + css));
  const flow = el('div', { class: 'flow' });
  root.append(flow);
  f.stage.prepend(box);
  let z = 1;
  const s = { box, root, flow, fit: 1, onzoom: v => { flow.style.zoom = s.fit * v; }, get z() { return z; }, get room() { return box.offsetWidth - 14; }, tell: () => { s.onzoom(z); s.bar.zoom(z * s.fit); s.hand.mark(); } };
  s.hand = hand(f, box, {
    get: () => z,
    set: v => { z = v; s.onzoom(z); s.bar.zoom(z * s.fit); },
    min: () => min, max: () => max,
    seat: (x, y) => s.leaf && [...flow.querySelectorAll(s.leaf)].find(l => y <= l.getBoundingClientRect().bottom + 8) || flow,
    dbl: () => 2
  });
  s.bar = tools(f, { zoom: s.hand.zoom, one: () => s.hand.zoomTo(1 / s.fit), fits: () => s.hand.zoomTo(1), label });
  s.bar.zoom(1);
  s.track = (sel, name) => {
    s.leaf = sel;
    const upd = () => {
      const l = flow.querySelectorAll(sel), mid = box.getBoundingClientRect().top + box.clientHeight * .4;
      let i = 0;
      while (i < l.length - 1 && l[i + 1].getBoundingClientRect().top < mid) i++;
      s.bar.where(`${name} ${i + 1}/${s.count || l.length}`);
    };
    box.addEventListener('scroll', upd, { passive: true });
    upd();
  };
  s.lazy = (nodes, go) => {
    const io = new IntersectionObserver(es => { for (const e of es) if (e.isIntersecting) { io.unobserve(e.target); go(e.target); } }, { root: box, rootMargin: '600px 0px' });
    nodes.forEach(n => io.observe(n));
    const old = f.stop;
    f.stop = () => { old?.(); io.disconnect(); };
  };
  s.shown = () => { dropPoster(f, base); s.hand.land(); if (!calm.matches) box.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 180 }); };
  return s;
}

/** Khung chữ (mã nguồn, văn bản, markdown): vẫn bôi đen để chép được, phóng to được. */
function reading(f, box) {
  box.classList.add('scrolls');
  let z = 1;
  const h = hand(f, box, { get: () => z, set: v => { z = v; box.style.setProperty('--z', z); bar.zoom(z); }, min: () => .5, max: () => 5, seat: () => box.firstElementChild || box, grab: false });
  const bar = tools(f, { zoom: h.zoom, one: () => h.zoomTo(1), fits: () => h.zoomTo(1) });
  bar.zoom(1);
  f.stage.prepend(box);
}

const PAPER = `
  :host{display:block}
  *{box-sizing:border-box}
  .flow{min-width:min-content}
  .leaf{position:relative;margin:0 auto 14px;background:#fff;color:#000;border-radius:5px;overflow:hidden;box-shadow:0 1px 2px rgb(0 20 40/.18),0 8px 24px -10px rgb(0 20 40/.4)}
  .stack{padding:16px 16px 64px}
  p{margin:0}`;

/** Gắn ảnh nằm trong file Office. */
function parts(root, path) {
  for (const i of root.querySelectorAll('img[data-part]')) {
    i.loading = 'lazy';
    i.draggable = false;
    i.onerror = () => { i.style.visibility = 'hidden'; };
    i.src = url('part', { p: path, n: i.dataset.part });
  }
}

/** Máy thiếu font của slide thì chữ thay thế thường to hơn: co lại cho vừa khung như bản gốc. */
function snug(l) {
  for (const t of l.querySelectorAll('.tx[data-fit]')) {
    const over = () => t.scrollHeight - t.clientHeight > Math.max(3, t.clientHeight * .03);
    if (!over()) continue;
    let lo = .55, hi = 1;
    for (let i = 0; i < 6; i++) { const z = (lo + hi) / 2; t.style.zoom = z; if (over()) hi = z; else lo = z; }
    t.style.zoom = lo;
  }
}

/** Địa chỉ của một vùng ảnh ở độ nét gốc. */
const areaOf = row => (r, w, h) => url('area', { p: row.path, r: r.join(), w: Math.max(w, h), t: row.mtime });

// ---------- Từng loại file ----------
const VIEW = {
  async image(f, row, info, base) {
    const svg = info.ext === 'svg', render = w => url('render', { p: row.path, w, t: row.mtime });
    const big = { real: info.real, area: areaOf(row) };
    if (info.size >= 45e6) return picture(f, base, render(3000), big);
    await picture(f, base, url('raw', { p: row.path, t: row.mtime }), { vector: svg }).catch(() => picture(f, base, render(3000), big));
  },
  async render(f, row, info, base) {
    const w = Math.min(2600, Math.max(1200, stageW(f) * 1.2 | 0));
    const at = w => url('render', { p: row.path, w, t: row.mtime });
    await picture(f, base, at(w), { real: info.real, more: info.real ? at : null, area: info.real ? areaOf(row) : null });
  },
  async pdf(f, row, info, base) {
    const d = await api('pdf', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    const art = /^(ai|eps|epsf|epsi)$/.test(info.ext), what = art ? L('Bản vẽ', 'Artboard') : L('Trang', 'Page');
    f.addFacts([[art ? L('Số bản vẽ', 'Artboards') : L('Số trang', 'Pages'), num(d.count)], [L('Khổ', 'Page size'), d.pages[0] ? d.pages[0].map(v => (v / 96 * 2.54).toLocaleString(LANG, { maximumFractionDigits: 1 })).join(' × ') + ' cm' : '']], true);
    const sheets = d.pages.map(([w, h], i) => ({
      w, h,
      src: w => url('page', { p: row.path, i, w, t: row.mtime }),
      area: (r, w) => url('area', { p: row.path, i, r: r.join(), w, t: row.mtime })
    }));
    await board(f, base, sheets, { vector: true, paper: true, name: what, count: d.count, tail: d.count > d.pages.length ? L(`Còn ${num(d.count - d.pages.length)} trang nữa. Bấm Mở để xem hết.`, `${num(d.count - d.pages.length)} more pages. Click Open to see them all.`) : '' });
  },
  /** EPS: vẽ trọn file bằng Ghostscript; không được thì dùng ảnh nhỏ kèm sẵn và nói rõ. */
  async eps(f, row, info, base) {
    try { await VIEW.pdf(f, row, info, base); } catch (e) {
      if (!live(f)) return;
      $$('.board,.tools,.map', f.stage).forEach(n => n.remove());
      try { await VIEW.render(f, row, info, base); } catch { throw e; }
      f.addFacts([[L('Xem trước', 'Preview'), L('Ảnh nhỏ kèm sẵn', 'Embedded thumbnail')]]);
      note(e.message);
    }
  },
  async sheet(f, row, info, base) {
    const d = await api('sheet', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    const s = scroller(f, base, { css: SHEET, cls: 'white', label: false });
    const put = v => {
      s.flow.innerHTML = v.html;
      if (v.cut) s.flow.append(el('p', { class: 'cut' }, L('Bảng còn dài. Bấm Mở để xem hết.', 'The table goes on. Click Open to see it all.')));
      s.box.scrollTop = s.box.scrollLeft = 0;
      fit();
    };
    // Bảng rộng thì thu lại cho thấy nhiều cột hơn, nhưng chữ vẫn phải đọc được.
    const fit = () => {
      s.flow.style.zoom = 1;
      const t = s.flow.querySelector('table');
      s.fit = t ? Math.max(.68, Math.min(1, s.room / t.offsetWidth)) : 1;
      s.tell();
    };
    put(d);
    f.fit = fit;
    f.addFacts([[L('Trang tính', 'Sheets'), num(d.sheets.length)]], true);
    if (d.sheets.length > 1) {
      const t = el('div', { class: 'tabs seg wide' }), wrap = el('div', { class: 'tabwrap' }, t), seg = segment(t, 9);
      d.sheets.forEach((n, i) => t.append(el('button', { onclick: async e => {
        const b = e.currentTarget;
        seg.pick(b);
        b.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'smooth' });
        const v = await api('sheet', { p: row.path, i });
        if (!live(f)) return;
        v.error ? (s.flow.textContent = v.error) : put(v);
        if (!calm.matches) s.box.animate([{ opacity: .2 }, { opacity: 1 }], { duration: 200 });
      } }, n)));
      f.stage.append(wrap);
      f.stage.classList.add('tabbed');
      seg.pick($$('button', t)[d.active], true);
      wrap.addEventListener('wheel', e => { wrap.scrollLeft += e.deltaY; }, { passive: true });
    }
    s.shown();
  },
  async doc(f, row, info, base) {
    const d = await api('doc', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    const s = scroller(f, base, { css: DOC });
    s.flow.className = 'stack';
    for (const h of d.pages) {
      const l = el('div', { class: 'leaf page', style: `width:${d.width}px;min-height:${Math.min(d.height, 1400)}px;padding:${d.padding}` });
      l.innerHTML = h;
      s.flow.append(l);
    }
    parts(s.flow, row.path);
    const fit = () => { s.fit = Math.min(1.25, (s.room - 10) / (d.width + 32)); s.tell(); };
    f.fit = fit;
    fit();
    s.track('.leaf', L('Trang', 'Page'));
    if (d.cut) s.flow.append(el('p', { class: 'cut' }, L('Tài liệu còn dài. Bấm Mở để xem hết.', 'The document goes on. Click Open to see it all.')));
    s.shown();
  },
  async slides(f, row, info, base) {
    const d = await api('slides', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    f.addFacts([[L('Số slide', 'Slides'), num(d.count)]], true);
    const s = scroller(f, base, { css: SLIDE });
    s.count = d.count;
    s.flow.className = 'stack';
    const leaves = Array.from({ length: d.count }, (_, i) => { const l = el('div', { class: 'leaf' }); l.i = i; s.flow.append(l); return l; });
    s.onzoom = z => {
      const w = s.fit * z * d.width;
      for (const l of leaves) { l.style.width = w + 'px'; l.style.height = w * d.height / d.width + 'px'; if (l.firstChild) l.firstChild.style.transform = `scale(${w / d.width})`; }
    };
    const fit = f.fit = () => { s.fit = Math.max(80, s.room - 32) / d.width; s.tell(); };
    fit();
    s.lazy(leaves, async l => {
      const v = await api('slide', { p: row.path, i: l.i });
      if (!live(f)) return;
      l.innerHTML = v.html || '';
      parts(l, row.path);
      snug(l);
      fit();
    });
    s.track('.leaf', 'Slide');
    s.shown();
  },
  async video(f, row, info, base) {
    const big = url('thumb', { p: row.path, w: 1024, t: row.mtime });
    const v = el('video', { controls: true, preload: 'metadata', playsInline: true, poster: big, src: url('raw', { p: row.path, t: row.mtime }) });
    v.disablePictureInPicture = true;
    v.volume = .6;
    const box = el('div', { class: 'film' }, v);
    v.onerror = () => { if (live(f)) { const i = el('img', { src: big, alt: '', draggable: false }); box.replaceChildren(i, el('p', { class: 'glass deep' }, L('Khung xem trước không phát được kiểu mã hoá của video này. Bấm Mở để xem bằng trình phát trên máy.', 'The preview cannot play this video format. Click Open to use your media player.'))); } };
    await base?.ready;
    if (!live(f)) return;
    f.stage.prepend(box);
    dropPoster(f, base);
  },
  async audio(f, row, info, base) {
    const ok = base && await base.ready;
    if (!live(f)) return;
    if (!ok) plate(f, row);
    f.stage.append(el('audio', { controls: true, preload: 'metadata', src: url('raw', { p: row.path, t: row.mtime }), onerror: e => e.target.replaceWith(el('p', { class: 'under' }, L('Không phát được file âm thanh này ở đây.', 'This audio file cannot be played here.'))) }));
  },
  async text(f, row, info) {
    const d = await api('text', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    f.addFacts([[L('Bảng mã', 'Encoding'), d.enc]]);
    const box = el('div', { class: 'code', tabIndex: -1 }), lines = d.text.split('\n');
    const prose = /^(txt|log|srt|vtt|ass|nfo|)$/.test(info.ext) || lines.length > 6000;
    if (prose) box.append(el('pre', { class: 'prose' }, d.text));
    else {
      const pre = el('pre');
      pre.innerHTML = paint(d.text, info.ext).split('\n').map(l => `<span>${l || ' '}</span>`).join('');
      box.append(pre);
    }
    if (d.cut) box.append(el('p', { class: 'cut' }, L('File còn dài. Bấm Mở để xem hết.', 'The file goes on. Click Open to see it all.')));
    reading(f, box);
  },
  async csv(f, row, info, base) {
    const d = await api('table', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    const s = scroller(f, base, { css: SHEET, cls: 'white', label: false });
    const n = Math.min(80, Math.max(...d.rows.map(r => r.length), 1));
    const t = el('table', { class: 'xl grid csv' }), tb = el('tbody');
    d.rows.forEach((r, i) => {
      const tr = el('tr', {}, el('th', {}, String(i + 1)));
      for (let c = 0; c < n; c++) { const v = r[c] ?? ''; tr.append(el('td', { class: (i ? '' : 'h ') + (/^-?[\d.,]+%?$/.test(v) ? 'n' : ''), title: '' }, v)); }
      tb.append(tr);
    });
    t.append(tb);
    s.flow.append(t);
    if (d.cut) s.flow.append(el('p', { class: 'cut' }, L('Bảng còn dài. Bấm Mở để xem hết.', 'The table goes on. Click Open to see it all.')));
    s.shown();
    f.addFacts([[L('Bảng mã', 'Encoding'), d.enc]]);
  },
  async md(f, row) {
    const d = await api('text', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    const box = el('div', { class: 'code md', tabIndex: -1 });
    box.innerHTML = markdown(d.text);
    for (const i of $$('img[data-src]', box)) i.src = url('raw', { p: parentOf(row.path) + '\\' + i.dataset.src.replaceAll('/', '\\') });
    reading(f, box);
  },
  async font(f, row) {
    const name = 'xem' + Date.now(), face = new FontFace(name, `url("${url('raw', { p: row.path })}")`);
    try { await face.load(); } catch { throw new Error(L('Phông chữ này bị hỏng hoặc không đọc được', 'This font is damaged or unreadable')); }
    if (!live(f)) return;
    document.fonts.add(face);
    f.stop = () => document.fonts.delete(face);
    const t = (s, v) => el('p', { style: `font-size:${s}px` }, v);
    // Ký tự có thật trong phông thì bề rộng không đổi theo phông dự phòng.
    const pen = document.createElement('canvas').getContext('2d');
    const wide = (c, spare) => { pen.font = `40px ${name}, ${spare}`; return pen.measureText(c).width; };
    const has = c => wide(c, 'monospace') === wide(c, 'serif');
    const every = s => [...s].every(has), page = (...kids) => f.stage.prepend(el('div', { class: 'code font', style: `font-family:${name}` }, ...kids));
    const plainly = v => el('p', { class: 'say' }, v);
    if (!every('aghmw')) {
      const own = [];
      for (let c = 0xE000; c < 0xF900 && own.length < 160; c++) if (has(String.fromCharCode(c))) own.push(String.fromCharCode(c));
      for (let c = 0x2190; c < 0x2C00 && own.length < 160; c++) if (has(String.fromCharCode(c))) own.push(String.fromCharCode(c));
      return page(plainly(L('Phông này không có chữ cái, chỉ có ký hiệu.', 'This font has no letters, only symbols.')), el('div', { class: 'glyphs' }, ...own.map(c => el('span', {}, c))));
    }
    if (en || !every('ạếữợỹđ')) return page(t(64, en ? 'Hamburg Aa' : 'Tra hoa Aa'), en ? null : plainly('Phông này không có đủ dấu tiếng Việt.'), t(30, 'The quick brown fox jumps'),
      t(20, 'Aa Bb Cc Dd Ee Ff Gg Hh Ii Jj Kk Ll Mm Nn Oo Pp Qq Rr Ss Tt Uu Vv Ww Xx Yy Zz'), t(20, '0123456789  .,:;!?  &@#%  ()[]{}'));
    page(plainly('Có đủ dấu tiếng Việt.'), t(64, 'Trà hoa Ấ ỗ ữ'),
      t(30, 'Tìm nhanh mọi file trên máy và ổ mạng'), t(20, 'Aa Ăă Ââ Bb Cc Dd Đđ Ee Êê Gg Hh Ii Kk Ll Mm Nn Oo Ôô Ơơ Pp Qq Rr Ss Tt Uu Ưư Vv Xx Yy'),
      t(20, '0123456789  .,:;!?  &@#%  ()[]{}'), t(16, 'Hương trà sen thoảng nhẹ trong sương sớm, vị ngọt đọng lại rất lâu nơi cuống họng.'));
  },
  async archive(f, row) {
    const d = await api('archive', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    f.addFacts([[L('Bên trong', 'Contains'), num(d.count) + L(' file', d.count === 1 ? ' file' : ' files')], [L('Giải nén ra', 'Unpacked size'), bytes(d.size)]], true);
    const files = d.items.filter(i => !i[2]);
    f.stage.prepend(el('div', { class: 'code list' }, ...files.map(([n, s]) => {
      const k = n.lastIndexOf('/') + 1;
      return el('div', { class: 'li' }, el('span', { class: 'n' }, k ? el('small', {}, n.slice(0, k)) : null, n.slice(k)), el('i', {}, bytes(s)));
    }), d.cut ? el('p', { class: 'cut' }, L('Danh sách còn dài.', 'The list goes on.')) : null));
  },
  async folder(f, row) {
    const d = await api('folder', { p: row.path });
    if (!live(f)) return;
    if (d.error) throw new Error(d.error);
    f.setSize([bytes(d.bytes), L(`${num(d.files)} file, ${num(d.dirs)} thư mục`, `${num(d.files)} file${d.files === 1 ? '' : 's'}, ${num(d.dirs)} folder${d.dirs === 1 ? '' : 's'}`)]);
    if (!d.count) return plate(f, row, L('Thư mục trống', 'Empty folder'));
    const kids = d.items.map(i => ({ ...i, path: row.path.replace(/\\$/, '') + '\\' + i.name, ctime: 0 }));
    f.stage.prepend(el('div', { class: 'code list' },
      el('button', { class: 'pill within', onclick: () => scopeTo(row.path.replace(/\\$/, '')) }, icon('search'), L('Tìm trong thư mục này', 'Search in this folder')),
      ...kids.map(k => {
        const x = extOf(k);
        return el('div', { class: 'li go', onclick: e => { const r = e.currentTarget.getBoundingClientRect(); show(k, { from: { y: r.top, h: r.height } }); }, ondblclick: () => act('open', [k.path]) },
          el('img', { alt: '', loading: 'lazy', draggable: false, src: url('icon', { p: k.path, e: k.dir ? 'folder' : /^(exe|lnk|ico|url|msi|)$/.test(x) ? '' : x, w: Math.round(20 * dpr()) }), onerror: e => { e.target.style.visibility = 'hidden'; } }),
          el('span', { class: 'n' }, k.name), el('i', {}, k.dir ? '' : bytes(k.size)));
      }), d.count > kids.length ? el('p', { class: 'cut' }, L(`Còn ${num(d.count - kids.length)} mục nữa.`, `${num(d.count - kids.length)} more items.`)) : null));
  },
  async none(f, row, info, base) {
    if (base && await base.ready && live(f)) {
      // Có ảnh thu nhỏ thì phóng nó ra; không thì hiện biểu tượng.
      const big = new Image();
      big.src = url('thumb', { p: row.path, w: 1024, t: row.mtime });
      await big.decode().catch(() => {});
      if (live(f) && big.naturalWidth) { big.className = 'poster big'; base.img.replaceWith(big); return; }
    }
    if (live(f)) plate(f, row, /^(exe|msi|lnk|url|dll|sys)$/.test(info.ext) ? '' : L('Loại file này chưa xem trước được nội dung.', 'This file type has no preview yet.'));
  }
};

const SHEET = `
  .xl{border-collapse:collapse;table-layout:fixed;font-family:Calibri,'Segoe UI',sans-serif;color:#000;background:#fff;line-height:1.25}
  .xl.csv{table-layout:auto;font:12px/1.35 'Segoe UI',sans-serif}
  :where(.xl) td{padding:1px 4px;white-space:nowrap;overflow:hidden;vertical-align:bottom;height:20px}
  .xl.csv td{max-width:320px;text-overflow:ellipsis;padding:4px 8px}
  .xl td.h{font-weight:600;background:#f2f6f8}
  :where(.xl.grid) td{border:1px solid #e1e5e8}
  :where(.xl) td.n{text-align:right;font-variant-numeric:tabular-nums}
  .xl th{font:11px 'Segoe UI',sans-serif;color:#5d6b75;background:#f3f6f8;border:1px solid #dde3e7;padding:1px 4px;text-align:center;white-space:nowrap}
  .xl thead th{position:sticky;top:0;z-index:2}
  .xl tbody th{position:sticky;left:0;z-index:1;min-width:34px}
  .cut{padding:14px 18px 60px;font:13px 'Segoe UI Variable Text','Segoe UI',sans-serif;color:#4c5b66}`;
const DOC = `
  .page{font-family:'Times New Roman',serif;font-size:11pt;line-height:1.18;overflow-wrap:break-word}
  .page p{min-height:1em}
  .tab{display:inline-block;width:36pt}
  .mark{display:inline-block;min-width:18pt;text-indent:0}
  .link{color:#0b57d0;text-decoration:underline}
  .box{display:inline-block;vertical-align:top;max-width:100%}.line{display:block}
  .tbl{border-collapse:collapse;max-width:100%;margin:2pt 0}
  .tbl td{padding:1pt 5pt;vertical-align:top}.tbl.lined td{border:1px solid #444}
  .cut{padding:4px 0 50px;text-align:center;font:13px 'Segoe UI',sans-serif;color:#8695a0}`;
const SLIDE = `
  .slide{position:relative;transform-origin:0 0;background:#fff;overflow:hidden;font-family:Calibri,'Segoe UI',sans-serif;color:#000}
  .el{position:absolute}
  .cover{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
  .ln svg{width:100%;height:100%;overflow:visible}
  .tx{position:absolute;inset:0;display:flex;flex-direction:column;overflow-wrap:break-word}
  .tx p{width:100%;flex:none;white-space:pre-wrap}
  .mark{display:inline-block;text-indent:0}
  .pt{width:100%;height:100%;border-collapse:collapse;table-layout:fixed}
  .pt td{position:relative;border:1px solid #fff;vertical-align:middle;padding:0}.pt .tx{position:static}
  .ghost{display:grid;place-items:center;border:1px dashed #9ab;color:#567;font-size:18px;background:#f4f8fa}`;

// ---------- Tô màu mã nguồn ----------
const esc = s => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const WORDS = 'abstract|and|as|async|await|break|case|catch|class|const|continue|def|default|del|do|echo|elif|else|end|enum|except|export|extends|false|False|finally|fn|for|foreach|from|function|if|impl|import|in|interface|is|let|loop|match|mod|mut|new|nil|None|not|null|or|package|pass|private|protected|pub|public|raise|return|select|self|Self|static|struct|super|switch|this|throw|trait|true|True|try|type|typeof|undefined|unsafe|use|using|var|void|where|while|with|yield|SELECT|FROM|WHERE|INSERT|UPDATE|DELETE|CREATE|TABLE|JOIN|AND|OR|NOT|NULL';
function paint(t, x) {
  if (t.length > 160000) return esc(t);
  const hash = /^(py|sh|bash|yaml|yml|toml|ini|cfg|conf|ps1|psm1|rb|r|env|gitignore|properties|reg)$/.test(x), web = /^(html|htm|xml|svg|vue|svelte)$/.test(x);
  const com = web ? '<!--[\\s\\S]*?-->' : hash ? '#[^\\n]*|(?:^|\\n);[^\\n]*' : x === 'json' || x === 'css' ? '/\\*[\\s\\S]*?\\*/' : '//[^\\n]*|/\\*[\\s\\S]*?\\*/';
  const re = new RegExp(`(${com})|("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'|\`(?:\\\\.|[^\`\\\\])*\`)|(${web ? '</?[\\w:-]+|/?>' : `\\b(?:${WORDS})\\b`})|(\\b\\d[\\w.]*)`, 'g');
  let o = '', i = 0;
  const wrap = (c, s) => esc(s).split('\n').map(l => `<i class="${c}">${l}</i>`).join('\n');
  for (const m of t.matchAll(re)) {
    o += esc(t.slice(i, m.index)) + wrap(m[1] ? 'k0' : m[2] ? 'k1' : m[3] ? 'k2' : 'k3', m[0]);
    i = m.index + m[0].length;
  }
  return o + esc(t.slice(i));
}

// ---------- Markdown ----------
function markdown(t) {
  const inline = s => esc(s)
    .replace(/`([^`]+)`/g, (_, c) => '<code>' + c.replace(/[*_[\]]/g, c => `&#${c.charCodeAt(0)};`) + '</code>')
    .replace(/!\[([^\]]*)\]\(([^)\s]+)[^)]*\)/g, (_, a, u) => /^(https?|data):/.test(u) ? `<em>${a}</em>` : `<img alt="${a}" data-src="${u}">`)
    .replace(/\[([^\]]+)\]\(([^)\s]+)[^)]*\)/g, '<u>$1</u>')
    .replace(/\*\*([^*]+)\*\*|__([^_]+)__/g, (_, a, b) => `<b>${a || b}</b>`)
    .replace(/(^|[\s(])[*_]([^*_\s][^*_]*)[*_](?=[\s).,;:!?]|$)/g, '$1<em>$2</em>');
  const L = t.replace(/\r/g, '').replace(/^---\n[\s\S]*?\n---\n/, '').split('\n'), out = [];
  for (let i = 0; i < L.length; i++) {
    const l = L[i];
    let m;
    if ((m = /^\s*(```|~~~)/.exec(l))) {
      const c = [];
      while (++i < L.length && !L[i].trim().startsWith(m[1])) c.push(L[i]);
      out.push('<pre class="block">' + esc(c.join('\n')) + '</pre>');
    } else if ((m = /^(#{1,6})\s+(.*?)\s*#*$/.exec(l))) out.push(`<h${m[1].length}>${inline(m[2])}</h${m[1].length}>`);
    else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) out.push('<hr>');
    else if (/^\s*\|?.+\|/.test(l) && /^\s*\|?[\s:|-]+\|?\s*$/.test(L[i + 1] || '') && (L[i + 1] || '').includes('-')) {
      const r = s => s.trim().replace(/^\||\|$/g, '').split('|').map(c => inline(c.trim()));
      let h = '<table><tr>' + r(l).map(c => `<th>${c}</th>`).join('') + '</tr>';
      i++;
      while (/\|/.test(L[i + 1] || '')) h += '<tr>' + r(L[++i]).map(c => `<td>${c}</td>`).join('') + '</tr>';
      out.push(h + '</table>');
    } else if ((m = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(l))) {
      const box = m[3].replace(/^\[([ xX])\]\s/, (_, c) => (c === ' ' ? '☐ ' : '☑ '));
      out.push(`<div class="item" style="margin-left:${m[1].replace(/\t/g, '    ').length * 9 + 4}px"><span>${/\d/.test(m[2]) ? m[2] : '•'}</span><div>${inline(box)}</div></div>`);
    } else if (/^\s*>/.test(l)) out.push('<blockquote>' + inline(l.replace(/^\s*>\s?/, '')) + '</blockquote>');
    else if (l.trim()) {
      const p = [l];
      while (L[i + 1]?.trim() && !/^\s*(#{1,6}\s|[-*+]\s|\d+[.)]\s|>|```|~~~|\|)/.test(L[i + 1])) p.push(L[++i]);
      out.push('<p>' + inline(p.join(' ')) + '</p>');
    }
  }
  return out.join('');
}

// ---------- Xem lớn cả cửa sổ ----------
export function full(on) {
  if (on === wide || (on && !cur && !getPref('show'))) return;
  const a = pane.getBoundingClientRect();
  wide = on;
  document.body.classList.toggle('full', on);
  const b = pane.getBoundingClientRect(), box = r => ({ left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
  if (on && !cur) { const i = window.tn.list.cur; if (i >= 0) window.tn.list.go(i, { quiet: true }); }
  if (calm.matches || !a.width || !b.width) return face?.fit?.();
  document.body.classList.add('growing');
  const k = pane.animate([{ position: 'fixed', ...box(a) }, { position: 'fixed', ...box(b) }], { duration: on ? 440 : 360, easing: on ? 'cubic-bezier(.2,1.05,.3,1)' : 'cubic-bezier(.3,.7,.2,1)' });
  k.onfinish = () => { document.body.classList.remove('growing'); face?.fit?.(); };
}
