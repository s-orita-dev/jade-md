// 未保存のタブのファイルが外で書き換えられ、帯の「このまま編集」を選んだ後に、元に戻して前の本文に戻っても、
//   未保存の印は消えない（R164 の続き。レビューの指摘）。
//   Electron 版は、外の書き換えを拾うと、覚えている本文（m.body）をディスクの新しい中身に入れ替え（vault.js 135 行の
//   Object.assign）、未保存かを本文どうしで比べる（editor.js 64 行 isKeyDirty）。前の本文はディスクの中身と違うので未保存のまま。
//   jade-rs は、保存した本文（Buffer の saved_text）が前のディスクのままで、前の本文に戻すと未保存でないと取り違えていた
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

describe('「このまま編集」の後に元に戻しても、未保存の印が残る', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '外.md': '前の本文\n' } });
    await app.openMemo('外');
  });
  after(() => app?.close());

  it('（jade-rs）外の書き換えを「このまま編集」で退け、打った字を元に戻して前の本文にしても、未保存のまま', async () => {
    await app.select(0, 0);
    await app.type('編集');
    await app.waitFor((s) => s.doc?.dirty, { message: '未保存にならない' });
    await sleep(300);
    app.write('外.md', 'ディスクの新しい本文\n');
    await app.waitFor((s) => s.files.outdated, { timeout: EXTERNAL_TIMEOUT, message: '帯が出ません' });
    await app.click('#od-dismiss-0');
    await app.waitFor((s) => !s.files.outdated, { message: '帯が閉じません' });
    await app.select(2, 2);
    await app.key('Ctrl+Z');
    const s = await app.waitFor((st) => st.doc?.text === '前の本文\n', { message: '前の本文に戻りません' });
    // ディスクは「ディスクの新しい本文」なので、前の本文は未保存の変更（保存すると、ディスクの中身を前の本文で上書きする）
    assert.equal(s.doc.dirty, X(true, false), '未保存の印');
  });
});
