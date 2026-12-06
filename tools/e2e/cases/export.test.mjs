// Electron 版の test/e2e/export.test.js を書き起こしたもの（HTML・PDF の出力で、保存先を選んでいる間は「書き出しています…」を出さない）。
//   OS の保存先の画面は出さず、E2E の口で選んだことにする（apps/jade-gpui/src/e2e_outside.rs）。
//   JADE_E2E_SLOW_PICK で「保存先を選んでいる間」を延ばし、その間に処理中の箱（状態の export.busy）を始めないことを確かめる。
//   jade-rs は、箱を出す前に少し待つ（app/busy.rs の SHOW_DELAY）ので、出たかではなく、始めたか（busy が null でない）で見る
import assert from 'node:assert/strict';
import { existsSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const PICK_MS = 1500; // 保存先を選んでいる間（JADE_E2E_SLOW_PICK）

describe('出力: 保存先を選んでいる間', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '出力.md': '# 出力\n\n本文と数式 $x^2$\n' },
      beforeStart: (a) => {
        a.env.JADE_E2E_SLOW_PICK = String(PICK_MS);
      },
    });
    await app.openMemo('出力');
  });
  after(() => app?.kill());

  for (const [kind, ext] of [['HTML', 'html'], ['PDF', 'pdf']]) {
    it(`${kind}: 保存先を選んでいる間は「書き出しています…」を出さず、書き出せる`, async () => {
      const t0 = Date.now();
      await app.command(`このメモを出力（${kind}`);
      // 処理中の箱を始めた時刻（出力を始めた時刻からの経過）を、状態を見張って記録する
      let opened = null;
      const file = join(app.exportDir, `出力.${ext}`);
      await waitUntil(
        async () => {
          if (opened === null && (await app.state()).export.busy === '書き出しています…') opened = Date.now() - t0;
          return existsSync(file) && statSync(file).size > 0;
        },
        { timeout: 15_000, message: `${kind} ができません` },
      );
      await app.waitFor((s) => s.export.busy === null, { message: '処理中の表示が閉じません' });
      assert.ok(X(opened === null || opened >= PICK_MS, opened !== null && opened < PICK_MS), `保存先を選んでいる間（${PICK_MS}ms）に、処理中の表示を出した（${opened}ms で始めた）`);
    });
  }
});
