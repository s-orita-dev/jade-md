// 後のコマに回した処理（on_next_frame・after_layout・cx.spawn の中）で、編集欄の選択か本文を変える書き方を止める。
//   後のコマを待つ間にも、キーと打つ字は届く。待つ間に打った字は、変える前の選択に入り、続けて打った字は変えた後の選択に入る
//   （字が違う所に入る。2026-12-03 の種 20261330: PageDown が、画面の外のカーソルを after_layout の中で動かしていた）。
//   選択や本文は、命令の中で変え切る。描いた配置が要るなら、この入力の処理の終わりにその場で描き直す
//   （editor/input.rs の draw_now。window.defer は次の入力より先に回る）。後のコマに残してよいのは、流す量の直しだけ。
//   見る書き方: 後回しの呼び出し（on_next_frame(…)・after_layout(…)・.spawn(…)・.spawn_in(…)）の括弧の中に、
//   選択か本文を変える呼び出し（move_to・move_each・edit・edit_each・insert・page・vertical・scroll_to_offset・
//   scroll_to_heading・undo・redo）か、選択への代入（.selection = …）がある所。
//   当たらない所（窓の答えを待つ間は本文に打てない、など）は、呼び出しの行か 2 つ上までに「// deferred-lint: 理由」と書く。
//
//   node tools/deferred-selection-lint.mjs   apps/jade-gpui/src の .rs を見る（関門 ①。tools/gate.ps1）。見つければ ファイル:行 を出して終了コード 1
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const ALLOW = 'deferred-lint:';
const DEFER = /(?:\bon_next_frame|\bafter_layout|\.spawn|\.spawn_in)\s*\(/g;
const CHANGES = [
  /\.(?:move_to|move_each|edit|edit_each|insert|page|vertical|scroll_to_offset|scroll_to_heading|undo|redo)\s*\(/,
  /\.selection\s*=[^=]/,
];

/** コメントを空白にし、文字列と文字の中身を空白にする（括弧を数えるため。位置と改行は変えない） */
export function blank(text) {
  let out = '';
  for (let i = 0; i < text.length; ) {
    const c = text[i];
    const two = text.slice(i, i + 2);
    if (two === '//') {
      const j = text.indexOf('\n', i);
      const end = j < 0 ? text.length : j;
      out += ' '.repeat(end - i);
      i = end;
    } else if (two === '/*') {
      const j = text.indexOf('*/', i + 2);
      const end = j < 0 ? text.length : j + 2;
      out += text.slice(i, end).replace(/[^\n]/g, ' ');
      i = end;
    } else if (c === '"') {
      let j = i + 1;
      while (j < text.length && text[j] !== '"') j += text[j] === '\\' ? 2 : 1;
      out += '"' + text.slice(i + 1, j).replace(/[^\n]/g, ' ') + '"';
      i = j + 1;
    } else if (c === "'" && /^'(?:\\.|[^\\'])'/.test(text.slice(i, i + 4))) {
      // 文字（'(' など）。寿命（'a）は文字として扱わない
      const m = /^'(?:\\.|[^\\'])'/.exec(text.slice(i, i + 4))[0];
      out += "'" + ' '.repeat(m.length - 2) + "'";
      i += m.length;
    } else {
      out += c;
      i++;
    }
  }
  return out;
}

/** 1 つのファイルの中身から、[{ line, what }] を返す */
export function findInSource(text) {
  const raw = text.split(/\r?\n/);
  const code = blank(text.replace(/\r\n/g, '\n'));
  const lineAt = (pos) => code.slice(0, pos).split('\n').length;
  const found = [];
  for (const m of code.matchAll(DEFER)) {
    // 呼び出しの括弧の中身（対になる閉じ括弧まで）
    let depth = 0;
    let end = m.index + m[0].length - 1;
    for (; end < code.length; end++) {
      if (code[end] === '(') depth++;
      else if (code[end] === ')' && --depth === 0) break;
    }
    const inner = code.slice(m.index + m[0].length, end);
    const hit = CHANGES.map((re) => re.exec(inner)).find(Boolean);
    if (!hit) continue;
    const line = lineAt(m.index);
    if (raw.slice(Math.max(0, line - 3), line).some((l) => l.includes(ALLOW))) continue;
    found.push({ line, what: `${m[0].replace(/\s*\($/, '')} の中で ${hit[0].replace(/\s*[(=][^]*$/, '')}（${lineAt(m.index + m[0].length + hit.index)} 行）` });
  }
  return found;
}

function rustFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...rustFiles(p));
    else if (name.endsWith('.rs')) out.push(p);
  }
  return out;
}

/** リポジトリの apps/jade-gpui/src を見る。[{ file, line, what }] */
export function scan(root = ROOT) {
  const found = [];
  for (const f of rustFiles(join(root, 'apps', 'jade-gpui', 'src'))) {
    for (const x of findInSource(readFileSync(f, 'utf8'))) found.push({ file: relative(root, f).replaceAll('\\', '/'), ...x });
  }
  return found;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const found = scan();
  if (found.length) {
    console.log('後のコマに回した処理の中で、編集欄の選択か本文を変えています。待つ間に打った字が、違う所に入ります（種 20261330）。');
    console.log('命令の中で変え切ってください（描いた配置が要るなら editor/input.rs の draw_now）。当たらない所は「// deferred-lint: 理由」:');
    for (const f of found) console.log(`  ${f.file}:${f.line}  ${f.what}`);
    process.exit(1);
  }
  console.log('後のコマで選択・本文を変える所: 無し');
}
