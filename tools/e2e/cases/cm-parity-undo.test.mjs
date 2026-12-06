// 元に戻す（Ctrl+Z）のまとまりと、元に戻した後の未保存の印を、Electron 版（CodeMirror 6）と同じにする（R163・R164）。
//   人の速さ（字の間 100ms、まとまりの間 600〜700ms）で打ってから、Ctrl+Z を 3 回押し、押すたびの本文・カーソル・未保存の印を見る。
//   期待値は、突き合わせの道具（tools/cm-parity）で Electron 版の本物の編集欄に同じ並びを流して得た値（2026-12-01）。
//   CodeMirror の決まり: @codemirror/commands dist/index.js 499 行 addChanges（newGroupDelay 500ms・打つと消すはまとめる・
//   選択だけの動きの後はまとめない・userEvent が input.type / delete でない変更はまとめない）。
//   未保存の印は、本文が保存した時の本文と違うか（Electron 版 renderer/editor.js 64 行 isKeyDirty）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// 間（ms）は、元に戻すのまとめ方が見る時計を止めて、その分だけ進めて作る（sleep で作ると、PC が混んで命令が
//   400ms 以上遅れたときに、100ms の間のつもりが 500ms を超えて揺れた。2026-12-02 のレビュー。app/e2e/areas/editing.rs の clock）
const advance = (app, ms) => app.area('editing', 'clock', { freeze: true, advance_ms: ms });

// [名前, 最初の本文（カーソルは末尾）, 並び, Ctrl+Z を押すたびの [本文, カーソル, 未保存]]
const CASES = [
  ['700ms 空けて打った字は、別のまとまり', '', [['type', 'a'], 100, ['type', 'b'], 700, ['type', 'c'], 100], [['ab', 2, true], ['', 0, false], ['', 0, false]]],
  ['600ms ずつ空けて打つと、1 字ずつ戻る', '', [['type', 'a'], 600, ['type', 'b'], 600, ['type', 'c'], 100], [['ab', 2, true], ['a', 1, true], ['', 0, false]]],
  ['Enter の後に続けて打った字は、Enter と一緒に戻る', '', [['type', 'a'], 100, ['type', 'b'], 100, ['key', 'Enter'], 100, ['type', 'c'], 100, ['type', 'd'], 700], [['ab', 2, true], ['', 0, false], ['', 0, false]]],
  ['続けて打って消したものは、1 つにまとまる', 'x', [['type', 'a'], 100, ['type', 'b'], 100, ['key', 'Backspace'], 100], [['x', 1, false], ['x', 1, false], ['x', 1, false]]],
  ['カーソルを動かした後に打った字は、別のまとまり', 'xy', [['type', 'a'], 100, ['key', 'ArrowLeft'], 100, ['type', 'b'], 100], [['xya', 2, true], ['xy', 2, false], ['xy', 2, false]]],
  ['書式（Ctrl+B）は、打った字とまとめない', 'abc', [['type', 'd'], 100, ['key', 'Ctrl+B'], 100], [['abcd', 4, true], ['abc', 3, false], ['abc', 3, false]]],
  ['打った字を戻して保存した時の本文になれば、未保存の印は消える', 'abc', [['type', 'd'], 100], [['abc', 3, false], ['abc', 3, false], ['abc', 3, false]]],
];

describe('元に戻すのまとまりと未保存の印が CodeMirror と同じ', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '戻.md': '' } });
    await app.openMemo('戻');
    await advance(app, 0);
  });
  after(async () => {
    await app?.area('editing', 'clock', { freeze: false }).catch(() => {});
    await app?.close();
  });

  for (const [name, doc, plan, want] of CASES) {
    it(name, async () => {
      await app.loadDoc(doc);
      await app.select(doc.length);
      for (const step of plan) {
        if (typeof step === 'number') await advance(app, step);
        else if (step[0] === 'type') await app.type(step[1]);
        else await app.key(step[1]);
      }
      const seen = [];
      for (let i = 0; i < want.length; i++) {
        await app.key('Ctrl+Z');
        const s = await app.state();
        seen.push([s.doc.text, s.editing.selections[0][1], s.doc.dirty]);
      }
      // -Break: 外した値（何も戻らない）で落ちることを確かめる
      assert.deepEqual(seen, X(want, []));
    });
  }
});
