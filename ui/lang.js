// Ngôn ngữ giao diện. Chỗ nào có chữ thì viết luôn cả hai: L('tiếng Việt', 'English').
export const en = document.documentElement.lang === 'en';
export const L = (vi, other) => en ? other : vi;

// Trong index.html, chữ viết dạng "tiếng Việt | English".
for (const a of ['title', 'aria-label', 'placeholder'])
  for (const e of document.querySelectorAll(`[${a}*=" | "]`)) e.setAttribute(a, L(...e.getAttribute(a).split(' | ')));
