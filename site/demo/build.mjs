// 動く画面（ホームページの demo/）のファイルの一覧と、書き出し。手元のサーバー（serve.mjs）と公開用のビルド（pages.mjs → build.mjs）が
// demoEntries() を使い、Astro のビルド（astro.config.mjs）も同じ一覧を、中身の印（demoStamp）の付いた /demo/<印>/ に書き出す。
// どちらも同じ一覧なので、手元で見た物と公開する物がずれない。
//   shim.js                   ← site/demo/shim.js（メイン側の代役）
//   look.css・look.js・clear.svg・check.svg ← site/demo/（見た目を Rust 版に合わせる層）
//   control.js                ← site/demo/（ページから動かす窓口 window.jadeDemo）
//   rust/overrides.css・accents.css ← apps/jade-gpui/themes/（Rust 版が Electron 版の色に重ねる値。tools/gen-themes.mjs と同じ重ね方）
//   vault.json                ← docs/screenshots/vault の .md を 1 つにまとめたもの（Rust 版の確かめと同じ Vault）
//   app/…                     ← Electron 版 Jade の画面（renderer/）。動かす仕組みは Electron 版のまま、見た目だけを Rust 版に寄せる。
//                                index.html には上の物を読む行を足して、検索欄の autofocus を外す。themelist.js には Rust 版に無い
//                                テーマと、見た目を合わせていないテーマ・形を外す行を、mdsyntax.js にはコードの色付けを見た目の層に
//                                替えさせる行を足す（元のファイルは書き換えない）
//   THIRD-PARTY-LICENSES.txt  ← app/vendor に入っている部品のライセンス
// Electron 版の場所は JADE_ELECTRON_DIR で変えられる。Electron 版のフォルダーは読むだけ。
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const jade = process.env.JADE_ELECTRON_DIR || 'C:/projects/Jade';
const renderer = path.join(jade, 'renderer');
const here = path.join(repo, 'site', 'demo');
const vaultDir = path.join(repo, 'docs', 'screenshots', 'vault');
const rustThemesDir = path.join(repo, 'apps', 'jade-gpui', 'themes');
const themesGen = path.join(repo, 'apps', 'jade-gpui', 'src', 'themes_gen.rs');

// index.html の <head> の先頭に差し込む物: 代役は、画面のどのスクリプトよりも先に読む（app/index.html から見た場所）
const HEAD_FIRST = ['<script src="../shim.js"></script>'];
// </head> の前に差し込む物: Rust 版の色（themes.css の後ろに重ねる。同じ詳細度なので、後に読んだ方が勝つ）、見た目の層、窓口。
//   スクリプトは defer（画面の組み立て app.js より先に動き、DOM は読み終えている）
const HEAD_LAST = [
  '<link rel="stylesheet" href="../rust/overrides.css">',
  '<link rel="stylesheet" href="../rust/accents.css">',
  '<link rel="stylesheet" href="../look.css">',
  '<script src="../look.js" defer></script>',
  '<script src="../control.js" defer></script>',
];
// vendor の束（build/*-entry.js）が取り込む部品。ライセンスは、ここから依存をたどって集める
const VENDOR_ENTRIES = ['build/codemirror-entry.js', 'build/marked-entry.js', 'build/katex-entry.js'];
const VENDOR_EXTRA = ['mermaid']; // renderer/vendor/mermaid.min.js は、node_modules からそのまま写した物

// dir の下のファイルを、「/」区切りの相対パスで返す
function walk(dir, prefix = '') {
  const out = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const rel = prefix ? `${prefix}/${e.name}` : e.name;
    if (e.isDirectory()) out.push(...walk(path.join(dir, e.name), rel));
    else out.push(rel);
  }
  return out;
}

// サンプルの Vault を { files: [{ path, text }] } にする（path は「フォルダ/名前.md」。改行は LF にそろえる）
function vaultJson() {
  const files = walk(vaultDir)
    .filter((rel) => rel.endsWith('.md'))
    .sort()
    .map((rel) => ({ path: rel, text: fs.readFileSync(path.join(vaultDir, rel), 'utf8').replace(/\r\n/g, '\n') }));
  if (!files.length) throw new Error('サンプルの Vault に .md が無い: ' + vaultDir);
  return JSON.stringify({ files });
}

