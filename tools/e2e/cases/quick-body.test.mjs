// Ctrl+P の窓で、名前と本文をまとめて探す。開いたメモがツリーで見える。保存のお知らせの帯を出さない（2026-12-22。Electron 版には無い動き）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil, withApp } from '../lib.mjs';

const FILES = {
  '00 手順/バックアップの確認.md': '週に 1 回見る。\n',
  '00 手順/作業.md': '# 作業\n\n1 行目\n\n設定を変える前に、必ずバックアップを取る。\n',
  '01 雑記/日記.md': 'バックアップの話を聞いた。\n',
  '01 雑記/別.md': '関係のないメモ。\n',
};
for (let i = 0; i < 60; i++) FILES[`01 雑記/埋め ${String(i).padStart(2, '0')}.md`] = '本文\n';

const search = async (app, text) => {
  await app.key('Ctrl+P');
  await app.waitFor((s) => s.focus === 'quick', { message: '検索の窓が開かない' });
  await app.type(text);
  return (await app.waitFor((s) => s.quick === text, { message: '語が入らない' })).palette.items.map((i) => i.t);
};

describe('（jade-rs）検索の窓', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES, uiState: { favorites: ['vault/01 雑記/別.md'] } });
  });
  after(() => app?.kill());

  it('（jade-rs）サイドバーの「検索」を押すと窓が開き、名前の合うメモが先頭、本文に語があるメモが後ろに並ぶ', async () => {
    await app.click('#search-open');
    await app.waitFor((s) => s.focus === 'quick', { message: '検索の行を押しても窓が開かない' });
    await app.key('Escape');
    const got = await search(app, 'バックアップ');
    assert.equal(got[0], 'バックアップの確認');
    assert.deepEqual(got.slice(1).sort(), ['作業', '日記']);
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: '窓が閉じない' });
  });

  it('（jade-rs）本文で当たったメモを選ぶと、その行へ移り、ツリーの畳んだフォルダが開いて、そのメモの行が見える', async () => {
    await app.click('row:dir:vault/00 手順');
    await app.waitFor((s) => !s.rows.includes('memo:vault/00 手順/作業.md'), { message: 'フォルダが畳まれない' });
    const got = await search(app, 'バックアップ');
    await app.key('Down', got.indexOf('作業'));
    await app.key('Enter');
    const s = await app.waitFor((s) => s.doc?.title === '作業', { message: '本文で当たったメモが開かない' });
    assert.equal(s.doc.text.slice(0, s.doc.selection[1]).split('\n').length, 5, 'カーソルが、語のある 5 行目に無い');
    await waitUntil(() => app.shown('row:memo:vault/00 手順/作業.md'), { message: '開いたメモの行がツリーに見えない' });
  });

  it('（jade-rs）お気に入りから開いても、一覧は動かない', async () => {
    await app.scroll('#list-box', -100000);
    const fav = (await app.elements('fav-')).find((e) => /^fav-\d+$/.test(e.id) && e.visible);
    assert.ok(fav, 'お気に入りの行が無い（テストの前提）');
    await app.click(`#${fav.id}`);
    await app.waitFor((s) => s.doc?.title === '別', { message: 'お気に入りのメモが開かない' });
    await app.send('frame');
    assert.deepEqual((await app.elements(fav.id))[0]?.bounds, fav.bounds, '押したお気に入りの行が動いた');
  });

  it('（jade-rs）名前の合うメモが無くても Enter では作らず、Ctrl+Enter で、その名前のメモを作って開く', async () => {
    assert.deepEqual(await search(app, '新しい案'), []);
    await app.key('Enter');
    assert.equal(app.exists('01 雑記/新しい案.md'), false, 'Enter でメモができた');
    await app.key('Ctrl+Enter');
    await app.waitFor((s) => s.doc?.title === '新しい案', { message: 'Ctrl+Enter でメモが開かない' });
    assert.ok(app.exists('01 雑記/新しい案.md'));
  });

  it('（jade-rs）保存しても、お知らせの帯は出さない（右下に出る）', async () => {
    const before = (await app.state()).notices.length;
    await app.type('書いた');
    await app.key('Ctrl+S');
    await app.waitFor((s) => /^保存しました/.test(s.files.save ?? ''), { message: '右下に「保存しました」が出ない' });
    assert.equal((await app.state()).notices.length, before);
  });

  it('（jade-rs）幕を押すと窓が閉じ、本文にフォーカスが戻る', async () => {
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.focus === 'quick', { message: '検索の窓が開かない' });
    await app.clickAt(60, 700);
    await app.waitFor((s) => s.quick === null && s.focus === 'editor', { message: '幕を押しても閉じないか、本文に戻らない' });
  });
});

