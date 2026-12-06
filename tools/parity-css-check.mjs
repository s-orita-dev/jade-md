// Electron 版 Jade の CSS（renderer/style.css・shapes.css・themes.css・motion.css）を規則ごとに分け、
// jade-gpui のソースのコメントから引かれているかを調べる。
//   引かれている: .rs・tools/gen-*.mjs のコメントに「style.css 304 行」「shapes.css 116〜124・506〜520 行」
//                 のように、規則の行の範囲に入る行がある。行が無く「style.css の .e-title」とだけあれば、
//                 その名前（.e-title）を持つ規則を「名前で引用」とする
//   生成       : tools/gen-themes.mjs・gen-titlebar.mjs が読む規則（変数だけのテーマ・形のブロックと、道具に書いたセレクタ）
// 引かれていない規則は docs/parity-css.tsv に状態（済 / 未 / −）を書く。
//   列: ファイル / 行 / セレクタ / 状態 / jade-gpui の場所 / メモ。ファイルとセレクタで引き当てる（同じセレクタが
//   同じファイルに複数あれば、セレクタの後ろに「 #2」のように何番目かを付ける）
// 表に無い規則、表にあるが Electron 版に無くなった規則があれば、終了コードを 1 にする。
//
// 使い方: node tools/parity-css-check.mjs [--jade <Electron 版の場所>] [--gpui <jade-rs の場所>] [--table <対応表>]
//           [--list]（引かれていない規則を全部出す） [--kinds]（見落としやすい種類ごとの数を出す）
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DROPPED_THEMES } from './theme-css.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const gpuiRoot = argOf('--gpui') ?? root;
const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-css.tsv');
const FILES = ['style.css', 'shapes.css', 'themes.css', 'motion.css'];

// ---------- CSS を規則に分ける（@media などの中も。行は 1 から） ----------
export function parseCss(text) {
  // コメントは同じ長さの空白にして、行の番号を保つ
  const src = text.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ' '));
  const lineStarts = [0];
  for (let i = 0; i < src.length; i++) if (src[i] === '\n') lineStarts.push(i + 1);
  const lineAt = (off) => {
    let lo = 0;
    let hi = lineStarts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (lineStarts[mid] <= off) lo = mid;
      else hi = mid - 1;
    }
    return lo + 1;
  };
  const rules = [];
  const stack = []; // 開いている @ の規則（@media … など）
  let headStart = 0; // 今読んでいるセレクタ・@ の規則の始まり
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (ch === ';' && src.slice(headStart, i).trim().startsWith('@')) {
      headStart = i + 1; // @import などの 1 行の @ の規則
    } else if (ch === '}') {
      const closed = stack.pop();
      if (closed?.keyframes) rules.at(-1).end = lineAt(i);
      headStart = i + 1;
    } else if (ch === '{') {
      const raw = src.slice(headStart, i);
      const head = raw.trim().replace(/\s+/g, ' ');
      const start = lineAt(headStart + raw.length - raw.trimStart().length);
      if (head.startsWith('@') && !/^@(font-face|page)/.test(head)) {
        const keyframes = /^@(-webkit-)?keyframes/.test(head);
        stack.push({ at: head, keyframes });
        // @keyframes は中身ごと 1 つの規則として扱う
        if (keyframes) rules.push({ selector: head, start, end: start, at: '', decls: [], keyframesOf: head });
        headStart = i + 1;
        continue;
      }
      let j = i + 1;
      let depth = 1;
      while (j < src.length && depth) {
        if (src[j] === '{') depth++;
        else if (src[j] === '}') depth--;
        j++;
      }
      if (!stack.some((st) => st.keyframes)) {
        rules.push({
          selector: head,
          start,
          end: lineAt(j - 1),
          at: stack.map((st) => st.at).join(' '),
          decls: src.slice(i + 1, j - 1).split(';').map((d) => d.trim()).filter(Boolean),
        });
      }
      i = j - 1;
      headStart = j;
    }
  }
  return rules;
}