// 検索欄（index.html 46 行の #search）の autofocus は外して配る。動く画面はホームページの図の iframe に入るので、autofocus が効くと、
//   外のページにフォーカスが無い時に、外のフォーカスが iframe へ移り、ページが図までスクロールする（2026-12-08、図 1 の外までスクロールしていた人が、
//   起動の 0.9 秒で図 1 まで戻された）。起動した後のフォーカスは、Electron 版のまま本文に置く（埋め込まれた時は、見る人が触るまで
//   置かない。control.js）ので、検索欄に入っていたのは、本文を開くまでの一瞬だけ
const SEARCH_TAG = /<input id="search"[^>]*>/;
const AUTOFOCUS = /\sautofocus(?:=(?:""|''|"autofocus"|'autofocus'|autofocus))?(?=[\s/>])/;

function appIndex() {
  const html = fs.readFileSync(path.join(renderer, 'index.html'), 'utf8');
  if (!html.includes('<head>') || !html.includes('</head>')) throw new Error('renderer/index.html に <head>・</head> が無い（代役と見た目の層を差し込めない）');
  const search = html.match(SEARCH_TAG)?.[0];
  if (!search || !AUTOFOCUS.test(search)) throw new Error('renderer/index.html の検索欄（<input id="search" …>）に autofocus が無い（外して配る物が無い。build.mjs の SEARCH_TAG を見直す）');
  return html
    .replace(search, search.replace(AUTOFOCUS, ''))
    .replace('<head>', '<head>\n  ' + HEAD_FIRST.join('\n  '))
    .replace('</head>', '  ' + HEAD_LAST.join('\n  ') + '\n</head>');
}

