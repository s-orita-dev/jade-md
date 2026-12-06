// 表のセルの編集は、Esc 以外のどの終わり方でも、打った字を確定する（本文に入れる）。Esc だけが打った字を捨てる。
//   前は、セルで打ってから別のセルを押すと、前のセルを確定せずに新しいセルの編集に置き換え、打った字が黙って消えた（main でも同じ。
//   2026-12-02 のレビューで見つかった）。Electron 版は、別のセルを押すと前のセルを確定してから編集する（table.js の onMouseDown）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n後\n';
const DONE = '| 日本打 |';

// 値の行の 1 列目（「日本」）のセルを開いて「打」を打つ。値の行の 2 列目のセルの枠も返す
async function typeInCell(app) {
  await app.openMemo('メモ');
  await app.select(DOC.length);
  await app.send('frame');
  const cells = (await app.state()).editing.cells;
  const last = Math.max(...Object.keys(cells).map((k) => Number(k.split(':')[0])));
  const [a, b] = [cells[`${last}:0`], cells[`${last}:1`]];
  await app.clickAt(a[0] + a[2] / 2, a[1] + a[3] / 2);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
  await app.key('End');
  await app.type('打');
  return b;
}

const FILES = { 'メモ.md': DOC, '別のメモ.md': '別\n' };

describe('（jade-rs）表のセルの編集は、Esc 以外のどの終わり方でも確定する', () => {
  it('（jade-rs）別のセルを押すと、前のセルに打った字が本文に入り、押したセルの編集になる', () =>
    withApp({ files: FILES }, async (app) => {
      const b = await typeInCell(app);
      await app.clickAt(b[0] + b[2] / 2, b[1] + b[3] / 2);
      await app.send('frame');
      const s = await app.state();
      assert.equal(s.doc.text.includes(DONE), X(true, false), `打った字が消えた: ${JSON.stringify(s.doc.text)}`);
      assert.equal(s.editing.cell?.col, 1, '押したセルの編集にならない');
    }));

  it('（jade-rs）表の外の本文を押すと、打った字が本文に入る', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      const p = await app.point(0);
      await app.clickAt(p.x + 1, p.y + p.h / 2);
      await app.send('frame');
      assert.ok((await app.state()).doc.text.includes(DONE), '打った字が消えた');
    }));

  it('（jade-rs）別のメモのタブへ移って戻ると、打った字が本文に入っている', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('別のメモ');
      await typeInCell(app);
      await app.openMemo('別のメモ');
      await app.openMemo('メモ');
      assert.ok((await app.state()).doc.text.includes(DONE), '打った字が消えた');
    }));

  it('（jade-rs）Ctrl+S で、打った字が本文に入り、ファイルに書かれる', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      await app.key('Ctrl+S');
      await app.waitFile('メモ.md', (t) => t.includes(DONE), { timeout: 5000 }).catch(() => {});
      assert.ok((await app.state()).doc.text.includes(DONE), '打った字が本文に入らない');
      assert.ok(app.file('メモ.md').includes(DONE), '打った字がファイルに書かれない');
    }));

  it('（jade-rs）閲覧専用に切り替えると（Ctrl+Shift+E）、打った字が本文に入る', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      await app.key('Ctrl+Shift+E');
      await app.send('frame');
      assert.equal((await app.state()).doc.text.includes(DONE), X(true, false), '打った字が消えた');
    }));

  it('（jade-rs）タブを閉じる（Ctrl+W）と、打った字を未保存として、閉じてよいかを確かめる（黙って捨てない）', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('別のメモ');
      await typeInCell(app);
      await app.key('Ctrl+W');
      await app.send('frame');
      const s = await app.state();
      assert.equal(!!s.ask, X(true, false), '閉じてよいかを確かめない（打った字を黙って捨てた）');
      assert.ok(s.doc.text.includes(DONE), '打った字が本文に入らない');
    }));

  it('（jade-rs）アプリを閉じて起動し直すと、打った字が未保存の下書きとして戻る', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      await app.restart();
      await app.openMemo('メモ');
      await app.waitFor((s) => s.doc?.text.includes(DONE), { timeout: 5000, message: '打った字が戻らない' }).catch(() => {});
      assert.equal((await app.state()).doc.text.includes(DONE), X(true, false), '打った字が戻らない（下書きに入らなかった）');
    }));

  // トレイの「終了」・更新の入れ替え（quit.rs の quit_app）は、窓の × と別の道で、セルを確定せずに下書きを書いていた
  //   （save-async の 1 人目のレビュー）。E2E は、標準入力を閉じるとこの道で終わる（app/e2e/mod.rs）
  it('（jade-rs）トレイの「終了」の道で終えて起動し直しても、打った字が未保存の下書きとして戻る', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      app.proc.stdin.end();
      await Promise.race([app.closed, new Promise((r) => setTimeout(r, 15000))]);
      assert.notEqual(app.exited, null, 'トレイの「終了」の道で終わらない');
      await app.start();
      await app.openMemo('メモ');
      await app.waitFor((s) => s.doc?.text.includes(DONE), { timeout: 5000, message: '打った字が戻らない' }).catch(() => {});
      assert.equal((await app.state()).doc.text.includes(DONE), X(true, false), '打った字が戻らない（下書きに入らなかった）');
    }));

  // ↑↓・PageUp・PageDown は、セルの入力欄の中で止める（Electron 版の入力欄と同じ。前は入力欄を素通りしてアプリの割り当て
  //   （一覧の移り）に届き、セルの編集が確定せずに閉じて、打った字が消えた。メモが 2 つ以上あるときに起きた。レビュー役の cprobe10）
  it('（jade-rs）セルで打って ↓ を 3 回押しても、打った字は消えない（セルの編集が続く）', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      for (let i = 0; i < 3; i++) await app.key('Down');
      await app.send('frame');
      const s = await app.state();
      // ↓ は入力欄の中で止まるので、同じセルの編集が続いている（打った字は入力欄にある）
      assert.equal(!!s.editing.cell, X(true, false), `セルの編集が閉じた（打った字が消えた。本文 ${JSON.stringify(s.doc.text)}）`);
      await app.key('Enter');
      await app.send('frame');
      assert.ok((await app.state()).doc.text.includes(DONE), 'Enter で確定しても打った字が入らない');
    }));

  // 分割（Ctrl+\）でタブを隣のペインへ移すとき・分割を閉じるときも、先にセルを確定する（前は打った字が消えた。レビュー役の cprobe10）
  it('（jade-rs）セルで打って分割し（Ctrl+\\）、分割を閉じても、打った字は消えない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('別のメモ');
      await typeInCell(app);
      await app.key('Ctrl+\\');
      await new Promise((r) => setTimeout(r, 300));
      await app.command('分割を閉じる');
      await new Promise((r) => setTimeout(r, 300));
      await app.openMemo('メモ');
      const s = await app.state();
      assert.equal(s.doc.text.includes(DONE), X(true, false), `打った字が消えた: ${JSON.stringify(s.doc.text)}`);
    }));

  it('（jade-rs）Esc だけは、打った字を捨てる', () =>
    withApp({ files: FILES }, async (app) => {
      await typeInCell(app);
      await app.key('Escape');
      await app.send('frame');
      assert.equal((await app.state()).doc.text, DOC, 'Esc で打った字が入った');
    }));
});
