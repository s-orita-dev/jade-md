// 動く画面（ホームページの demo/）のファイルの一覧と、書き出し。手元のサーバー（serve.mjs）と公開用のビルド（pages.mjs → build.mjs）が
// demoEntries() を使い、Astro のビルド（astro.config.mjs）も同じ一覧を、中身の印（demoStamp）の付いた /demo/<印>/ に書き出す。
// どちらも同じ一覧なので、手元で見た物と公開する物がずれない。
//   shim.js                   ← site/demo/shim.js（メイン側の代役）
//   look.css・look.js・clear.svg・check.svg・check-ink.svg ← site/demo/（見た目を Rust 版に合わせる層）
//   control.js                ← site/demo/（ページから動かす窓口 window.jadeDemo）
//   rust/stone.css            ← apps/jade-gpui/src/theme_table.rs の THEMES（Stone Light・Stone Dark）を、Electron 版の CSS の変数の名前で書き出した物
//   vault.json                ← docs/screenshots/vault の .md を 1 つにまとめたもの（Rust 版の確かめと同じ Vault）
//   app/…                     ← Electron 版 Jade の画面（renderer/）。動かす仕組みは Electron 版のまま、見た目だけを Rust 版に寄せる。
//                                index.html には上の物を読む行を足して、検索欄の autofocus を外す。テーマ・形・配色の一覧（themelist.js・
//                                prefs.js・mdcolors.js・palette.js）は Rust 版の物に替え、mdsyntax.js にはコードの色付けを見た目の層に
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
const themeTable = path.join(repo, 'apps', 'jade-gpui', 'src', 'theme_table.rs');

