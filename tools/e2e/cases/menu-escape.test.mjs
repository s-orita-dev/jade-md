// （jade-rs）本文の側の右クリックのメニュー（本文・表・画像）と書式の一覧は、Esc で、メニューだけが閉じる（2026-12-26 に、画面で見つけた）。
//   前は、範囲を選んで右クリック → Esc で、選択だけが解けてメニューが残った。GPUI はキーの割り当ての操作を capture_key_down より
//   先に配り、操作が使うとそこで止めるため、メニューを閉じる所まで Esc が届かなかった。
//   Electron 版は renderer/ctxmenu.js 40 行の Escape で、どこにフォーカスがあってもメニューを閉じる
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><rect width="200" height="120" fill="#3a7"/></svg>';
const DOC = '一行目の文\n二行目の文\n三行目の文\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n![絵](絵.svg)\n\n後\n';

describe('（jade-rs）本文の側のメニューは、Esc で、メニューだけが閉じる', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': DOC, '絵.svg': SVG } });
    await app.openMemo('メモ');
  });
  after(() => app?.kill());

  const selections = async () => (await app.state()).editing.selections;
  const menu = async () => (await app.state()).editing.menu;

  // 本文の from〜to を選ぶ。前のケースのメニューが残っていれば、先に外（サイドバーの下の空き）を押して閉じる
  async function start(from, to = from) {
    await app.clickAt(140, 700);
    await app.select(from, to);
    await app.send('frame');
  }

  // 本文の位置 pos の字を右クリックして、メニューが出るまで待つ
  async function openBody(pos) {
    await app.send('frame');
    const p = await app.charCenter(pos);
    await app.clickAt(p.x, p.y, { button: 'right' });
    await app.waitFor((s) => s.editing.menu, { message: '本文のメニューが出ない' });
  }

  // Esc を 1 回押すと、id のメニューが閉じ、選択は変わらない
  async function escapeCloses(name, id) {
    await app.target(id);
    const before = await selections();
    await app.key(X('Escape', 'F13'));
    await app.send('frame');
    assert.equal(await app.shown(id), false, `Esc を押しても${name}が閉じない`);
    assert.deepEqual(await selections(), before, `${name}を閉じる Esc で、選択（カーソル）も変わった`);
  }

  it('（jade-rs）範囲を選んで右クリック → 1 回目の Esc はメニューだけを閉じ、2 回目の Esc で選択が解ける', async () => {
    await start(0);
    await app.key('Shift+ArrowDown', 3);
    const selected = await selections();
    await openBody(2);
    assert.deepEqual(await selections(), selected, '選んだ所の右クリックで、選択が変わった');
    await escapeCloses('本文のメニュー', '#ctx-item-0-0');
    await app.key('Escape');
    assert.notDeepEqual(await selections(), selected, '2 回目の Esc で、選択が解けない');
  });

  it('（jade-rs）範囲を選んでいないときも、本文のメニューは Esc で閉じる', async () => {
    await start(0);
    await openBody(2);
    await escapeCloses('本文のメニュー', '#ctx-item-0-0');
  });

  it('（jade-rs）表のメニューは、Esc で閉じる（範囲を選んでいても、選択は残る）', async () => {
    await start(0, 3);
    const cells = (await app.state()).editing.cells;
    const c = cells[Object.keys(cells).at(-1)];
    await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
    await escapeCloses('表のメニュー', '#table-menu-0');
  });

  it('（jade-rs）画像のメニューは、Esc で閉じる（範囲を選んでいても、選択は残る）', async () => {
    await start(0, 3);
    await app.rightClick(`#image-${Buffer.byteLength(DOC.slice(0, DOC.indexOf('![')))}`);
    await escapeCloses('画像のメニュー', '#image-menu-9');
  });

  it('（jade-rs）書式ツールバーの一覧は、Esc で閉じる（範囲を選んでいても、選択は残る）', async () => {
    await start(0, 3);
    await app.setPrefs({ formatBar: true });
    await app.click('#fmt-bar-menu-0');
    await escapeCloses('書式の一覧', '#fmt-menu-0');
    await app.setPrefs({ formatBar: false });
  });

  it('（jade-rs）本文のメニューを出したまま Ctrl+Shift+P でパレットを開くと、メニューは閉じる', async () => {
    await start(0, 3);
    await openBody(1);
    await app.key('Ctrl+Shift+P');
    await app.waitFor((s) => s.palette, { message: 'パレットが開かない' });
    await app.send('frame');
    assert.equal(await menu(), X(null, 'x'), 'パレットの上に、本文のメニューが残った');
    await app.key('Escape');
    await waitUntil(async () => !(await app.state()).palette, { message: 'パレットが閉じない' });
  });
});
