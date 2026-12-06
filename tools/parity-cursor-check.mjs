// Electron 版 Jade の CSS の `cursor:`（マウスのポインターの形）を、宣言ごとに jade-rs の対応と突き合わせる（R130）。
//   parity-css-check.mjs は規則ごとに「引いたか」を見るので、規則を引いていても、その中のポインターの形だけが抜けた所
//   （本文に書いた URL の上が指にならない、など）は見つからなかった。ここでは、ポインターの形の宣言を 1 つずつ表に書かせる。
//
// 表 docs/parity-cursor.tsv の列: ファイル / 行 / セレクタ / cursor / 状態 / jade-gpui の場所 / 確かめ / メモ
//   状態: 済（jade-rs も同じ形）・違い（形が違う）・未（確かめていない）・−（当てはまらない。メモに理由）。
//     違い・未は、メモに docs/regressions.md の R 番号が要る（違いを済で隠さず、確かめていない物は未として出し続ける）
//   jade-gpui の場所: 「apps/jade-gpui/src/…:関数の名前」。済なら要る。その関数の本体（コメントを除く）に、同じ形の
//     ポインターを頼む GPUI の呼び出し（CALLS）があること。無い関数・呼び出しの無い関数・違う形は止める。
//     行の番号では留めない（ほかの直しで行がずれるたびに外れた。2026-12-01 の関門 ④）。関数の名前が変われば、ここで止まる
//   確かめ: 「ケースのファイル › ケースの名前の一部」（tools/e2e/cases）。書いたら、ケースがあり、known で包んでいないこと
// 終了コード 1: Electron 版にあって表に無い宣言、表にあって Electron 版に無い宣言、上の決まりに合わない行がある。未の行は一覧を出す
//
// 使い方: node tools/parity-cursor-check.mjs [--jade <Electron 版の場所>] [--table <表>]
//         node tools/parity-cursor-check.mjs --seed > docs/parity-cursor.tsv  … 表の最初の形を作る（parity-css.tsv と引用から）
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, dirname, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseCss, citationsOf } from './parity-css-check.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const FILES = ['style.css', 'shapes.css', 'themes.css', 'motion.css'];
const HEAD = ['ファイル', '行', 'セレクタ', 'cursor', '状態', 'jade-gpui の場所', '確かめ', 'メモ'];
const norm = (s) => s.replace(/\s+/g, ' ').trim();

// Electron 版の `cursor:` の宣言（{ file, line, selector, cursor }）
export function cursorDecls(cssByFile) {
  const out = [];
  for (const [file, text] of Object.entries(cssByFile)) {
    for (const r of parseCss(text)) {
      for (const d of r.decls) {
        const m = /^cursor\s*:\s*(.+)$/i.exec(d);
        if (m) out.push({ file, line: r.start, end: r.end, selector: norm(r.selector), cursor: norm(m[1]) });
      }
    }
  }
  return out;
}

