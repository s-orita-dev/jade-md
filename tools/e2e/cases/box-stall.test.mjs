// 右クリックのメニュー・コマンドパレットを開くときに、Box Drive の同期フォルダの場所（sync_root_folder.txt）を画面のスレッドで
//   読まない（R175）。開くたびに、そのファイルの更新時刻を画面のスレッドで見ていた（box_link.rs の is_in_box → box_root）。
//   ディスクが混んでいると（保存を裏で書いている間など）、その 1 回が 50〜360ms 待ち、メニューが遅れて出た。
//   JADE_E2E_SLOW_DISK_MS で、Box の場所を読むたびに 300ms 待つよう見せかけて確かめる（slow_io.rs）。
//   場所は裏で読んで覚えておくので、Box Drive を後から入れた・同期フォルダを変えた・消したときに、覚えた値が古いまま残らないことも確かめる
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

// 画面のスレッドが 1 回でふさがってよい長さの上限（delete-stall.test.mjs と同じ。人が「押してすぐ応えた」と感じる長さの目安）
const LIMIT_MS = 100;
const SLOW_MS = 300;
const TRIES = 3;

// 右クリックのメニューの項目（上から順。viewer.test.mjs と同じ）
const menuOf = (s) =>
  Object.entries(s.targets)
    .filter(([k]) => k.startsWith('menu:'))
    .sort((a, b) => a[1][1] - b[1][1])
    .map(([k]) => k.slice('menu:'.length));

// 偽の Box Drive のデータの場所（同期フォルダの場所のファイルを置く・消すのは、各ケースが行う）
const boxData = (a) => join(a.dir, 'boxdata');
const rootFile = (a) => join(boxData(a), 'shell', 'sync_root_folder.txt');
// 同期フォルダを、ルートを置くフォルダ（vault の 1 つ上。lib.mjs は roots\vault に置く）にする
function installBox(a, root = join(a.dir, 'roots')) {
  mkdirSync(join(boxData(a), 'shell'), { recursive: true });
  writeFileSync(rootFile(a), root);
}

async function launch(withBox) {
  return App.launch({
    files: { 'メモ.md': '# メモ\n本文\n' },
    env: { JADE_E2E_SLOW_DISK_MS: String(SLOW_MS) },
    beforeStart(a) {
      mkdirSync(boxData(a), { recursive: true });
      a.env.JADE_TEST_BOX_DATA = boxData(a);
      if (withBox) installBox(a);
    },
  });
}

// メモの右クリックのメニューを開いて閉じる。戻り値: 項目・開くまでの画面のスレッドの止まりの最大（ms）
async function memoMenu(app) {
  await app.stall();
  await app.rightClick('row:memo:vault/メモ.md');
  const s = await app.waitFor((s) => menuOf(s).length > 0, { message: '右クリックのメニューが出ません' });
  const ms = await app.stall();
  await app.key('Escape');
  await app.waitFor((s) => menuOf(s).length === 0, { message: 'メニューが閉じません' });
  return { labels: menuOf(s), ms };
}

// 同じ操作を TRIES 回行い、止まりの一番短いものが上限に収まるか（混み具合の揺れでは落ちず、待つ不具合では毎回 SLOW_MS より長く止まる）
async function assertNoStall(what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) all.push(await fn());
  const best = Math.min(...all);
  assert.ok(best < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

const BOX_ITEMS = ['Box.com で表示', 'Box のリンクをコピー'];
const hasBox = (labels) => BOX_ITEMS.every((l) => labels.includes(l));

describe('Box Drive の場所を、画面のスレッドで読まない', () => {
  let app;
  before(async () => {
    app = await launch(true);
    await app.target('row:memo:vault/メモ.md');
  });
  after(() => app?.kill());

  it('（jade-rs）メモの右クリックのメニューを開いても、画面が止まらない（Box の項目は出る）', async () => {
    // 起動の直後は、裏で場所を読み終えるまで、Box の項目が出ないことがある
    await waitUntil(async () => hasBox((await memoMenu(app)).labels), { timeout: 10000, message: 'Box Drive の中のメモに、Box の項目が出ません' });
    await assertNoStall('右クリックのメニューを開くの', async () => (await memoMenu(app)).ms);
  });

  it('（jade-rs）コマンドパレット（Ctrl+Shift+P）を開いても、画面が止まらない', async () => {
    await app.area('core', 'open', { file: 'vault/メモ.md' });
    await assertNoStall('コマンドパレットを開くの', async () => {
      await app.stall();
      await app.key('Ctrl+Shift+P');
      await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開きません' });
      const ms = await app.stall();
      await app.key('Escape');
      await app.waitFor((s) => s.quick === null, { message: 'コマンドパレットが閉じません' });
      return ms;
    });
  });

  it('（jade-rs）E2E の状態を読んでも、画面が止まらない（viewer の段の box）', async () => {
    await assertNoStall('状態を読むの', async () => {
      await app.stall();
      const s = await app.state();
      assert.deepEqual(s.viewer.box, [true]);
      return app.stall();
    });
  });
});

describe('覚えた Box Drive の場所が、古いまま残らない', () => {
  let app;
  before(async () => {
    app = await launch(false);
    await app.target('row:memo:vault/メモ.md');
  });
  after(() => app?.kill());

  // メニューを開き直しながら、Box の項目が出る・消えるのを待つ（場所は裏で読み直すので、変えた直後の 1 回は前の値のことがある）
  const until = (want, message) => waitUntil(async () => hasBox((await memoMenu(app)).labels) === want, { timeout: 10000, message });

  it('（jade-rs）起動の後に Box Drive を入れたら、Box の項目が出る', async () => {
    assert.equal(hasBox((await memoMenu(app)).labels), false, 'Box Drive が無いのに、Box の項目が出ています');
    installBox(app);
    await until(true, 'Box Drive を入れた後も、Box の項目が出ません');
  });

  it('（jade-rs）同期フォルダを別の場所に変えたら、Box の項目が消え、戻したら出る', async () => {
    installBox(app, join(app.dir, 'ほかの場所'));
    await until(false, '同期フォルダの外になったのに、Box の項目が残っています');
    installBox(app);
    await until(true, '同期フォルダを戻しても、Box の項目が出ません');
  });

  it('（jade-rs）Box Drive を外したら（場所のファイルが消えたら）、Box の項目が消える', async () => {
    rmSync(rootFile(app));
    await until(false, '場所のファイルが消えたのに、Box の項目が残っています');
  });
});
