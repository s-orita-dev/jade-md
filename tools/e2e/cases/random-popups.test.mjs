// 本文の位置を覚えるポップアップ（補完・表のメニュー）を出したまま、補完やメニューの外で本文・カーソルを変えてから、選ぶキー・項目を押す
//   並びを、無作為に流す（tools/e2e/random/app.mjs の POPUP_OPS）。2.5.0 からの 2 つの落ち（「[[」→ Ctrl+Z → Enter、
//   表のメニュー → Ctrl+Z → 項目）の形を、ほかの組み合わせでも拾うため（2026-12-02）。
//   約束は random-app と同じ（書いた内容が失われない・落ちない・止まらない・途中の状態が残らない）。
//   アプリ全体の並び（random-app）に混ぜると、関門の種の並びが変わって前からある別の止まりに当たるので、別のケースにした。
//   種は決まった値（GATE_SEED）。失敗したら、出た種を JADE_RANDOM_SEED に渡すと、同じ並びをやり直せる
import assert from 'node:assert/strict';
import { describe, it, before, X } from '../lib.mjs';
import { runSoak, soakReport, launchSoakApp, stallSummary, POPUP_OPS } from '../random/app.mjs';
import { seedFrom } from '../random/rng.mjs';

const GATE_SEED = 20261202;

describe('無作為な操作の並び（ポップアップを出したまま本文を変える）', () => {
  let app = null;
  before(async () => {
    app = await launchSoakApp();
  });

  // 60 回で、空いた PC で 40 秒ほど（2026-12-02 の実測）。時間切れは random-app と同じ形
  const CASE_TIMEOUT_MS = 300_000;
  it('（jade-rs）無作為な操作の並び（ポップアップ）: 補完・表のメニューを出したまま本文を変えても、落ちず、書いた内容が失われない', { timeout: CASE_TIMEOUT_MS }, async () => {
    const seed = process.env.JADE_RANDOM_SEED ? seedFrom('JADE_RANDOM_SEED') : GATE_SEED;
    const steps = Number(process.env.JADE_RANDOM_STEPS) || 60;
    const deadline = Date.now() + CASE_TIMEOUT_MS - 30_000;
    const res = await runSoak({ app, seed, steps, ops: POPUP_OPS, until: () => Date.now() < deadline });
    console.log(`止まりの最大（ms）: ${stallSummary(res.soak)}`);
    console.log(`内訳: ${Object.entries(res.soak.counts).map(([k, n]) => `${k} ${n}`).join('・')}`);
    const rerun = `JADE_RANDOM_SEED=${seed} JADE_RANDOM_STEPS=${steps}`;
    const failure = res.ok ? null : soakReport(res, rerun);
    assert.equal(failure, X(null, 'わざと外した期待'), `種 ${seed} から ${steps} 回`);
    const done = res.soak.ops.length;
    assert.ok(done >= steps, `時間内に ${steps} 回を終えられなかった（種 ${seed}、${done} 回目まで。${rerun} でやり直せる）`);
  });
});
