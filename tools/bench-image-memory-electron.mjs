// bench-image-memory.mjs と同じ手順を、Electron 版 Jade で測る（同じ試しのメモ・同じ開き方と閉じ方）。
// 起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js の App）を使う:
//   ・ウィンドウは表示しない（KM_TEST_HIDDEN）。設定・キャッシュは一時フォルダ（KM_TEST_USER_DATA）で、%APPDATA%\Jade には触れない
//   ・Electron 版のフォルダは読むだけで、書き換えない（試しのメモは一時フォルダに置く）
// メモリは、Electron のプロセス全部（main・renderer・GPU などの子のプロセス）の合計。
//
//   node tools/bench-image-memory-electron.mjs --jade C:\projects\Jade [回数=3] [画像の数=8]
//
// 画像の大きさは BENCH_W・BENCH_H（既定 3000×2000）、測る前に待つ時間は BENCH_SETTLE_MS（既定 1500 ミリ秒）。
// 隠したウィンドウでも画像を描いたかを見るため、開いた後に、読み終えた本文の画像の数（読んだ / 本文の画像）を出す。
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { imageMemos, memory, sleep, line } from './bench-image-lib.mjs';

const args = process.argv.slice(2);
const at = args.indexOf('--jade');
if (at < 0) throw new Error('--jade <Electron 版のフォルダ> がありません');
const jade = args.splice(at, 2)[1];
const ROUNDS = Number(args[0] ?? 3);
const IMAGES = Number(args[1] ?? 8);
const W = Number(process.env.BENCH_W ?? 3000);
const H = Number(process.env.BENCH_H ?? 2000);

const { App } = createRequire(import.meta.url)(join(jade, 'test', 'e2e', 'lib.js'));

async function settle(app) {
  await sleep(Number(process.env.BENCH_SETTLE_MS ?? 1500));
  return memory(app.proc.pid);
}

// lib.js の write は文字列で書くので、PNG は起動の前に、バイトのまま置く
const files = imageMemos({ memos: 1, images: IMAGES, w: W, h: H });
const text = Object.fromEntries(Object.entries(files).filter(([, v]) => typeof v === 'string'));
const app = await App.launch({
  files: text,
  beforeStart: (a) => {
    for (const [rel, v] of Object.entries(files)) if (typeof v !== 'string') a.write(rel, v);
  },
});
try {
  await app.openMemo('空');
  console.log(`起動の後: ${line(await settle(app))}（プロセス ${memory(app.proc.pid).count} 個）`);
  for (let r = 1; r <= ROUNDS; r++) {
    await app.openMemo('画像0');
    // 本文にカーソルを置いて（開いた直後は一覧にフォーカスがある）、下まで送って、どの画像も描かせる
    //   （CodeMirror は見えている所の行だけを作る）
    await app.select(0, 0);
    for (let k = 0; k < IMAGES * 2; k++) {
      await app.key('PageDown');
      await sleep(100);
    }
    const opened = await settle(app);
    const loaded = await app.run(() => {
      const imgs = [...document.querySelectorAll('.pane.active img.cm-image')];
      return `${imgs.filter((i) => i.complete && i.naturalWidth > 0).length} / ${imgs.length}（${document.visibilityState}）`;
    });
    // 画像のメモのタブを閉じて、画像の無いメモにする
    await app.key('Ctrl+W');
    await app.openMemo('空');
    const closed = await settle(app);
    console.log(`${r} 回目: 開いて ${line(opened)}・読んだ画像 ${loaded} → 閉じて ${line(closed)}`);
  }
} finally {
  await app.close();
}
