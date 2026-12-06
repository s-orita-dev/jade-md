// 空の本文の案内（「本文　（ / で書式、 [[ でメモへのリンク、 # でタグ）」）。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   Electron 版は CodeMirror の placeholder で、本文の 1 行目の中に 1 つだけ出す（mdeditor.js 146 行・style.css 562 行の .cm-placeholder）。
//   2.0.0 は、別々の 2 つの直し（R71・R74）がそれぞれ案内を足していて、同じ文を 2 か所から描いていた。
//   本体の窓では重なって 1 つに見えたが、書き留め窓では字体が違って字がずれ、読めなかった（目で見るレビューの D37）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const TEXT = '本文　（ / で書式、 [[ でメモへのリンク、 # でタグ）';
// 描く字の数（空白は字を描かない）
const CHARS = [...TEXT].filter((c) => !/\s/.test(c)).length;

describe('空の本文の案内', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': '本文\n' } });
  });
  after(() => app?.kill());

  it('（jade-rs）新しいメモの空の本文に、案内を 1 つだけ描く（同じ文を重ねて描かない）', async () => {
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.doc && s.focus === 'editor', { message: '新しいメモの本文にフォーカスが入りません' });
    await app.send('frame');
    // 本文の 1 行目の箱（#ln-0）の中に描いた字
    const glyphs = (await app.painted('#ln-0')).glyphs.filter((g) => g.font);
    assert.equal(glyphs.length, X(CHARS, CHARS * 2), `案内の字の数が ${CHARS} でない（${glyphs.length}。重ねて描いている）`);
  });
});
