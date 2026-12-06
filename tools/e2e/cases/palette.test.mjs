// Electron 版の test/e2e/palette.test.js を書き起こしたもの。コマンドパレットの最近使ったコマンド
//   何も打たずに開いたとき（「>」だけ）は、最近実行したコマンドを新しい順に先頭に出し、その後ろにいつもの並びを続ける。
//   文字を打って絞り込んだときは、最近使ったかに関係なく、いつもの並び。再起動しても残る。今は使えないコマンドは出さない
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

describe('コマンドパレットの最近使ったコマンド', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモA.md': '# メモA\n\n本文\n' } });
    await app.openMemo('メモA');
  });
  after(() => app?.kill());

  // パレットを「>」+ q で開き、候補（{ t: コマンド名, recent: 「最近使った」が添えてあるか }）を集めて閉じる
  async function items(q = '') {
    await app.key('Ctrl+Shift+P');
    await app.waitFor((s) => s.palette, { message: 'パレットが開きません' });
    if (q) await app.type(q);
    const s = await app.waitFor((s) => s.quick === `>${q}`, { message: '入力が入りません' });
    await app.key('Escape');
    return s.palette.items;
  }
  const names = (list) => list.map((i) => i.t);
  const recentNames = (list) => list.filter((i) => i.recent).map((i) => i.t);
  // ペインの数（Electron 版の window.__km.state.panes.length）
  const panes = () => app.area('palette', 'panes');
  const waitPanes = (n, message) => waitUntil(async () => (await panes()) === n, { message });

  it('使った記録が無ければ、いつもの並びのまま（「最近使った」は付かない）', async () => {
    const list = await items();
    assert.equal(list[0].t, X('共有モードを開始（ウェブ会議の画面共有向け）', 'サイドバーの開閉'));
    assert.deepEqual(recentNames(list), []);
  });

  it('何も打たずに開くと、最近実行したコマンドを新しい順に先頭に出し、同じコマンドを 2 回出さない', async () => {
    await app.command('情報パネル');
    await app.command('サイドバーの開閉');
    await app.command('サイドバーの開閉'); // 同じコマンドをもう一度（並びの先頭のまま、2 つにならない）
    const list = await items();
    assert.deepEqual(names(list).slice(0, 2), X(['サイドバーの開閉', '情報パネル（アウトライン・バックリンク・タグ）の開閉'], ['情報パネル（アウトライン・バックリンク・タグ）の開閉', 'サイドバーの開閉']));
    assert.deepEqual(recentNames(list), names(list).slice(0, 2));
    assert.equal(names(list)[2], '共有モードを開始（ウェブ会議の画面共有向け）', '最近の分の後ろは、いつもの並び');
    assert.equal(new Set(names(list)).size, list.length, '同じコマンドが 2 回出ています');
  });

  it('文字を打って絞り込んだときは、最近使ったかに関係なく、いつもの並び', async () => {
    const list = await items('開閉');
    // いつもの並びでは、情報パネルがサイドバーより先（最近使った順なら逆になる）
    assert.deepEqual(names(list), X(['情報パネル（アウトライン・バックリンク・タグ）の開閉', 'サイドバーの開閉'], ['サイドバーの開閉', '情報パネル（アウトライン・バックリンク・タグ）の開閉']));
    assert.deepEqual(recentNames(list), []);
  });

  it('語を打ったときだけ出す項目（テーマごと）は、最近使っても何も打たずには出さない（まとめた項目は出す）', async () => {
    await app.command('テーマを選ぶ'); // 「>テーマ: 」で開き直すので、閉じる
    await app.waitFor((s) => s.quick === '>テーマ: ', { message: '「>テーマ: 」で開き直しません' });
    await app.key('Escape');
    await app.command('テーマ: Jade');
    await app.command('テーマ: Light');
    await app.command('テーマ: Dark'); // 既定のテーマ（Dark）に戻す
    const list = await items();
    assert.ok(!names(list).some((n) => n.startsWith('テーマ: ')), 'テーマごとの項目が出ています');
    // テーマごとの項目は覚えない（出ない項目が 5 件の枠を使い、前に使ったコマンドを押し出さないように）
    assert.deepEqual(recentNames(list), X(['テーマを選ぶ…', 'サイドバーの開閉', '情報パネル（アウトライン・バックリンク・タグ）の開閉'], ['テーマを選ぶ…', 'サイドバーの開閉']));
  });

  it('名前が入れ替わるコマンド（記号の表示の切り替え）は、入れ替わった後の名前で最近の分に出す', async () => {
    await app.command('Markdown の記号を常に表示する');
    const list = await items();
    assert.equal(list[0].t, X('Markdown の記号をカーソルの所だけ表示する', 'Markdown の記号を常に表示する'));
    assert.ok(list[0].recent);
    await app.command('Markdown の記号をカーソルの所だけ表示する'); // 元に戻す
  });

  it('今は使えないコマンドは、最近使ったものでも出さない', async () => {
    await app.command('画面を右に分割');
    await waitPanes(2, '分割されません');
    let list = await items();
    assert.ok(!names(list).includes('画面を右に分割'), '分割中に「画面を右に分割」が出ています');
    await app.command('分割を閉じる');
    await waitPanes(1, '分割が閉じません');
    list = await items();
    assert.ok(!names(list).includes('分割を閉じる'), '分割していないのに「分割を閉じる」が出ています');
    // 期待を外すのは分割を閉じた後（-Break で落ちても、続くケースが分割のまま始まらないように）
    assert.ok(X(recentNames(list).includes('画面を右に分割'), !recentNames(list).includes('画面を右に分割')), '使えるようになったら、また最近の分に出る');
  });

  it('共有モード中は、共有中に使えるコマンドだけを最近の分に出す', async () => {
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    // 落ちても（-Break など）共有モードを終えてから次へ進む（Electron 版は確かめの後に終える）
    try {
      const list = await items();
      assert.ok(!names(list).includes('サイドバーの開閉'), '共有中に使えないコマンドが出ています');
      // 最近の 5 件（分割を閉じる・画面を右に分割・記号の表示・テーマを選ぶ…・サイドバーの開閉）のうち、共有中に使えるのは「テーマを選ぶ…」だけ
      assert.deepEqual(recentNames(list), X(['テーマを選ぶ…'], []));
    } finally {
      await app.key('F5');
      await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    }
  });

  it('再起動しても、最近使ったコマンドは残る（ui-state.json）', async () => {
    const before = recentNames(await items());
    assert.ok(before.length >= 3);
    await app.restart();
    assert.deepEqual(recentNames(await items()), X(before, before.slice(1)));
    // Electron 版の app.errors（画面側のエラー）にあたるもの: jade-rs のエラーの記録（APPDATA\jade-gpui\logs\errors.log。errlog.rs）
    const log = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
    assert.equal(existsSync(log) ? readFileSync(log, 'utf8') : '', '', 'エラーが記録されています');
  });
});
