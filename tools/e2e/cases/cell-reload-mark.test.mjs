// 表のセルの編集中に外の書き換えが来て「待たせた読み直し」の印（reload_after_cell）を付けた後、セルの編集が窓の無い所で閉じられても
//   （閲覧専用の切り替え・Ctrl+W）、印を片付ける。前は印が残り、後で別のセルを変えずにやめると、帯を出さずに読み直しを当てて、
//   打った字（セルの字も、後で本文に打った字も）を黙って消した（cell-commit と main の cell-edit-stale を合わせた形だけで起きた。
//   2026-12-02 のレビュー役 fix-tabs の実測 A・B・C。手順は共有メモの cell-commit-review/cprobe9）
import assert from 'node:assert/strict';
import { describe, it, withApp, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n| 二 | 三 |\n\n後\n';
const EXT = `外の行\n${DOC}`;
const FILES = { 'メモ.md': DOC, '別.md': '別\n' };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 表の row 行目（0 が見出し）の col 列のセルを開く
async function openCell(app, row, col) {
  const s = await app.state();
  await app.select(s.doc.text.length);
  await app.send('frame');
  const cells = (await app.state()).editing.cells;
  const lines = [...new Set(Object.keys(cells).map((k) => Number(k.split(':')[0])))].sort((a, b) => a - b);
  const c = cells[`${lines[row]}:${col}`];
  await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
}

// ほかのアプリが、頭に 1 行足して書き換える（帯が出るまで待つ）
async function rewrite(app) {
  await sleep(300);
  app.write('メモ.md', EXT);
  await app.waitFor((s) => s.files.outdated || s.doc.text === EXT, { timeout: EXTERNAL_TIMEOUT, message: '読み直しが届かない' });
  await sleep(200);
}

// 本文の頭で打ち、別のセルを開いて変えずにやめる（Esc）
async function typeThenOtherCellEsc(app) {
  await app.select(0);
  await app.type('本文');
  await openCell(app, 2, 1);
  await app.key('Escape');
  await app.send('frame');
  await sleep(300);
  return app.state();
}

describe('（jade-rs）待たせた読み直しの印は、セルの編集が窓の無い所で閉じられても片付ける', () => {
  it('（jade-rs）A: セルで打つ → 外の書き換え → 閲覧専用を入れて切る → 本文で打つ → 別のセルを Esc でも、どちらの字も消えない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('メモ');
      await openCell(app, 1, 0);
      await app.key('End');
      await app.type('打');
      await rewrite(app);
      await app.key('Ctrl+Shift+E');
      await sleep(200);
      await app.key('Ctrl+Shift+E');
      await sleep(200);
      const s = await typeThenOtherCellEsc(app);
      assert.equal(s.doc.text.includes('日本打'), X(true, false), `セルの字が消えた: ${JSON.stringify(s.doc.text)}`);
      assert.equal(s.doc.text.includes('本文'), true, `本文の字が消えた: ${JSON.stringify(s.doc.text)}`);
    }));

  it('（jade-rs）B: セルを開いただけ → 外の書き換え → 閲覧専用を入れて切る → 本文で打つ → 別のセルを Esc でも、本文の字は消えない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('メモ');
      await openCell(app, 1, 0);
      await rewrite(app);
      await app.key('Ctrl+Shift+E');
      await sleep(200);
      await app.key('Ctrl+Shift+E');
      await sleep(200);
      const s = await typeThenOtherCellEsc(app);
      assert.equal(s.doc.text.includes('本文'), X(true, false), `本文の字が消えた: ${JSON.stringify(s.doc.text)}`);
    }));

  it('（jade-rs）C: セルで打つ → 外の書き換え → Ctrl+W → 確認をキャンセル → 別のセルを Esc でも、セルの字は消えない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('メモ');
      await openCell(app, 1, 0);
      await app.key('End');
      await app.type('打');
      await rewrite(app);
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.ask, { message: '確認が出ない' });
      await app.key('Escape');
      await sleep(300);
      const t = await app.state();
      if (t.ask) await app.click(`ask:${t.ask.buttons.find((b) => /キャンセル/.test(b))}`);
      await openCell(app, 2, 1);
      await app.key('Escape');
      await app.send('frame');
      await sleep(300);
      const s = await app.state();
      assert.equal(s.doc.text.includes('日本打'), X(true, false), `セルの字が消えた: ${JSON.stringify(s.doc.text)}`);
    }));
});
