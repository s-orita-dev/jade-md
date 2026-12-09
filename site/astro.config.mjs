// @ts-check
// Jade のホームページ（静的な HTML に書き出す）。書き出す先は site/dist。
// 公開用のビルドは build.mjs（node site/build.mjs）、手元で見るのは .claude/launch.json の「site」
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'astro/config';
import react from '@astrojs/react';
// 動く画面（/demo/）の一覧と書き出し。作るのは別の会話（demo-rust-look）で、このファイルからは呼ぶだけ（site/demo/ には書かない）
import { buildDemo, demoEntries } from './demo/build.mjs';

const SITE = 'https://jade-md.app';
const here = path.dirname(fileURLToPath(import.meta.url));

// src/ の外から配るファイル（配る場所 → 中身）。アイコンは、アプリやリポジトリにある物を、そのまま写す（public/ に二重に置かない）。
// 書き出すときは dist に書き、dev では同じ物を返す（手元で見た物と、公開する物をずらさない）
/** @type {Record<string, () => string | Buffer>} */
const EXTRA = {
  // SVG を読まない所のための写し。.ico はアプリのアイコンそのもの
  'favicon.ico': () => fs.readFileSync(path.join(here, '..', 'apps', 'jade-gpui', 'assets', 'icon.ico')),
  // iPhone のホーム画面用の 180px の PNG（白地。透明のままだと黒地になる）
  'apple-touch-icon.png': () => fs.readFileSync(path.join(here, 'apple-touch-icon.png')),
  'robots.txt': () => `User-agent: *\nAllow: /\n\nSitemap: ${SITE}/sitemap.xml\n`,
  // ページは 1 枚だけ。lastmod は、ページの元（index.astro）を直した日
  'sitemap.xml': () => {
    const day = fs.statSync(path.join(here, 'src', 'pages', 'index.astro')).mtime.toISOString().slice(0, 10);
    return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n  <url><loc>${SITE}/</loc><lastmod>${day}</lastmod></url>\n</urlset>\n`;
  },
  // Cloudflare Pages の _headers。動く画面（demo/。枠の中で読む物）と、予備の住所（pages.dev）は noindex にする（robots.txt で止めると、noindex が読まれない）。
  // /_astro/ のファイルは、名前に中身の印が入っていて、中身が変われば名前も変わるので、長く持たせてよい
  _headers: () =>
    `https://:project.pages.dev/*\n  X-Robots-Tag: noindex\n\n/_astro/*\n  Cache-Control: public, max-age=31536000, immutable\n`,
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
        // 動く画面: /demo/<場所> を、書き出す物と同じ一覧（demoEntries）から返す。一覧は、サーバーを起こした時に 1 度だけ作る
        const demo = demoEntries();
        server.middlewares.use((req, res, next) => {
          const p = decodeURIComponent((req.url || '').split('?')[0]);
          if (!p.startsWith('/demo/')) return next();
          const get = demo.get(p.slice('/demo/'.length));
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
        const { files, bytes } = buildDemo(fileURLToPath(new URL('demo/', dir)));
        logger.info(`動く画面（demo/）を書き出しました: ${files} ファイル、${(bytes / 1024 / 1024).toFixed(1)} MB`);
      },
    },
  };
}

export default defineConfig({
  site: SITE,
  output: 'static',
  outDir: './dist',
  // 下絵（design/）と前のページ（index.html・demo/）は、Astro の外の物。src/ と public/ だけを使う
  srcDir: './src',
  publicDir: './public',
  devToolbar: { enabled: false },
  server: { port: 4321, host: '127.0.0.1' },
  vite: {
    plugins: [tailwindcss()],
  },
  integrations: [react(), extraFiles()],
});
