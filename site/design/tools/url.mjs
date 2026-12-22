// 道具が開くページの住所（名前 → URL）。shots.mjs・breaks.mjs・widths.mjs・herocheck.mjs が使う。
//   a・b・c … 下絵 site/design/<名前>.html（手元のサーバー node site/serve.mjs。4173）
//   now     … 前のページ site/index.html（同じサーバー）
//   site    … 本番のページ（Astro の書き出し site/dist。先に node site/build.mjs）。dist を返す小さいサーバーを、この道具の中で開く。
//            公開する物そのものを見るため。Astro は、絵や CSS の場所を「/」から書くので、serve.mjs の /built/ の下では読めない
// still が true（既定）なら、動きを止めた形（?still）で開く。撮るたびに同じ絵になるように。
// open が true なら、畳んだ節を全部開いた形（?open）で開く（本番のページ。2026-12-11 に、細かい説明を <details> で畳んだ）
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const BASE = process.env.SITE_URL || 'http://localhost:4173';
const dist = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'dist');
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.png': 'image/png', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.woff': 'font/woff',
  '.txt': 'text/plain; charset=utf-8', '.xml': 'application/xml; charset=utf-8',
  // 動く画面（dist/demo/）が読む物
  '.json': 'application/json; charset=utf-8', '.md': 'text/markdown; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
};
let distBase = null;

async function serveDist() {
  if (distBase) return distBase;
  if (!fs.existsSync(path.join(dist, 'index.html'))) throw new Error(`${dist} に index.html が無い。先に node site/build.mjs を動かす`);
  const server = http.createServer((req, res) => {
    const rel = decodeURIComponent(req.url.split('?')[0]).replace(/^\/+/, '');
    let full = path.resolve(dist, rel || 'index.html');
    if (full !== dist && !full.startsWith(dist + path.sep)) {
      res.writeHead(403);
      return res.end();
    }
    if (fs.existsSync(full) && fs.statSync(full).isDirectory()) full = path.join(full, 'index.html');
    if (!fs.existsSync(full)) {
      res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
      return res.end('not found');
    }
    res.writeHead(200, { 'content-type': TYPES[path.extname(full)] || 'application/octet-stream', 'cache-control': 'no-store' });
    res.end(fs.readFileSync(full));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  // 道具の終わりに、このサーバーのために待ち続けない
  server.unref();
  distBase = `http://127.0.0.1:${server.address().port}`;
  return distBase;
}

/** 名前（a・b・c・now・site）のページの URL */
export async function pageUrl(name, { still = true, open = false } = {}) {
  const marks = [still && 'still', open && 'open'].filter(Boolean);
  const q = marks.length ? '?' + marks.join('&') : '';
  if (name === 'site') return `${await serveDist()}/${q}`;
  if (name === 'en') return `${await serveDist()}/en/${q}`; // 英語のページ
  if (name === 'now') return `${BASE}/index.html`;
  return `${BASE}/design/${name}.html${q}`;
}
