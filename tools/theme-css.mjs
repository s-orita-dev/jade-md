// テーマの CSS（Electron 版の themes.css と、jade-rs の上書き overrides.css）を読む部品。tools/gen-themes.mjs・theme-overrides.mjs が使う

// ---------- jade-rs で出さないテーマ ----------

// Electron 版の themelist.js にあって、jade-rs では一覧に出さないテーマと、設定に残っていたときに読み替える先
// （2026-12-01 のユーザーの決め「両方消しましょう」。docs/PARITY.md・docs/regressions.md の R170）。
// Electron 版の themes.css・themelist.js は変えない。gen-themes.mjs は表から外し、読み替えの表を themes_gen.rs に書く。
// parity-css-check.mjs は、このテーマだけの変数のブロックを「生成」と数えない（表に「−」で書く）
export const DROPPED_THEMES = { jade: 'light', 'jade-deep': 'dark' };

// ---------- 色の読み取り ----------

// #rgb・#rrggbb・rgb(…)・rgba(…) を 0xRRGGBBAA（数）にする。色でなければ null
export function parseColor(text) {
  const s = text.trim();
  let m = /^#([0-9a-f]{3})$/i.exec(s);
  if (m) return parseInt([...m[1]].map((c) => c + c).join('') + 'ff', 16);
  m = /^#([0-9a-f]{6})$/i.exec(s);
  if (m) return parseInt(m[1] + 'ff', 16);
  m = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)$/i.exec(s);
  if (m) {
    const ch = [m[1], m[2], m[3]].map((v) => Math.min(255, Math.round(+v)));
    const a = m[4] === undefined ? 255 : Math.min(255, Math.round(+m[4] * 255));
    return fromChannels([ch[0], ch[1], ch[2], a]);
  }
  return null;
}
export const channels = (c) => [(c >>> 24) & 255, (c >>> 16) & 255, (c >>> 8) & 255, c & 255];
export const fromChannels = ([r, g, b, a]) => ((r << 24) | (g << 16) | (b << 8) | a) >>> 0;
export const hex = (c) => '0x' + c.toString(16).padStart(8, '0');

// ---------- themes.css ----------

// コメントを除き、最上位のブロックを { セレクタ（空白をそろえたもの）: { 変数名: 値 } } にする。
// 同じセレクタが複数あれば、後のものを重ねる
export function parseBlocks(css) {
  const blocks = new Map();
  const body = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of body.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = m[1].trim().replace(/\s+/g, ' ');
    const vars = blocks.get(selector) ?? {};
    for (const decl of m[2].split(';')) {
      const d = /^\s*--([\w-]+)\s*:\s*([\s\S]+?)\s*$/.exec(decl);
      if (d) vars[d[1]] = d[2];
      // 変数でない宣言は、@名前 で持つ（形の色の一部は、部品の規則にしか書いていない）
      const plain = /^\s*([a-z][\w-]*)\s*:\s*([\s\S]+?)\s*$/.exec(decl);
      if (plain) vars['@' + plain[1]] = plain[2];
    }
    blocks.set(selector, vars);
  }
  return blocks;
}

// 変数を色にする。var(--x) はそのテーマの（重ねた後の）値に置き換える。色でなければ null
export function resolveColor(vars, name, seen = []) {
  const raw = vars[name];
  if (raw === undefined || seen.includes(name)) return null;
  return evalColor(vars, raw, [...seen, name]);
}

// 値の式を色にする。読めるのは 色・transparent・var(--x)・color-mix(in srgb, A N%, B)。読めなければ null
export function evalColor(vars, text, seen) {
  const s = text.trim();
  if (s === 'transparent') return 0;
  const v = /^var\(\s*--([\w-]+)\s*\)$/.exec(s);
  if (v) return resolveColor(vars, v[1], seen);
  const m = /^color-mix\(\s*in srgb\s*,([\s\S]*)\)$/.exec(s);
  if (m) {
    const parts = splitTop(m[1]);
    if (parts.length !== 2) return null;
    const [a, b] = parts.map((p) => {
      const pm = /^([\s\S]*?)\s+([\d.]+)%$/.exec(p.trim());
      return pm ? { c: evalColor(vars, pm[1], seen), pct: +pm[2] } : { c: evalColor(vars, p, seen), pct: null };
    });
    if (a.c === null || b.c === null) return null;
    // 割合が片方だけなら、もう一方は残り。どちらも無ければ半分ずつ
    const pa = a.pct ?? (b.pct === null ? 50 : 100 - b.pct);
    return mixColor(a.c, b.c, pa / 100);
  }
  return parseColor(s);
}

// 括弧の外のカンマで分ける
export function splitTop(text) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (const ch of text) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      out.push(cur);
      cur = '';
    } else cur += ch;
  }
  out.push(cur);
  return out;
}

// color-mix(in srgb, a p, b) と同じ混ぜ方（不透明度をかけた値で混ぜ、チャンネルは丸める）
export function mixColor(a, b, p) {
  const ca = channels(a);
  const cb = channels(b);
  const wa = (ca[3] / 255) * p;
  const wb = (cb[3] / 255) * (1 - p);
  const alpha = wa + wb;
  if (alpha === 0) return 0;
  const rgb = [0, 1, 2].map((i) => Math.round((ca[i] * wa + cb[i] * wb) / alpha));
  return fromChannels([...rgb, Math.round(alpha * 255)]);
}

// テーマ key の変数（すりガラスのオン・オフ）。:root → 土台（ダーク）→ テーマ → すりガラスの上書きを、この順で重ねる。
//   Jade・Deep Jade はテーマの値がすりガラスの色で、オフの上書き（:not([data-glass])）がある。ほかのテーマは逆に、オンの上書き（[data-glass]）がある
export function themeVars(blocks, key, glass) {
  const layer = blocks.get(glass ? `:root[data-theme="${key}"][data-glass]` : `:root[data-theme="${key}"]:not([data-glass])`);
  return {
    ...(blocks.get(':root') ?? {}),
    ...(blocks.get(':root, :root[data-theme="dark"]') ?? {}),
    ...(blocks.get(`:root[data-theme="${key}"]`) ?? {}),
    ...(layer ?? {}),
  };
}
