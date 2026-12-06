// 保存の、ファイルを書く前の仕事（新しいメモの名前を決める・本文が参照する画像を確かめる）を、画面のスレッドでしない（R162 の 3）。
//   main 8c94f505 の random-app（種 20261130）で、新しいメモの保存の間に画面が 415ms 止まり、その 404ms は「保存」の区間の頭から
//   「保存（ファイルを書く）」の区間の頭までにあった。その間に画面のスレッドがするのは、新しいメモの名前を決めるためにフォルダを
//   読むこと（jade_core::save::unique_memo_path の read_dir）と、本文が参照する画像が、メモのフォルダの images にあるかを見ること
//   （image_store::sync_images の exists）だけで、どちらもディスクを待つ。
//   JADE_E2E_SLOW_DISK_MS で、その 1 回ずつを 300ms 待つよう見せかけて確かめる（slow_io.rs）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

// 画面のスレッドが 1 回でふさがってよい長さの上限（delete-stall.test.mjs と同じ）
const LIMIT_MS = 100;
const TRIES = 3;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 同じ操作を TRIES 回行い、止まりの一番短いものが上限に収まるか（混み具合の揺れでは落ちず、待つ不具合では毎回 300ms より長く止まる）
async function shortest(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) {
    await sleep(900); // 下書き（画面の状態）を書き終えてから測る
    await app.stall();
    await fn(i);
    await sleep(900);
    all.push(await app.stall());
  }
  assert.ok(Math.min(...all) < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

describe('保存の、ファイルを書く前の仕事で、画面が止まらない', () => {
  it('（jade-rs）新しいメモを保存するとき、名前を決めるためにフォルダを読むのを、画面のスレッドで待たない', () =>
    withApp({ files: { 'メモ.md': '# メモ\n本文\n' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      await shortest(app, '新しいメモの保存', async (i) => {
        await app.key('Ctrl+N');
        await app.waitFor((s) => s.doc && s.focus === 'editor', { message: `新しいメモ ${i} が開く` });
        await app.type(`新しい題${i}`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty && s.doc.file === `vault/新しい題${i}.md`, { timeout: 10000, message: `新しいメモ ${i} の保存が済む` });
      });
      assert.ok(app.exists(`新しい題${TRIES - 1}.md`));
    }));

  it('（jade-rs）画像を参照するメモを保存するとき、画像がメモのフォルダにあるかを、画面のスレッドで確かめない', () =>
    withApp({ files: { '絵.md': '# 絵\n![](images/a.png)\n![](images/b.png)\n', 'images/a.png': 'a', 'images/b.png': 'b' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      await app.openMemo('絵', 'vault/絵.md');
      await shortest(app, '画像を参照するメモの保存', async (i) => {
        // 打って 0.5 秒の自動保存が先に走ることもあるので、打つ所から測る（打つ・自動保存・Ctrl+S のどれで止まっても数える）
        await app.setDoc(`# 絵\n![](images/a.png)\n![](images/b.png)\n版 ${i}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: `版 ${i} の保存が済む` });
      });
      assert.match(app.file('絵.md'), /版 2/);
    }));
});
