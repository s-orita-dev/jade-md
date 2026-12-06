// Electron 版の test/e2e/calloutfold.test.js を書き起こしたもの。折りたためるコールアウト
//   （> [!NOTE]- 題 は開いたときに閉じている / > [!NOTE]+ 題 は開いている。editor/fold.rs）
//   メモを開いたときの状態、印のクリックとキーでの開閉、開閉しても本文・ファイルが変わらず未保存にならないこと、
//   閲覧専用のタブでも開閉できることを確かめる
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const BODY = '前の行\n\n> [!NOTE]- ログ\n> 行A\n> 行B\n\n> [!TIP]+ 補足\n> 行C\n\n後ろの行\n';
// 「> [!NOTE]- ログ」の行（0 から数えて 2 行目）の開閉の印（editor/render.rs の ("fold-toggle", 行)）
const NOTE_TOGGLE = '#fold-toggle-2';

describe('折りたためるコールアウト', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '手順.md': BODY } });
    await app.openMemo('手順');
  });
  after(() => app?.kill());

  // 編集欄に出ている文字（畳まずに出している行。areas/calloutfold.rs）
  const shown = async () => (await app.state()).calloutfold.shown;
  const waitShown = (text, want, message) => app.waitFor((s) => s.calloutfold?.shown.includes(text) === want, { message });
  // 印を押す。閲覧専用に切り替えた直後などは、題の欄の高さを測り直して本文が 1 描画遅れて動くので、
  //   印の枠が 2 回続けて同じになってから押す（動く前の枠を押すと、印の外を押してしまう）
  async function clickToggle() {
    let prev = null;
    for (let i = 0; i < 50; i++) {
      const b = JSON.stringify((await app.bounds(NOTE_TOGGLE))?.visible ?? null);
      if (b !== 'null' && b === prev) break;
      prev = b;
      await app.send('frame');
    }
    await app.click(NOTE_TOGGLE);
  }

  it('メモを開いたとき、「-」のコールアウトは閉じていて、「+」のコールアウトは開いている', async () => {
    const text = await shown();
    assert.ok(text.includes('ログ') && !text.includes(X('行A', 'ログ')) && !text.includes('行B'), `「-」のコールアウトが閉じていません: ${text}`);
    assert.ok(text.includes('補足') && text.includes('行C'), `「+」のコールアウトが開いていません: ${text}`);
    assert.ok(text.includes('前の行') && text.includes('後ろの行'), `ほかの行まで隠れました: ${text}`);
    // 開閉の印（Electron 版の .cm-callout-toggle）。開いている行の印は、マウスを乗せるまで透明だが、要素はある
    assert.equal((await app.elements('fold-toggle-')).length, X(2, 3), '開閉の印が 2 つありません');
  });

  it('印のクリックで開閉でき、本文もファイルも変わらず、未保存にならない', async () => {
    await clickToggle();
    await waitShown('行A', X(true, false), '印をクリックしても開きません');
    await clickToggle();
    await waitShown('行A', false, '印をもう一度クリックしても閉じません');
    assert.equal(await app.doc(), BODY, '開閉で本文が変わりました');
    assert.equal(app.file('手順.md'), BODY, '開閉でファイルが変わりました');
    // Electron 版は右下の保存の状態（.e-save）が空のままかを見る。jade-rs は編集欄とタブの未保存の印
    const s = await app.state();
    assert.equal(s.doc.dirty, false, '開閉しただけで、保存の状態が変わりました（未保存になった）');
    assert.ok(s.tabs.every((t) => !t.dirty), '開閉しただけで、タブが未保存になった');
  });

  it('題の行にカーソルを置いて Ctrl+Shift+] で開き、Ctrl+Shift+[ で閉じる', async () => {
    const title = BODY.indexOf('ログ') + 1;
    await app.select(title, title);
    // lib の key は、Shift と記号のキーを、本物のキーと同じ打鍵（Shift を外した記号の字。] なら }）にしてから送る（app/e2e/mod.rs の key）
    await app.key('Ctrl+Shift+]');
    await waitShown('行A', X(true, false), 'Ctrl+Shift+] で開きません');
    await app.key('Ctrl+Shift+[');
    await waitShown('行A', false, 'Ctrl+Shift+[ で閉じません');
    assert.equal(await app.doc(), BODY, 'キーでの開閉で本文が変わりました');
  });

  it('閲覧専用のタブでも、印のクリックで開閉できる', async () => {
    await app.select(0, 0);
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
    await clickToggle();
    await waitShown('行A', X(true, false), '閲覧専用のタブで開きません');
    await clickToggle();
    await waitShown('行A', false, '閲覧専用のタブで閉じません');
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => !s.doc?.locked, { message: '閲覧専用が外れません' });
  });
});
