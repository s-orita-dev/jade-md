// 本文の下の空き（Electron 版の .e-page の padding-bottom: 30vh）で押して上の行へ引くと、本文の尻から選ぶ（R167 の追いレビュー）。
//   Electron 版は、本文より下の点を本文の尻と読み、押した所から選び始める（tools/cm-parity で、同じ本文・同じ点のドラッグを流して
//   [[16, 3]] を得た。2026-12-02）。jade-rs は、空きで押しても何もせず、前は前のカーソルの所から、R167 の直しの後は何も選ばなかった
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const DOC = '一行目の文\n二行目の文\n三行目\n';

describe('（jade-rs）本文の下の空きから引いて選ぶ', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '' } });
    await app.openMemo('メモ');
  });
  after(() => app?.close());

  it('（jade-rs）本文の下の空きで押して、1 行目の途中まで引くと、本文の尻からそこまでを選び、原文をコピーする', async () => {
    await app.loadDoc(DOC);
    await app.select(2);
    await app.send('frame');
    const p = await app.point(3);
    const last = await app.point(DOC.length);
    const from = [p.x + 31, last.y + last.h + 60];
    const to = [p.x + 1, p.y + p.h / 2];
    await app.mouse('down', ...from);
    await app.mouse('move', from[0], (from[1] + to[1]) / 2);
    await app.mouse('move', ...to);
    await app.mouse('up', ...to);
    await app.send('frame');
    assert.deepEqual((await app.state()).editing.selections, X([[DOC.length, 3]], [[2, 2]]), '選択');
    await app.setClipboard('');
    await app.key('Ctrl+C');
    assert.equal(await app.clipboard(), DOC.slice(3), 'コピー');
  });
});
