// 補完（[[・#・/ の候補の一覧）は、本文からフォーカスが外れたら閉じる（CodeMirror の autocompletion の closeOnBlur。既定で true。
//   Electron 版の slash.js 54 行の autocompletion は、これを変えていない）。前は、別のメモのタブへ移って戻っても開いたまま残り、
//   Enter・Tab で候補が入った（2026-12-02 のレビューで見つかった）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const FILES = { 'メモ.md': '', '別のメモ.md': '別\n', 'リンク先.md': '# リンク先\n' };

describe('（jade-rs）本文からフォーカスが外れたら、補完を閉じる', () => {
  it('（jade-rs）「[[」で補完を出し、別のメモのタブへ移って戻ると、補完は閉じていて、Enter はふつうの改行', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('別のメモ');
      await app.openMemo('メモ');
      await app.loadDoc('一行目\n');
      await app.select(3);
      await app.type('[[');
      await app.waitFor((s) => s.editing?.completion?.items.length > 0, { message: '[[ の候補が出ません' });
      await app.openMemo('別のメモ');
      await app.openMemo('メモ');
      await app.send('frame');
      const s = await app.state();
      assert.equal(s.editing.completion, X(null, '（外した値）'), 'タブを移って戻っても、補完が開いたまま');
      await app.key('Enter');
      assert.equal((await app.state()).doc.text, '一行目[[\n\n', 'Enter で候補が入った');
    }));
});

// R191: 補完の窓を出したまま、確認の画面（JadeApp::ask。ここでは未保存のタブを Ctrl+W で閉じる）を出すと、補完の窓が閉じずに
//   確認の画面の上に描かれ、ボタンを覆って、押した点を受け取った（確認が閉じない。Esc では閉じる）。polish-body が無作為の操作の
//   種 4242 から縮めた手順（本文の 7 行目に「あ」を 22 字、その終わりで [[、リンク先のメモ 8 個で窓が高くなる）。
//   Electron 版は、確認が <dialog> の showModal（一番上の層）で、補完は本文のフォーカスが外れると閉じる
describe('（jade-rs）補完を出したまま確認の画面を出す', () => {
  const files = { 'メモ.md': `# メモ\n\n\n\n\n\n${'あ'.repeat(22)}\n` };
  for (let i = 1; i <= 8; i++) files[`リンク先${i}.md`] = `# リンク先${i}\n`;
  it('（jade-rs）「[[」で補完を出したまま Ctrl+W で未保存のタブを閉じると、補完は閉じ、確認の「キャンセル」が効く', () =>
    withApp({ files }, async (app) => {
      await app.openMemo('メモ');
      const doc = await app.doc();
      await app.select(doc.lastIndexOf('あ') + 1);
      await app.type('[[');
      await app.target('#complete-list');
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.ask, { message: '確認が出ない' });
      await app.send('frame');
      assert.equal((await app.state()).editing.completion, X(null, '（外した値）'), '確認の画面が出ても、補完が開いたまま');
      await app.click('ask:キャンセル');
      const closed = await app.waitFor((s) => !s.ask, { timeout: 2000 }).then(() => true).catch(() => false);
      assert.equal(closed, true, '「キャンセル」で確認が閉じない（補完の窓が押した点を受け取った）');
      assert.ok((await app.state()).doc, 'タブが閉じた');
    }));
});

// 確認の画面が出ている間は、本文の側の浮く物（表のメニュー・画像のメニュー・リンクのプレビューなど）を確認より上に残さない。
//   確認を出すときに閉じる（Electron 版は、確認が <dialog> の showModal で一番上の層に出て、下の物を押せない）
describe('（jade-rs）表のメニューを出したまま確認の画面を出す', () => {
  const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n後\n';
  it('（jade-rs）表のメニューを出したまま Ctrl+W で未保存のタブを閉じると、メニューは閉じ、確認の「キャンセル」が効く', () =>
    withApp({ files: { 'メモ.md': DOC, '別.md': '別\n' } }, async (app) => {
      await app.openMemo('別');
      await app.openMemo('メモ');
      await app.select(0);
      await app.type('a');
      await app.select(DOC.length + 1);
      await app.send('frame');
      const cells = (await app.state()).editing.cells;
      const last = Math.max(...Object.keys(cells).map((k) => Number(k.split(':')[0])));
      const c = cells[`${last}:0`];
      await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
      await app.send('frame');
      assert.ok((await app.elements('table-menu')).some((e) => e.visible), '表のメニューが出ない');
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.ask, { message: '確認が出ない' });
      await app.send('frame');
      const open = (await app.elements('table-menu')).filter((e) => e.visible).length;
      assert.equal(open, X(0, -1), '確認の画面が出ても、表のメニューが出たまま');
      await app.click('ask:キャンセル');
      const closed = await app.waitFor((s) => !s.ask, { timeout: 2000 }).then(() => true).catch(() => false);
      assert.equal(closed, true, '「キャンセル」で確認が閉じない');
    }));
});
