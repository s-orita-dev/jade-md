// 表のセルの右クリックのメニュー（表の操作）を出したまま、本文が変わったら、メニューを閉じる。
//   前は、メニューが開いたときのセルの位置を覚えたまま、Ctrl+Z などで本文がずれても出し続け、項目を押すと、古い位置（字の途中）へ
//   カーソルを置いて表の操作をし、table_edit.rs で panic してアプリが終わった（2.5.0 から。2026-12-02 に、補完の落ち
//   （completion-stale）と同じ形を洗っていて見つけた）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n';

describe('（jade-rs）表のメニューを出したまま本文が変わったら、メニューを閉じる', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '' } });
    await app.openMemo('メモ');
  });
  after(() => app?.close());

  it('（jade-rs）本文の頭で打つ → 表のセルを右クリック → 元に戻す（本文が 1 バイトずれる）→ メニューの項目を押しても落ちない', async () => {
    await app.loadDoc(DOC);
    await app.select(0);
    await app.type('a');
    await app.select(DOC.length + 1);
    await app.send('frame');
    // 値の行（「日本」のセル）を右クリックする
    const cells = (await app.state()).editing.cells;
    const lines = Object.keys(cells).map((k) => Number(k.split(':')[0]));
    const c = cells[`${Math.max(...lines)}:0`];
    await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
    await app.send('frame');
    const items = (await app.elements('table-menu')).filter((e) => e.visible);
    assert.ok(items.length > 0, '表のメニューが出ない');
    await app.key('Ctrl+Z');
    await app.send('frame');
    assert.equal((await app.state()).doc.text, DOC, '元に戻すで「a」が消える');
    const open = (await app.elements('table-menu')).filter((e) => e.visible).length;
    assert.equal(open, X(0, -1), '本文が変わったのに、表のメニューが出たまま');
    // 出ていた所（1 つ目の項目）を押しても、落ちない
    const it0 = items[0].visible;
    await app.clickAt(it0[0] + 5, it0[1] + it0[3] / 2);
    await app.send('frame');
    assert.equal(app.crashed(), null, 'メニューの項目を押してアプリが落ちた');
    assert.equal((await app.state()).doc.text, DOC, 'メニューを閉じた後の押下で、表が変わった');
  });
});
