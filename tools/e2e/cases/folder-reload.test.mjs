// フォルダの右クリックの「再読み込み」（jade-rs だけ。Electron 版には無い）。
//   Box Drive が後から足したファイルは、変更の知らせ（フォルダの監視）が来ないことがあり、窓を切り替えるまで一覧に出なかった。
//   JADE_E2E_NO_WATCH=1 で監視を止め、変更の知らせが来ない場所を作る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const RELOADED = (name) => `「${name}」を読み直しました`;
const titles = (s) => s.memos.map((m) => m.title);

async function pressReload(app, row) {
  await app.rightClick(row);
  await app.waitFor((s) => s.targets['menu:再読み込み'], { message: `${row} の右クリックに「再読み込み」がありません` });
  await app.click('menu:再読み込み');
}

describe('（jade-rs）フォルダの右クリックの再読み込み', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '前から.md': '前から\n', '別.md': '別\n', 'sub/中.md': '中\n' },
      env: { JADE_E2E_NO_WATCH: '1' },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）監視が止まっていると、ほかのアプリで足したメモは、待っても一覧に出ない', async () => {
    app.write('sub/足した.md', '足した本文\n');
    await app.holds((s) => !titles(s).includes(X('足した', '前から')), { ms: 1500, message: '監視が止まっていません（足したメモが勝手に出た）' });
  });

  it('（jade-rs）フォルダの行の右クリックの「再読み込み」で、足したメモが一覧に出て、読み直したと知らせる', async () => {
    await pressReload(app, 'row:dir:vault/sub');
    await app.waitFor((s) => titles(s).includes(X('足した', '無いメモ')), { message: '再読み込みしても、足したメモが一覧に出ません' });
    const s = await app.waitFor((s) => s.notices.includes(RELOADED('sub')), { message: '読み直したお知らせが出ません' });
    // 変わっていないメモ（3 件）は読み直さない。読んだのは足した 1 件だけ
    assert.equal(s.watch.last_reread, X(1, 4), '変わっていないメモの中身まで読み直した');
  });

  it('（jade-rs）ルートの行の右クリックの「再読み込み」でも、足したメモが一覧に出て、読み直したと知らせる', async () => {
    app.write('ルートに足した.md', 'ルート\n');
    await app.holds((s) => !titles(s).includes('ルートに足した'), { ms: 800, message: '監視が止まっていません' });
    await pressReload(app, 'row:dir:vault');
    await app.waitFor((s) => titles(s).includes(X('ルートに足した', '無いメモ')), { message: '再読み込みしても、足したメモが一覧に出ません' });
    const s = await app.waitFor((s) => s.notices.includes(RELOADED('vault')), { message: '読み直したお知らせが出ません' });
    assert.equal(s.watch.last_reread, X(1, 5), '変わっていないメモの中身まで読み直した');
  });
});

describe('（jade-rs）再読み込みのお知らせは、押した後に始まった読み直しが終わってから出す', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '前から.md': '前から\n', 'sub/中.md': '中\n' },
      // 読み終えた結果を当てるのを遅らせて、読み直しの最中に 2 回目を押す
      env: { JADE_E2E_NO_WATCH: '1', JADE_E2E_SLOW_APPLY_MS: '3000' },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）読み直しの最中に押したら、押す前に始まっていた読み直しが終わっても、知らせない', async () => {
    await pressReload(app, 'row:dir:vault/sub');
    // 1 回目の結果を当てるのを待っている間に、メモを足して、もう一度押す（この読み直しは 1 回目の後に始まる）
    await app.waitFor((s) => s.watch.reloading, { message: '読み直しが始まりません' });
    const before = (await app.state()).watch.load_seq;
    app.write('途中で足した.md', '途中\n');
    await pressReload(app, 'row:dir:vault');
    // 1 回目が終わった時点では、足したメモはまだ一覧に無く、知らせも出ていない
    const mid = await app.waitFor((s) => s.watch.load_done >= before, { message: '1 回目の読み直しが終わりません' });
    assert.ok(!titles(mid).includes('途中で足した'), '1 回目の結果に、後から足したメモが入っている（待ちが足りない）');
    assert.deepEqual(mid.notices.filter((t) => t.includes('読み直しました')), X([], [RELOADED('vault')]), '押す前に始まっていた読み直しの結果で、読み直したと知らせた');
    // 押した後に始まった読み直しが終わると、メモが出て、知らせが出る
    const s = await app.waitFor((s) => s.notices.includes(RELOADED('vault')), { timeout: 10000, message: '読み直したお知らせが出ません' });
    assert.ok(s.watch.load_done > before, '押した後に始まった読み直しが終わる前に知らせた');
    assert.ok(titles(s).includes('途中で足した'), '知らせたのに、足したメモが一覧に出ていない');
  });
});
