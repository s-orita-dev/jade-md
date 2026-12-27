// 本文の 1 行目で Shift+Tab を押すと、題（ファイル名）の欄へ移る（2026-12-27 のユーザーの報告「1 行目でシフトタブを押しても、
//   タイトルに移動できない」）。戻す字下げがあれば、今までどおり字下げを戻し、戻す物が無くなってから移る。
//   題の欄にフォーカスがあるかは、打った字が題に入り、本文に入らないことで見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

describe('（jade-rs）本文の 1 行目の Shift+Tab で題へ移る', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '本文\n' } });
    await app.openMemo('メモ');
  });
  after(() => app?.kill());

  // 「印」を打って、題の末尾に入ったか・本文に入ったかを返し、題と本文を元に戻す
  async function typedInto() {
    const was = (await app.state()).doc;
    await app.type('印');
    await app.send('frame');
    const now = (await app.state()).doc;
    const into = now.title === `${was.title}印` && now.text === was.text ? 'title' : now.title === was.title && now.text !== was.text ? 'body' : `どちらでもない（題 ${now.title}・本文 ${JSON.stringify(now.text)}）`;
    if (into === 'title') await app.key('Backspace');
    return into;
  }

  it('（jade-rs）字下げの無い 1 行目なら、題の末尾へ移り、本文は変わらない。Enter で本文へ戻る', async () => {
    for (const [doc, pos] of [['本文\n二行目', 1], ['', 0], ['- 項目\n- 次', 3], ['# 見出し', 0]]) {
      await app.setDoc(doc, pos);
      await app.key('Shift+Tab');
      assert.equal(await app.doc(), doc, '本文が変わった');
      assert.equal(await typedInto(), X('title', 'body'), `${JSON.stringify(doc)} の 1 行目から題へ移らない`);
      await app.key('Enter');
      assert.equal(await typedInto(), 'body', 'Enter で本文へ戻らない');
    }
  });

  it('（jade-rs）1 行目に字下げがあれば、先に字下げを戻し、無くなってから題へ移る', async () => {
    await app.setDoc('  - 項目', 6);
    await app.key('Shift+Tab');
    assert.equal(await app.doc(), X('- 項目', '  - 項目'));
    assert.equal((await app.state()).focus, 'editor', '字下げを戻しただけで本文から出た');
    await app.key('Shift+Tab');
    assert.equal(await app.doc(), '- 項目');
    assert.equal(await typedInto(), 'title');
  });

  it('（jade-rs）2 行目・2 行にわたる選択・足したカーソルでは、題へ移らない', async () => {
    await app.setDoc('一\n二', 3);
    await app.key('Shift+Tab');
    assert.equal(await typedInto(), X('body', 'title'), '2 行目から題へ移った');
    await app.setDoc('一\n二', 0);
    await app.select(0, 3);
    await app.key('Shift+Tab');
    assert.equal(await typedInto(), 'body', '2 行の選択から題へ移った');
    await app.setDoc('一\n二', 0);
    await app.key('Ctrl+Alt+ArrowDown');
    await app.key('Shift+Tab');
    assert.equal(await typedInto(), 'body', '足したカーソルがあるのに題へ移った');
  });

  it('（jade-rs）1 行目が表なら、前のセルへ戻り、最初のセルからは題へ移る（記号の表示でも、セルの編集中でも）', async () => {
    const doc = '| あ | い |\n| --- | --- |\n| 1 | 2 |\n\n後';
    await app.setDoc(doc, doc.indexOf('い'));
    await app.key('Shift+Tab');
    assert.equal((await app.state()).focus, 'editor', '2 列目から題へ移った');
    await app.key('Shift+Tab');
    assert.equal(await typedInto(), X('title', 'body'), '記号の表示の最初のセルから題へ移らない');

    await app.setDoc(doc, doc.length);
    await app.send('frame');
    const c = (await app.state()).editing.cells['0:1'];
    await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2);
    await app.send('frame');
    assert.equal((await app.state()).editing.cell?.col, 1, 'セルの編集に入らない');
    await app.key('Shift+Tab');
    assert.equal((await app.state()).editing.cell?.col, 0, '前のセルへ移らない');
    await app.key('Shift+Tab');
    assert.ok(!(await app.state()).editing.cell, 'セルの編集が終わらない');
    assert.equal(await typedInto(), 'title', 'セルの編集中の最初のセルから題へ移らない');
  });

  it('（jade-rs）1 行目が表で、見出しの列の外に文字を打っている間は、題へ移らず見出しの最後のセルへ戻る', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    await app.setDoc(grid, grid.indexOf('値') + 1);
    await app.key('Tab');
    await app.type('備考');
    await app.key('Shift+Tab');
    assert.equal((await app.state()).focus, X('editor', 'other'), '列の外から題へ移った');
    await app.type('段');
    // 打った文字が列になり、その列が見出しの最後のセルになる
    assert.match((await app.doc()).split('\n')[0], /^\| 名前 \| 値 +\| 備考段 *\|$/, '見出しの最後のセルへ戻らない');
  });

  it('（jade-rs）1 行目が表でも、複数行を選んでいれば題へ移らない（選択の先頭が最初のセルにあっても）', async () => {
    const doc = '| あ | い |\n| --- | --- |\n| 1 | 2 |\n\n後';
    await app.setDoc(doc, doc.length);
    await app.select(doc.length, doc.indexOf('あ'));
    await app.key('Shift+Tab');
    assert.equal(await typedInto(), X('body', 'title'), '複数行の選択から題へ移った');
  });

  it('（jade-rs）1 行目が長くて題が上へ流れていても、移ると題が見える', async () => {
    const doc = '一画面より高くなるまで続く、とても長い一行目の文です。'.repeat(150);
    await app.setDoc(doc, doc.length);
    for (let i = 0; i < 3; i++) await app.send('frame');
    assert.ok((await app.state()).editing.scroll[1] > 100, '題が上へ流れていない（ケースの前提）');
    await app.key('Shift+Tab');
    for (let i = 0; i < 3; i++) await app.send('frame');
    assert.deepEqual((await app.state()).editing.scroll, X([0, 0], [0, 1]), '題の所まで戻らない');
    assert.equal(await typedInto(), 'title');
  });

  it('（jade-rs）閲覧専用のタブでは、書き換えられない題へは移らない', async () => {
    await app.setDoc('本文', 0);
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc.locked, { message: '閲覧専用になりません' });
    await app.key('Shift+Tab');
    assert.equal((await app.state()).focus, X('editor', 'other'));
    await app.key('Ctrl+Shift+E');
  });
});
