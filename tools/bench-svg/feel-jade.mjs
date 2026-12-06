// 画像のタブで、大きい SVG を触った感じを測る（窓を出さない release 版。JADE_E2E_EXE で別のビルド）。
//   node tools/bench-svg/feel-jade.mjs [--dir <SVG のフォルダ>]   （--dir の SVG は名前順の初めの 1 つを a.svg として使う）
//   - 拡大: Ctrl+ホイールを 16ms おきに 20 回。1 コマの draw の平均・最大・16.7ms を超えたコマの数。カーソルの下の図の点の
//     ずれ（拡大がカーソルを中心にしているか。図の単位）
//   - 止めてから細かい絵ができるまで（最後のホイールから、SVG を画素にし終えるまで）
//   - ドラッグ: 16ms おきに 60 回動かす。1 コマの時間と、1 回の往復（送ってから描き終えて返るまで）の平均・最大
//   - 戻ったとき: 別のタブで 10 秒置いてから戻り、図が出るまで（描いた画像がある）と、粗い絵を作り直し終えるまで
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App } from '../e2e/lib.mjs';
import { sleep } from '../bench-image-lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const i = process.argv.indexOf('--dir');
const DIR = i >= 0 ? process.argv[i + 1] : null;
const svg = DIR
  ? ['a.svg', readFileSync(join(DIR, readdirSync(DIR).filter((f) => f.endsWith('.svg')).sort()[0]))]
  : ['puml-9680x1820.svg', readFileSync(join(HERE, 'samples', 'puml-9680x1820.svg'))];

const r1 = (v) => Math.round(v * 10) / 10;
// 16.7ms を超えたコマの、前後 100ms に画素にし終えた SVG（遅いコマが、絵を GPU に送る時と重なるか）
let allRenders = [];
const slowNear = (frames) =>
  frames.filter((f) => f[1] > 16700).map((f) => {
    const near = allRenders.filter((r) => Math.abs(r.at - f[0]) < 100000).map((r) => `${r.w}×${r.h} が ${Math.round((r.at - f[0]) / 1000)}ms`);
    return `${Math.round(f[1] / 1000)}ms（${near.join('・') || '近くに画素化なし'}）`;
  }).join(' / ');
const stats = (frames) => {
  const d = frames.map((f) => f[1] / 1000);
  return d.length ? `draw 平均 ${r1(d.reduce((a, b) => a + b, 0) / d.length)}・最大 ${r1(Math.max(...d))} ms・16.7ms 超 ${d.filter((x) => x > 16.7).length}/${d.length} コマ` : 'コマ無し';
};

const app = await App.launch({ files: { '文字.md': '文字\n', [`図/${svg[0]}`]: svg[1] }, prefs: { treeExts: 'svg png' } });
try {
  await app.openMemo('文字');
  await app.click(`row:file:vault/図/${svg[0]}`, { clicks: 2 });
  await app.waitFor((s) => s.viewer.view?.in_tab);
  await sleep(2000);
  const b = await app.target('#image-tab-stage');
  const c = { x: b.x + b.w * 0.3, y: b.y + b.h * 0.4 };
  const view = async () => (await app.state()).viewer.view;
  const now = () => app.area('image-paint', 'now');

  // 拡大
  await app.key('1');
  await sleep(1000);
  let v0 = await view();
  const anchor = (v) => [(c.x - b.x - v.x) / v.scale, (c.y - b.y - v.y) / v.scale];
  const a0 = anchor(v0);
  let since = await now();
  for (let k = 0; k < 20; k++) {
    await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' });
    await sleep(16);
  }
  const lastOp = await now();
  const v1 = await view();
  const a1 = anchor(v1);
  const zoomFrames = await app.area('image-paint', 'frames', { since });
  await sleep(1500);
  const renders = (await app.area('image-paint', 'svg_renders')).filter((r) => r.at >= lastOp);
  console.log(`拡大 ${r1(v0.scale)}→${r1(v1.scale)} 倍: ${stats(zoomFrames)}・カーソルの下の点のずれ ${r1(Math.hypot(a1[0] - a0[0], a1[1] - a0[1]))}（図の単位）`);
  console.log(`止めてから細かい絵ができるまで: ${renders.length ? `${Math.round((renders[0].at - lastOp) / 1000)} ms（画素にするのに ${Math.round(renders[0].us / 1000)} ms、${renders[0].w}×${renders[0].h}）` : '作らなかった'}`);

  // ドラッグ
  await app.key('1');
  await sleep(1000);
  since = await now();
  const rt = [];
  await app.mouse('down', c.x, c.y);
  for (let k = 1; k <= 60; k++) {
    const t = performance.now();
    await app.mouse('move', c.x + Math.sin(k / 6) * 300, c.y + Math.cos(k / 9) * 150);
    rt.push(performance.now() - t);
    await sleep(16);
  }
  await app.mouse('up', c.x, c.y);
  const dragFrames = await app.area('image-paint', 'frames', { since });
  allRenders = await app.area('image-paint', 'svg_renders');
  console.log(`遅いコマ: 拡大 ${slowNear(zoomFrames) || '無し'}・ドラッグ ${slowNear(dragFrames) || '無し'}`);
  console.log(`ドラッグ 60 回: ${stats(dragFrames)}・1 回の往復 平均 ${r1(rt.reduce((a, b) => a + b, 0) / rt.length)}・最大 ${r1(Math.max(...rt))} ms`);

  // 別のタブで 10 秒置いて戻る
  await app.key('0');
  await sleep(1000);
  await app.openMemo('文字');
  await sleep(10_000);
  since = await now();
  const t0 = performance.now();
  await app.click(`row:file:vault/図/${svg[0]}`, { clicks: 2 });
  let shown = null;
  for (let k = 0; k < 200 && shown === null; k++) {
    const v = await view();
    if (v?.in_tab && (await app.painted('#image-tab-stage')).images.length) shown = Math.round(performance.now() - t0);
    else await sleep(10);
  }
  await sleep(1500);
  const back = (await app.area('image-paint', 'svg_renders')).filter((r) => r.at >= since);
  console.log(`10 秒後に戻る: 図が出るまで ${shown} ms（往復を含む）・作り直し ${back.length} 回${back.length ? `（終わりまで ${Math.round((back.at(-1).at - since) / 1000)} ms）` : ''}`);

  // 等倍のまま別のタブで 10 秒置いて戻り、見えている所の細かい絵（枠ほどの大きさの絵）ができるまで
  await app.key('1');
  await sleep(1500);
  await app.openMemo('文字');
  await sleep(10_000);
  since = await now();
  await app.click(`row:file:vault/図/${svg[0]}`, { clicks: 2 });
  await sleep(2000);
  const zr = (await app.area('image-paint', 'svg_renders')).filter((r) => r.at >= since);
  const sharp = zr.find((r) => r.w >= b.w * 0.9 && r.h >= b.h * 0.9 && r.w < b.w * 3);
  console.log(`等倍のまま 10 秒後に戻る: くっきりするまで ${sharp ? Math.round((sharp.at - since) / 1000) + ' ms' : '（細かい絵を作らなかった）'}・作った絵 ${zr.map((r) => `${r.w}×${r.h}`).join(' → ')}`);
} finally {
  await app.close();
}
process.exit(0);
