// Electron 版の test/e2e/home.test.js を書き起こしたもの。ホーム画面（メモを開いていないときに、メモを 1 行ずつ並べる）
//   ・欄（進行中・最近開いたメモ）が、ステータス・開いた記録に付いてくる
//   ・行を押すとメモが開き、タブを閉じるとホームに戻る
//   ・隠したフォルダのメモと、共有モード中のメモ名は出さない
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

const FILES = {
  'ノート/進行中の件.md': '---\nstatus: active\n---\n# 進行中の件\n\n今週中に**見積り**を出す。\n',
  'ノート/ふつうのメモ.md': '# ふつうのメモ\n\n- 箇条書きの 1 行目\n',
  '秘密/顧客A.md': '顧客 A の打ち合わせ\n',
};

// 欄の名前（jade-rs の見出しの文字 → Electron 版の data-home-sec）
const SECTION = { 進行中: 'active', 最近開いたメモ: 'recent', 最近更新したメモ: 'updated' };

// いまのホーム画面: { mode, sections: { 欄: [行のタイトル] } }（描いた行から。areas/home.rs）
async function home(app) {
  const h = (await app.state()).home;
  const sections = {};
  for (const [name, rows] of Object.entries(h.sections)) sections[SECTION[name] ?? name] = rows.map((r) => r.title);
  return { mode: h.mode, sections };
}
async function row(app, title) {
  const h = (await app.state()).home;
  return Object.values(h.sections).flat().find((r) => r.title === title) ?? null;
}

// ほかのアプリで「進行中の件」のステータスを「済み」に書き換え、出したままのホームの進行中の欄から消えることを確かめる。
//   待ちを 2 つに分ける（Electron 版と同じ）: アプリが書き換えを読み終えるまで（EXTERNAL_TIMEOUT）と、読み終えた後にホームへ出し直すまで（5 秒）
const externalDone = async (app) => {
  app.write('ノート/進行中の件.md', '---\nstatus: done\n---\n# 進行中の件\n\n済んだ。\n');
  // 読み終えたことは、ステータスの欄の数で見る（Electron 版の state.memos の meta.status。jade-rs のメモの状態は欄の数に出る）
  await app.waitFor((s) => s.sidebar?.status.some((r) => r.key === 'done'), { timeout: EXTERNAL_TIMEOUT, message: 'ほかのアプリでの書き換えを、アプリが読みません' });
  await app.waitFor((s) => !(s.home?.sections['進行中'] ?? []).some((r) => r.title === '進行中の件'), { message: '外での書き換えが、ホームの進行中の欄に反映されません' });
};

// 操作中のタブを閉じて、ホーム画面に戻るのを待つ
const closeToHome = async (app) => {
  await app.key('Ctrl+W');
  await app.waitFor((s) => s.doc === null && s.home?.mode != null, { message: 'タブを閉じても、空の画面に戻りません' });
};

