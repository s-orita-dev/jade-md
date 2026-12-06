// 表のセルを打っている間に、ほかのアプリの書き換え（同期のフォルダの更新など）が読み直されても、打った字を失わず、
//   古い位置に書かない。前は、未保存の変更が無いとみなして本文をファイルの中身に置き換え、セルの編集を黙って閉じていた
//   （打った字が消える）。続けて Enter・Tab を押すと、本文の古い位置に入り、画像の行「![](p.png)」の途中が改行になるなど、
//   メモが壊れた（2.5.0 より前から。2026-12-02 のレビューで見つかった）。
//   セルの編集中は、未保存の変更があるときと同じく、本文を置き換えずに外での更新の帯を出す
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT, withApp } from '../lib.mjs';

const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n![](p.png)\n後\n';
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

describe('（jade-rs）表のセルの編集中に、ほかのアプリの書き換えが読み直される', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': DOC, 'p.png': PNG } });
    await app.openMemo('メモ');
  });
  after(() => app?.close());

  it('（jade-rs）打った字を失わず、帯を出し、Enter で今の本文の同じセルに入る', async () => {
    await app.select(DOC.length);
    await app.send('frame');
    // 値の行の 1 列目（「日本」）のセルを編集する
    const cells = (await app.state()).editing.cells;
    const lines = Object.keys(cells).map((k) => Number(k.split(':')[0]));
    const c = cells[`${Math.max(...lines)}:0`];
    await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2);
    await app.send('frame');
    assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
    await app.key('End');
    await app.type('打');
    // ほかのアプリが、頭に 1 行足して書き換える
    app.write('メモ.md', `あいう\n${DOC}`);
    await app.waitFor((s) => s.files.outdated || !s.editing.cell, { timeout: EXTERNAL_TIMEOUT, message: '読み直しが届きません' });
    const mid = await app.state();
    assert.equal(!!mid.editing.cell, X(true, false), '読み直しで、セルの編集が閉じた（打った字が消えた）');
    assert.equal(!!mid.files.outdated, true, '外での更新の帯が出ない');
    assert.equal(mid.doc.text, DOC, '本文を、ファイルの中身に置き換えた');
    await app.key('Enter');
    await app.send('frame');
    const s = await app.state();
    assert.ok(s.doc.text.includes('| 日本打 |'), `打った字が、同じセルに入らない: ${JSON.stringify(s.doc.text)}`);
    assert.ok(s.doc.text.includes('\n![](p.png)\n'), `画像の行が壊れた: ${JSON.stringify(s.doc.text)}`);
  });
});

// セルの編集を、中身を変えずにやめた（Esc・変えずに Enter・表の外をクリック）ときは、ユーザーの未保存の変更が無ければ、待たせていた
//   読み直しを当てる（帯だけが残って古い本文を見せ続けない。何も変えていない人が「上書きする」で外の新しい中身を消す道を作らない。
//   前は帯が残り、古い本文のまま「未保存」になり、起動し直すと古い本文が「前回の未保存の編集内容」として戻った）。
//   セルを変えて確定したときは、ふつうの「未保存＋外で更新」（帯が残り、Ctrl+S で上書きを確かめる）
describe('（jade-rs）表のセルの編集中に外の書き換えが来て、セルの編集をやめる', () => {
  const NEW = `あいう\n${DOC}`;
  // セルを開き（打つなら打ち）、外の書き換えが帯になるまで待つ
  async function openCellAndRewrite(app, { typed = '', writes = [NEW] } = {}) {
    await app.openMemo('メモ');
    await app.select(DOC.length);
    await app.send('frame');
    const cells = (await app.state()).editing.cells;
    const lines = Object.keys(cells).map((k) => Number(k.split(':')[0]));
    const c = cells[`${Math.max(...lines)}:0`];
    await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2);
    await app.send('frame');
    assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
    if (typed) {
      await app.key('End');
      await app.type(typed);
    }
    for (const [i, w] of writes.entries()) {
      app.write('メモ.md', w);
      // 1 回目は帯が出るまで、2 回目からは（帯は出たままなので）読み直しが届くまで待つ
      if (i === 0) await app.waitFor((s) => s.files.outdated, { timeout: EXTERNAL_TIMEOUT, message: '帯が出ない' });
      else await new Promise((r) => setTimeout(r, 4000));
    }
    assert.ok((await app.state()).editing.cell, '読み直しで、セルの編集が閉じた');
  }

  async function settled(app, text) {
    await app.waitFor((s) => s.doc.text === text && !s.files.outdated, { timeout: 3000, message: '待たせた読み直しが当たらない' }).catch(() => {});
    return app.state();
  }

  for (const [name, stop] of [
    ['Esc でやめる', async (app) => app.key('Escape')],
    ['変えずに Enter で確定する', async (app) => app.key('Enter')],
    ['表の外（1 行目）をクリックする', async (app) => {
      const p = await app.point(0);
      await app.clickAt(p.x + 1, p.y + p.h / 2);
    }],
  ]) {
    it(`（jade-rs）セルを開いただけで、${name}と、外の新しい中身になり、帯が閉じ、未保存にならない`, () =>
      withApp({ files: { 'メモ.md': DOC, 'p.png': PNG } }, async (app) => {
        await openCellAndRewrite(app);
        await stop(app);
        await app.send('frame');
        const s = await settled(app, NEW);
        assert.equal(s.doc.text, X(NEW, DOC), '外の新しい中身にならない（古い本文のまま）');
        assert.equal(!!s.files.outdated, false, '帯が残った');
        assert.equal(s.doc.dirty, false, '何も変えていないのに未保存になった');
      }));
  }

  it('（jade-rs）セルを開いている間に外の書き換えが 2 回来て、Esc でやめると、最後の中身になる', () =>
    withApp({ files: { 'メモ.md': DOC, 'p.png': PNG } }, async (app) => {
      const LAST = `えお\n${DOC}`;
      await openCellAndRewrite(app, { writes: [NEW, LAST] });
      await app.key('Escape');
      await app.send('frame');
      const s = await settled(app, LAST);
      assert.equal(s.doc.text, X(LAST, DOC), '最後の外の中身にならない');
      assert.equal(s.doc.dirty, false, '何も変えていないのに未保存になった');
    }));

  it('（jade-rs）セルで打ってから確定すると、帯が残り、未保存になる（ふつうの「未保存＋外で更新」）', () =>
    withApp({ files: { 'メモ.md': DOC, 'p.png': PNG } }, async (app) => {
      await openCellAndRewrite(app, { typed: '打' });
      await app.key('Enter');
      await app.send('frame');
      const s = await app.state();
      assert.ok(s.doc.text.includes('| 日本打 |'), `打った字がセルに入らない: ${JSON.stringify(s.doc.text)}`);
      assert.equal(!!s.files.outdated, true, '帯が閉じた');
      assert.equal(s.doc.dirty, true, '打ったのに未保存にならない');
    }));
});
