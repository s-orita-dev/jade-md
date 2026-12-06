// 表のセルを押して編集に入ると、押した字の所にカーソルを置く（字の左の余白は先頭、右の空きは末尾）。
//   前は、どこを押しても入力欄のカーソルが末尾で、長い値の先頭は欄の外へ送られ、先頭を狙って押しても先頭に置けなかった
//   （2026-12-03 のユーザーの報告）。Electron 版は押した所に関わらず末尾（renderer/table.js 396 行の setSelectionRange(len, len)）
//   だが、ユーザーの指摘なので、わざと違える（docs/PARITY.md の表の行）。キーで移ったとき（Tab など）は、これまでどおり末尾
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const LONG = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめも';
const DOC = [
  '前',
  '',
  '| 名前 | 値 |',
  '|---|---|',
  `| 長い | ${LONG} |`,
  '| 記号 | **太**字\\|縦の後 |',
  '| 混ぜ | abcあいdef |',
  '',
  '後',
  '',
].join('\n');
const FILES = { 'メモ.md': DOC };

// 表の k 行目（データの 0 から）の値の列（1 列目）のセルの枠 [x, y, w, h]
async function cellRect(app, k) {
  const cells = (await app.state()).editing.cells;
  const lines = [...new Set(Object.keys(cells).map((key) => Number(key.split(':')[0])))].sort((a, b) => a - b);
  // 見出しの行・データの行の順（区切りの行は枠を持たない）
  return cells[`${lines[1 + k]}:1`];
}

// セルの中に描いた、字 ch の枠（最初の 1 つ）
async function glyphOf(app, rect, ch) {
  const [x, y, w, h] = rect;
  const p = await app.painted({ x, y, w, h });
  const g = p.glyphs.find((g) => g.font?.text === ch);
  assert.ok(g, `セルに「${ch}」が描かれていない: ${p.glyphs.map((g) => g.font?.text ?? '').join('')}`);
  return g.bounds;
}

async function open(app) {
  await app.openMemo('メモ');
  await app.select(0);
  await app.send('frame');
}

// 本文の表で、名前の列が name の行の、値の列の字（前後の空白を除く。\| はそのまま）。確定すると列の幅をそろえ直すので、
//   空白の数では比べない
function valueOf(text, name) {
  const row = text.split('\n').find((l) => l.startsWith(`| ${name} |`));
  assert.ok(row, `「${name}」の行が無い: ${JSON.stringify(text)}`);
  return row.slice(`| ${name} |`.length).replace(/\|\s*$/, '').trim();
}

// (x, y) を押してセルの編集に入り、「★」を打って Esc 以外（Enter）で確定する。確定した本文を返す
async function clickTypeCommit(app, x, y) {
  await app.clickAt(x, y);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
  await app.type('★');
  await app.key('Enter');
  await app.send('frame');
  return (await app.state()).doc.text;
}

describe('（jade-rs）表のセルを押すと、押した字の所にカーソルを置く', () => {
  it('（jade-rs）長い値のセルの、頭の字を押すと、先頭に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 0);
      const g = await glyphOf(app, r, 'あ');
      const text = await clickTypeCommit(app, g[0] + 1, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '長い'), X(`★${LONG}`, `${LONG}★`), '先頭に入らない');
    }));

  it('（jade-rs）セルの左の余白を押すと、先頭に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 0);
      const g = await glyphOf(app, r, 'あ');
      const text = await clickTypeCommit(app, r[0] + 2, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '長い'), X(`★${LONG}`, `${LONG}★`), '先頭に入らない');
    }));

  it('（jade-rs）値の中ほどの字を押すと、その字の前に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 0);
      const g = await glyphOf(app, r, 'か');
      const text = await clickTypeCommit(app, g[0] + 1, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '長い'), X(LONG.replace('か', '★か'), `${LONG}★`), '押した字の前に入らない');
    }));

  it('（jade-rs）太字の記号と \\| のあるセルでも、押した字の前に打てる（隠した記号の分をずらさない）', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 1);
      const g = await glyphOf(app, r, '縦');
      const text = await clickTypeCommit(app, g[0] + 1, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '記号'), X('**太**字\\|★縦の後', '**太**字\\|縦の後★'), '押した字の前に入らない');
    }));

  it('（jade-rs）全角と半角の混ざったセルでも、押した字の前に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 2);
      const g = await glyphOf(app, r, 'd');
      const text = await clickTypeCommit(app, g[0] + 1, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '混ぜ'), X('abcあい★def', 'abcあいdef★'), '押した字の前に入らない');
    }));

  it('（jade-rs）字より右の空きを押すと、末尾に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 2);
      const g = await glyphOf(app, r, 'f');
      const text = await clickTypeCommit(app, r[0] + r[2] - 4, g[1] + g[3] / 2);
      assert.equal(valueOf(text, '混ぜ'), X('abcあいdef★', '★abcあいdef'), '末尾に入らない');
    }));

  it('（jade-rs）Tab で移ったセルは、これまでどおり末尾に打つ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 2);
      // 「混ぜ」のセル（0 列目）を押してから Tab で値のセルへ
      await app.clickAt(r[0] - 10, r[1] + r[3] / 2);
      await app.send('frame');
      assert.equal((await app.state()).editing.cell?.col, 0, '名前のセルの編集に入らない');
      await app.key('Tab');
      await app.send('frame');
      await app.type('★');
      await app.key('Enter');
      await app.send('frame');
      const text = (await app.state()).doc.text;
      assert.equal(valueOf(text, '混ぜ'), X('abcあいdef★', '★abcあいdef'), '末尾に入らない');
    }));
});
