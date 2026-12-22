// （jade-rs）横に長い表の横スクロールバーは、バーの幅がつまみの最小の幅（24px）より狭くても落ちない（R113）。
//   2026-11-30 に見つけた: 窓の幅 600 で、欄に収まらない表を出すと、table_view.rs の paint_bar の
//   `clamp(24., track_w)` が「min > max」で panic した（バーの幅 18.4px）
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';

describe('（jade-rs）表の横スクロールバー', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'バー.md': 'x\n' }, prefs: { appearance: 'light' } });
    await app.openMemo('バー');
  });
  after(() => app?.close());

  it('（jade-rs）狭い窓で、欄に収まらない表を出しても落ちず、横スクロールバーを表の下に描く', async () => {
    await app.resize(600, 800);
    // 長い文の列（最低 12em）を 3 つ並べ、狭くしない幅の合計でも欄に収まらない表にする。横スクロールバーが出る
    //   （長い列 1 つだと、本文の余白しだいで 600px の窓に収まり、前提が崩れた。2026-12-22）
    const long = 'x'.repeat(80);
    const text = ['先頭', '', '| 名前 | 値 | 値 2 | 値 3 |', '| --- | --- | --- | --- |', `| 例 | ${long} | ${long} | ${long} |`, '', '末尾'].join('\n');
    await app.setDoc(text, 0);
    await new Promise((r) => setTimeout(r, 500));
    // 落ちていれば、ここで描いた物を読めない（App が panic を NG にする）
    const row = await app.target('#ln-4');
    const { quads } = await app.painted('#ln-4');
    // バーの溝（高さ 14px の四角）を、表の行の中に描く
    const bars = quads.filter((q) => Math.abs(q.bounds[3] - 14) < 0.5 && q.bounds[2] > 0);
    assert.ok(bars.length > 0, '横スクロールバーを描いていない');
    for (const q of bars) {
      const [x, , w] = q.bounds;
      assert.ok(x >= row.x - 0.5 && x + w <= row.x + row.w + 0.5, `バーが表の行の外にはみ出した: ${JSON.stringify(q.bounds)} / ${JSON.stringify(row)}`);
    }
  });
});
