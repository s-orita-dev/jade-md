// （jade-rs）表の列は、場所が余っているかぎり、セルの文字が 1 行に収まる幅にする（2026-12-22）。
//   「歯医者」が「歯医 / 者」に折れた。列の幅は字数からの見積もりで、全角だけのセルは実際の幅と同じになり、余裕が 0 で、小数の丸めで
//   折れた。また、半角を一律 0.6 字分と見ていて、W・M・@・大文字の続く語や絵文字では足りなかった（table.rs の col_bounds・char_width）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

// 1 つの表に入れる文字。どれも 16 字より短い（長い文の列は、折り返してよい）
const CELLS = [
  '歯医者', '会議室', '（全角）', '「歯医者」', 'あいうえお', '全角八文字の列だ', '全角九文字の列です',
  'WWW MMM', 'MMM WWW MMM', '@@@ @@@', 'HUD OGQ', 'DNS HTTP GUI', 'Wi-Fi の MAC', '100% & 50%', 'a = b + c', '==強調==',
  '😀 😀 😀', 'A → B', '— あ —', '①②③', '**太字の列**', '`ls -la`', '文 #タグ',
];
// セルごとに 1 つの表にする（同じ列の長いセルが、短いセルの不足を隠さないように）。1 列目と、コピーのボタンの場所がある 2 列目
const docOf = (part) => part.map((w) => `| 列 | 列 |\n|---|---|\n| ${w} | ${w} |\n`).join('\n') + '\n末尾\n';

describe('（jade-rs）表のセルは、場所が余っていれば折れない', () => {
  // 字の大きさと窓の倍率（丸めの向きが変わる組）
  for (const [docSize, scale] of [[16, 1.25], [16, 1], [15, 1], [17, 1.5], [20, 1.25]]) {
    it(`（jade-rs）字の大きさ ${docSize}px・窓の倍率 ${scale}: どのセルも 1 行`, () =>
      withApp({ files: { 'メモ.md': 'x\n' }, prefs: { docSize }, env: { JADE_E2E_SCALE: String(scale) } }, async (app) => {
        await app.openMemo('メモ');
        const folded = [];
        for (let i = 0; i < CELLS.length; i += 3) {
          const part = CELLS.slice(i, i + 3);
          const doc = docOf(part);
          await app.setDoc(doc, doc.length);
          // 表を置ける幅を測ってから、もう一度描く
          await app.send('frame');
          await app.send('frame');
          const { cells } = (await app.state()).editing;
          part.forEach((w, k) => {
            const head = cells[`${k * 4}:0`];
            for (const c of [0, 1]) {
              const cell = cells[`${k * 4 + 2}:${c}`];
              assert.ok(head && cell, `「${w}」の表を描いていない`);
              if (cell[3] > head[3] * X(1.5, 0.5)) folded.push(`${c + 1} 列目「${w}」（幅 ${cell[2].toFixed(1)}px）`);
            }
          });
        }
        assert.deepEqual(folded, []);
      }));
  }

  it('（jade-rs）本当に狭いときは、今までどおり折り返す', () =>
    withApp({ files: { 'メモ.md': 'x\n' } }, async (app) => {
      await app.resize(620, 700);
      await app.openMemo('メモ');
      const long = 'あいうえおかきくけこさしす';
      const doc = `| 列 | 列 | 列 | 列 |\n|---|---|---|---|\n| ${[long, long, long, long].join(' | ')} |\n\n末尾\n`;
      await app.setDoc(doc, doc.length);
      await app.send('frame');
      await app.send('frame');
      const { cells } = (await app.state()).editing;
      assert.ok(cells['2:0'][3] > cells['0:0'][3] * X(1.5, 99), '狭いのに折り返していない');
    }));
});
