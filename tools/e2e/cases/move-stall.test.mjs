// 右クリックの「ファイルを移動」（R117）・パレットの名前の変更（R122）で、画面が止まらない。どちらも、メモの履歴（版）を
//   新しい場所へ移す処理（jade_core::history::move_versions。フォルダを作る・版を移す・meta.json を書く・古いフォルダを消す）を
//   画面のスレッドで待っていた。E2E で測ると 25〜275ms。E2E の一時フォルダの履歴は小さいので、JADE_E2E_SLOW_HISTORY_MS で
//   300ms を見せかけて確かめる（history_move.rs）。止まりの上限は、削除（delete-stall.test.mjs）と同じ 100ms を 3 回の一番短いもので
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const LIMIT_MS = 100;
const TRIES = 3;
const files = {};
for (let i = 0; i < TRIES; i++) files[`メモ${i}.md`] = `# メモ${i}\n本文 ${i}\n`;
files['箱/中の紙.md'] = '# 中の紙\n';
const opts = { files, env: { JADE_E2E_SLOW_HISTORY_MS: '300' } };

async function shortest(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) {
    await app.stall();
    await fn(i);
    all.push(await app.stall());
  }
  assert.ok(Math.min(...all) < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

describe('ファイルを移動・名前の変更で、画面が止まらない', () => {
  it('（jade-rs）右クリックの「ファイルを移動」で、画面が止まらず、メモが移る', () =>
    withApp(opts, async (app) => {
      await shortest(app, 'ファイルを移動', async (i) => {
        await app.rightClick(`row:memo:vault/メモ${i}.md`);
        await app.click('menu:ファイルを移動');
        const key = await app.waitFor(() => true).then(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === '箱'));
        await app.click(key);
        await app.waitFor((s) => s.memos.some((m) => m.file === `vault/箱/メモ${i}.md`), { message: '箱へ移る' });
      });
      for (let i = 0; i < TRIES; i++) assert.ok(app.exists(`箱/メモ${i}.md`) && !app.exists(`メモ${i}.md`));
    }));

  it('（jade-rs）パレットの名前の変更で、画面が止まらず、名前が変わる', () =>
    withApp(opts, async (app) => {
      await shortest(app, '名前の変更', async (i) => {
        await app.openMemo(`メモ${i}`, `vault/メモ${i}.md`);
        await app.command('このメモの名前を変更');
        await app.key('Ctrl+A');
        await app.type(`新しい名前${i}`);
        await app.key('Enter');
        await app.waitFor((s) => s.memos.some((m) => m.file === `vault/新しい名前${i}.md`), { message: '名前が変わる' });
      });
      for (let i = 0; i < TRIES; i++) assert.ok(app.exists(`新しい名前${i}.md`) && !app.exists(`メモ${i}.md`));
    }));

  // 履歴の移し替えの途中に窓を閉じても、断らずに、移し終えてから終わる（main.rs の history_move::wait_idle）。
  //   前（移し替えを quit_gate に入れた途中の版）は、移している間の × が黙って断られ、閉じられなかった
  it('（jade-rs）名前を変えてすぐ窓を閉じても、閉じられる', () =>
    withApp(opts, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.command('このメモの名前を変更');
      await app.key('Ctrl+A');
      await app.type('すぐ閉じる');
      await app.key('Enter');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/すぐ閉じる.md'), { message: '名前が変わる' });
      await app.close({ keep: true });
      assert.ok(app.exists('すぐ閉じる.md'));
    }));
});
