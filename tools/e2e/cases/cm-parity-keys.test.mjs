// 編集欄のカーソルと選択の動きを、Electron 版（CodeMirror 6）と同じにする（docs/cm-parity.md の波 1。R150〜）。
//   期待値は、突き合わせの道具（tools/cm-parity）で、Electron 版の本物の編集欄に同じ操作を流して得た結果
//   （target/cm-parity/table-all.jsonl。2026-12-01）。Electron 版が要らないよう、値をここに写した。
//   本文は tools/cm-parity/vocab.mjs の DOCS と同じ
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';
import { DOCS } from '../../cm-parity/vocab.mjs';

// [本文の候補, 始めの選択, 操作, 期待（sels: [[anchor, head]]、text: 変わるときの本文）]
//   操作は E2E のキーの名前か、{ dbl: true }（始めの位置の字をダブルクリック）
const CASES = [
  // R150: Ctrl+←→ は CodeMirror の moveByGroup と同じ（改行をまたいで次の語の境目まで・選択があれば端へ畳む）
  ['para', [10, 10], 'Ctrl+ArrowLeft', { sels: [[8, 8]] }],
  ['para', [10, 10], 'Ctrl+ArrowRight', { sels: [[17, 17]] }],
  ['para', [0, 9], 'Ctrl+ArrowLeft', { sels: [[0, 0]] }],
  ['para', [0, 9], 'Ctrl+ArrowRight', { sels: [[9, 9]] }],
  ['para', [43, 43], 'Ctrl+ArrowLeft', { sels: [[41, 41]] }],
  ['hr', [2, 2], 'Ctrl+ArrowRight', { sels: [[6, 6]] }],
  ['hr', [2, 2], 'Ctrl+ArrowLeft', { sels: [[0, 0]] }],
  ['hr', [2, 2], 'Ctrl+Shift+ArrowLeft', { sels: [[2, 0]] }],
  ['hr', [2, 2], 'Ctrl+Shift+ArrowRight', { sels: [[2, 6]] }],
  ['ja', [41, 41], 'Ctrl+ArrowLeft', { sels: [[39, 39]] }],
  // R151: 選択があるときの ↑↓ は、選択の端へ畳むだけ（cursorLineDown の rangeEnd）
  ['hr', [0, 1], 'ArrowDown', { sels: [[1, 1]] }],
  ['para', [12, 20], 'ArrowUp', { sels: [[12, 12]] }],
  // ↑↓ の横の位置が字のちょうど真ん中なら、字の前に着く（posAtCoords の after は x が真ん中より右のときだけ）。
  //   区切りの行の尻の x が、下の行の「太」の真ん中に来る（表の記号の行の字体は、全角が半角 2 字分）
  ['table', [21, 21], 'ArrowDown', { sels: [[30, 30]] }],
  ['table', [21, 21], 'Shift+ArrowDown', { sels: [[21, 30]] }],
  // R152: Escape で選択を畳む（simplifySelection）
  ['edges', [0, 1], 'Escape', { sels: [[1, 1]] }],
  // R153: チェックの行でない Ctrl+Enter は、下に空行（insertBlankLine。その行の字下げを写す）
  ['edges', [0, 0], 'Ctrl+Enter', { text: 'a\n', sels: [[2, 2]] }],
  ['list', [5, 5], 'Ctrl+Enter', { text: '- 項目\n  - 入れ子\n  \n    - 深い\n- 次\n\n1. 番号\n2. 次の番号\n\n- [ ] 未完了\n- [x] 完了\n', sels: [[15, 15]] }],
  // R154: ダブルクリックは groupAt（空行では選ばない・押した字の種類の続き）
  ['para', [10, 10], { dbl: true }, { sels: [[10, 10]] }],
  ['inline', [18, 18], { dbl: true }, { sels: [[18, 19]] }],
  // R155: PageUp・PageDown は、画像・表の行や短い本文でも、本文の頭・尻まで動く
  ['image', [12, 12], 'PageUp', { sels: [[0, 0]] }],
  ['image', [12, 12], 'PageDown', { sels: [[26, 26]] }],
  ['table', [56, 56], 'PageUp', { sels: [[0, 0]] }],
  // R156: Ctrl+↑↓ は、Electron 版（Chromium の既定）と同じく、前・次の行の頭へ
  ['para', [0, 0], 'Ctrl+ArrowDown', { sels: [[10, 10]] }],
  ['para', [26, 26], 'Ctrl+ArrowUp', { sels: [[10, 10]] }],
  ['edges', [0, 0], 'Ctrl+ArrowDown', { sels: [[1, 1]] }],
  ['edges', [1, 1], 'Ctrl+ArrowUp', { sels: [[0, 0]] }],
  ['para', [0, 0], 'Ctrl+Shift+ArrowDown', { sels: [[0, 10]] }],
  // R157: Shift+Alt+A でブロックのコメント（CodeMirror の Alt-A は Shift つき）
  ['edges', [0, 0], 'Shift+Alt+A', { text: '<!--  -->a', sels: [[0, 0]] }],
  ['para', [0, 9], 'Shift+Alt+A', { text: '<!-- 一つ目の段落です。 -->\n\n二つ目の段落 with English words here.\n', sels: [[5, 14]] }],
  // R158: 最後の行で Ctrl+Shift+K を押したら、カーソルは前の行の尻（deleteLine）
  ['para', [43, 43], 'Ctrl+Shift+K', { sels: [[42, 42]] }],
  // R159: Ctrl+Shift+\（対の括弧へ）は、対が無ければ何もしない（選択を保つ。toMatchingBracket）。
  //   GPUI は Shift と \ を Shift 後の字 | で渡す（editor/mod.rs の codemirror_default_keys_in_body）
  ['para', [0, 9], 'Ctrl+|', { sels: [[0, 9]] }],
  // R166: 画像だけの行の、隠した記法の中にカーソルがあっても、打った字は画像の後ろに入る（Electron 版は画像を 1 字として扱う。
  //   livepreview.js の atomicRanges。選択は中に置いたままで、打った字だけが後ろへ。検索の当たり・元に戻すの選択で中に入りうる）
  ['image', [12, 12], { type: 'a' }, { text: '前\n\n![絵](images/a.png)a\n\n後ろ\n', sels: [[22, 22]] }],
  // R165: Enter・Shift+Enter のふつうの改行は insertNewlineAndIndent（カーソルの後ろの空白を消し、その行の字下げを写す）。
  //   行の頭（記号より前）の Enter は、箇条書き・引用の記号を続けない
  ['list', [5, 5], 'Enter', { text: '- 項目\n\n  - 入れ子\n    - 深い\n- 次\n\n1. 番号\n2. 次の番号\n\n- [ ] 未完了\n- [x] 完了\n', sels: [[8, 8]] }],
  ['quote', [11, 11], 'Enter', { text: '> 引用の 1 行目\n\n> 引用の 2 行目\n\n> [!NOTE] 補足\n> 本文\n', sels: [[12, 12]] }],
  ['inline', [18, 18], 'Enter', { text: '本文 **太字** と *斜体* と\n~~消し~~ と `コード` の行\n', sels: [[19, 19]] }],
  ['list', [12, 12], 'Shift+Enter', { text: '- 項目\n  - 入れ子\n  \n    - 深い\n- 次\n\n1. 番号\n2. 次の番号\n\n- [ ] 未完了\n- [x] 完了\n', sels: [[15, 15]] }],
  // チェックの記号（- [ ] ）の途中の Enter も、記号を続けない（記号より前と同じ。R165）
  ['list', [46, 46], 'Enter', { text: '- 項目\n  - 入れ子\n    - 深い\n- 次\n\n1. 番号\n2. 次の番号\n\n- [ \n] 未完了\n- [x] 完了\n', sels: [[47, 47]] }],
  // コードブロックの中の Enter も、その行の字下げを写す（insertNewlineAndIndent。R165 の残り。レビューの指摘）
  ['code', [35, 35], 'Enter', { text: '前の行\n\n```js\nconst a = 1;\n  return a;\n  \n```\n\n文中の `code` です\n', sels: [[38, 38]] }],
  ['inline', [18, 18], 'Shift+Enter', { text: '本文 **太字** と *斜体* と\n~~消し~~ と `コード` の行\n', sels: [[19, 19]] }],
];

