// 画像の記法の中にカーソルがあるときに打った字の行き先（R166）と、「記号を常に見せる」との組（親の確かめの頼み）。
//   Electron 版は、設定に関わらず画像を画像のまま描き（記法は右クリックの「記号を表示して編集」でだけ出す）、記法の中に
//   置いたカーソルから打った字は画像の後ろに入る（突き合わせの道具で、オン・オフ・画像だけの行・文の途中の画像の 4 組を
//   Electron 版の編集欄に流して確かめた。2026-12-01）。
//   jade-rs は、オンのとき文の途中の画像を記法のまま見せる（前からある Electron 版との差。親がユーザーに聞く。docs/cm-parity.md）。
//   そのときは記法が見えているので、見えている記法の中へ打てること（画像の後ろへ飛ばないこと）を確かめる
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const ONLY = '前\n\n![絵](images/a.png)\n\n後ろ\n';
const INLINE = '前の ![絵](images/a.png) 後ろ\n';

// [名前, 常に見せる, 本文, 打った後の本文]
const CASES = [
  ['オフ・画像だけの行: 画像の後ろに入る', false, ONLY, '前\n\n![絵](images/a.png)Z\n\n後ろ\n'],
  ['オン・画像だけの行: 画像のまま描くので、画像の後ろに入る', true, ONLY, '前\n\n![絵](images/a.png)Z\n\n後ろ\n'],
  ['オフ・文の途中の画像: 画像の後ろに入る', false, INLINE, '前の ![絵](images/a.png)Z 後ろ\n'],
  ['オン・文の途中の画像: 記法が見えているので、見えている記法の中に入る', true, INLINE, '前の ![絵](imaZges/a.png) 後ろ\n'],
];

describe('画像の記法の中にカーソルがあるときに打った字の行き先', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '画.md': '' } });
    await app.openMemo('画');
  });
  after(async () => {
    await app?.setPrefs({ alwaysShowMarks: false }).catch(() => {});
    await app?.close();
  });

  for (const [name, always, text, want] of CASES) {
    it(name, async () => {
      await app.setPrefs({ alwaysShowMarks: always });
      await app.loadDoc(text);
      // 記法の中（images の ima の後ろ）にカーソルを置く（検索の当たり・元に戻すの選択と同じく、選択の命令で）
      await app.select(text.indexOf('ima') + 3);
      await app.send('frame');
      await app.type('Z');
      await app.send('frame');
      const s = await app.state();
      assert.equal(s.doc.text, X(want, text), '打った後の本文');
    });
  }
});