// ポインターの形ごとに、それを頼む GPUI の呼び出し（行のコメントを除いた所で探す）。ここに無い形（help・zoom-in・
// progress・自前の画像の I ビーム var(--cursor-text)）は、GPUI に無いので済にできない
const CALLS = {
  pointer: /cursor_pointer\(|CursorStyle::PointingHand/,
  default: /cursor_default\(|CursorStyle::Arrow/,
  text: /cursor_text\(|CursorStyle::IBeam/,
  'col-resize': /cursor_col_resize\(|cursor_ew_resize\(|CursorStyle::(ResizeColumn|ResizeLeftRight)/,
  'row-resize': /cursor_row_resize\(|cursor_ns_resize\(|CursorStyle::(ResizeRow|ResizeUpDown)/,
  'nwse-resize': /cursor_nwse_resize\(|CursorStyle::ResizeUpLeftDownRight/,
  grab: /cursor_grab\(|CursorStyle::OpenHand/,
  grabbing: /cursor_grabbing\(|CursorStyle::ClosedHand/,
};

// Rust のソースから、関数 `name` の本体（{ から対応する } まで）を、コメントを除いて返す。無ければ null。
// 波かっこは、コメント・文字列（"…"・r"…"・r#"…"#）・文字（'{'）の中の物を数えない
export function fnBody(src, name) {
  const head = new RegExp(`(^|[^\\w])fn\\s+${name}\\b`, 'm');
  // コメントの中の「fn 名前」を拾わないよう、先にコメントを空白にした写しで探す
  const code = stripComments(src);
  const m = head.exec(code);
  if (!m) return null;
  const open = code.indexOf('{', m.index + m[0].length);
  if (open < 0) return null;
  let depth = 0;
  for (let i = open; i < code.length; i++) {
    const c = code[i];
    if (c === '"' || (c === 'r' && /^r#*"/.test(code.slice(i, i + 8)) && !/\w/.test(code[i - 1] ?? ''))) {
      i = skipString(code, i);
      continue;
    }
    if (c === "'" && /^'(\\.|[^\\'])'/.test(code.slice(i, i + 4))) {
      i = code.indexOf("'", i + (code[i + 1] === '\\' ? 3 : 2));
      continue;
    }
    if (c === '{') depth++;
    else if (c === '}' && --depth === 0) return code.slice(open, i + 1);
  }
  return null;
}

// 文字列の終わりの位置（i は始まりの " か r）
function skipString(code, i) {
  if (code[i] === 'r') {
    const hashes = /^r(#*)"/.exec(code.slice(i))[1];
    const end = code.indexOf(`"${hashes}`, i + 2 + hashes.length);
    return end < 0 ? code.length : end + hashes.length;
  }
  for (let j = i + 1; j < code.length; j++) {
    if (code[j] === '\\') j++;
    else if (code[j] === '"') return j;
  }
  return code.length;
}

// 行のコメント（// …）と囲みのコメント（/* … */）を、同じ長さの空白にする（文字列の中の // は残す）
function stripComments(src) {
  let out = '';
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (c === '"' || (c === 'r' && /^r#*"/.test(src.slice(i, i + 8)) && !/\w/.test(src[i - 1] ?? ''))) {
      const end = skipString(src, i);
      out += src.slice(i, end + 1);
      i = end;
    } else if (c === '/' && src[i + 1] === '/') {
      const end = src.indexOf('\n', i);
      const stop = end < 0 ? src.length : end;
      out += ' '.repeat(stop - i);
      i = stop - 1;
    } else if (c === '/' && src[i + 1] === '*') {
      const end = src.indexOf('*/', i + 2);
      const stop = end < 0 ? src.length : end + 2;
      out += src.slice(i, stop).replace(/[^\n]/g, ' ');
      i = stop - 1;
    } else out += c;
  }
  return out;
}

const keyOf = (d) => `${d.file}\t${d.selector}\t${d.cursor}`;

export function parseTable(text) {
  return text
    .split(/\r?\n/)
    .slice(1)
    .filter((l) => l.trim())
    .map((l) => {
      const [file, line, selector, cursor, state, place, check, memo] = l.split('\t');
      return { file, line: Number(line), selector: norm(selector ?? ''), cursor: norm(cursor ?? ''), state, place: place ?? '', check: check ?? '', memo: memo ?? '' };
    });
}

// 表の行の決まり（違反の文の配列）。fs は { exists, read } を差し替えられる（テスト用）
export function checkRows(decls, rows, { exists, read, rNumbers }) {
  const problems = [];
  const want = new Map(decls.map((d) => [keyOf(d), d]));
  const seen = new Set();
  for (const r of rows) {
    const k = keyOf(r);
    const at = `${r.file} ${r.line} 行「${r.selector}」の cursor: ${r.cursor}`;
    if (!want.has(k)) {
      problems.push(`${at}: Electron 版に無い（消えたか変わった）。表から外すか直す`);
      continue;
    }
    if (seen.has(k)) problems.push(`${at}: 表に 2 行ある`);
    seen.add(k);
    if (r.state === '済') {
      const [path, name] = r.place.split(':');
      if (!path || !exists(path)) problems.push(`${at}: 済なのに jade-gpui の場所が無い（${r.place || '空'}）`);
      else if (!/^[A-Za-z_]\w*$/.test(name ?? '')) problems.push(`${at}: 場所は関数の名前で書く（「ファイル:関数の名前」。${r.place} の行の番号は、ほかの直しでずれる）`);
      else if (!CALLS[r.cursor]) problems.push(`${at}: ${r.cursor} は GPUI に無い形なので、済にできない（違いか未にする）`);
      else {
        const body = fnBody(read(path), name);
        if (body === null) problems.push(`${at}: ${path} に関数 ${name} が無い`);
        else if (!CALLS[r.cursor].test(body)) problems.push(`${at}: ${path} の ${name} の中に、${r.cursor} のポインターの形を頼む呼び出しが無い`);
      }
    } else if (r.state === '違い' || r.state === '未') {
      const ids = r.memo.match(/R\d+/g) ?? [];
      if (!ids.length || !ids.some((id) => rNumbers.has(id))) problems.push(`${at}: ${r.state}なのに、メモに docs/regressions.md の R 番号が無い`);
    } else if (r.state === '−') {
      if (!r.memo.trim()) problems.push(`${at}: − の理由がメモに無い`);
    } else problems.push(`${at}: 状態「${r.state}」は使えない（済・違い・−・未）`);
    if (r.check) {
      const [file, name] = r.check.split('›').map((s) => s.trim());
      const p = join('tools', 'e2e', 'cases', file);
      if (!exists(p)) problems.push(`${at}: 確かめのケースのファイル ${p} が無い`);
      else if (name) {
        const text = read(p);
        const i = text.indexOf(name);
        if (i < 0) problems.push(`${at}: 確かめのケース「${name}」が ${file} に無い`);
        else {
          const next = text.indexOf('it(', i + name.length);
          if (/known\(/.test(text.slice(i, next < 0 ? undefined : next))) problems.push(`${at}: 確かめのケース「${name}」が known で包まれている（通っていない）`);
        }
      }
    }
  }
  for (const [k, d] of want) if (!seen.has(k)) problems.push(`${d.file} ${d.line} 行「${d.selector}」の cursor: ${d.cursor}: 表に無い（足して、状態を書く）`);
  return problems;
}

function walk(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...walk(p));
    else if (p.endsWith('.rs')) out.push(p);
  }
  return out;
}

// 表の最初の形: parity-css.tsv の行の状態と場所を写し、表に無い（コメントで引いた）規則は、引いた .rs の行を場所にする
function seed(decls) {
  const css = readFileSync(join(root, 'docs', 'parity-css.tsv'), 'utf8').split(/\r?\n/).slice(1).map((l) => l.split('\t'));
  const sources = walk(join(root, 'apps', 'jade-gpui', 'src')).map((p) => ({ p: relative(root, p).replaceAll('\\', '/'), lines: readFileSync(p, 'utf8').split(/\r?\n/) }));
  const lines = [HEAD.join('\t')];
  for (const d of decls) {
    const row = css.find((x) => x[0] === d.file && norm(x[2] ?? '') === d.selector);
    let state = '未';
    let place = '';
    let memo = '';
    if (row) {
      place = row[4] ? (row[4].startsWith('apps/') ? row[4] : `apps/jade-gpui/src/${row[4]}`) : '';
      memo = (row[5] ?? '').slice(0, 200);
      const r = memo.match(/R\d+/);
      state = row[3] === '済' ? '済' : row[3] === '−' ? '−' : r ? '違い' : '未';
    } else {
      for (const s of sources) {
        const i = s.lines.findIndex((l) => citationsOf(l).some((c) => c.file === d.file && c.lines.some(([a, b]) => a <= d.end && d.line <= b)));
        if (i >= 0) {
          place = `${s.p}:${i + 1}`;
          state = '済';
          memo = 'コメントで引いている（parity-css-check の引用）';
          break;
        }
      }
    }
    lines.push([d.file, d.line, d.selector, d.cursor, state, place, '', memo].join('\t'));
  }
  return lines.join('\n') + '\n';
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const args = process.argv.slice(2);
  const argOf = (n) => (args.includes(n) ? args[args.indexOf(n) + 1] : undefined);
  const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
  const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-cursor.tsv');
  const css = Object.fromEntries(FILES.map((f) => [f, readFileSync(join(jadeDir, 'renderer', f), 'utf8')]));
  const decls = cursorDecls(css);
  if (args.includes('--seed')) {
    process.stdout.write(seed(decls));
    process.exit(0);
  }
  const rows = parseTable(readFileSync(tablePath, 'utf8'));
  const rNumbers = new Set(readFileSync(join(root, 'docs', 'regressions.md'), 'utf8').match(/^\| (R\d+) \|/gm)?.map((m) => m.slice(2, -2)) ?? []);
  const problems = checkRows(decls, rows, {
    exists: (p) => existsSync(join(root, p)),
    read: (p) => readFileSync(join(root, p), 'utf8'),
    rNumbers,
  });
  const count = (s) => rows.filter((r) => r.state === s).length;
  console.log(`ポインターの形の宣言 ${decls.length}（済 ${count('済')}・違い ${count('違い')}・− ${count('−')}・未 ${count('未')}）`);
  for (const r of rows.filter((r) => r.state === '未')) console.log(`  未（確かめていない）: ${r.file} ${r.line} 行「${r.selector}」の cursor: ${r.cursor}`);
  for (const p of problems) console.log(`  ${p}`);
  process.exit(problems.length ? 1 : 0);
}
