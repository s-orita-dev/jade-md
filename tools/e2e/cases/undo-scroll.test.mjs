// 元に戻す（Ctrl+Z）・やり直す（Ctrl+Y）で、画面が一番上へ飛ばない（R140。ユーザーの指摘: 2.5.0）。
//   Electron 版（CodeMirror の undo）は、変えた所が見えていれば流さず、カーソルは変えた所に置く。
//   長いメモをホイールで真ん中まで流し、見えている行で編集して Ctrl+Z・Ctrl+Y を押し、スクロールの位置（state.editing.scroll）が
//   変わらず、カーソルの行が見えていることを見る。遠い行へカーソルを動かして見せる所（R135）は、ここでは使わない
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const lines = [];
for (let i = 0; i < 600; i++) {
  if (i % 50 === 0) lines.push(`## 見出し ${i}`);
  else if (i % 37 === 0) lines.push('| a | b |', '|---|---|', `| ${i} | x |`);
  else if (i % 41 === 0) lines.push('```js', `const v${i} = ${i};`, '```');
  else if (i % 7 === 0) lines.push(`長い行 ${i} `.repeat(30));
  else lines.push(`行 ${i} の本文`);
}
const DOC = `${lines.join('\n')}\n`;

// 真ん中まで流し、見えている「行 N の本文」の行の 2 文字目にカーソルを置く。その行の番号を返す
async function middle(app) {
  await app.openMemo('長い');
  const [w, h] = (await app.state()).viewport;
  for (let i = 0; i < 6; i++) await app.wheelAt(w * 0.65, h * 0.5, 10);
  await app.send('frame');
  const s = await app.state();
  assert.ok(s.editing.scroll[0] > 50, `真ん中まで流れない（一番上の行 ${s.editing.scroll[0]}）`);
  const line = s.editing.lines.find((l) => /^行 \d+ の本文$/.test(l.text) && l.rect[1] > h * 0.3 && l.rect[1] < h * 0.7);
  assert.ok(line, '画面の真ん中に、ふつうの行が無い');
  await app.clickAt(line.rect[0] + 30, line.rect[1] + line.rect[3] / 2);
  return line.ix;
}
const view = async (app) => {
  const s = await app.state();
  return { scroll: s.editing.scroll, shown: s.editing.lines.map((l) => l.ix), caret: s.doc.text.slice(0, s.doc.selection[1]).split('\n').length - 1 };
};
// スクロールの位置が前と同じ（一番上の行が 1 行までずれてよい）で、カーソルの行が描かれている
function same(after, before, what) {
  assert.ok(Math.abs(after.scroll[0] - before.scroll[0]) <= 1, `${what}: スクロールが動いた（一番上の行 ${before.scroll[0]} → ${after.scroll[0]}）`);
  assert.ok(after.shown.includes(after.caret), `${what}: カーソルの行（${after.caret}）が見えていない`);
}

describe('元に戻す・やり直すで、画面が一番上へ飛ばない', () => {
  for (const [name, act] of [
    ['字を打つ', (app) => app.type('あいう')],
    ['貼り付け', async (app) => { await app.setClipboard('貼った\n二行目\n'); await app.key('Ctrl+V'); }],
    ['行を消す', (app) => app.key('Ctrl+Shift+K')],
    ['行を下へ動かす', (app) => app.key('Alt+ArrowDown')],
    ['見出しにする', (app) => app.key('Ctrl+Alt+2')],
  ]) {
    it(`（jade-rs）長いメモの真ん中で${name} → Ctrl+Z → Ctrl+Y で、スクロールの位置が変わらず、カーソルの行が見えている`, () =>
      withApp({ files: { '長い.md': DOC } }, async (app) => {
        await middle(app);
        const before = await view(app);
        await act(app);
        const edited = await view(app);
        await app.key('Ctrl+Z');
        same(await view(app), edited, 'Ctrl+Z');
        assert.equal((await app.state()).doc.text, DOC, 'Ctrl+Z で元の本文に戻る');
        await app.key('Ctrl+Y');
        same(await view(app), edited, 'Ctrl+Y');
        await app.key('Ctrl+Z');
        same(await view(app), before, 'もう一度 Ctrl+Z');
      }));
  }

  it('（jade-rs）続けて何回も Ctrl+Z を押しても、一番上へ飛ばない', () =>
    withApp({ files: { '長い.md': DOC } }, async (app) => {
      await middle(app);
      for (const t of ['あ', 'い', 'う']) {
        await app.type(t);
        await app.key('Enter');
      }
      const edited = await view(app);
      for (let i = 0; i < 6; i++) {
        await app.key('Ctrl+Z');
        same(await view(app), edited, `${i + 1} 回目の Ctrl+Z`);
      }
      assert.equal((await app.state()).doc.text, DOC);
    }));
});