// index.html の <head> の先頭に差し込む物: 代役は、画面のどのスクリプトよりも先に読む（app/index.html から見た場所）
const HEAD_FIRST = ['<script src="../shim.js"></script>'];
// </head> の前に差し込む物: Rust 版の色（themes.css の後ろに重ねる。同じ詳細度なので、後に読んだ方が勝つ）、見た目の層、窓口。
//   スクリプトは defer（画面の組み立て app.js より先に動き、DOM は読み終えている）
const HEAD_LAST = [
  '<link rel="stylesheet" href="../rust/stone.css">',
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

// Rust 版のテーマの表（apps/jade-gpui/src/theme_table.rs の THEMES。すりガラスの GLASS_THEMES は使わない）を読む。
//   色は 0xRRGGBBAA → CSS の色
const cssColor = (hex) => '#' + (hex.endsWith('ff') ? hex.slice(0, 6) : hex);
const COLOR_FIELD = /^\s*(\w+): 0x([0-9a-f]{8}),$/gm;
const colorsIn = (text) => Object.fromEntries([...text.matchAll(COLOR_FIELD)].map((m) => [m[1], cssColor(m[2])]));
export function rustThemes() {
  const src = fs.readFileSync(themeTable, 'utf8').replace(/\r\n/g, '\n');
  const table = src.match(/pub const THEMES: \[Theme; (\d+)\] = \[\n([\s\S]*?)\n\];/);
  if (!table) throw new Error('theme_table.rs に THEMES の表が無い: ' + themeTable);
  const themes = table[2].split(/^    Theme \{$/m).slice(1).map((t) => {
    const pick = (re, what) => t.match(re) ?? (() => { throw new Error('theme_table.rs の THEMES から読めない: ' + what); })();
    const [, colors, syn] = pick(/^        c: Colors \{\n([\s\S]*?)^            syn: Syntax \{\n([\s\S]*?)^            \},$/m, 'c');
    const swatch = pick(/swatch: \[0x(\w{8}), 0x(\w{8}), 0x(\w{8})\]/, 'swatch').slice(1).map(cssColor);
    return {
      key: pick(/key: "([a-z-]+)"/, 'key')[1],
      name: pick(/name: "([^"]+)"/, 'name')[1],
      dark: pick(/\bdark: (true|false)/, 'dark')[1] === 'true',
      side: swatch[0],
      main: swatch[1],
      accent: swatch[2],
      c: colorsIn(colors),
      syn: colorsIn(syn),
      md: colorsIn(pick(/^        md: MdColors \{\n([\s\S]*?)^        \},$/m, 'md')[1]),
      shadow: [...pick(/shadow: &\[([\s\S]*?)\],$/m, 'shadow')[1].matchAll(/x: ([\d.]+),\s*y: ([\d.]+),\s*blur: ([\d.]+),\s*spread: ([\d.]+),\s*color: 0x(\w{8})/g)]
        .map((m) => `${+m[1]}px ${+m[2]}px ${+m[3]}px ${+m[4]}px ${cssColor(m[5])}`)
        .join(', '),
    };
  });
  if (themes.length !== Number(table[1])) throw new Error(`theme_table.rs の THEMES から ${table[1]} 個読めない（${themes.length} 個）`);
  return themes;
}

// Rust 版の色を、Electron 版の CSS の変数（themes.css）の名前で書き出す。初めの 1 コマ（data-theme が付く前）は Stone Dark
function stoneCss() {
  const block = (t) => {
    // 表の項目の名前は、変数の名前の「-」を「_」にした物（side_bg → --side-bg）。違うのは type だけ
    const vars = { ...t.c };
    for (const [k, v] of Object.entries(t.syn)) vars[`syn_${k === 'ty' ? 'type' : k}`] = v;
    // 記号の色は、記号を常に見せる設定で薄くなる（style.css の --md-mark-auto）ので、テーマの色としては書かない（--sub と同じ色）
    for (const [k, v] of Object.entries(t.md)) if (k !== 'mark') vars[`md_${k}`] = v;
    const lines = Object.entries(vars).map(([k, v]) => `  --${k.replace(/_/g, '-')}: ${v};`);
    const scheme = t.dark ? 'dark' : 'light';
    return [
      `${t.key === 'stone-dark' ? ':root, ' : ''}:root[data-theme="${t.key}"] {`,
      `  --scheme: ${scheme}; --side-scheme: ${scheme};`,
      ...lines,
      `  --link: ${t.c.accent_text}; --side-btn: ${t.c.side_input}; --shadow: ${t.shadow};`,
      '}',
    ].join('\n');
  };
  return '/* site/demo/build.mjs が apps/jade-gpui/src/theme_table.rs から書き出した */\n' + rustThemes().map(block).join('\n') + '\n';
}

// Rust 版の標準の配色（theme_table.rs の PRESET_SCHEMES）
function rustSchemes() {
  const src = fs.readFileSync(themeTable, 'utf8').replace(/\r\n/g, '\n');
  const table = src.match(/pub const PRESET_SCHEMES: \[Scheme; (\d+)\] = \[\n([\s\S]*?)\n\];/);
  const schemes = (table?.[2] ?? '').split(/^    Scheme \{$/m).slice(1).map((t) => ({
    id: t.match(/id: "([^"]+)"/)[1],
    name: t.match(/name: crate::i18n::n_\("([^"]+)"\)/)[1],
    theme: t.match(/theme: "([^"]+)"/)[1],
    colors: Object.fromEntries([...t.matchAll(/\("(\w+)", 0x(\w{6})ff\)/g)].map((m) => [m[1], '#' + m[2]])),
    preset: true,
  }));
  if (!table || schemes.length !== Number(table[1])) throw new Error('theme_table.rs の PRESET_SCHEMES を読めない: ' + themeTable);
  return schemes;
}

// renderer の 1 ファイルを読み、決まった所を置き換える。置き換える字が無ければ止める（Electron 版が変わったのに、黙って古い見た目を配らない）
function patched(name, swaps, tail = '') {
  let src = fs.readFileSync(path.join(renderer, name), 'utf8').replace(/\r\n/g, '\n');
  for (const [from, to] of swaps) {
    if (!src.includes(from)) throw new Error(`renderer/${name} に「${from}」が無い（Rust 版の見た目に替えられない）`);
    src = src.replace(from, () => to);
  }
  return tail ? `${src}\n// ---- 動く画面（site/demo/build.mjs が足した行） ----\n${tail}\n` : src;
}

// テーマは Rust 版の 2 つ（Stone Light・Stone Dark）、形は角丸の 1 つ（stone）だけにする。前のテーマ・形・配色は、設定にもパレットにも出さない。
//   形の名前 stone は、Electron 版の形の CSS（shapes.css の窓枠・ブロック、themes.css の帳面）のどれにも当たらないので、
//   形を足す前の土台の style.css（角丸の見た目）だけが効く。残りは look.css が合わせる
function appThemeList() {
  const themes = rustThemes().map(({ key, name, side, main, accent }) => ({ key, name, side, main, accent }));
  return patched(
    'themelist.js',
    [["export const DEFAULT_SHAPE = 'frame';", "export const DEFAULT_SHAPE = 'stone';"]],
    [
      `THEMES.splice(0, THEMES.length, ...${JSON.stringify(themes)});`,
      "for (const k of Object.keys(SHAPES)) delete SHAPES[k];",
      "SHAPES.stone = { name: '角丸', desc: '', look: {} };",
      "STANDARD_SHAPES.splice(0, STANDARD_SHAPES.length, 'stone');",
    ].join('\n'),
  );
}
// 本文の幅の既定は、780px までで真ん中（pref_items.rs の pageWidth・pageFit）
const appPrefs = () => patched('prefs.js', [["mdSchemeOf: {}, theme: 'dark',", "mdSchemeOf: {}, theme: 'stone-dark',"], ['pageWidth: 900', 'pageWidth: 780'], ['pageFit: true', 'pageFit: false']]);
const appMdColors = () => patched('mdcolors.js', [['export const PRESET_SCHEMES = [', 'export const PRESET_SCHEMES = [']], `PRESET_SCHEMES.splice(0, PRESET_SCHEMES.length, ...${JSON.stringify(rustSchemes())});`);
// パレットのテーマと形の項目は、Rust 版の明暗の 3 つ（システムに合わせる・ライト・ダーク。quick.rs の Sub::Theme）に替える。
//   明暗は look.js が持つ（jadeLook.appearance）
const appPalette = () =>
  patched('palette.js', [
    ["...THEMES.map((t) => ({ label: `テーマ: ${t.name}`, icon: 'palette', sub: true, share: true, when: () => getPref('theme') !== t.key, run: () => setPref('theme', t.key) })),",
     "...globalThis.jadeLook.APPEARANCES.map(([key, name]) => ({ label: `テーマ: ${name}`, icon: 'palette', sub: true, share: true, when: () => globalThis.jadeLook.appearance() !== key, run: () => globalThis.jadeLook.setAppearance(key) })),"],
    ['...STANDARD_SHAPES.map(', '...[].map('],
    // メモは、名前で当たった物の後ろに、本文に語がある物を並べる（quick.rs の body_hits。語のまわりを右に出し、押すとその行へ移る）。
    //   場所は、ルートが 1 つなのでルートの名前を省く（titlebar.rs の place_label）
    ['function memoItems(q) {', 'function memoItems(q) {\n  const named = namedItems(q);\n  const ts = termsOf(q);\n  if (!ts.length) return named;\n  return [...named.map((it, i) => (i ? it : { ...it, head: \'メモ\' })), ...bodyItems(ts, named)];\n}\nfunction namedItems(q) {'],
    ['<span class="d">${highlight(m.folder, ts)}</span>`,\n      run: () => gotoMemo(m.id),', '<span class="d">${esc(m.folder.split(\'/\').slice(1).join(\' / \'))}</span>`,\n      id: m.id,\n      run: () => gotoMemo(m.id),'],
    ["items = mode.items(q);", "items = mode.items(q);\n  const heads = (it) => (it.head ? `<li class=\"demo-sec\">${it.head}</li>` : '');"],
    ["items.map((it, i) => `<li data-i", "items.map((it, i) => `${heads(it)}<li data-i"],
    ["const hint = mode === MODES[''] ?", "newName = mode === MODES[''] && !isSharing() ? newNameOf(q) : '';\n  const hint = newName ? `<li class=\"demo-sec\">操作</li><li class=\"demo-create\">${icon('plus', 16)}<span class=\"t\">「${esc(newName)}」という名前で新規メモ</span><kbd>Ctrl+Enter</kbd></li>` : mode === MODES[''] && !q ?"],
    ["} else if (e.key === 'Enter' && !e.isComposing) {", "} else if (e.key === 'Enter' && e.ctrlKey && newName) {\n      e.preventDefault();\n      createNamed();\n    } else if (e.key === 'Enter' && !e.isComposing) {"],
    ["    const li = e.target.closest('li[data-i]');", "    if (e.target.closest('li.demo-create')) return createNamed();\n    const li = e.target.closest('li[data-i]');"],
    ["import { newMemo, newNamedMemo,", "import { createMemo, newMemo, newNamedMemo,"],
  ], [
    '// 打った語を名前にした新しいメモ（quick.rs の quick_new_name・create_from_quick）。選択中のフォルダに作る',
    "let newName = '';",
    "const newFolder = () => state.focusFolder || findMemo(curKey())?.folder || state.memos[0]?.folder || '';",
    "const newNameOf = (q) => (!q || /[\\\\/:*?\"<>|]/.test(q) || state.memos.some((m) => m.folder === newFolder() && m.title.toLowerCase() === q.toLowerCase()) ? '' : q);",
    'function createNamed() {',
    '  const name = newName;',
    '  closePalette();',
    '  createMemo(name, newFolder());',
    '}',
    '// 本文に語があるメモ（quick_open.rs の around_hit: 語より前が 8 字より長ければ、頭を「…」で切る）',
    'function bodyItems(ts, named) {',
    '  const seen = new Set(named.map((it) => it.id));',
    '  const out = [];',
    '  for (const m of visibleMemos()) {',
    '    if (seen.has(m.id) || !hasAll(`${m.title}\\n${m.body}`.toLowerCase(), ts)) continue;',
    '    let pos = 0;',
    '    for (const line of m.body.split(\'\\n\')) {',
    '      const text = line.trim().replace(/^[-*+># ]+/, \'\').replace(/^\\[[ xX]\\] /, \'\').trim();',
    '      const at = Math.min(...ts.map((t) => text.toLowerCase().indexOf(t)).filter((i) => i >= 0));',
    '      if (Number.isFinite(at)) {',
    '        const start = pos;',
    '        const shown = (at > 8 ? \'…\' + text.slice(at - 8) : text).slice(0, 61);',
    '        out.push({ updated: m.updated, html: `${icon(\'file\', 14)}<span class="t">${highlight(m.title, ts)}</span><span class="d">${highlight(shown, ts)}</span>`, run: () => gotoPos(m.id, start) });',
    '        break;',
    '      }',
    '      pos += line.length + 1;',
    '    }',
    '  }',
    '  out.sort((a, b) => b.updated - a.updated);',
    '  if (out.length) out[0].head = \'本文に含むメモ\';',
    '  return out.slice(0, 30);',
    '}',
  ].join('\n'));

// mdsyntax.js（コードブロックの色付けの言語の一覧 codeLanguages を markdown() に渡す所）に、一覧を見た目の層（look.js の
//   jadeLook.codeLanguages）が返す一覧に入れ替える行を足す。codeLanguages は束（vendor/codemirror.js）が export した配列で、
//   markdown() は配列を持ったまま、色を付けるときに言語を探すので、中身を入れ替えれば、最初に色を付ける前なら効く。
//   look.js（defer）は app.js（module）より先に動く。look.js が無ければ、Electron 版の一覧のまま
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
  for (const name of ['shim.js', 'look.css', 'look.js', 'clear.svg', 'check.svg', 'check-ink.svg', 'control.js']) map.set(name, file(path.join(here, name)));
  // コールアウトの印（look.css が使う。Rust 版の絵）
  for (const name of ['info', 'status-done', 'star', 'warn', 'status-dropped']) map.set(`icons/${name}.svg`, file(path.join(repo, 'apps', 'jade-gpui', 'assets', 'icons', `${name}.svg`)));
  map.set('rust/stone.css', stoneCss);
  map.set('vault.json', vaultJson);
  map.set('THIRD-PARTY-LICENSES.txt', thirdPartyLicenses);
  const changed = {
    'index.html': appIndex,
    'themelist.js': appThemeList,
    'prefs.js': appPrefs,
    'mdcolors.js': appMdColors,
    'palette.js': appPalette,
    'mdsyntax.js': appMdSyntax,
  };
  for (const rel of walk(renderer)) map.set(`app/${rel}`, changed[rel] ?? file(path.join(renderer, rel)));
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
