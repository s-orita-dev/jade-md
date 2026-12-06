// （jade-rs）フォーカスの置き場所の約束: フォーカスは、いつも見えている物にある。無ければ本文か、ホーム（アプリ全体）に置く。
//   見えない物（隠したサイドバーの検索の欄など）に残ると、キーの行き先が無くなり、Ctrl+P・Ctrl+Shift+P などが効かなくなる（R99）。
//   Electron 版は、隠した欄（display: none）にはフォーカスが入らないので、この形の不具合が起きない
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

describe('フォーカスの置き場所', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '本文\n', '別.md': '別の本文\n' } });
  });
  after(() => app?.kill());

  // Ctrl+P（メモを開く）と Ctrl+Shift+P（コマンド）の欄が開くこと。開いたら Escape で閉じる
  async function paletteOpens(when) {
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.quick !== null, { timeout: 2000, message: `${when}: Ctrl+P の欄が開きません（フォーカス: ${(await app.state()).focus}）` });
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: `${when}: Ctrl+P の欄が閉じません` });
    await app.key('Ctrl+Shift+P');
    await app.waitFor((s) => s.quick !== null, { timeout: 2000, message: `${when}: Ctrl+Shift+P の欄が開きません` });
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: `${when}: Ctrl+Shift+P の欄が閉じません` });
  }

  // サイドバーが隠れているのに、フォーカスが検索の欄（サイドバーの中）にある、を見張る
  async function notInHiddenSearch(when) {
    const s = await app.state();
    assert.notEqual(s.focus, X('search', 'other'), `${when}: 隠れたサイドバーの検索の欄にフォーカスがある`);
  }

  it('（jade-rs）検索の欄を使った後にサイドバーを隠しても、Ctrl+P の欄が開く', async () => {
    await app.click('#search-field');
    await app.waitFor((s) => s.focus === 'search', { message: '検索の欄にフォーカスが入りません' });
    await app.key('Ctrl+Shift+B');
    await notInHiddenSearch('検索の欄からサイドバーを隠した後');
    await paletteOpens('検索の欄からサイドバーを隠した後');
    await app.key('Ctrl+Shift+B');
  });

  it('（jade-rs）サイドバーを隠して再起動しても、Ctrl+P の欄が開く', async () => {
    await app.openMemo('メモ');
    await app.waitFor((s) => s.doc?.title === 'メモ', { message: 'メモを開けません' });
    await app.key('Ctrl+Shift+B');
    await app.restart();
    await app.waitFor((s) => s.ready && s.doc?.title === 'メモ', { message: '再起動の後にメモが開き直されません' });
    await notInHiddenSearch('再起動の後');
    await paletteOpens('サイドバーを隠して再起動した後');
  });

  it('（jade-rs）メモを開かずにサイドバーを隠して再起動しても、Ctrl+P の欄が開く', async () => {
    // 前のケースの続き（サイドバーは隠れたまま）。タブを閉じるボタンで全部閉じて、ホームで再起動する
    await app.click('#tab-close-l-0');
    await app.waitFor((s) => s.doc === null, { message: 'タブを閉じられません' });
    await app.restart();
    await app.waitFor((s) => s.ready, { message: '再起動の後に読み込みが終わりません' });
    await notInHiddenSearch('ホームで再起動の後');
    await paletteOpens('ホームでサイドバーを隠して再起動した後');
    // 次のケースのため、サイドバーを出しておく
    await app.key('Ctrl+Shift+B');
  });

  // 同じ形の穴を探す: 見えている物を隠す・閉じる操作の後も、キーが効く
  it('（jade-rs）検索の欄にフォーカスがあるまま共有モードを始めても、Ctrl+P の欄が開く', async () => {
    await app.openMemo('メモ');
    await app.click('#search-field');
    await app.waitFor((s) => s.focus === 'search', { message: '検索の欄にフォーカスが入りません' });
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    await notInHiddenSearch('共有モードを始めた後');
    await paletteOpens('検索の欄から共有モードを始めた後');
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
  });

  it('（jade-rs）検索の欄から設定を開いて閉じても、Ctrl+P の欄が開く', async () => {
    await app.click('#search-field');
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.settings, { message: '設定が開きません' });
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
    await paletteOpens('設定を閉じた後');
  });

  it('（jade-rs）情報パネルを隠しても、分割を閉じても、タブを全部閉じても、Ctrl+P の欄が開く', async () => {
    await app.openMemo('メモ');
    await app.key('Ctrl+Shift+O');
    await paletteOpens('情報パネルを隠した後');
    await app.key('Ctrl+Shift+O');
    await app.command('画面を右に分割');
    await app.waitFor((s) => s.share?.split === true, { message: '分割できません' });
    await app.command('分割を閉じる');
    await paletteOpens('分割を閉じた後');
    while ((await app.state()).doc) {
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.modal === null && !s.ask, { message: 'タブを閉じる途中で止まりました' });
    }
    await paletteOpens('タブを全部閉じた後');
  });

  it('（jade-rs）メモを開いていないとき、サイドバーを隠していても、Ctrl+F でサイドバーを開いて検索の欄に置く', async () => {
    // 前のケースの続き（タブを全部閉じた）。Electron 版の app.js 52 行は、メモを開いていなければ focusSearch（サイドバーを開いて置く）
    await app.waitFor((s) => s.doc === null, { message: 'メモを開いたままです' });
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => s.sidebar?.shown === false, { message: 'サイドバーが隠れません' });
    await app.key('Ctrl+F');
    await app.waitFor((s) => s.sidebar?.shown === X(true, 'x') && s.focus === 'search', { timeout: 2000, message: 'Ctrl+F でサイドバーが開かない、または検索の欄にフォーカスが無い' });
  });
});