// Rust 版のテーマの名前（apps/jade-gpui/src/themes_gen.rs の THEMES の並び）
export function rustThemeKeys() {
  const src = fs.readFileSync(themesGen, 'utf8');
  const head = src.match(/pub const THEMES: \[Theme; (\d+)\] = \[/);
  if (!head) throw new Error('themes_gen.rs に THEMES の表が無い: ' + themesGen);
  const keys = [...src.slice(head.index).matchAll(/^\s*key: "([a-z0-9-]+)",$/gm)].slice(0, Number(head[1])).map((m) => m[1]);
  if (keys.length !== Number(head[1])) throw new Error(`themes_gen.rs の THEMES から名前を ${head[1]} 個読めない（${keys.length} 個）`);
  return keys;
}

// 動く画面では選べなくするテーマと、選べる形（親の会話の決め、2026-12-08）。帳面（Ledger）のテーマとブロックの形は、Rust 版にあるが、
//   見た目を Rust 版に合わせていない。出すと、Rust 版に無い見た目を「Rust 版の画面」として見せてしまうので、設定のテーマの表・形の欄、
//   パレット、jadeDemo.setTheme から外す。帳面の形は、帳面のテーマの間だけ出る（Electron 版 prefs.js 467 行）ので、テーマを外せば出ない。
//   出ていないことは、突き合わせの道具（check/parts.mjs の NOT_OFFERED）が見る
export const HIDDEN_THEMES = ['ledger'];
const OFFERED_SHAPES = ['frame'];

// themelist.js の THEMES（設定のテーマの表・パレットのテーマの一覧・設定の読み込みの確かめが使う）を Rust 版の並びにそろえ、
//   HIDDEN_THEMES を外す行と、STANDARD_SHAPES（設定の形の欄・パレットの形の項目・設定の読み込みの確かめが使う）を OFFERED_SHAPES に
//   絞る行を足す。どちらも export した配列なので、中身を入れ替えれば、読み込んだどのモジュールにも効く。
//   Rust 版だけのテーマ（Electron 版に色が無い）は、動く画面では出せないので止める（黙って外さない）
function appThemeList() {
  const src = fs.readFileSync(path.join(renderer, 'themelist.js'), 'utf8');
  if (!/^export const THEMES = \[$/m.test(src)) throw new Error('renderer/themelist.js に「export const THEMES = [」が無い（テーマの一覧をそろえられない）');
  if (!/^export const STANDARD_SHAPES = \[/m.test(src)) throw new Error('renderer/themelist.js に「export const STANDARD_SHAPES = [」が無い（選べる形を絞れない）');
  // 設定に形が無い・知らない形のときは既定の形になる（Electron 版 prefs.js 303 行・themelist.js 50 行の shapeKeyOf）ので、既定も選べる形に要る
  const defaultShape = src.match(/^export const DEFAULT_SHAPE = '([a-z-]+)';$/m)?.[1];
  if (!OFFERED_SHAPES.includes(defaultShape)) throw new Error(`renderer/themelist.js の既定の形（DEFAULT_SHAPE「${defaultShape}」）が、動く画面で選べる形（${OFFERED_SHAPES.join('・')}）に無い`);
  const keys = rustThemeKeys().filter((k) => !HIDDEN_THEMES.includes(k));
  const missing = keys.filter((k) => !src.includes(`key: '${k}'`));
  if (missing.length) throw new Error('Electron 版に無いテーマが Rust 版にある（動く画面に色が無い）: ' + missing.join(', '));
  return (
    src +
    '\n// ---- 動く画面（site/demo/build.mjs が足した行）: テーマの一覧を Rust 版（apps/jade-gpui/src/themes_gen.rs）の並びにそろえる。' +
    `Rust 版に無いテーマと、見た目を Rust 版に合わせていないテーマ（${HIDDEN_THEMES.join('・')}）は外す。選べる形も絞る ----\n` +
    `THEMES.splice(0, THEMES.length, ...${JSON.stringify(keys)}.map((k) => THEMES.find((t) => t.key === k)));\n` +
    `STANDARD_SHAPES.splice(0, STANDARD_SHAPES.length, ...${JSON.stringify(OFFERED_SHAPES)});\n`
  );
}

// mdsyntax.js（コードブロックの色付けの言語の一覧 codeLanguages を markdown() に渡す所）に、一覧を見た目の層（look.js の
//   jadeLook.codeLanguages）が返す一覧に入れ替える行を足す。codeLanguages は束（vendor/codemirror.js）が export した配列で、
//   markdown() は配列を持ったまま、色を付けるときに言語を探すので、中身を入れ替えれば、最初に色を付ける前なら効く。
//   look.js（defer）は app.js（module）より先に動く。見た目の層を空にした画面（look-check.mjs の --no-look）では、Electron 版の一覧のまま
function appMdSyntax() {
  const src = fs.readFileSync(path.join(renderer, 'mdsyntax.js'), 'utf8');
  if (!/^import \{[^}]*\bcodeLanguages\b[^}]*\} from '\.\/vendor\/codemirror\.js';$/m.test(src)) {
    throw new Error('renderer/mdsyntax.js が vendor/codemirror.js の codeLanguages を読んでいない（コードの色付けを Rust 版に替えられない）');
  }
  return (
    src +
    '\n// ---- 動く画面（site/demo/build.mjs が足した行）: コードブロックの色付けを、見た目の層（look.js）が Rust 版の分け方に替える ----\n' +
    'if (globalThis.jadeLook?.codeLanguages) codeLanguages.splice(0, codeLanguages.length, ...globalThis.jadeLook.codeLanguages(codeLanguages));\n'
  );
}

// 組み込んだ部品の名前（@scope/name か name）を取り出す
const packageOf = (spec) => (spec.startsWith('@') ? spec.split('/').slice(0, 2).join('/') : spec.split('/')[0]);

// ライセンスのファイルを同梱していない部品の本文。package.json の表記が MIT のときだけ、定型文で代える。
//   ほかの表記は、定型文を決めていないので止める（黙って飛ばさない）
const MIT_TEXT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;
function standardText(name, pkg, license) {
  if (license !== 'MIT') throw new Error(`ライセンスのファイルが無く、表記も MIT ではない部品: ${name}（${license || '表記なし'}）。THIRD-PARTY-LICENSES.txt を作れない`);
  const author = typeof pkg.author === 'string' ? pkg.author : pkg.author?.name;
  if (!author) throw new Error(`ライセンスのファイルも作者の表記も無い部品: ${name}`);
  return `（この部品はライセンスのファイルを同梱していないので、package.json の表記 MIT の定型文を載せる）\n\nThe MIT License (MIT)\n\nCopyright (c) ${author}\n\n${MIT_TEXT}`;
}

// vendor に入っている部品のライセンスの本文を 1 つにまとめる。
//   束が取り込む部品から、dependencies を node_modules の中でたどる（束に入らない物まで拾うことはあるが、漏らさない側に倒す）。
//   ライセンスのファイルが無い部品は、黙って飛ばさず、ここで止める
function thirdPartyLicenses() {
  const modules = path.join(jade, 'node_modules');
  const roots = new Set(VENDOR_EXTRA);
  for (const entry of VENDOR_ENTRIES) {
    const src = fs.readFileSync(path.join(jade, entry), 'utf8');
    for (const m of src.matchAll(/from\s+['"]([^'".][^'"]*)['"]/g)) roots.add(packageOf(m[1]));
  }
  const seen = new Map(); // 名前 → { version, license, text }
  const queue = [...roots];
  while (queue.length) {
    const name = queue.shift();
    if (seen.has(name)) continue;
    const dir = path.join(modules, name);
    const pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
    const file = fs.readdirSync(dir).find((f) => /^(licen[sc]e|copying)(\.|$)/i.test(f));
    const license = typeof pkg.license === 'string' ? pkg.license : '';
    const text = file ? fs.readFileSync(path.join(dir, file), 'utf8').replace(/\r\n/g, '\n').trim() : standardText(name, pkg, license);
    seen.set(name, { version: pkg.version, license, text });
    // 入れ子の node_modules に別の版がある依存は、上の階層の版で代える（ライセンスの本文は版で変わらない前提）
    for (const dep of Object.keys(pkg.dependencies || {})) if (fs.existsSync(path.join(modules, dep, 'package.json'))) queue.push(dep);
  }
  const names = [...seen.keys()].sort();
  const head = [
    'demo/app/vendor の中のファイルは、次の部品をまとめた物です。それぞれのライセンスの本文を、下に載せます。',
    '',
    ...names.map((n) => `- ${n} ${seen.get(n).version}${seen.get(n).license ? `（${seen.get(n).license}）` : ''}`),
  ];
  const body = names.map((n) => `${'='.repeat(72)}\n${n} ${seen.get(n).version}\n${'='.repeat(72)}\n\n${seen.get(n).text}\n`);
  return head.join('\n') + '\n\n' + body.join('\n');
}

// demo/ の中の場所（相対パス。「/」区切り）→ 中身を返す関数。中身は、呼ばれたときに読む（手元のサーバーでは、直せば読み直すだけで反映する）
export function demoEntries() {
  const map = new Map();
  const file = (full) => () => fs.readFileSync(full);
  for (const name of ['shim.js', 'look.css', 'look.js', 'clear.svg', 'check.svg', 'control.js']) map.set(name, file(path.join(here, name)));
  for (const name of ['overrides.css', 'accents.css']) map.set(`rust/${name}`, file(path.join(rustThemesDir, name)));
  map.set('vault.json', vaultJson);
  map.set('THIRD-PARTY-LICENSES.txt', thirdPartyLicenses);
  const patched = { 'index.html': appIndex, 'themelist.js': appThemeList, 'mdsyntax.js': appMdSyntax };
  for (const rel of walk(renderer)) map.set(`app/${rel}`, patched[rel] ?? file(path.join(renderer, rel)));
  return map;
}

// 動く画面の中身の印（16 進 10 字）。[場所, 中身] の並びを、場所の順に、場所・バイト数・中身でつないだ SHA-256 の頭。
//   公開では、動く画面を dist/demo/<印>/ に置く。どのファイルの中身が変わっても、印が変わり、iframe が読む組が丸ごと別の URL になるので、
//   見る人のブラウザーに残った古いファイルと、新しいページが食い違わない（2026-12-12、古い control.js が残り、新しいページが呼んだ halt が無かった）。
//   確かめの道具（design/tools/demostamp.mjs）も、この関数で dist の中身から印を出し直し、置いた場所の名前と比べる
export function demoStamp(files) {
  const h = crypto.createHash('sha256');
  for (const [rel, body] of [...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
    const buf = Buffer.from(body);
    h.update(`${rel}\0${buf.length}\0`);
    h.update(buf);
  }
  return h.digest('hex').slice(0, 10);
}
