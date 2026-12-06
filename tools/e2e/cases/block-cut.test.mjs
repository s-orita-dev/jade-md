// Electron 版の test/e2e/block-cut.test.js を書き起こしたもの。ブロックの形の札（端を斜めに切った見出し）で、札の本体と
// 斜めの切り口の継ぎ目に、地の色の縦線が出ないこと。描いた画面の画素（app.pixels）で確かめる。
//   Electron 版は、札の幅を書き換えて継ぎ目を画素の 1/4・3/4 の所に置いてから測る。jade-rs は描く物を書き換えられないので、
//   描いたままの継ぎ目で測る（拡大率はこの PC の画面のもの。125% なら、継ぎ目は画素の途中に来ることが多い）。
//   jade-rs の札は、本体の四角（quad）と、切り口の三角（shape.rs の cut_end のパス）を別に描く
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const dist = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);

// 札の本体と切り口の継ぎ目: 一色で塗ったパス（三角）と、同じ色の地の四角が、横に接している所
async function seams(app) {
  const [w, h] = (await app.state()).viewport;
  const all = await app.send('painted', { x: 0, y: 0, w, h });
  const out = [];
  for (const p of all.paths.filter((p) => p.color)) {
    const [px, py, pw, ph] = p.visible;
    for (const q of all.quads.filter((q) => q.background === p.color)) {
      const [qx, qy, qw, qh] = q.visible;
      if (qy > py + ph || py > qy + qh) continue;
      if (Math.abs(qx + qw - px) < 0.5) out.push({ side: 'right', at: px, top: py, height: ph, color: p.color });
      else if (Math.abs(px + pw - qx) < 0.5) out.push({ side: 'left', at: qx, top: py, height: ph, color: p.color });
    }
  }
  return out;
}

describe('ブロックの札の継ぎ目に縦線が出ない', () => {
  for (const theme of ['light', 'dark']) {
    describe(theme, () => {
      let app;
      before(async () => {
        app = await App.launch({ files: { 'メモ.md': '# 見出し\n' }, prefs: { theme, shape: 'block' } });
        await app.resize(1200, 800);
        await app.openMemo('メモ');
        // マウスを札から離す（乗せた色で描かないように）
        await app.mouse('move', 600, 500);
      });
      after(() => app?.kill());

      it('札の本体と切り口の間の画素が、札の色と同じ', async () => {
        const found = await seams(app);
        assert.ok(found.length >= 2, `斜めの切り口の札が見つかりません（${found.length} 個）。テストの準備を見直す`);
        const bad = [];
        for (const b of found) {
          // 右の三角は上から 1/4、左の三角は下から 1/4 の高さなら、継ぎ目から 2px 先まで札の色。三角の外（継ぎ目から 14px 先）は地の色
          const y = b.top + b.height * (b.side === 'right' ? 0.25 : 0.75);
          const x0 = b.side === 'right' ? b.at - 2 : b.at - 16;
          const p = await app.pixels({ x: x0, y: y - 0.5, w: 18, h: 1 });
          const row = [];
          for (let i = 0; i < p.w; i++) row.push(rgb(p.rawAt(i, 0)));
          const k = p.scale;
          const near = row.filter((_, i) => Math.abs(p.x + i - b.at * k) <= 2 * k);
          const bg = b.side === 'right' ? row[row.length - 1] : row[0];
          const ref = rgb(b.color);
          const contrast = dist(ref, bg);
          assert.ok(contrast >= 30, `札と地の色の差が小さく（${contrast}）、継ぎ目の縦線を見分けられません（${JSON.stringify(b)}）`);
          const worst = Math.max(...near.map((c) => dist(c, ref)));
          if (worst > X(Math.max(3, contrast * 0.1), -1)) bad.push(`${b.side} ${b.at}px（差 ${worst}・札と地の差 ${contrast}。並び ${JSON.stringify(near)}）`);
        }
        assert.deepEqual(bad, [], `本体と切り口の継ぎ目に、札の色と違う画素があります: ${bad.join(' / ')}`);
      });
    });
  }
});
