// 画像の多いメモを開いて閉じるのを繰り返し、jade-gpui のメモリ（Working Set・Private Bytes）を外から測る。
// E2E の土台（tools/e2e/lib.mjs）で、窓を出さずに release 版を動かすので、ユーザーの画面は使わない。
// Electron 版の同じ測り方は bench-image-memory-electron.mjs。
//
//   node tools/bench-image-memory.mjs [回数=3] [画像の数=8]
//
// 出すもの: 起動の後・開いた後・閉じた後のメモリ（MB）を、開閉の回ごとに 1 行。GPU は、このプロセスの GPU の専用メモリと共有メモリ。
//   BENCH_DISTINCT=1 なら回ごとに別の画像のメモを開き、BENCH_SETTLE_MS で測る前に待つ時間（既定 1500 ミリ秒）を変える。
// 画像は 3000×2000 の PNG（色の段のある絵。写真 1 枚ぶんほどの画素）を作って置く。大きさは BENCH_W・BENCH_H で変え、
//   BENCH_ALPHA=1 なら透明のある PNG にする。開いてから、どの画像も解き終えるまでの時間も出す（PageDown で送る時間を含む）。
import { App } from './e2e/lib.mjs';
import { imageMemos, memory, sleep, line } from './bench-image-lib.mjs';

const ROUNDS = Number(process.argv[2] ?? 3);
const IMAGES = Number(process.argv[3] ?? 8);
const W = Number(process.env.BENCH_W ?? 3000);
const H = Number(process.env.BENCH_H ?? 2000);
// BENCH_DISTINCT=1 なら、回ごとに別の画像のメモ（別の画像）を開く。閉じた画像を持ち続けると、回ごとに増える
const DISTINCT = process.env.BENCH_DISTINCT === '1';

// 落ち着くまで待ってから測る（画像を読む・描くのは裏のスレッドなので）
async function settle(app) {
  await sleep(Number(process.env.BENCH_SETTLE_MS ?? 1500));
  await app.state(); // 1 回描かせる
  await sleep(500);
  return memory(app.proc.pid);
}

const app = await App.launch({ files: imageMemos({ memos: DISTINCT ? ROUNDS : 1, images: IMAGES, w: W, h: H, alpha: process.env.BENCH_ALPHA === '1' }) });
try {
  await app.openMemo('空');
  console.log(`起動の後: ${line(await settle(app))}`);
  for (let r = 1; r <= ROUNDS; r++) {
    const name = `画像${DISTINCT ? r - 1 : 0}`;
    const t0 = Date.now();
    await app.openMemo(name);
    // 本文にカーソルを置いて（開いた直後は一覧にフォーカスがある）、下まで送って、どの画像も描かせる
    await app.select(0, 0);
    for (let k = 0; k < IMAGES * 2; k++) {
      await app.key('PageDown');
      await sleep(100);
    }
    // 開いてから、どの画像も解き終えるまでの時間（縮めて解いた画像の数で見る。scaled は editor/scaled_images.rs）
    await app.waitFor((s) => (s.viewer.scaled?.length ?? 0) >= IMAGES, { timeout: 120_000, message: '画像を解き終えません' });
    const ready = Date.now() - t0;
    const opened = await settle(app);
    // 画像のメモのタブを閉じて、画像の無いメモにする
    await app.key('Ctrl+W');
    await app.openMemo('空');
    await app.waitFor((s) => s.tabs.every((t) => !t.file.endsWith(`${name}.md`)), { message: '画像のメモのタブが閉じません' });
    const closed = await settle(app);
    console.log(`${r} 回目: 開いて ${line(opened)}（全部出るまで ${ready} ms） → 閉じて ${line(closed)}`);
  }
} finally {
  await app.kill();
}
