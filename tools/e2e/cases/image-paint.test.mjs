// Electron 版の test/e2e/image-paint.test.js を書き起こしたもの。画像の描き直し: サイドバーの開閉の動きの間に、本文の画像を描き直さない。
//   Electron 版は、開閉 1 回あたりの描画（Paint）の時間を、文字だけのメモと比べる。jade-rs は、描いた回数（状態の frames）で
//   動きが毎コマ描かれたことを確かめ、SVG を画素にした回数（状態の svg_renders。vendor/gpui の svg_renderer の render_pixmap）が
//   開閉の間に増えないこと（SVG を図形から描き直していないこと）を見る。描き直しの重さそのものより、はっきり確かめられる。
//   隠した窓も、見える窓と同じく vsync ごとに描く（vendor/gpui/src/e2e.rs）ので、動きの間は毎コマ描く
import assert from 'node:assert/strict';
import { test, App, X, waitUntil } from '../lib.mjs';

// 重い SVG（細かい点 約 2 万個・ぼかしの影）
function heavySvg() {
  const dots = [];
  for (let y = 4; y < 1200; y += 6) for (let x = 4; x < 600; x += 6) dots.push(`<circle cx="${x}" cy="${y}" r="1.2"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="1200" viewBox="0 0 600 1200">
<defs><filter id="s"><feGaussianBlur stdDeviation="6"/></filter></defs>
<rect width="600" height="1200" fill="#fff"/><g fill="#23876a" filter="url(#s)">${dots.join('')}</g></svg>\n`;
}
const TEXT = Array.from({ length: 40 }, (_, i) => `段落 ${i} の文です。`).join('\n\n') + '\n';
const TOGGLES = 4; // 偶数（最後はサイドバーが開いた状態に戻る）

// サイドバーを TOGGLES 回開閉する。開閉ごとに、動きが終わるまで（描いた回数が増えなくなるまで）待つ。
//   返す値: { frames: 動きの間に描いた回数, svg: SVG を画素にした回数の増え }
async function toggleMany(app) {
  const s0 = await app.state();
  for (let i = 0; i < TOGGLES; i++) {
    await app.key('Ctrl+Shift+B');
    // 動き（0.18 秒）が終わるまで待つ: 描いた回数が 100ms 増えなければ止まった
    let last = -1;
    await waitUntil(async () => {
      const f = (await app.state()).frames;
      const still = f === last;
      last = f;
      return still;
    }, { interval: 100, timeout: 5000, message: 'サイドバーの動きが止まりません' });
  }
  const s1 = await app.state();
  return { frames: s1.frames - s0.frames, svg: s1.svg_renders - s0.svg_renders };
}

test('重い SVG を開いていても、サイドバーの開閉の動きの間に SVG を描き直さない（描画の時間が、文字だけのメモと同じくらい）', async () => {
  const app = await App.launch({
    files: { '文字.md': TEXT, '図.md': `${TEXT.slice(0, 40)}\n![図](images/heavy.svg)\n\n![図](images/heavy.svg)\n\n${TEXT}`, 'images/heavy.svg': heavySvg() },
    motion: true, // 開閉の動きそのものを動かす
    prefs: { motion: true },
  });
  try {
    await app.openMemo('文字');
    const text = await toggleMany(app);
    // 動きを止めて測ると、毎コマの描き直しが起きない（Electron 版の「サイドバーが動いていません」）
    assert.ok(text.frames > TOGGLES * 3, `サイドバーが動いていません（描いた回数 ${text.frames}）。Windows の「アニメーション効果」がオフだと動かない`);
    await app.openMemo('図');
    // 2 つの SVG が描かれるまで待つ（色つきの絵として描く）
    await waitUntil(async () => (await app.painted('#pane-l')).images.length >= 1, { timeout: 20000, message: 'SVG が表示されません' });
    const before = (await app.state()).svg_renders;
    assert.ok(before > 0, 'SVG を画素にしていない（数え方の誤り）');
    const withSvg = await toggleMany(app);
    assert.ok(withSvg.frames > TOGGLES * 3, `図のメモで、サイドバーが動いていません（描いた回数 ${withSvg.frames}）`);
    assert.equal(withSvg.svg, X(0, -1), `開閉の動きの間に、SVG を ${withSvg.svg} 回描き直しています`);
  } finally {
    await app.close();
  }
});
