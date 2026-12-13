// （jade-rs）E2E の loadDoc は、タブを開き直したのと同じく、前の本文の畳み・測った行の高さ・スクロール・上下の移動の横の位置を残さない。
//   編集欄の突き合わせ（tools/cm-parity）は 1 つのアプリでケースを続けて流し、ケースごとに loadDoc で入れ直す。Electron 版の側は
//   setState で編集欄の状態を作り直す（tools/cm-parity/host.mjs の load）。jade-rs の側は、前と同じ本文だと何も作り直さず、
//   前のケースの「すべて畳む」（Ctrl+Alt+[）・「すべて開く」の後で、本文 many の 890 からの Shift+PageUp が 0・890 に着いた
//   （はじめては 666）。前のケースで何が残るかが回すたびに違い、短い表の件数が入れ替わった（2026-12-13。関門 ④）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';
import { DOCS } from '../../cm-parity/vocab.mjs';

const DOC = DOCS.many;

// 本文を入れ直して 890 に置き、Shift+PageUp を押した後の選択と、入れ直した直後の畳み・スクロール
async function fromFresh(app) {
  await app.loadDoc(DOC);
  const loaded = (await app.state()).editing;
  await app.select(890, 890);
  await app.key('Shift+PageUp');
  await app.send('frame');
  const s = await app.state();
  return { 選択: s.editing.selections, 入れ直した直後の畳み: loaded.folds, 入れ直した直後のスクロール: loaded.scroll };
}

// 前のケース: 本文を入れて pos に置き、key を押す
async function before(app, pos, key) {
  await app.loadDoc(DOC);
  await app.select(pos, pos);
  await app.key(key);
  await app.send('frame');
}

describe('（jade-rs）E2E の loadDoc は、前の本文の状態を残さない', () => {
  it('（jade-rs）すべて畳む・すべて開く・↓ の後に同じ本文を入れ直しても、はじめて入れたときと同じに動く', () =>
    withApp({ files: { '突.md': '' } }, async (app) => {
      await app.openMemo('突');
      const first = await fromFresh(app);
      assert.deepEqual(first.入れ直した直後の畳み, [], 'はじめて入れた本文に畳んだ所は無い');
      const got = {};
      for (const [pos, key] of [
        [14, 'Ctrl+Alt+['],
        [14, 'Ctrl+Alt+]'],
        [500, 'ArrowDown'],
        [1086, 'Ctrl+End'],
      ]) {
        await before(app, pos, key);
        got[`${pos} で ${key} の後`] = await fromFresh(app);
      }
      const want = Object.fromEntries(Object.keys(got).map((k) => [k, first]));
      assert.deepEqual(got, X(want, {}), '前のケースの状態が残った');
    }));
});
