// Electron 版 Jade のアイコンを、jade-gpui の表にする道具。
//   apps/jade-gpui/src/icons_gen.rs と apps/jade-gpui/assets/icons/<名前>.svg（icons.js の PATHS の全部と、JADE_RS_ICONS の jade-rs だけのもの）
//   テーマの色は jade-rs で持つ（apps/jade-gpui/src/theme_table.rs。2026-12-21 まではこの道具の前の形 gen-themes.mjs が作っていた）
//
//   node tools/gen-icons.mjs [Jade のフォルダ]          表を書き出す
//   node tools/gen-icons.mjs --check [Jade のフォルダ]  書かずに、今の表と照らし合わせる（違えば終了コード 1）
//
// Jade のフォルダは、引数 → 環境変数 JADE_DIR → C:\projects\Jade の順で決める。
// 出典（読むだけ。書き換えない）: renderer/icons.js。

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const check = args.includes('--check');
const jadeDir = args.find((a) => !a.startsWith('--')) ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const srcDir = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'apps', 'jade-gpui', 'src');
const iconsOutPath = path.join(srcDir, 'icons_gen.rs');
const iconsDir = path.join(srcDir, '..', 'assets', 'icons');

const errors = [];
const fail = (msg) => errors.push(msg);
const readSource = (name) => {
  const p = path.join(jadeDir, 'renderer', name);
  if (!existsSync(p)) {
    fail(`${p} が読めません`);
    return '';
  }
  return readFileSync(p, 'utf8');
};

// ---------- アイコン（icons.js の PATHS と icon() の svg の属性） ----------

// icons.js は document を使う関数を持つが、読み込むだけなら触らない。PATHS は export していないので、末尾に足して読む
async function readIcons(text) {
  if (!text) return [];
  const tmpl = /return `<svg class="ico" ([^>]*)>\$\{PATHS\[name\] \|\| ''\}<\/svg>`/.exec(text);
  if (!tmpl) fail('icons.js の icon() の svg の書き方が読めません');
  // 大きさ（width・height）は描く側で決めるので外す。class・aria は画像には要らない
  const attrs = (tmpl?.[1] ?? '').replace(/\s*(width|height)="\$\{size\}"/g, '').replace(/\s*aria-hidden="true"/, '');
  const mod = await import('data:text/javascript;base64,' + Buffer.from(text + '\nexport { PATHS };\n', 'utf8').toString('base64'));
  const entries = Object.entries(mod.PATHS ?? {});
  if (entries.length === 0) fail('icons.js の PATHS が読めません');
  // GPUI は形だけを使い、色は文字の色で塗る。currentColor は黒にしておく
  return [...entries, ...Object.entries(JADE_RS_ICONS)].map(([name, body]) => ({
    name,
    variant: name.split('-').map((w) => w[0].toUpperCase() + w.slice(1)).join(''),
    svg: `<svg xmlns="http://www.w3.org/2000/svg" ${attrs}>${body}</svg>`.replace(/currentColor/g, '#000'),
  }));
}

// jade-rs だけのアイコン（Electron 版の icons.js の PATHS に無いもの）。PATHS の全部の後ろにつなぐ。形は lucide
const JADE_RS_ICONS = {
  // フォルダの右クリックの「再読み込み」
  'refresh-cw': '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
  // 注意書き（[!WARNING]）の印
  warn: '<path d="M12 4 2.8 20h18.4z"/><path d="M12 10v4"/><path d="M12 17h.01"/>',
};

// Rust の文字列の書き方
const q = (s) => '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';

function emitIcons(icons) {
  const o = [];
  const line = (indent, text) => o.push('    '.repeat(indent) + text);
  o.push('//! 生成: tools/gen-icons.mjs（出典: Electron 版の icons.js の PATHS）。手で書き換えない');
  o.push('');
  // PATHS の全部を持つので、まだ画面で使っていないアイコンがある（組 A〜E が使う）
  o.push('#![allow(dead_code)]');
  o.push('');
  o.push('/// 線のアイコン（icons.js の PATHS の名前。並びも同じ）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Icon {');
  for (const i of icons) line(1, `${i.variant},`);
  o.push('}');
  o.push('');
  o.push('/// （icons.js の名前, SVG）。並びは Icon と同じ。SVG は assets/icons/<名前>.svg');
  o.push(`pub const ICONS: [(&str, &str); ${icons.length}] = [`);
  for (const i of icons) line(1, `(${q(i.name)}, include_str!("../assets/icons/${i.name}.svg")),`);
  o.push('];');
  return o.join('\n') + '\n';
}

// ---------- 実行 ----------

const icons = await readIcons(readSource('icons.js'));

if (errors.length > 0) {
  for (const e of errors) console.error(`エラー: ${e}`);
  process.exit(1);
}

// Rust の表は rustfmt を通してから書く（cargo fmt をかけても変わらない形にするため。手で rustfmt の形をまねると、長さの境目でずれる）
function rustfmt(text) {
  const r = spawnSync('rustfmt', ['--edition', '2024', '--emit', 'stdout'], { input: text, encoding: 'utf8' });
  if (r.status !== 0) {
    console.error(`エラー: rustfmt で整えられません（${r.error?.message ?? r.stderr}）`);
    process.exit(1);
  }
  return r.stdout.replace(/\r\n/g, '\n');
}

const outputs = [
  [iconsOutPath, rustfmt(emitIcons(icons))],
  ...icons.map((i) => [path.join(iconsDir, `${i.name}.svg`), i.svg + '\n']),
];
// アイコンの置き場には、生成した SVG だけを置く（PATHS から消えた名前の SVG は残さない）
const stale = existsSync(iconsDir) ? readdirSync(iconsDir).filter((f) => !icons.some((i) => `${i.name}.svg` === f)) : [];
const summary = `アイコン ${icons.length}`;
if (check) {
  let same = stale.length === 0;
  for (const f of stale) console.error(`${path.join(iconsDir, f)} は icons.js の PATHS にありません。node tools/gen-icons.mjs で作り直してください`);
  for (const [file, text] of outputs) {
    const now = existsSync(file) ? readFileSync(file, 'utf8').replace(/\r\n/g, '\n') : null;
    if (now !== text) {
      console.error(`${file} が、出典から作った表と違います。node tools/gen-icons.mjs で作り直してください`);
      same = false;
    }
  }
  if (!same) process.exit(1);
  console.log(`表は出典と一致しています（${summary}）`);
} else {
  mkdirSync(iconsDir, { recursive: true });
  for (const f of stale) rmSync(path.join(iconsDir, f));
  // 中身が同じなら書かない。書くときは、今のファイルの改行（git の autocrlf で CRLF のことがある）に合わせる
  let written = 0;
  for (const [file, text] of outputs) {
    const now = existsSync(file) ? readFileSync(file, 'utf8') : null;
    if (now !== null && now.replace(/\r\n/g, '\n') === text) continue;
    writeFileSync(file, now?.includes('\r\n') ? text.replace(/\n/g, '\r\n') : text, 'utf8');
    written++;
  }
  console.log(`icons_gen.rs・assets/icons を作りました（${summary}。中身が変わって書き換えたファイル ${written}）`);
}
