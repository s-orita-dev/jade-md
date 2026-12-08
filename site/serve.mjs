// ホームページを手元で見るための小さいサーバー（127.0.0.1 だけで待つ）。
//   /…        → pages.mjs の一覧を、その場で読んで返す（元のファイルを直すと、読み直すだけで反映する）
//   /built/…  → build.mjs が作った site/dist を、そのまま返す（公開する物を、下の階層に置いた形で確かめるため）
// 使い方: node site/serve.mjs
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { entries, repo, typeOf } from './pages.mjs';

const PORT = Number(process.env.PORT) || 4173;
const dist = path.join(repo, 'site', 'dist');

function read(url) {
  const rel = url.replace(/^\/+/, '');
  if (rel === 'built' || rel.startsWith('built/')) {
    const full = path.resolve(dist, rel.slice('built/'.length) || 'index.html');
    if (full !== dist && !full.startsWith(dist + path.sep)) return null; // dist の外へ出るパス
    return fs.readFileSync(fs.statSync(full).isDirectory() ? path.join(full, 'index.html') : full);
  }
  // 手元だけ: 案を選ぶための下絵と参考画像（site/design）。pages.mjs の一覧に無いので、公開する物には入らない
  if (rel.startsWith('design/')) {
    const root = path.join(repo, 'site', 'design');
    const full = path.resolve(root, rel.slice('design/'.length));
    if (!full.startsWith(root + path.sep)) return null; // design の外へ出るパス
    return fs.readFileSync(full);
  }
  const get = entries().get(rel || 'index.html');
  return get ? get() : null;
}

http
  .createServer((req, res) => {
    const url = decodeURIComponent(req.url.split('?')[0]);
    let body = null;
    try {
      body = read(url);
    } catch (e) {
      if (e.code !== 'ENOENT') {
        console.error(url, e);
        res.writeHead(500, { 'content-type': 'text/plain; charset=utf-8' });
        return res.end(String(e.message));
      }
    }
    if (body == null) {
      res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
      return res.end('not found');
    }
    const name = url.endsWith('/') || url === '/built' ? 'index.html' : url;
    res.writeHead(200, { 'content-type': typeOf(name), 'cache-control': 'no-store' });
    res.end(body);
  })
  .listen(PORT, '127.0.0.1', () => console.log(`http://localhost:${PORT}/`));
