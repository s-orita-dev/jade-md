// ホームページに載せるファイルの一覧（配る場所 → 中身）。手元のサーバー（serve.mjs）と、公開用のビルド（build.mjs）が
// 同じ一覧を使うので、手元で見た物と公開する物がずれない。配る場所はすべて相対で、サイトをどの階層に置いても動く。
//   index.html                     ← site/index.html
//   favicon.svg                    ← Electron 版の renderer/jade.svg
//   robots.txt・sitemap.xml・_headers ← 検索エンジン向け（ここで作る）
//   shots/…png                     ← docs/screenshots の画像
//   demo/shim.js                   ← site/demo/shim.js（メイン側の代役）
//   demo/vault.json                ← docs/screenshots/vault の .md を 1 つにまとめたもの
//   demo/app/…                     ← Electron 版 Jade の画面（renderer/）。index.html にだけ、代役を読む 1 行を差し込む
//   demo/THIRD-PARTY-LICENSES.txt  ← demo/app/vendor に入っている部品のライセンス
// Electron 版の場所は JADE_ELECTRON_DIR で変えられる。Electron 版のフォルダーは読むだけで、書き換えない。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const jade = process.env.JADE_ELECTRON_DIR || 'C:/projects/Jade';
const renderer = path.join(jade, 'renderer');
const shotsDir = path.join(repo, 'docs', 'screenshots');
const vaultDir = path.join(shotsDir, 'vault');

const SITE = 'https://jade-md.app'; // 公開の住所（index.html の canonical と同じ）
const SHOTS =['memo-light.png', 'diagram-dark.png'];
// 代役は、画面のどのスクリプトよりも先に読む（demo/app/index.html から見た場所）
const SHIM_TAG = '<script src="../shim.js"></script>';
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

function appIndex() {
  const html = fs.readFileSync(path.join(renderer, 'index.html'), 'utf8');
  if (!html.includes('<head>')) throw new Error('renderer/index.html に <head> が無い（代役を差し込めない）');
  return html.replace('<head>', '<head>\n  ' + SHIM_TAG);
}

// import している部品の名前（@scope/name か name）を取り出す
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

// 配る場所（相対パス）→ 中身を返す関数。中身は、呼ばれたときに読む
export function entries() {
  const map = new Map();
  const file = (full) => () => fs.readFileSync(full);
  map.set('index.html', file(path.join(repo, 'site', 'index.html')));
  map.set('favicon.svg', file(path.join(renderer, 'jade.svg')));
  // SVG を読まない所のための写し。.ico はアプリのアイコンそのもの。180px の PNG は、Electron 版の build/icon.png を
  // 白地に縮めた物（iPhone のホーム画面用。透明のままだと黒地になる）
  map.set('favicon.ico', file(path.join(repo, 'apps', 'jade-gpui', 'assets', 'icon.ico')));
  map.set('apple-touch-icon.png', file(path.join(repo, 'site', 'apple-touch-icon.png')));
  // 検索エンジン向け。ページは index.html の 1 枚だけ。動かせる画面（demo/）は、枠の中で読む物なので、検索の結果に出さない
  map.set('robots.txt', () => `User-agent: *\nAllow: /\n\nSitemap: ${SITE}/sitemap.xml\n`);
  map.set('sitemap.xml', () => {
    const day = fs.statSync(path.join(repo, 'site', 'index.html')).mtime.toISOString().slice(0, 10);
    return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n  <url><loc>${SITE}/</loc><lastmod>${day}</lastmod></url>\n</urlset>\n`;
  });
  // Cloudflare Pages の _headers。demo/ と、予備の住所（pages.dev）は noindex にする（robots.txt で止めると、noindex が読まれない）
  map.set('_headers', () => `/demo/*\n  X-Robots-Tag: noindex\n\nhttps://:project.pages.dev/*\n  X-Robots-Tag: noindex\n`);
  for (const name of SHOTS) map.set(`shots/${name}`, file(path.join(shotsDir, name)));
  map.set('demo/shim.js', file(path.join(repo, 'site', 'demo', 'shim.js')));
  map.set('demo/vault.json', vaultJson);
  map.set('demo/THIRD-PARTY-LICENSES.txt', thirdPartyLicenses);
  for (const rel of walk(renderer)) map.set(`demo/app/${rel}`, rel === 'index.html' ? appIndex : file(path.join(renderer, rel)));
  return map;
}

export const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
  '.png': 'image/png', '.ico': 'image/x-icon','.svg': 'image/svg+xml', '.xml': 'application/xml; charset=utf-8',
};
export const typeOf = (name) => TYPES[path.extname(name).toLowerCase()] || 'application/octet-stream';
