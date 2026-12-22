// 体験版（dist/demo/）を、中身の印の付いた場所に置いているかを確かめる。1 つでも外れれば、終了コード 1。
// きっかけ（2026-12-12）: 公開の直後、見る人のブラウザーに残っていた古い /demo/control.js（URL に版の印が無く、Cloudflare のゾーンの設定で
// 4 時間持たれる）が使われ、新しいページ（FigureGuide）が呼んだ jadeDemo.halt が無く、誤りが出て、自動の再生が止まった。
// 体験版は ES モジュールの import の連なりで読み合うので、問い合わせの印（?v=）はファイルごとには付けられない（import の先に印が伝わらず、
// control.js が import する prefs.js と、app.js が import する prefs.js が別のモジュールになる）。そこで、組の全体を dist/demo/<印>/ に置く。
// 見る物:
//   置き場所 … dist/demo/ の中は、16 進 10 字の名前のフォルダー 1 つだけ（印の無いファイル・フォルダーが無い）
//   印       … フォルダーの名前が、その中のファイルの中身から出し直した印（demo/build.mjs の demoStamp）と同じ
//   ページ   … dist のページ（.html）と、ページの JavaScript（_astro/*.js）の中の「/demo/」が、どれも「/demo/<印>/」で始まる（1 つは要る）
//   読む物   … 本番のページを開き、体験版が重なってから「試す」を 2 つ押す。その間に、体験版の文書（iframe）が読んだ物と、ページが /demo/ から
//              読んだ物の URL が、どれも「/demo/<印>/」で始まる
// 使い方: node demostamp.mjs <cdp.mjs> [名前（site。url.mjs）]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { demoStamp } from '../../demo/build.mjs';
import { pageUrl } from './url.mjs';

const [cdp, name = 'site'] = process.argv.slice(2);
if (!cdp) { console.error('使い方: node demostamp.mjs <cdp.mjs> [名前]'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const dist = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'dist');
const demoDir = path.join(dist, 'demo');

let bad = 0;
const report = (ok, label, detail) => { if (!ok) bad++; console.log(`${ok ? 'ok  ' : 'NG  '}${label}${detail ? '  ' + detail : ''}`); };
// dir の下のファイルを、「/」区切りの相対パスで
const walk = (dir, prefix = '') => fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
  const rel = prefix ? `${prefix}/${e.name}` : e.name;
  return e.isDirectory() ? walk(path.join(dir, e.name), rel) : [rel];
});

if (!fs.existsSync(path.join(dist, 'index.html'))) throw new Error(`${dist} に index.html が無い。先に node site/build.mjs を動かす`);

// 置き場所と印
const top = fs.readdirSync(demoDir, { withFileTypes: true });
const stamped = top.filter((e) => e.isDirectory() && /^[0-9a-f]{10}$/.test(e.name));
const loose = top.filter((e) => !stamped.includes(e));
const stamp = stamped.length === 1 ? stamped[0].name : null;
report(!!stamp && !loose.length, '置き場所', stamp && !loose.length
  ? `dist/demo/${stamp}/ だけ`
  : `印の付いたフォルダー ${stamped.length} 個、印の無い物 ${loose.length} 個（${loose.slice(0, 6).map((e) => e.name + (e.isDirectory() ? '/' : '')).join('・')}${loose.length > 6 ? ' …' : ''}）`);
if (stamp) {
  const dir = path.join(demoDir, stamp);
  const again = demoStamp(walk(dir).map((rel) => [rel, fs.readFileSync(path.join(dir, rel))]));
  report(again === stamp, '印', again === stamp ? `中身から出し直しても ${stamp}` : `中身から出し直すと ${again}（フォルダーは ${stamp}）`);
}
// 印の付いた URL か（印が無い時は、どの URL も外れ）
const ok = (p) => !!stamp && p.startsWith(`/demo/${stamp}/`);

// ページ（dist の .html と _astro の .js。体験版の中は見ない）
const refs = [];
for (const rel of walk(dist)) {
  if (rel.startsWith('demo/') || !/\.(html|js)$/.test(rel)) continue;
  const text = fs.readFileSync(path.join(dist, rel), 'utf8');
  for (const m of text.matchAll(/\/demo\/[^"'`\s)]*/g)) refs.push({ rel, url: m[0] });
}
const off = refs.filter((r) => !ok(r.url));
report(refs.length > 0 && !off.length, 'ページ', !refs.length ? '「/demo/」を読む所が 1 つも無い' : off.length
  ? `印の無い URL ${off.length} 個: ${off.slice(0, 4).map((r) => `${r.rel} の ${r.url}`).join('、')}`
  : `${refs.length} か所とも /demo/${stamp}/`);

// 読む物（本番のページを開いて、読んだ URL を集める）
const b = await launch();
try {
  const p = await b.page();
  await p.size(1440, 900, { dpr: 1 });
  const reqs = [];
  p.on('Network.requestWillBeSent', (e) => reqs.push({ url: e.request.url, frame: e.frameId }));
  await p.cmd('Network.enable');
  // 自動の再生で中身が替わらないよう、動きを減らす設定で開く（読む物は「試す」で読ませる）
  await p.media({ 'prefers-reduced-motion': 'reduce' });
  await p.goto(await pageUrl(name, { still: false }), { wait: 0, timeout: 20000 });
  const main = (await p.cmd('Page.getFrameTree')).frameTree.frame.id;
  const isLive = `!!document.querySelector('#screen')?.classList.contains('is-live')`;
  let live = false;
  for (let i = 0; i < 150 && !(live = await p.eval(isLive)); i++) await sleep(200);
  if (!live) report(false, '読む物', '30 秒待っても、体験版が重ならない');
  else {
    // 「試す」で、後から読む物（control.js の import など）も読ませる。押すたびに初めの画面へ読み直す
    for (const op of ['vars', 'diagram']) {
      await p.click(`.try[data-op="${op}"]`);
      await sleep(3000);
    }
    const origin = new URL(await pageUrl(name, { still: false })).origin;
    // 体験版の文書が読んだ物（data: と blob: は除く）と、ページが /demo/ から読んだ物
    const seen = reqs.filter((r) => /^https?:/.test(r.url)).map((r) => ({ ...r, u: new URL(r.url) }));
    const fromDemo = seen.filter((r) => r.frame !== main || r.u.pathname.startsWith('/demo/'));
    const wrong = fromDemo.filter((r) => r.u.origin !== origin || !ok(r.u.pathname));
    report(fromDemo.length > 0 && !wrong.length, '読む物', !fromDemo.length ? '体験版の読んだ物が 1 つも無い' : wrong.length
      ? `印の無い URL ${wrong.length} 個: ${[...new Set(wrong.map((r) => r.u.pathname))].slice(0, 5).join('、')}`
      : `${fromDemo.length} 個とも /demo/${stamp}/`);
  }
  await p.close();
} finally { await b.close(); }

console.log(bad ? `体験版の印の確かめで落ちた: ${bad} 件` : '体験版は、中身の印の付いた場所だけから読まれています');
process.exit(bad ? 1 : 0);