// 見落としやすい種類
const KINDS = [
  ['hover', (r) => /:hover/.test(r.selector)],
  ['focus', (r) => /:focus/.test(r.selector)],
  ['active', (r) => /:active\b/.test(r.selector)],
  ['disabled', (r) => /:disabled|\[disabled\]/.test(r.selector)],
  ['selection', (r) => /::selection/.test(r.selector)],
  ['placeholder', (r) => /::?placeholder/.test(r.selector)],
  ['cursor', (r) => r.decls.some((d) => /^cursor\s*:/.test(d))],
  ['transition・animation', (r) => !!r.keyframesOf || r.decls.some((d) => /^(transition|animation)(-[a-z-]+)?\s*:/.test(d))],
  ['@media（幅）', (r) => /@media[^]*\((max|min)-(width|height)/.test(r.at)],
  ['@media（prefers-reduced-motion）', (r) => /prefers-reduced-motion/.test(r.at)],
  ['@media（高コントラスト）', (r) => /forced-colors|prefers-contrast|-ms-high-contrast/.test(r.at)],
];
export const kindsOf = (r) => KINDS.filter(([, f]) => f(r)).map(([k]) => k);

// ---------- jade-gpui のコメントの引用を読む ----------
// 「style.css 323・327・184 行」「shapes.css 116〜124・506〜520 行」「style.css の .e-title」
export function citationsOf(text) {
  const out = []; // { file, lines: [[a,b]], names: [] }
  for (const m of text.matchAll(/\b(style|shapes|themes|motion)\.css/g)) {
    const file = `${m[1]}.css`;
    const after = text.slice(m.index + m[0].length, m.index + m[0].length + 120);
    const lines = [];
    const list = /^\s*((?:\d+(?:\s*[〜~-]\s*\d+)?\s*[・、,]\s*)*\d+(?:\s*[〜~-]\s*\d+)?)\s*行/.exec(after);
    if (list) {
      for (const p of list[1].split(/[・、,]/)) {
        const [a, b] = p.split(/[〜~-]/).map((n) => Number(n.trim()));
        lines.push([a, b ?? a]);
      }
    }
    // 「の .e-title」「の #sidebar」（行の後ろの「行の .x」も）
    const names = [];
    const nameZone = /^[^。\n]{0,40}?の\s*((?:[.#][\w-]+[\s,・、]*)+)/.exec(after);
    if (nameZone) for (const n of nameZone[1].matchAll(/[.#][\w-]+/g)) names.push(n[0]);
    out.push({ file, lines, names });
  }
  return out;
}

function walk(dir, ext) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...walk(p, ext));
    else if (p.endsWith(ext)) out.push(p);
  }
  return out;
}

// セレクタの中の .クラス・#ID（「名前で引用」に使う）
const namesIn = (sel) => new Set(sel.match(/[.#][\w-]+/g) ?? []);

// セレクタが、出さないテーマのときにしか当たらないか（data-theme をどの枝でも出さないテーマに限り、
//   すりガラス（data-glass）など、ほかの条件で当たる枝が無い）
export function droppedOnly(selector) {
  const themes = [...selector.matchAll(/data-theme="([\w-]+)"/g)].map((m) => m[1]);
  if (themes.length === 0 || !themes.every((k) => k in DROPPED_THEMES)) return false;
  return !/\[data-glass\]/.test(selector.replace(/:not\(\[data-glass\]\)/g, ''));
}

export function check({ jadeDir, gpuiRoot, tableText }) {
  const rules = [];
  for (const file of FILES) {
    const text = readFileSync(join(jadeDir, 'renderer', file), 'utf8');
    const seen = new Map();
    for (const r of parseCss(text)) {
      const n = (seen.get(r.selector) ?? 0) + 1;
      seen.set(r.selector, n);
      rules.push({ ...r, file, key: `${file}\t${r.selector}${n > 1 ? ` #${n}` : ''}` });
    }
  }
  // 引用（.rs のすべてと、生成の道具）
  const sources = walk(join(gpuiRoot, 'apps', 'jade-gpui', 'src'), '.rs')
    .concat(walk(join(gpuiRoot, 'crates', 'jade-core', 'src'), '.rs'))
    .concat(['gen-themes.mjs', 'gen-titlebar.mjs'].map((f) => join(gpuiRoot, 'tools', f)));
  const cites = [];
  const genText = [];
  for (const f of sources) {
    const text = readFileSync(f, 'utf8');
    cites.push(...citationsOf(text));
    if (f.endsWith('.mjs')) genText.push(text);
  }
  const gen = genText.join('\n');
  for (const r of rules) {
    const byLine = cites.some((c) => c.file === r.file && c.lines.some(([a, b]) => a <= r.end && b >= r.start));
    const names = namesIn(r.selector);
    const byName = cites.some((c) => c.file === r.file && !c.lines.length && c.names.some((n) => names.has(n)));
    const onlyVars = r.decls.length > 0 && r.decls.every((d) => d.startsWith('--'));
    const generated =
      gen.includes(r.selector) ||
      (onlyVars && /^:root(\[data-(theme|shape)="[\w-]+"\])*(\[data-glass\]|:not\(\[data-glass\]\))?(, :root\[data-theme="dark"\])?$/.test(r.selector));
    // jade-rs で出さないテーマ（theme-css.mjs の DROPPED_THEMES）だけに当たる規則は、引用・生成があっても
    //   画面に出ないので、表に「−」と理由を書かせる（「済」のまま残さない）
    r.status = droppedOnly(r.selector) ? '引用なし' : byLine ? '行で引用' : generated ? '生成' : byName ? '名前で引用' : '引用なし';
  }
  // 対応表
  const table = new Map();
  const problems = [];
  tableText.split(/\r?\n/).slice(1).forEach((line, i) => {
    if (!line.trim()) return;
    const [file, ln, selector, state, where = '', note = ''] = line.split('\t');
    if (!file || !selector || !['済', '未', '−'].includes(state)) problems.push(`parity-css.tsv ${i + 2} 行目: 列か状態（済 / 未 / −）が正しくありません: ${line}`);
    else if (state === '−' && !note.trim()) problems.push(`parity-css.tsv ${i + 2} 行目: − には理由（メモ）が要ります`);
    else table.set(`${file}\t${selector}`, { ln, state, where, note, row: i + 2 });
  });
  const byKey = new Map(rules.map((r) => [r.key, r]));
  for (const [key, row] of table) if (!byKey.has(key)) problems.push(`parity-css.tsv ${row.row} 行目: Electron 版に無くなりました: ${key.replace('\t', ' ')}`);
  for (const r of rules) {
    const row = table.get(r.key);
    r.table = row?.state;
    r.where = row?.where ?? '';
    r.note = row?.note ?? '';
    if (row && row.state !== '−' && droppedOnly(r.selector)) {
      problems.push(`parity-css.tsv ${row.row} 行目: jade-rs で出さないテーマだけの規則なので、状態は − です（理由に R170）: ${r.key.replace('\t', ' ')}`);
    }
  }
  return { rules, problems };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const { rules, problems } = check({ jadeDir, gpuiRoot, tableText: readFileSync(tablePath, 'utf8') });
  const uncited = rules.filter((r) => r.status === '引用なし');
  const unknown = uncited.filter((r) => !r.table);
  // 表に書くときの「ファイル・行・セレクタ」の形で出す（後ろに行の終わり・@ の規則・種類）
  const fmt = (r) => `${r.file}\t${r.start}\t${r.key.split('\t')[1]}\t〜${r.end}\t${r.at}\t${kindsOf(r).join(',')}`;
  for (const p of problems) console.log(p);
  for (const r of args.includes('--list') ? uncited : unknown) console.log(`${r.table ? `表で${r.table}` : '表に無い'}: ${fmt(r)}`);
  if (args.includes('--kinds')) {
    console.log('種類\t規則\t引用なし\tうち未\tうち−');
    for (const [k] of KINDS) {
      const all = rules.filter((r) => kindsOf(r).includes(k));
      const un = all.filter((r) => r.status === '引用なし');
      console.log(`${k}\t${all.length}\t${un.length}\t${un.filter((r) => r.table === '未').length}\t${un.filter((r) => r.table === '−').length}`);
    }
  }
  const count = (s) => rules.filter((r) => r.status === s).length;
  const tcount = (s) => uncited.filter((r) => r.table === s).length;
  console.log(
    `規則 ${rules.length} 件: 行で引用 ${count('行で引用')}・生成 ${count('生成')}・名前で引用 ${count('名前で引用')}・引用なし ${uncited.length}` +
      `（表で済 ${tcount('済')}・未 ${tcount('未')}・− ${tcount('−')}・表に無い ${unknown.length}）・表の問題 ${problems.length}`,
  );
  process.exit(unknown.length || problems.length ? 1 : 0);
}
