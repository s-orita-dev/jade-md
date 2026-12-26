// メモに付く印（お気に入り・閲覧専用・最近開いた）は、メモの名前・場所が変わっても付いたまま残る。
//   書き込み先の ui-state.json を読んで確かめる（画面の一覧だけでは、再起動の後に消えるかが分からない）
import assert from 'node:assert/strict';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const files = { '甲.md': '# 甲\n', '乙.md': '# 乙\n', '箱/丙.md': '# 丙\n', '箱2/丁.md': '# 丁\n' };
const v = (...names) => names.map((n) => `vault/${n}.md`);
const marks = (app) => {
  const u = app.appFile('ui-state.json');
  return { favorites: u.favorites, locked: u.locked, recent: u.recent };
};
// 保存は少し遅れて届くので、同じになるまで待つ。ならなければ、違いを出して落とす
async function savedAs(app, want) {
  await waitUntil(() => JSON.stringify(marks(app)) === JSON.stringify(want)).catch(() => {});
  assert.deepEqual(marks(app), want);
}

describe('メモに付く印', () => {
  it('（jade-rs）メモの名前を変えても、お気に入り・閲覧専用・最近開いたの印が、並びのまま新しい名前に付く', () =>
    withApp({ files, uiState: { favorites: v('乙', '甲', '箱/丙'), locked: v('甲', '箱/丙'), recent: v('箱/丙', '甲') } }, async (app) => {
      await app.openMemo('甲', 'vault/甲.md');
      await app.command('このメモの名前を変更');
      await app.key('Ctrl+A');
      await app.type('新甲');
      await app.key('Enter');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/新甲.md'), { message: '名前が変わる' });
      await savedAs(app, { favorites: v('乙', '新甲', '箱/丙'), locked: v('新甲', '箱/丙'), recent: v('新甲', '箱/丙') });
      assert.equal((await app.state()).doc.locked, true, '開いているタブの閲覧専用が外れた');
    }));

  it('（jade-rs）フォルダの名前を変えると、中のメモの印だけが付け替わり、名前の頭が同じ別のフォルダは変わらない', () =>
    withApp({ files, uiState: { favorites: v('箱2/丁', '箱/丙'), locked: v('箱/丙', '箱2/丁'), recent: v('箱2/丁', '箱/丙') } }, async (app) => {
      await app.waitFor((s) => s.memos.length === 4);
      await app.rightClick('row:dir:vault/箱');
      await app.click('menu:名前を変更');
      await app.waitFor((s) => s.tree_input, { message: '名前を変える欄' });
      await app.key('Ctrl+A');
      await app.type('改箱');
      await app.key('Enter');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/改箱/丙.md'), { message: 'フォルダの名前が変わる' });
      await savedAs(app, { favorites: v('箱2/丁', '改箱/丙'), locked: v('改箱/丙', '箱2/丁').sort(), recent: v('箱2/丁', '改箱/丙') });
    }));
});
