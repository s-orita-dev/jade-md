// Electron 版のテーマの値を、jade-rs でわざと違える上書き（apps/jade-gpui/themes/overrides.css）を読む。
//   tools/gen-themes.mjs が、Electron 版の themes.css の後ろにつないで表にし、違えた値の一覧を docs/theme-overrides.tsv に書く
//   （--check はこの一覧も照らす）。字の突き合わせ（tools/parity-text）は、この一覧にある色の違いだけを「わざと」として通す。
//   通すのは、変数ではなく、そのテーマの「Electron 版の色 → jade-rs の色」の組で見る。同じテーマで、たまたま同じ色の組に
//   変わった別の所（上書きしていない変数から出た色）も通ってしまう（止めるほどではないので、そのままにしている）。
//
// 書き方（overrides.css）: Electron 版の themes.css と同じ。ただし次のとおりに限る。
//   ・セレクタは :root[data-theme="<Electron 版のテーマ>"] と、その [data-glass]・:not([data-glass]) の層だけ
//   ・1 行に変数 1 つ。行の終わりに /* jade-rs: 理由 */ を必ず付ける
// 止める物: 理由の無い上書き・Electron 版に無いテーマ・Electron 版に無い変数・どの状態でも値が変わらない上書き
//   （Electron 版と同じ値、または後ろの層に隠れて効かない物。もう要らない上書きを残さない）
import { parseBlocks, resolveColor, themeVars } from './theme-css.mjs';

export const OVERRIDE_COLUMNS = ['テーマ', 'すりガラス', '変数', 'Electron', 'jade-rs', '理由'];

// jade-rs だけの変数（Electron 版の themes.css に無い）と、Electron 版でその役に当たる変数。
//   overrides.css に書けるのはこの変数だけで、上書きの一覧には「Electron 版の代わりの変数の色 → jade-rs の色」として並べる
//   （字の突き合わせは、Electron 版がその所に描く色 = 代わりの変数の色と比べるので、それで通る）。
//   書かなかったテーマは、gen-themes.mjs が代わりの変数の値を入れる。Electron 版の CSS の規則ではないので parity-css-check には出ない
//   ・accent-text: 強調色を字・細い印に使う所の色（R173。--accent は塗り・線にも使うので変えず、字だけを 4.5 にする）
export const JADE_RS_VARS = { 'accent-text': 'accent' };

// 0xRRGGBBAA → '#rrggbb'（不透明）か '#rrggbb@0.56'（半透明。tools/parity-text の showColor と同じ書き方）
export const showColor = (n) => {
  const h = '#' + (n >>> 8).toString(16).padStart(6, '0');
  const a = (n & 255) / 255;
  return a < 0.995 ? `${h}@${a.toFixed(2)}` : h;
};

const SELECTOR = /^:root\[data-theme="([^"]+)"\](\[data-glass\]|:not\(\[data-glass\]\))?$/;
const DECL = /^--([\w-]+)\s*:\s*(.+?)\s*;\s*\/\*\s*jade-rs:\s*(\S.*?)\s*\*\/$/; // 理由は空白でない字から始まる（空白だけの理由を通さない）

