// 運んだ後に、運んでいる途中の見た目が残らないこと。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   2.0.0 で、タブを運んだり分割したりした後に、選んでいるタブが薄い箱のまま（字も閉じるボタンも薄い）残った。
//   Electron 版のタブの運びはブラウザーのドラッグで、離せば・やめれば必ず dragend が来て、薄さ（style.css 375 行の
//   .tab.dragging）も落とす先の面も消える。jade-rs も、離した後・やめた後に何も残らないことを見る。
//   薄いかは、タブの字の色の不透明度（app.painted の glyphs の color の末尾 2 桁。運んでいる間は元の 0.45 倍）で読む。
//   選んでいないタブの字は、運んでいなくても半透明（Dark で 0x91・Light で 0x99）なので、0x80 で分ける
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

const center = (b) => [b.x + b.w / 2, b.y + b.h / 2];
// タブの字の不透明度（0〜255）。字が無ければ null
async function tabAlpha(app, name) {
  const g = (await app.painted(name)).glyphs.filter((x) => x.font);
  return g.length ? Math.min(...g.map((x) => parseInt(x.color.slice(7, 9), 16))) : null;
}
const dropLayers = async (app) => (await app.elements('drop-layer')).filter((e) => e.visible).length;

// タブ name を押して、少し動かして運び始める（離さない）。運んでいる間はタブが薄いことも見る
async function startDrag(app, name) {
  const [x, y] = center(await app.target(name));
  const rest = await tabAlpha(app, name);
  await app.mouse('move', x, y);
  await app.mouse('down', x, y);
  await app.mouse('move', x + 8, y + 8);
  await app.mouse('move', x + 40, y + 120);
  await app.send('frame');
  // 押したタブは選んだタブになり、字の元の濃さが変わることがある（半透明 → 不透明）
  const alpha = await tabAlpha(app, name);
  assert.ok([rest, 0xff].some((a) => Math.abs(alpha - a * 0.45) <= 1), `運んでいる間に、タブが薄くならない（前提。元 ${rest}・今 ${alpha}）`);
  return [x, y];
}
// 運んでいる途中の見た目が残っていない（何度か描き直した後も）
async function nothingLeft(app, name, what) {
  for (let i = 0; i < 3; i++) await app.send('frame');
  assert.deepEqual({ faint: (await tabAlpha(app, name)) < 0x80, layers: await dropLayers(app) }, { faint: false, layers: 0 }, `${what}の後に、運んでいる途中の見た目が残った`);
}

describe('タブを運んだ後', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'ノート/一つ目.md': '# 一つ目\n', 'ノート/二つ目.md': '# 二つ目\n' }, uiState: { showPanel: false } });
    await app.openMemo('一つ目');
    // 仮開きをやめて（タブの左の端を押す。statusbar.test.mjs と同じ）、タブを 2 つにする（分割の面はタブが 2 つから出る）
    const t = await app.target('#tab-l-0');
    await app.clickAt(t.x + 6, t.y + t.h / 2);
    await app.waitFor((s) => s.tabs.length === 1 && !s.tabs[0].preview, { message: '仮開きが解けません' });
    await app.openMemo('二つ目');
    await app.waitFor((s) => s.tabs.length === 2, { message: 'タブが 2 つになりません' });
  });
  after(() => app?.kill());

  it('（jade-rs）押した所で離すと、タブは薄くなく、落とす先の層も出ていない', async () => {
    const [x, y] = await startDrag(app, '#tab-l-0');
    await app.mouse('move', x, y);
    await app.mouse('up', x, y);
    await nothingLeft(app, '#tab-l-0', '離した');
  });

  it('（jade-rs）運んでいる間にウィンドウが前面でなくなる（Alt+Tab・ほかの窓が前に出る）と、運ぶのをやめる', async () => {
    await startDrag(app, '#tab-l-0');
    await app.activate(false);
    await app.activate(true);
    await nothingLeft(app, '#tab-l-0', 'ウィンドウが前面でなくなった');
    // ボタンは押したままの扱いなので、離しておく
    await app.mouse('up', 1, 1);
  });

  it('（jade-rs）運んでいる間に、ボタンを押していないマウスの動きが来る（ウィンドウの外で離した）と、運ぶのをやめる', async () => {
    const [x, y] = await startDrag(app, '#tab-l-0');
    // ウィンドウの外で離すと、離したことはウィンドウに届かず、次に戻ってきたときの動きはボタン無しになる
    await app.hover(x + 60, y + 200);
    await nothingLeft(app, '#tab-l-0', 'ボタン無しのマウスの動き');
    app.pressed = null;
  });

  it('（jade-rs）運んでいる間に Esc を押すと、運ぶのをやめる', async () => {
    const [x, y] = await startDrag(app, '#tab-l-0');
    await app.key('Escape');
    await nothingLeft(app, '#tab-l-0', 'Esc');
    await app.mouse('up', x, y);
  });

  // Electron 版はブラウザーのドラッグなので、Esc で運ぶのをやめると、その後に本文の上で離しても何も落ちない
  it('（jade-rs）運んでいる間に Esc を押した後、本文の右半分で離しても、分割にならない', async () => {
    const main = await app.target('#main');
    await startDrag(app, '#tab-l-0');
    await app.key('Escape');
    const [tx, ty] = [main.x + main.w * 0.8, main.y + main.h / 2];
    await app.mouse('move', tx, ty);
    await app.mouse('up', tx, ty);
    for (let i = 0; i < 3; i++) await app.send('frame');
    assert.equal(await app.area('palette', 'panes'), 1, 'Esc でやめた後に離した所で、分割になった');
  });

  it('（jade-rs）タブを本文の右半分へ運んで分割した後も、タブを閉じて開き直した後も、どのタブも薄くない', async () => {
    const main = await app.target('#main');
    await startDrag(app, '#tab-l-0');
    const [tx, ty] = [main.x + main.w * 0.8, main.y + main.h / 2];
    await app.mouse('move', tx, ty);
    await app.send('frame');
    await app.mouse('up', tx, ty);
    await waitUntil(async () => (await app.area('palette', 'panes')) === 2, { message: '分割になりません' });
    await nothingLeft(app, '#tab-r-0', '分割');
    await nothingLeft(app, '#tab-l-0', '分割');
    // 右のタブを閉じて、開き直す
    await app.click('#tab-r-0');
    await app.key('Ctrl+W');
    await waitUntil(async () => (await app.area('palette', 'panes')) === 1, { message: '分割が閉じません' });
    await app.openMemo('一つ目');
    await nothingLeft(app, '#tab-l-0', '開き直し');
  });
});

