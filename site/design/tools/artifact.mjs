// 下絵の一式を、Artifact（claude.ai の自分だけのページ）に上げる形にまとめる。出す場所は site/design/artifact/（.gitignore で外してある）。
// 入れる物: 選ぶページ（index.html）、3 案（a・b・c.html）、3 案が使う絵（app/）、比べる用の今のページ（now.html と shots/）。
// 入れない物: 実物の Jade の画面（/demo/app）。live.js は中身の無い物に替えるので、どの幅でも絵のまま。
// 使い方: node artifact.mjs   （終わりに、入れたファイルの一覧を artifact/files.json に書く）
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const design = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const site = path.resolve(design, '..');
const out = path.join(design, 'artifact');
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(out, 'app'), { recursive: true });
fs.mkdirSync(path.join(out, 'shots'), { recursive: true });

const files = [];
function put(rel, data) { fs.writeFileSync(path.join(out, rel), data); files.push(rel); }
function need(ok, msg) { if (!ok) { console.error('NG ' + msg); process.exit(1); } }

// 3 案。絵の名前を集める（HTML に書いてある物と、スクリプトが組み立てる物）
const imgs = new Set();
for (const n of ['a', 'b', 'c']) {
  const html = fs.readFileSync(path.join(design, n + '.html'), 'utf8');
  for (const m of html.matchAll(/app\/([\w-]+\.png)/g)) imgs.add(m[1]);
  for (const m of html.matchAll(/data-file="([\w-]+)"/g)) { imgs.add(m[1] + '-cat.png'); imgs.add(m[1] + '-phone.png'); }
  for (const m of html.matchAll(/data-shot="([\w-]+)"/g)) imgs.add(m[1] + '.png');
  put(n + '.html', html);
}
for (const f of [...imgs].sort()) {
  const src = path.join(design, 'app', f);
  need(fs.existsSync(src), '絵が無い: app/' + f);
  put('app/' + f, fs.readFileSync(src));
}

// 実物の画面は入れない。3 案は、live.js が無いときと同じ道（絵のまま）を通る
put('live.js', '// Artifact では、実物の Jade の画面を読み込まない（絵のまま）。\n');

// 選ぶページ。今のページの住所を替え、実物が動かないことを書く
let chooser = fs.readFileSync(path.join(design, 'mockups.html'), 'utf8');
const swaps = [
  ["now: { src: '/index.html',", "now: { src: 'now.html',"],
  ['<meta name="robots" content="noindex">', '<meta name="claude:search" content="Jade（Windows 向けの Markdown メモアプリ）のホームページの下絵 3 案を、ボタンで切り替えて比べるページ。A カタログ、B 対照、C 図解と、今のページを、幅いっぱい・1440px・375px で見られる。">'],
  ['<span class="ref" id="ref"></span>', '<span class="note">ここでは、アプリの画面は絵です（動く物は、手元の PC で）</span>\n  <span class="ref" id="ref"></span>'],
  ['.ref { margin-left: auto; color: #b4b4b4; }', '.ref { margin-left: auto; color: #b4b4b4; }\n  .note { color: #e0c070; }'],
];
for (const [a, b] of swaps) { need(chooser.includes(a), '選ぶページに、替える所が無い: ' + a); chooser = chooser.replace(a, b); }
put('index.html', chooser);

// 今のページ（比べる用）。絵は、公開用のビルドと同じ docs/screenshots から
// 今のページは、広い幅で実物の画面（demo/app）を読み込んで、絵を隠す。ここには実物が無いので、読み込まずに絵のままにする
let now = fs.readFileSync(path.join(site, 'index.html'), 'utf8');
const guard = 'if (!wide.matches || frame.src) return;';
need(now.includes(guard), '今のページに、実物を読み込む所が見つからない');
now = now.replace(guard, 'return; // Artifact では読み込まない');
put('now.html', now);
for (const m of new Set([...now.matchAll(/shots\/([\w-]+\.png)/g)].map((x) => x[1]))) {
  const src = path.join(site, '..', 'docs', 'screenshots', m);
  need(fs.existsSync(src), '今のページの絵が無い: ' + m);
  put('shots/' + m, fs.readFileSync(src));
}

fs.writeFileSync(path.join(out, 'files.json'), JSON.stringify(files.map((f) => ({ as: f, path: path.join(out, f) })), null, 0));
const bytes = files.reduce((s, f) => s + fs.statSync(path.join(out, f)).size, 0);
console.log(files.length + ' 個、' + (bytes / 1048576).toFixed(1) + ' MiB → ' + out);
