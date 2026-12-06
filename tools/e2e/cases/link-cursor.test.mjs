// 本文のリンクの上のポインター（R130）。Electron 版は、クリックで開ける所（data-href・data-wiki。style.css 598 行）だけが指の形:
//   Markdown のリンク・[[メモ]] は記号を隠しているとき（livepreview.js 208〜225 行・wikilink.js 40〜60 行）、
//   本文に書いた URL・ファイルの場所は、カーソルの行でなければ（記号を常に見せる設定でも。livepreview.js 345 行・wikilink.js 66 行）。
//   ここで見るのは、アプリが頼むポインターの形（状態の pointer.cursor）。OS が実際に出す形が、マウスを止めたときに 1 つ前の
//   形のままになる不具合（GPUI の Windows の窓）は、隠した窓の E2E では見えないので、実機の画面で確かめる（verify の
//   features/link-cursor.md。drive.ps1 の cursor の手）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const DOC = ['# リンク', '', 'Markdown [例のサイト](https://example.com) の行', '', 'メモへ [[別のメモ]] の行', '', '生の URL https://example.com/path の行', '', 'タグ #話題 の行', '', '最後の行', ''].join('\n');
const files = { 'リンク.md': DOC, '別のメモ.md': '# 別のメモ\n' };

async function cursorAt(app, x, y) {
  await app.send('mouse', { kind: 'move', x, y });
  return (await app.state()).pointer.cursor;
}
async function cursorOnText(app, text) {
  const from = DOC.indexOf(text);
  assert.ok(from >= 0, `本文に「${text}」がありません`);
  const a = await app.point(from);
  const b = await app.point(from + text.length);
  assert.ok(a && b, `「${text}」の位置が分かりません`);
  return cursorAt(app, (a.x + b.x) / 2, a.y + a.h / 2);
}
// カーソルを最後の行に置いた（どのリンクの行もカーソルの行でない）状態で開く
async function ready(app) {
  await app.openMemo('リンク');
  await app.select(DOC.indexOf('最後の行'));
}
const LINKS = { md: '例のサイト', wiki: '別のメモ', url: 'https://example.com/path', tag: '#話題' };
async function cursors(app) {
  const got = {};
  for (const [k, t] of Object.entries(LINKS)) got[k] = await cursorOnText(app, t);
  got.plain = await cursorOnText(app, '最後の行');
  return got;
}

describe('本文のリンクの上は、クリックで開けるときに指の形', () => {
  it('（jade-rs）記号を隠しているとき: Markdown のリンク・[[メモ]]・URL・タグの上は指、ふつうの字の上は I ビーム', () =>
    withApp({ files }, async (app) => {
      await ready(app);
      assert.deepEqual(await cursors(app), { md: 'pointer', wiki: 'pointer', url: 'pointer', tag: 'pointer', plain: 'text' });
    }));

  it('（jade-rs）記号を常に見せる設定: 本文に書いた URL だけが指（Markdown のリンク・[[メモ]] は Ctrl+クリックで開く）', () =>
    withApp({ files, prefs: { alwaysShowMarks: true } }, async (app) => {
      await ready(app);
      const got = await cursors(app);
      assert.equal(got.url, 'pointer', 'URL');
      assert.equal(got.md, 'text', 'Markdown のリンク');
      assert.equal(got.wiki, 'text', '[[メモ]]');
    }));

  it('（jade-rs）本文に書いた URL を、カーソルの行でなければクリックだけで開き、カーソルの行では I ビームのまま', () =>
    withApp({ files }, async (app) => {
      await ready(app);
      const from = DOC.indexOf(LINKS.url);
      const a = await app.point(from + 4);
      await app.clickAt(a.x, a.y + a.h / 2);
      await app.waitFor(() => app.outside().some((o) => o.kind === 'url' && o.target === LINKS.url), { message: 'URL がブラウザで開かれる' });
      // カーソルの行（記号を見せている行）は、クリックはカーソルを置く。ポインターも I ビーム
      await app.select(from + 2);
      assert.equal(await cursorOnText(app, LINKS.url), 'text');
    }));

  it('（jade-rs）閲覧専用のタブ・分割の両方のペイン・拡大した字でも、URL とリンクの上は指', () =>
    withApp({ files }, async (app) => {
      await ready(app);
      await app.key('Ctrl+Shift+E');
      await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になる' });
      assert.deepEqual(await cursors(app), { md: 'pointer', wiki: 'pointer', url: 'pointer', tag: 'pointer', plain: 'text' }, '閲覧専用');
      await app.key('Ctrl+Shift+E');
      await app.zoom(3);
      assert.deepEqual(await cursors(app), { md: 'pointer', wiki: 'pointer', url: 'pointer', tag: 'pointer', plain: 'text' }, '拡大');
      await app.zoom(0);
      // タブが 1 つだと、分割は空の右のペインを作るだけ（panes.rs の split_tab）。2 つにしてから、リンクのメモを右へ移す
      await app.area('core', 'open', { file: 'vault/別のメモ.md' });
      await app.area('core', 'open', { file: 'vault/リンク.md' });
      await app.waitFor((s) => s.doc?.file === 'vault/リンク.md' && s.tabs.length === 2, { message: 'タブが 2 つ' });
      await app.select(DOC.indexOf('最後の行'));
      await app.key('Ctrl+' + String.fromCharCode(92));
      await app.waitFor((s) => s.other_tabs && !s.active_left, { message: '右に分かれる' });
      await app.select(DOC.indexOf('最後の行'));
      assert.deepEqual(await cursors(app), { md: 'pointer', wiki: 'pointer', url: 'pointer', tag: 'pointer', plain: 'text' }, '右のペイン');
    }));

  it('（jade-rs）字を選んでドラッグしている途中は、リンクの上でも指にならず、離れたら元に戻る', () =>
    withApp({ files }, async (app) => {
      await ready(app);
      const p = await app.point(DOC.indexOf('最後の行'));
      await app.mouse('down', p.x + 2, p.y + p.h / 2);
      const u = await app.point(DOC.indexOf(LINKS.url) + 4);
      await app.mouse('move', u.x, u.y + u.h / 2, { button: 'left' });
      const during = (await app.state()).pointer.cursor;
      await app.mouse('up', u.x, u.y + u.h / 2);
      assert.notEqual(during, 'pointer', 'ドラッグの途中に指になった');
      assert.equal(await cursorOnText(app, LINKS.url), 'text', 'ドラッグで URL の行がカーソルの行になったので I ビーム');
      assert.equal(await cursorOnText(app, LINKS.md), 'pointer');
      assert.equal(await cursorOnText(app, 'の行'), 'text', 'リンクから外れたら I ビームに戻る');
    }));
});
