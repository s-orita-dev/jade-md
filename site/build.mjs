// 公開用に、ホームページのファイルを site/dist にまとめる（pages.mjs の一覧を、そのまま書き出す）。
// できた site/dist は、どの階層に置いても動く静的なファイルだけのフォルダー。
// 使い方: node site/build.mjs
import fs from 'node:fs';
import path from 'node:path';
import { entries, repo } from './pages.mjs';

const dist = path.join(repo, 'site', 'dist');
// 前の出力を消すのは、このビルドが作ったフォルダーだけ（印のファイルで見分ける。別の物を消さない）
const MARK = '.jade-site-dist';

if (fs.existsSync(dist)) {
  if (!fs.existsSync(path.join(dist, MARK))) throw new Error(`${dist} は、このビルドが作ったフォルダーではない（${MARK} が無い）。消さずに止める`);
  fs.rmSync(dist, { recursive: true });
}
fs.mkdirSync(dist, { recursive: true });
fs.writeFileSync(path.join(dist, MARK), '');

let bytes = 0;
const all = entries();
for (const [rel, get] of all) {
  const body = get();
  const full = path.join(dist, rel);
  fs.mkdirSync(path.dirname(full), { recursive: true });
  fs.writeFileSync(full, body);
  bytes += Buffer.byteLength(body);
}
console.log(`${all.size} ファイル・${(bytes / 1048576).toFixed(1)} MB を ${dist} に書いた`);