describe('（jade-rs）検索の窓（レビューで見つけた不具合）', () => {
  // 位置は保存した本文から求めるので、未保存の編集で本文がずれていると、字の途中に当たって落ちた（2026-12-22）
  const FILE = { 'a.md': 'aaa\n# 目印\n本文\n' };
  const dirty = async (app) => {
    await app.openMemo('a');
    await app.key('Ctrl+Home');
    await app.type('ああああああ');
    await app.waitFor((s) => s.doc?.dirty, { message: '未保存にならない（前提）' });
  };
  const lineOf = (s) => s.doc.text.slice(0, s.doc.selection[1]).split('\n').length;

  it('（jade-rs）未保存の編集があるメモを本文の結果から開いても落ちず、語のある行へ移る', () =>
    withApp({ files: FILE }, async (app) => {
      await dirty(app);
      await search(app, '目印');
      await app.key('Enter');
      const s = await app.waitFor((s) => s.quick === null && s.focus === 'editor', { message: '本文の結果から開かない' });
      assert.equal(lineOf(s), 2, '語のある行に移っていない');
    }));

  it('（jade-rs）未保存の編集があるメモを「#」の見出しから開いても落ちない', () =>
    withApp({ files: FILE }, async (app) => {
      await dirty(app);
      await app.key('Ctrl+P');
      await app.type('#目印');
      await app.waitFor((s) => s.quick === '#目印');
      await app.key('Enter');
      await app.waitFor((s) => s.quick === null && s.focus === 'editor', { message: '見出しから開かない' });
    }));

  it('（jade-rs）未保存の編集があるメモを、絞り込んだ一覧の結果の行から開いても落ちない', () =>
    withApp({ files: FILE }, async (app) => {
      await dirty(app);
      await app.openFilter();
      await app.type('目印');
      await app.waitFor((s) => s.search === '目印' && s.rows.length === 1, { message: '一覧が絞られない' });
      const [r] = [await app.target('row:memo:vault/a.md')];
      await app.clickAt(r.x + 60, r.y + r.h * 0.5);
      await app.send('frame');
      await app.state();
    }));

  // 名前で当たったメモを 12 件で切り、残りを本文の側でも除いていた
  it('（jade-rs）本文の結果があっても、名前で当たったメモは全部出る', () => {
    const files = { '雑談.md': '会議の話\n' };
    for (let i = 0; i < 30; i++) files[`会議 ${String(i).padStart(2, '0')}.md`] = 'x\n';
    return withApp({ files }, async (app) => {
      const got = await search(app, '会議');
      assert.equal(got.filter((t) => t.startsWith('会議 ')).length, 30);
      assert.equal(got.at(-1), '雑談');
    });
  });

  // 本文を真ん中に寄せたので、広い窓では左右に大きな余白ができる
  it('（jade-rs）本文の左右の余白を押すと、その高さの行の頭・終わりにカーソルが入る', () =>
    withApp({ files: { 'a.md': '一行目\n二行目の文\n三行目\n' } }, async (app) => {
      await app.resize(1900, 900);
      await app.openMemo('a');
      await app.send('frame');
      const ln = await app.target('#ln-1');
      const paper = await app.target('#page-sb');
      await app.clickAt(paper.x + paper.w - 40, ln.y + ln.h / 2);
      await app.waitFor((s) => s.doc.selection[1] === '一行目\n二行目の文'.length, { message: '右の余白を押しても、行の終わりに入らない' });
      await app.clickAt(paper.x + 40, ln.y + ln.h / 2);
      await app.waitFor((s) => s.doc.selection[1] === '一行目\n'.length, { message: '左の余白を押しても、行の頭に入らない' });
    }));
});