// css: overrides.css の中身。electronBlocks: Electron 版の themes.css を parseBlocks した物。themes: Electron 版のテーマの key の並び
// 返す値: { rows: 違えた値（テーマ・すりガラスの状態・変数ごと）, errors: 止める理由 }
export function readOverrides(css, electronBlocks, themes) {
  const errors = [];
  const declared = []; // { theme, sel, name, value, reason, line }
  const lines = css.split(/\r?\n/);
  let sel = null;
  let inComment = false;
  lines.forEach((raw, i) => {
    let line = raw.trim();
    const at = `overrides.css ${i + 1} 行`;
    // ブロックの外の複数行のコメント（説明）を飛ばす
    if (inComment) {
      if (line.includes('*/')) inComment = false;
      return;
    }
    if (!sel && line.startsWith('/*') && !line.includes('*/')) {
      inComment = true;
      return;
    }
    if (!line || (line.startsWith('/*') && line.endsWith('*/'))) return;
    if (!sel) {
      const m = /^(.+?)\s*\{$/.exec(line);
      if (!m) return errors.push(`${at}: ブロックの始まり（セレクタ {）が読めません`);
      const s = SELECTOR.exec(m[1].trim());
      if (!s) return errors.push(`${at}: セレクタ ${m[1].trim()} は使えません（:root[data-theme="…"] と、その [data-glass]・:not([data-glass]) だけ）`);
      if (!themes.includes(s[1])) errors.push(`${at}: ${s[1]} は Electron 版に無いテーマです（新しいテーマは extra の仕組みで足す）`);
      sel = { text: m[1].trim(), theme: s[1] };
      return;
    }
    if (line === '}') {
      sel = null;
      return;
    }
    const d = DECL.exec(line);
    if (!d) {
      if (/^--[\w-]+\s*:/.test(line)) return errors.push(`${at}: 上書きに理由（行の終わりの /* jade-rs: 理由 */）がありません`);
      return errors.push(`${at}: 1 行に変数 1 つと理由のコメント、の形で書きます`);
    }
    declared.push({ theme: sel.theme, sel: sel.text, name: d[1], value: d[2], reason: d[3], at });
  });
  if (sel) errors.push('overrides.css: 閉じていないブロックがあります');

  // 上書きをつないだブロックで、テーマ・すりガラスの状態ごとに、上書き前と後の色を比べる
  const after = parseBlocks([...electronBlocks].map(([s, v]) => `${s} { ${Object.entries(v).filter(([k]) => !k.startsWith('@')).map(([k, x]) => `--${k}: ${x}`).join('; ')} }`).join('\n') + '\n' + declared.map((x) => `${x.sel} { --${x.name}: ${x.value} }`).join('\n'));
  const rows = [];
  for (const x of declared) {
    if (!themes.includes(x.theme)) continue;
    let known = false;
    let changed = false;
    // jade-rs だけの変数は、Electron 版で代わりに当たる変数の色と比べる
    const electronName = JADE_RS_VARS[x.name] ?? x.name;
    for (const glass of [false, true]) {
      const beforeVars = themeVars(electronBlocks, x.theme, glass);
      if (beforeVars[electronName] === undefined) continue;
      known = true;
      const b = resolveColor(beforeVars, electronName);
      const a = resolveColor(themeVars(after, x.theme, glass), x.name);
      if (a === null) {
        errors.push(`${x.at}: --${x.name} の値 ${x.value} が色として読めません`);
        continue;
      }
      if (a !== b) {
        changed = true;
        rows.push({ theme: x.theme, glass: glass ? 'オン' : 'オフ', name: x.name, electron: b === null ? '' : showColor(b), jadeRs: showColor(a), reason: x.reason });
      }
    }
    if (!known) errors.push(`${x.at}: --${x.name} は、テーマ ${x.theme} の Electron 版に無い変数です`);
    else if (!changed) errors.push(`${x.at}: --${x.name} の上書きは、すりガラスのオン・オフのどちらでも効いていません（Electron 版と同じ値か、後ろの層に隠れている）`);
  }
  // 同じテーマ・状態・変数を 2 回書いたら、後の方が勝つ。表には勝った方だけを残す
  const seen = new Map();
  for (const r of rows) seen.set(`${r.theme}\t${r.glass}\t${r.name}`, r);
  const order = (r) => [themes.indexOf(r.theme), r.name, r.glass === 'オフ' ? 0 : 1];
  const out = [...seen.values()].sort((p, q) => {
    const [a, b] = [order(p), order(q)];
    return a[0] - b[0] || (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0) || a[2] - b[2];
  });
  // つなぐ CSS（gen-themes.mjs が Electron 版の後ろに足す）。理由のコメントは parseBlocks が外す
  return { rows: out, errors, css };
}

export const overridesTsv = (rows) => [OVERRIDE_COLUMNS.join('\t'), ...rows.map((r) => [r.theme, r.glass, r.name, r.electron, r.jadeRs, r.reason].join('\t'))].join('\n') + '\n';

export function parseOverridesTsv(tsv) {
  const lines = tsv.split(/\r?\n/).filter((l) => l.trim());
  if (lines[0] !== OVERRIDE_COLUMNS.join('\t')) throw new Error(`上書きの表の見出しが ${OVERRIDE_COLUMNS.join(' / ')} ではありません`);
  return lines.slice(1).map((l) => {
    const [theme, glass, name, electron, jadeRs, reason] = l.split('\t');
    return { theme, glass, name, electron, jadeRs, reason };
  });
}
