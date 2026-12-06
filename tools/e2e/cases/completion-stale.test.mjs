// 補完（[[ のメモ名・# のタグ・/ の書式）を出したまま、補完を通らずにカーソル・本文が変わったら、補完を閉じる。
//   前は、補完が覚えている始めの位置（[[ の後）がカーソルより後ろに残り、Enter（候補を選ぶ）で、その位置からカーソルまでを
//   置き換えようとして、逆の範囲（123..8）で panic し、アプリが終わった（2.5.0 から。2026-12-02 に、アプリ全体の無作為の操作の
//   種 31・遅いディスクの組で見つかった。遅いディスクは要らず、「[[」→ Ctrl+Z → Enter で落ちる）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const DOC = '一行目\n二行目\n';

describe('（jade-rs）補完を出したまま、カーソルや本文が補完の外で変わったら、補完を閉じる', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '', '別のメモ.md': '本文\n' } });
    await app.openMemo('メモ');
  });
  after(() => app?.close());

  // 二行目の尻で「[[」を打ち、メモ名の補完を出す
  async function openCompletion() {
    await app.loadDoc(DOC);
    await app.select(7);
    await app.type('[[');
    await app.waitFor((s) => s.editing?.completion?.items.length > 0, { message: '[[ の候補が出ません' });
  }

  async function enterDoesNotCrash() {
    await app.key('Enter');
    await app.send('frame');
    assert.equal(app.crashed(), null, 'Enter でアプリが落ちた');
    return app.state();
  }

  it('（jade-rs）「[[」→ 元に戻す（Ctrl+Z）→ Enter で落ちず、ふつうの改行になる', async () => {
    await openCompletion();
    await app.key('Ctrl+Z');
    assert.equal((await app.state()).doc.text, DOC, '元に戻すで「[[」が消える');
    const t = await enterDoesNotCrash();
    assert.equal(t.doc.text, X('一行目\n二行目\n\n', DOC), 'Enter はふつうの改行');
  });

  it('（jade-rs）「[[」→ 元に戻す → やり直す（Ctrl+Y）でも、補完は開かない（補完は打ったときだけ出す）', async () => {
    await openCompletion();
    await app.key('Ctrl+Z');
    await app.key('Ctrl+Y');
    const s = await app.state();
    assert.equal(s.doc.text, '一行目\n二行目[[\n', 'やり直すで「[[」が戻る');
    assert.equal(s.editing.completion, X(null, '（外した値）'), 'やり直した後に、補完が開いている');
    await enterDoesNotCrash();
  });

  it('（jade-rs）「[[」→ カーソルを本文の頭へ置く（E2E の select・無作為の操作の「カーソル」）→ Enter で落ちない', async () => {
    await openCompletion();
    await app.select(0);
    const s = await app.state();
    assert.equal(s.editing.completion, X(null, '（外した値）'), 'カーソルを動かした後も、補完が開いたまま');
    const t = await enterDoesNotCrash();
    assert.equal(t.doc.text, '\n一行目\n二行目[[\n', 'Enter はカーソルの所のふつうの改行');
  });
});