const name = ([doc, start, op]) => `${doc}・${start[0] === start[1] ? start[0] : `${start[0]}〜${start[1]}`} で ${typeof op === 'string' ? op : op.type !== undefined ? `${op.type} を打つ` : 'ダブルクリック'}`;

describe('編集欄のカーソルと選択が CodeMirror と同じに動く（波 1）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '突.md': '' } });
    await app.openMemo('突');
  });
  after(() => app?.close());

  for (const c of CASES) {
    it(name(c), async () => {
      const [doc, [a, h], op, want] = c;
      await app.loadDoc(DOCS[doc]);
      await app.select(a, h);
      await app.send('frame');
      if (typeof op === 'string') await app.key(op);
      else if (op.type !== undefined) await app.type(op.type);
      else {
        const p = await app.point(a);
        assert.ok(p, `位置 ${a} の行が描かれている`);
        for (let n = 1; n <= 2; n++) await app.clickAt(p.x + 1, p.y + p.h / 2, { clicks: n });
      }
      await app.send('frame');
      const s = await app.state();
      if (want.text !== undefined) assert.equal(s.doc.text, want.text, '本文');
      // -Break: 外した値（どの位置にも無い選択）で落ちることを確かめる
      assert.deepEqual(s.editing.selections, X(want.sels, [[-1, -1]]), '選択');
    });
  }
});
