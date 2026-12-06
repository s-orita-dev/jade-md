// jade-rs だけのケース: 画像のタブ・拡大表示で、画像をドラッグして離したら、ドラッグが終わる。
//   2026-12-01、ユーザーの指摘（2.4.0）:「ドラッグしてドロップしてもドロップ状態にならずにドラッグ状態が続き、カーソルに張り付く」。
//   元は、ボタンを離した知らせを枠（#image-tab-stage・#lightbox-stage）の上でしか受けず、枠の外（タブの帯・一覧・拡大表示の下の帯・
//   窓の外）で離すと、押したままの扱いが残った。動かした知らせはボタンを見ずに画像を動かしたので、離した後も絵がカーソルに付いて動いた。
//   離した知らせが来ない道（Alt+Tab で窓を離れて離した）は、次に動かしたとき、ボタンが押されていないことで終える。
//   Electron 版（panzoom.js）は、離した知らせを window で受けるので、どこで離しても終わる
import assert from 'node:assert/strict';
import { test, App, X } from '../lib.mjs';

const SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="3000" viewBox="0 0 4000 3000"><rect width="4000" height="3000" fill="#fff"/>${Array.from({ length: 40 }, (_, i) => `<rect x="${i * 100}" y="${(i % 7) * 400}" width="60" height="60" fill="#36c"/>`).join('')}</svg>`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function launch() {
  const app = await App.launch({ files: { '文字.md': '文字\n', '本文.md': '図\n\n![図](図/big.svg)\n', '図/big.svg': SVG }, prefs: { treeExts: 'svg png' } });
  await app.openMemo('文字');
  return app;
}

async function openTab(app) {
  await app.click('row:file:vault/図/big.svg', { clicks: 2 });
  await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
  return '#image-tab-stage';
}

async function openLightbox(app) {
  await app.openMemo('本文');
  const doc = await app.doc();
  await app.click(`#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`, { clicks: 2 });
  await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
  return '#lightbox-stage';
}

const view = async (app) => (await app.state()).viewer.view;

// 等倍にして、枠の真ん中を押し、左へ 200px 動かす。release(stage, c) で離し方を決める。離した後にボタンを押さずに動かして、
//   画像の位置が変わらないこと
async function dragThen(app, stageId, release) {
  await app.key('1');
  await sleep(300);
  const stage = await app.target(stageId);
  const c = { x: stage.x + stage.w / 2, y: stage.y + stage.h / 2 };
  await app.mouse('down', c.x, c.y);
  for (let k = 1; k <= 5; k++) await app.mouse('move', c.x - k * 40, c.y);
  const moved = await view(app);
  await release(stage, c);
  const after = await view(app);
  assert.ok(Math.abs(after.x - moved.x) < 1 && Math.abs(after.y - moved.y) < 1, `離したときに画像が動いた（${moved.x},${moved.y} → ${after.x},${after.y}）`);
  // ボタンを押さずに、枠の中を動かす
  for (let k = 1; k <= 5; k++) await app.hover(c.x + k * 30, c.y + k * 10);
  const later = await view(app);
  assert.ok(
    Math.abs(later.x - after.x) < X(1, -1) && Math.abs(later.y - after.y) < X(1, -1),
    `離した後も、ボタンを押さずに動かすと画像が付いて動く（${after.x},${after.y} → ${later.x},${later.y}）`,
  );
}

// 枠の外の点で離す（上へ外れた所）
const upAbove = (app) => async (stage, c) => app.mouse('up', c.x - 200, stage.y - 12);
// 枠の外の点で離す（下へ外れた所。拡大表示の下の帯）
const upBelow = (app) => async (stage, c) => app.mouse('up', c.x - 200, stage.y + stage.h + 12);
// 窓の外で離す
const upOutside = (app) => async (stage, c) => app.mouse('up', -40, c.y);
// 離した知らせが来ない（Alt+Tab で窓を離れて離した）
const noUp = () => async () => {};

test('（jade-rs）画像のタブで、ドラッグしてタブの帯の上で離すと、ドラッグが終わる', async () => {
  const app = await launch();
  try {
    await dragThen(app, await openTab(app), upAbove(app));
  } finally {
    await app.close();
  }
});

test('（jade-rs）画像のタブで、ドラッグして窓の外で離すと、ドラッグが終わる', async () => {
  const app = await launch();
  try {
    await dragThen(app, await openTab(app), upOutside(app));
  } finally {
    await app.close();
  }
});

test('（jade-rs）画像のタブで、ドラッグ中に離した知らせが来なくても（Alt+Tab）、ボタンを押さずに動かせばドラッグが終わる', async () => {
  const app = await launch();
  try {
    await dragThen(app, await openTab(app), noUp());
  } finally {
    await app.close();
  }
});

test('（jade-rs）拡大表示で、ドラッグして下の帯の上で離すと、ドラッグが終わる', async () => {
  const app = await launch();
  try {
    await dragThen(app, await openLightbox(app), upBelow(app));
  } finally {
    await app.close();
  }
});

test('（jade-rs）拡大表示で、ドラッグ中に離した知らせが来なくても、ボタンを押さずに動かせばドラッグが終わる', async () => {
  const app = await launch();
  try {
    await dragThen(app, await openLightbox(app), noUp());
  } finally {
    await app.close();
  }
});
