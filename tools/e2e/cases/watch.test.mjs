// Electron 版の test/e2e/watch.test.js を書き起こしたもの。ほかのアプリでの変更を拾う（起動時に読めなかったルートの監視）
import assert from 'node:assert/strict';
import { renameSync, existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

describe('起動時に読めなかったルートの監視', () => {
  let app;
  let away;
  before(async () => {
    app = await App.launch({
      files: { '前から.md': '前からあるメモ\n' },
      // 起動する前に、ルートのフォルダを別の名前にして、起動時には無い状態にする
      beforeStart: (a) => {
        away = a.vault + '-away';
        renameSync(a.vault, away);
      },
    });
  });
  after(() => app?.kill());

  const titles = async () => (await app.state()).memos.map((m) => m.title).sort();

  it(
    '起動時にルートが無くても、あとで読めるようになれば、ほかのアプリで足したメモが一覧に出る',
    async () => {
      assert.deepEqual(await titles(), [], '無いルートのメモが出ている');
      // ルートが読めるようになる（つながる）
      renameSync(away, app.vault);
      // ほかのアプリでメモを足す（ウィンドウには戻らない）
      app.write('足した.md', '足した本文\n');
      // 監視を始め直すまでの間隔（Electron 版の WATCH_RETRY）より長く待つ
      await app.waitFor((s) => s.memos.some((m) => m.title === X('足した', '足していない')), { timeout: EXTERNAL_TIMEOUT, message: 'ほかのアプリで足したメモが一覧に出ません' });
      assert.deepEqual(await titles(), ['前から', '足した']);
    },
  );

  it(
    'つながったあとは、ふだんと同じく、ほかのアプリでの変更をすぐ拾う',
    async () => {
      app.write('もう1つ.md', 'もう1つの本文\n');
      await app.waitFor((s) => s.memos.some((m) => m.title === X('もう1つ', '無いメモ')), { timeout: EXTERNAL_TIMEOUT, message: '監視が効いていません' });
    },
  );

  it('画面側でエラーが出ていない。起動時にルートが無かったことを、エラーとして記録しない（つながっていないのは、ふつうに起きるため）', () => {
    // jade-rs のエラーの記録は APPDATA\jade-gpui\logs\errors.log（errlog.rs）
    const log = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
    const text = existsSync(log) ? readFileSync(log, 'utf8') : '';
    assert.ok(!text.includes(X('監視', '')), `監視できなかったことをエラーとして記録した:\n${text}`);
  });
});

// 2026-11-30: ルートを全部外しても、古い監視の始め直し（5 秒ごと）が止まらず、外したルートを確かめ続けた
//   （現れると、監視を始めて読み直した）。全部外したら、監視をやめる
describe('（jade-rs）読めなかったルートを外したときの監視', () => {
  let app;
  let away;
  before(async () => {
    app = await App.launch({
      files: { '前から.md': '前からあるメモ\n' },
      beforeStart: (a) => {
        away = a.vault + '-away';
        renameSync(a.vault, away);
      },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）起動時に読めなかったルートを外して全部無くすと、そのルートの監視の始め直しをやめる', async () => {
    const s = await app.waitFor((s) => s.watch.missing?.length === 1, { message: '読めなかったルートの始め直しを待っていません' });
    await app.area('watch', 'remove_root', { name: s.watch.missing[0] });
    await app.waitFor((s) => s.watch.missing === X(null, 'まだ待つ'), { message: '外したルートの監視の始め直しが残っています' });
  });
});
