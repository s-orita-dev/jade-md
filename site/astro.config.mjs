// @ts-check
// Jade のホームページ（静的な HTML に書き出す）。書き出す先は site/dist。
// 公開用のビルドは build.mjs（node site/build.mjs）、手元で見るのは .claude/launch.json の「site」
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'astro/config';
import react from '@astrojs/react';
// 動く画面（/demo/）の一覧と、中身の印。作るのは別の会話（demo-rust-look）で、このファイルからは呼ぶだけ（site/demo/ には書かない）
import { demoEntries, demoStamp } from './demo/build.mjs';

const SITE = 'https://jade-md.app';
const here = path.dirname(fileURLToPath(import.meta.url));

// 動く画面の中身（場所 → 中身）と、置く場所。中身は設定を読んだ時に 1 度だけ読み、その中身から印を出し、その中身を書き出す
// （印を出した後に元のファイルが替わっても、印と書き出す中身がずれない）。
// 置く場所 /demo/<印>/ は、ページ（FigureGuide.tsx の iframe）へ import.meta.env.PUBLIC_DEMO_BASE で渡す。
// 印を URL の道に入れるのは、体験版が ES モジュールの import の連なり（相対の場所）で読み合うため。問い合わせの印（?v=）は import の先に
// 伝わらない。道に入れれば、iframe が読む物が丸ごと新しい URL になり、ブラウザーに残った古いファイルと食い違わない（2026-12-12、
// 古い control.js が残り、新しいページの呼んだ jadeDemo.halt が無かった。_headers の Cache-Control は、ゾーンの Browser Cache TTL に
// 上書きされることがあるので、それに頼らない）。dev では、中身はリクエストのたびに読み直す（印はサーバーを起こした時のまま）
const demoFiles = new Map([...demoEntries()].map(([rel, get]) => [rel, get()]));
const DEMO_BASE = `/demo/${demoStamp(demoFiles)}/`;

// src/ の外から配るファイル（配る場所 → 中身）。アイコンは、アプリやリポジトリにある物を、そのまま写す（public/ に二重に置かない）。
// 書き出すときは dist に書き、dev では同じ物を返す（手元で見た物と、公開する物をずらさない）
/** @type {Record<string, () => string | Buffer>} */
const EXTRA = {
  // SVG を読まない所のための写し。.ico はアプリのアイコンそのもの
  'favicon.ico': () => fs.readFileSync(path.join(here, '..', 'apps', 'jade-gpui', 'assets', 'icon.ico')),
  // iPhone のホーム画面用の 180px の PNG（白地。透明のままだと黒地になる）
  'apple-touch-icon.png': () => fs.readFileSync(path.join(here, 'apple-touch-icon.png')),
  'robots.txt': () => `User-agent: *\nAllow: /\n\nSitemap: ${SITE}/sitemap.xml\n`,
  // lastmod は、それぞれのページの元を直した日
  'sitemap.xml': () => {
    const url = (/** @type {string} */ at, /** @type {string[]} */ ...file) => `  <url><loc>${SITE}${at}</loc><lastmod>${fs.statSync(path.join(here, 'src', 'pages', ...file)).mtime.toISOString().slice(0, 10)}</lastmod></url>\n`;
    return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${url('/', 'index.astro')}${url('/en/', 'en', 'index.astro')}</urlset>\n`;
  },
  // Cloudflare Pages の _headers。動く画面（demo/。枠の中で読む物）と、予備の住所（pages.dev）は noindex にする（robots.txt で止めると、noindex が読まれない）。
  // /assets/ に「長く持つ」（immutable）は付けない。公開の直後、まだ行き渡っていない所で読まれると、違う中身が 1 年残る
  // （2026-12-22、CSS の住所にトップページの HTML が残り、ページが素の形で出た）。既定の、毎回確かめる形で足りる
  _headers: () =>
    `https://:project.pages.dev/*\n  X-Robots-Tag: noindex\n`,
};
/** @type {Record<string, string>} */
const TYPES = {
  '.ico': 'image/x-icon', '.png': 'image/png', '.xml': 'application/xml; charset=utf-8', '.svg': 'image/svg+xml',
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
  '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf',
};

/** @returns {import('astro').AstroIntegration} */
function extraFiles() {
  return {
    name: 'jade-extra-files',
    hooks: {
      'astro:server:setup': ({ server }) => {
        // 動く画面: /demo/<印>/<場所> を、書き出す物と同じ一覧（demoEntries）から返す。一覧は、サーバーを起こした時に 1 度だけ作る
        const demo = demoEntries();
        server.middlewares.use((req, res, next) => {
          const p = decodeURIComponent((req.url || '').split('?')[0]);
          if (!p.startsWith('/demo/')) return next();
          const get = p.startsWith(DEMO_BASE) ? demo.get(p.slice(DEMO_BASE.length)) : undefined;
          if (!get) {
            res.statusCode = 404;
            res.end('not found');
            return;
          }
          res.setHeader('Content-Type', TYPES[path.extname(p).toLowerCase()] || 'application/octet-stream');
          res.setHeader('Cache-Control', 'no-store');
          res.end(get());
        });
        server.middlewares.use((req, res, next) => {
          const name = (req.url || '').split('?')[0].slice(1);
          const get = EXTRA[name];
          if (!get) return next();
          res.setHeader('Content-Type', TYPES[path.extname(name)] || 'text/plain; charset=utf-8');
          res.end(get());
        });
      },
      'astro:build:done': ({ dir, logger }) => {
        for (const [name, get] of Object.entries(EXTRA)) fs.writeFileSync(new URL(name, dir), get());
        const root = fileURLToPath(new URL(DEMO_BASE.slice(1), dir));
        let bytes = 0;
        for (const [rel, body] of demoFiles) {
          const full = path.join(root, rel);
          fs.mkdirSync(path.dirname(full), { recursive: true });
          fs.writeFileSync(full, body);
          bytes += Buffer.byteLength(body);
        }
        logger.info(`動く画面（${DEMO_BASE}）を書き出しました: ${demoFiles.size} ファイル、${(bytes / 1024 / 1024).toFixed(1)} MB`);
      },
    },
  };
}

export default defineConfig({
  site: SITE,
  output: 'static',
  outDir: './dist',
  // 既定の _astro から変えた（2026-12-22）。_astro には、違う中身を 1 年持ってしまったブラウザーがある
  build: { assets: 'assets' },
  // 下絵（design/）と前のページ（index.html・demo/）は、Astro の外の物。src/ と public/ だけを使う
  srcDir: './src',
  publicDir: './public',
  devToolbar: { enabled: false },
  server: { port: 4321, host: '127.0.0.1' },
  vite: {
    plugins: [tailwindcss()],
    define: { 'import.meta.env.PUBLIC_DEMO_BASE': JSON.stringify(DEMO_BASE) },
  },
  integrations: [react(), extraFiles()],
});
