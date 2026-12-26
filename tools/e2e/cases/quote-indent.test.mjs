// リストの中の、字下げした引用・コールアウトを開いても落ちず、記号を隠して描く。
//   引用の記号を隠す範囲の始めが終わりより後ろになり、描くときに落ちた（2026-12-26、別の目の見直しで見つけた）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const DOC = ['- 項目', '', '    > 引甲', '', '\t> > 引乙', '', '    > [!NOTE] 題', '    > 引丙', '', '後', ''].join('\n');

describe('字下げした引用', () => {
  it('（jade-rs）開いても落ちず、「>」を出さない', () =>
    withApp({ files: { 'メモ.md': DOC } }, async (app) => {
      await app.openMemo('メモ');
      await app.select(DOC.length);
      await app.send('frame');
      const text = (await app.painted('#pane-l')).glyphs.map((g) => g.font?.text ?? '');
      for (const ch of ['甲', '乙', '丙']) assert.ok(text.includes(ch), `「${ch}」が描かれていない`);
      assert.equal(text.filter((t) => t === '>').length, X(0));
    }));
});
