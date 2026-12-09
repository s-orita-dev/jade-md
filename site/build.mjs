// 公開用に、ホームページ（site/src の Astro）を site/dist に書き出す。favicon.ico・robots.txt などは astro.config.mjs が足す。
// できた site/dist は、静的なファイルだけのフォルダー（Cloudflare Pages にそのまま上げる）。
// 使い方: node site/build.mjs（どの場所から動かしてもよい）。先に site/ で npm ci しておく
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const site = path.dirname(fileURLToPath(import.meta.url));
const dist = path.join(site, 'dist');
// 前の出力を消すのは、このビルドが作ったフォルダーだけ（印のファイルで見分ける。別の物を消さない）
const MARK = '.jade-site-dist';

if (fs.existsSync(dist)) {
  if (!fs.existsSync(path.join(dist, MARK))) throw new Error(`${dist} は、このビルドが作ったフォルダーではない（${MARK} が無い）。消さずに止める`);
  fs.rmSync(dist, { recursive: true });
}
const astro = path.join(site, 'node_modules', 'astro', 'bin', 'astro.mjs');
if (!fs.existsSync(astro)) throw new Error(`Astro が入っていない（${astro} が無い）。先に site/ で npm ci を動かす`);
// Astro は、作業の場所を site/ にして動かす（astro.config.mjs を、そこから探す）
const r = spawnSync(process.execPath, [astro, 'build'], { cwd: site, stdio: 'inherit' });
if (r.error) throw r.error;
if (r.status !== 0) process.exit(r.status ?? 1);
fs.writeFileSync(path.join(dist, MARK), '');

let files = 0;
let bytes = 0;
for (const e of fs.readdirSync(dist, { recursive: true, withFileTypes: true })) {
  if (!e.isFile()) continue;
  files++;
  bytes += fs.statSync(path.join(e.parentPath, e.name)).size;
}
console.log(`${files} ファイル・${(bytes / 1048576).toFixed(1)} MB を ${dist} に書いた`);
