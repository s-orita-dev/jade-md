// ホームページに載せるファイルの一覧（配る場所 → 中身）。手元のサーバー（serve.mjs）と、公開用のビルド（build.mjs）が
// 同じ一覧を使うので、手元で見た物と公開する物がずれない。配る場所はすべて相対で、サイトをどの階層に置いても動く。
//   index.html                     ← site/index.html
//   favicon.svg                    ← Electron 版の renderer/jade.svg
//   robots.txt・sitemap.xml・_headers ← 検索エンジン向け（ここで作る）
//   shots/…png                     ← docs/screenshots の画像
//   demo/…                         ← 動く画面（Electron 版の画面に、Rust 版の見た目を重ねた物）。一覧は site/demo/build.mjs の demoEntries
// Electron 版の場所は JADE_ELECTRON_DIR で変えられる。Electron 版のフォルダーは読むだけで、書き換えない。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { demoEntries } from './demo/build.mjs';

export const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const jade = process.env.JADE_ELECTRON_DIR || 'C:/projects/Jade';
const renderer = path.join(jade, 'renderer');
const shotsDir = path.join(repo, 'docs', 'screenshots');

const SITE = 'https://jade-md.app'; // 公開の住所（index.html の canonical と同じ）
const SHOTS =['memo-light.png', 'diagram-dark.png'];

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
  for (const [rel, get] of demoEntries()) map.set(`demo/${rel}`, get);
  return map;
}

export const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
  '.png': 'image/png', '.ico': 'image/x-icon','.svg': 'image/svg+xml', '.xml': 'application/xml; charset=utf-8',
};
export const typeOf = (name) => TYPES[path.extname(name).toLowerCase()] || 'application/octet-stream';
