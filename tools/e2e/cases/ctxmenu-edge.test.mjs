// （jade-rs）窓の右端で開いた右クリックのメニューの「ステータス」に乗せると、メニュー全体が左右に行ったり来たりして、
//   下の段を選べなかった（親がタブの右クリックで見つけた。R214）。下の段が出ると箱が広がって右端からはみ出し、
//   窓に収めるために箱ごと左へ動く → マウスの下が別の項目になり、下の段が閉じる → 箱が右端に戻る、の繰り返し。
//   本体は動かさず、下の段だけを、右に入れば本体の右・入らなければ本体の左に出す。
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const FILES = { 'メモ.md': '# メモ\n\n本文\n' };

const box = async (app, id) => (await app.bounds(id))?.bounds ?? null;

// メモの右クリックのメニューを (x, y) に出し、「ステータス」に乗せて、下の段が出るまで待つ
async function openStatus(app, x, y) {
  await app.area('motion', 'memo_menu', { title: 'メモ', x, y });
  const item = await app.target('menu:ステータス');
  const at = { x: item.x + item.w / 2, y: item.y + item.h / 2 };
  await app.hover(at.x, at.y);
  await waitUntil(async () => (await app.bounds('#ctx-sub'))?.visible, { message: '下の段が出ない' });
  return at;
}

describe('右クリックのメニューの下の段', () => {
  let app;
  let w;
  let h;
  before(async () => {
    app = await App.launch({ files: FILES });
    [w, h] = (await app.state()).viewport;
  });
  after(() => app?.kill());

  // メニューの外（一覧の空き所）を押して閉じる
  async function closeMenu() {
    await app.clickAt(10, h - 40);
    await waitUntil(async () => !(await app.shown('#ctxmenu')), { message: 'メニューが閉じない' });
  }

  it('（jade-rs）窓の右端でも、「ステータス」に乗せている間、本体は動かず、下の段は開いたまま（本体の左に出る）', async () => {
    await app.area('motion', 'memo_menu', { title: 'メモ', x: w - 2, y: 60 });
    await app.target('menu:ステータス');
    const before = await box(app, '#ctxmenu');
    const at = await openStatus(app, w - 2, 60);
    for (let i = 0; i < 8; i++) {
      // 実物のマウスの、小さな動き（同じ点にもう一度乗せる。乗せるたびに描き直される）
      await app.hover(at.x, at.y);
      assert.deepEqual(await box(app, '#ctxmenu'), X(before, null), `${i + 1} 回目: 本体の位置が、下の段を出す前から動いています`);
      assert.equal(!!(await app.bounds('#ctx-sub'))?.visible, true, `${i + 1} 回目: 下の段が閉じています`);
    }
    const [bx, , bw] = await box(app, '#ctxmenu');
    const [sx, sy, sw, sh] = await box(app, '#ctx-sub');
    assert.ok(sx >= 0 && sx + sw <= w && sy >= 0 && sy + sh <= h, `下の段が窓の外にはみ出しています: ${[sx, sy, sw, sh]}`);
    assert.ok(sx + sw <= bx + 1, `下の段が本体と重なっています（本体の左に出るはず）: 本体 ${bx}〜${bx + bw}・下の段 ${sx}〜${sx + sw}`);
    await closeMenu();
  });

  it('（jade-rs）窓の右端で開いたメニューの、本体の外に出ている下の段の項目を押せる（本体の外を押したとして閉じない）', async () => {
    await openStatus(app, w - 2, 60);
    await app.click('menu:進行中');
    await app.waitFile('メモ.md', (t) => t === X('---\nstatus: active\n---\n# メモ\n\n本文\n', 'x'));
    await waitUntil(async () => !(await app.shown('#ctxmenu')), { message: '項目を押してもメニューが閉じない' });
  });

  it('（jade-rs）窓の左のほうで開いたメニューの下の段は、「ステータス」の行の右に出る', async () => {
    await openStatus(app, 100, 60);
    const row = await app.target('menu:ステータス');
    const [sx, sy, sw, sh] = await box(app, '#ctx-sub');
    // 行の右端と下の段の左端の間は、本体の余白と枠だけ
    const gap = X(sx - (row.x + row.w), -1);
    assert.ok(gap >= 0 && gap <= 8, `下の段が行の右に付いていません: 行の右端 ${row.x + row.w}・下の段の左 ${sx}`);
    assert.ok(sx + sw <= w && sy >= 0 && sy + sh <= h, `下の段が窓の外にはみ出しています: ${[sx, sy, sw, sh]}`);
    await closeMenu();
  });

  it('（jade-rs）窓の右下の角で開いても、下の段は窓の中に収まり、本体は動かない', async () => {
    await app.area('motion', 'memo_menu', { title: 'メモ', x: w - 2, y: h - 2 });
    await app.target('menu:ステータス');
    const before = await box(app, '#ctxmenu');
    const at = await openStatus(app, w - 2, h - 2);
    await app.hover(at.x, at.y);
    await app.hover(at.x, at.y);
    assert.deepEqual(await box(app, '#ctxmenu'), X(before, null), '本体の位置が、下の段を出す前から動いています');
    const [sx, sy, sw, sh] = await box(app, '#ctx-sub');
    assert.ok(sx >= 0 && sx + sw <= w && sy >= 0 && sy + sh <= h, `下の段が窓の外にはみ出しています: ${[sx, sy, sw, sh]}`);
    await closeMenu();
  });

  // 一覧の空き所のメニュー（blank_menu）だけ、Esc で閉じなかった（R215）。Electron 版は renderer/ctxmenu.js の Esc で、どのメニューも閉じる
  it('（jade-rs）一覧の空き所を右クリックして出るメニューは、Esc で閉じる', async () => {
    await app.click('#search-field');
    await app.waitFor((s) => s.focus === 'search', { message: '検索の欄にフォーカスが入りません' });
    await app.type('kakuninn');
    await app.clickAt(100, 300, { button: 'right' });
    await waitUntil(async () => await app.shown('#ctxmenu'), { message: '一覧の空き所のメニューが出ない' });
    await app.key(X('Escape', 'F13'));
    await waitUntil(async () => !(await app.shown('#ctxmenu')), { message: 'Esc を押してもメニューが閉じない' });
    await app.key('Ctrl+A');
    await app.key('Backspace');
  });
});