describe('ホーム画面', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES });
    await app.waitFor((s) => s.home?.mode === 'home', { message: 'ホーム画面が出ません' });
  });
  after(() => app?.kill());

  it(
    '起動して何も開いていなければ、今日の日付を見出しに、進行中のメモと、更新の新しい順のメモを出す',
    async () => {
      const h = await home(app);
      assert.equal(h.mode, 'home');
      const d = new Date();
      assert.ok((await app.state()).home.heading.startsWith(`${d.getMonth() + 1}月${d.getDate()}日`), '見出しが今日の日付ではありません');
      assert.deepEqual(h.sections.active, [X('進行中の件', 'ふつうのメモ')]);
      assert.deepEqual([...h.sections.updated].sort(), ['ふつうのメモ', '進行中の件', '顧客A'].sort(), 'まだ何も開いていないので「最近更新したメモ」');
      assert.equal(h.sections.recent, undefined);
      const r = await row(app, '進行中の件');
      assert.deepEqual({ excerpt: r.excerpt, time: r.time, status: r.status }, { excerpt: '今週中に見積りを出す。', time: 'たった今', status: 'active' });
      // 行に乗せると「フォルダ/題」の吹き出し（home.js の title）を出す
      assert.equal(await app.tooltip('home:進行中:vault/ノート/進行中の件.md'), 'vault/ノート/進行中の件', '行に「フォルダ/題」の吹き出しがありません');
    },
  );

  it(
    '行を押すと、そのメモをふつうのタブ（仮開きではない）で開く。閉じると、最近開いたメモの先頭に出る',
    async () => {
      await app.click('home:最近更新したメモ:vault/ノート/ふつうのメモ.md');
      await app.waitFor((s) => s.doc?.title === 'ふつうのメモ', { message: '行のメモが開きません' });
      const s = await app.state();
      assert.equal(s.tabs.find((t) => t.active).preview, X(false, true), '仮開きのタブになっています');
      await closeToHome(app);
      const h = await home(app);
      assert.equal(h.mode, 'home');
      assert.deepEqual(h.sections.recent, ['ふつうのメモ']);
      assert.equal(h.sections.updated, undefined, '開いた記録があれば「最近更新したメモ」は出さない');
    },
  );

  it('ステータスを変えると、閉じた後のホームの欄に付いてくる。お気に入りの欄は作らない（サイドバーの上にあるため）', async () => {
    await app.openMemo('ふつうのメモ');
    await app.command('このメモのステータス: 進行中');
    await app.command('このメモをお気に入りに追加');
    await app.waitFor((s) => s.sidebar?.favorites.length === 1, { message: 'お気に入りに入りません' });
    await closeToHome(app);
    const h = await home(app);
    assert.deepEqual(h.sections.active, X(['ふつうのメモ', '進行中の件'], ['進行中の件', 'ふつうのメモ']), '進行中は、更新の新しい順');
    assert.equal(h.sections.favorites, undefined);
  });

  it('ほかのアプリでステータスを書き換えても、出したままのホームに反映する', async () => {
    await externalDone(app);
    assert.deepEqual((await home(app)).sections.active, [X('ふつうのメモ', '進行中の件')]);
  });

  it('隠したフォルダのメモは出さない', async () => {
    await app.openMemo('顧客A');
    await closeToHome(app);
    assert.ok((await home(app)).sections.recent.includes('顧客A'));
    await app.rightClick('row:dir:vault/秘密');
    await app.waitFor((s) => s.targets['menu:このフォルダを隠す'], { message: 'メニューに「このフォルダを隠す」がありません' });
    await app.click('menu:このフォルダを隠す');
    await app.waitFor((s) => !Object.values(s.home?.sections ?? {}).flat().some((r) => r?.title === X('顧客A', 'ふつうのメモ')), { message: '隠したフォルダのメモが、ホームに残っています' });
  });

  it('共有モード中は、メモを並べず、よく使う操作だけにする（他のメモ名を画面共有に映さない）', async () => {
    await app.openMemo('ふつうのメモ');
    await app.key('F5');
    await app.waitFor((s) => s.share?.sharing, { message: '共有モードに入りません' });
    await closeToHome(app);
    const s = await app.state();
    assert.equal(s.home.mode, X('start', 'home'));
    assert.equal(Object.values(s.home.sections).flat().length, 0);
    // 共有モードを終えると、ホームに戻る
    await app.key('F5');
    await app.waitFor((s) => s.home?.mode === 'home', { message: '共有モードを終えても、ホームに戻りません' });
  });
});

// 読むのが遅い PC（CI の Windows）でも、外での書き換えのホームへの反映を確かめられる（Electron 版は KM_TEST_SLOW_READ で、
//   メモ 1 件を読むのに 6 秒かかる PC を作る）。jade-rs には読むのを遅らせる口が無いので、ふつうの速さで、
//   「読み終えたら、出したままのホームに出し直す」ことを確かめる（docs/parity-e2e.tsv のメモ）
describe('ホーム画面: メモを読むのが遅い PC', () => {
  let app;
  before(async () => {
    // 進行中のメモを 2 件にする（1 件だけだと、済みにしたときに進行中の欄ごと消える）
    const files = { ...FILES, 'ノート/ふつうのメモ.md': '---\nstatus: active\n---\n# ふつうのメモ\n' };
    app = await App.launch({ files });
    await app.waitFor((s) => s.home?.mode === 'home', { message: 'ホーム画面が出ません' });
  });
  after(() => app?.kill());

  it('ほかのアプリでステータスを書き換えても、読み終えたら、出したままのホームに反映する', async () => {
    assert.deepEqual([...(await home(app)).sections.active].sort(), ['ふつうのメモ', '進行中の件'].sort());
    await externalDone(app);
    assert.deepEqual((await home(app)).sections.active, [X('ふつうのメモ', '進行中の件')]);
  });
});

describe('ホーム画面: 並べるメモが無いとき', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: {} });
  });
  after(() => app?.kill());

  it('空のフォルダでは、よく使う操作だけの画面にする', async () => {
    const s = await app.waitFor((s) => s.home?.mode != null, { message: '空の画面が出ません' });
    assert.equal(s.home.mode, X('start', 'home'));
    assert.equal(Object.values(s.home.sections).flat().length, 0);
  });
});