// タブ以外の運ぶ物（GPUI の運び: お気に入り・サイドバーの仕切り。jade-rs が自分で覚える運び: 画像の幅のつまみ）。
//   運んでいる途中かは、状態の drag（cx.has_active_drag）と doc.image_drag で読む
describe('ほかの物を運んだ後', () => {
  let app;
  const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="#4a8"/></svg>';
  before(async () => {
    app = await App.launch({
      files: { 'ノート/図のメモ.md': '前の行\n\n![図](pic.svg)\n\n後の行\n', 'ノート/pic.svg': SVG, 'ノート/b.md': '# b\n' },
      uiState: { showPanel: false, favorites: ['vault/ノート/b.md'] },
    });
    await app.openMemo('図のメモ');
    await app.waitFor((s) => s.sidebar?.favorites.length === 1, { message: 'お気に入りの欄に出ません' });
  });
  after(() => app?.kill());

  // 点 (x, y) を押して運び始め、ウィンドウが前面でなくなった後に、運ぶのが残っていないことを見る
  async function deactivateWhileDragging(x, y, dx, dy) {
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    await app.mouse('move', x + dx / 4, y + dy / 4);
    await app.mouse('move', x + dx, y + dy);
    await app.waitFor((s) => s.drag, { message: '運び始めません（前提）' });
    await app.activate(false);
    await app.activate(true);
    const s = await app.state();
    await app.mouse('up', x, y);
    return s.drag;
  }

  it('（jade-rs）お気に入りを運んでいる間にウィンドウが前面でなくなると、運ぶのをやめる', async () => {
    const row = (await app.elements('fav-')).find((e) => /^fav-\d+$/.test(e.id) && e.visible);
    const [x, y] = center({ x: row.bounds[0], y: row.bounds[1], w: row.bounds[2], h: row.bounds[3] });
    assert.equal(await deactivateWhileDragging(x, y, 0, 60), false, '運ぶのが残った');
  });

  it('（jade-rs）サイドバーの仕切りを運んでいる間にウィンドウが前面でなくなると、運ぶのをやめる', async () => {
    const [x, y] = center(await app.target('#side-splitter'));
    assert.equal(await deactivateWhileDragging(x, y, 60, 0), false, '運ぶのが残った');
  });

  it('（jade-rs）画像の幅のつまみを運んでいる間に、ボタンを押していないマウスの動きが来る（ウィンドウの外で離した）と、運ぶのを終える', async () => {
    const img = (await app.elements('image-')).find((e) => e.visible && /^image-\d+$/.test(e.id));
    assert.ok(img, '画像がありません');
    const [ix, iy, iw, ih] = img.bounds;
    // つまみは画像の右下（右へ 4px はみ出す 14px の四角。editor/image_view.rs の image_grip）
    const [x, y] = [ix + iw - 3, iy + ih - 5];
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    await app.mouse('move', x + 10, y);
    await app.waitFor((s) => s.doc.image_drag, { message: 'つまみを運び始めません（前提）' });
    await app.hover(x + 40, y + 80);
    for (let i = 0; i < 3; i++) await app.send('frame');
    const left = (await app.state()).doc.image_drag;
    app.pressed = null;
    await app.mouse('up', x + 40, y + 80);
    assert.equal(left, false, 'つまみを運ぶのが残った');
  });
});
