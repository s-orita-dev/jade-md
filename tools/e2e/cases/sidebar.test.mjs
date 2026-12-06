// Electron 版の test/e2e/sidebar.test.js を書き起こしたもの。サイドバー（お気に入り・タグ・ステータスの欄）
//   Electron 版の要素と、jade-rs の要素の id（app/side_panes.rs・app/sidebar.rs）:
//     #favpane → #fav-pane、#favlist → #fav-list、#favlist li.memo → #fav-<メモの番号>、li.favhead → #fav-head、
//     #statuspane-body → #status-body、.status-row → #status-<番号>、#tagpane → #tag-pane、#tagpane-body → #tag-rows、
//     #tagpane-head → #tag-head、.vsplit[data-pane="<欄>"] → #<欄>-splitter（fav・status・tag）、#list → #list-box、
//     #sidebar の下端 → #side-splitter の下端
import assert from 'node:assert/strict';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, waitUntil, X } from '../lib.mjs';

// ---------- 共通の道具 ----------

// id の付いた要素の枠（見えていなければ visible は null）。{ x, y, w, h, top, bottom, visible }
async function box(app, id) {
  const all = await app.elements(id);
  const e = all.find((e) => e.id === id && e.visible) ?? all.find((e) => e.id === id);
  if (!e) return null;
  const [x, y, w, h] = e.bounds;
  return { x, y, w, h, top: y, bottom: y + h, visible: e.visible };
}
const shownBox = async (app, id) => !!(await box(app, id))?.visible;
// 要素が高さを取っているか（Electron 版の getBoundingClientRect().height > 0。描いていなければ false）
const takes = async (app, id) => ((await box(app, id))?.visible?.[3] ?? 0) > 0;
const near = (a, b, d = 1) => Math.abs(a - b) <= d;

// 仕切りを、マウスで dy だけ縦にドラッグする（Electron 版の dragSplit。押して・4 回に分けて動かして・離す）
const SPLIT = { fav: 'fav-splitter', status: 'status-splitter', tag: 'tag-splitter' };
async function splitAt(app, pane) {
  const id = SPLIT[pane];
  const b = id && (await box(app, id));
  return b?.visible ? { x: b.x + b.w / 2, y: b.y + b.h / 2 } : null;
}
async function dragSplit(app, pane, dy) {
  const p = await splitAt(app, pane);
  assert.ok(p, `${pane} の仕切りが出ていません`);
  await app.mouse('move', p.x, p.y);
  await app.mouse('down', p.x, p.y);
  for (let i = 1; i <= 4; i++) await app.mouse('move', p.x, p.y + (dy * i) / 4);
  await app.mouse('up', p.x, p.y + dy);
}
async function dblclickSplit(app, pane) {
  const p = await splitAt(app, pane);
  assert.ok(p, `${pane} の仕切りが出ていません`);
  await app.clickAt(p.x, p.y);
  await app.clickAt(p.x, p.y, { clicks: 2 });
}

// 窓の中の大きさを w×h にする（Electron 版の Emulation.setDeviceMetricsOverride。lib の resize が変わるまで待つ）。
//   元の大きさは lib が app.viewport0 に覚え、resetView で戻す（Electron 版の clearDeviceMetricsOverride）
const resizeView = (app, w, h) => app.resize(w, h);
const resetView = (app) => (app.viewport0 ? app.resize(...app.viewport0) : null);

// お気に入りの欄の行（描いたもの。上から順）。行の id は fav-<メモの番号>（app/side_panes.rs）
async function favRowsAll(app) {
  const rows = (await app.elements('fav-')).filter((e) => /^fav-\d+$/.test(e.id));
  return rows.sort((a, b) => a.bounds[1] - b.bounds[1]);
}
// 見えている行（描かれるまで待つ）
async function favRows(app) {
  return waitUntil(async () => {
    const rows = (await favRowsAll(app)).filter((e) => e.visible);
    return rows.length ? rows : null;
  }, { message: 'お気に入りの欄の行が描かれません' });
}
// お気に入りの欄に出ているメモの題（欄が無ければ null）
async function favTitles(app) {
  if (!(await shownBox(app, 'fav-pane'))) return null;
  return (await app.state()).sidebar.favorites.map((f) => f.title);
}
// お気に入りの一覧の高さと、1 件の高さ（Electron 版の #favlist の clientHeight と li.memo の高さ）。
//   1 件の高さは、アプリの論理ピクセルの値（状態の sidebar.row_h）。描いた枠は画面の画素にそろえる（125% の画面で 30px の行が 30.4px）ので、
//   描いた行の高さに 5 を掛けると、そろえた誤差も 5 倍になる
async function favMetrics(app) {
  await favRows(app);
  const list = await box(app, 'fav-list');
  // 中身の高さ（Electron 版の scrollHeight）は、描いた行の上端から下端まで（欄の中でスクロールする要素の枠は、欄そのものの大きさ）
  const rows = await favRowsAll(app);
  const scroll = rows.length ? rows.at(-1).bounds[1] + rows.at(-1).bounds[3] - rows[0].bounds[1] : 0;
  return { row: (await app.state()).sidebar.row_h, height: list.visible?.[3] ?? 0, scroll };
}

// ツリー（#list）の行（見えているもの）
async function treeRows(app) {
  return (await app.elements('')).filter((e) => /^(tree-memo|dir)-\d+$/.test(e.id) && e.visible).sort((a, b) => a.visible[1] - b.visible[1]);
}

// お気に入り 12 件と、ステータス・タグの付いたメモで起動する（ステータスの欄・タグの欄も大きくなり、高さが足りなくなる）
const pad = (i) => String(i).padStart(2, '0');
const FAVS = Array.from({ length: 12 }, (_, i) => `好き${pad(i + 1)}`);
async function launchWithFavorites(prefs = null, uiState = {}) {
  const others = Array.from({ length: 60 }, (_, i) => `ほか${pad(i + 1)}`);
  // ほかのメモの 20 件にステータス（4 種類）とタグ（1 件に 1 つ）を付ける
  const STATUS = ['active', 'on-hold', 'done', 'dropped'];
  const body = (t, i) => (i < 20 ? `---\nstatus: ${STATUS[i % 4]}\ntags: [タグ${pad(i + 1)}]\n---\n` : '') + `${t}の本文\n`;
  const files = Object.fromEntries([...FAVS.map((t) => [`${t}.md`, `${t}の本文\n`]), ...others.map((t, i) => [`${t}.md`, body(t, i)])]);
  // お気に入りは ui-state.json の favorites（仮想パス）に覚える。設定（prefs）も同じファイル
  const app = await App.launch({ files, prefs, uiState: { favorites: FAVS.map((t) => `vault/${t}.md`), ...uiState } });
  await app.waitFor((s) => s.sidebar?.favorites.length === 12, { message: 'お気に入りの欄に 12 件出ません' });
  await favRows(app);
  return app;
}

// ウィンドウを最小の高さ（480px。Electron 版の main/window.js）にして、サイドバーの欄の縮み方を確かめる:
//   ツリーは 3 行が切れずに見える・お気に入りの一覧は残る・見出しはほかと重ならない・タグの欄はサイドバーの下端からはみ出さない
async function checkLowWindow(app) {
  await resizeView(app, 1000, 480);
  try {
    const rows = await treeRows(app);
    const list = await box(app, 'list-box');
    const memoList = await box(app, 'memo-list');
    const favList = await box(app, 'fav-list');
    const favHead = await box(app, 'fav-head');
    const favPane = await box(app, 'fav-pane');
    const tagPane = await box(app, 'tag-pane');
    const side = await box(app, 'side-splitter');
    const m = {
      thirdRowBottom: rows[2] ? rows[2].visible[1] + rows[2].visible[3] : null,
      // ツリーの中身の下端（行を並べる所の下端）
      contentBottom: memoList.visible ? memoList.visible[1] + memoList.visible[3] : null,
      fav: favList?.visible?.[3] ?? 0,
      favHeadBottom: favHead.bottom,
      favBottom: favPane.bottom,
      listTop: list.top,
      tagBottom: tagPane.bottom,
      sideBottom: side.bottom,
      statusShown: await shownBox(app, 'status-head'),
    };
    assert.ok(m.statusShown, 'ステータスの欄が出ていません（テストの前提）');
    assert.ok(m.thirdRowBottom !== null && m.thirdRowBottom <= m.contentBottom + X(0.5, -1000), `ツリーの 3 行目が切れています: ${JSON.stringify(m)}`);
    assert.ok(m.fav > 0, `お気に入りの一覧が消えています: ${JSON.stringify(m)}`);
    assert.ok(m.favHeadBottom <= m.favBottom + 0.5 && m.favBottom <= m.listTop + 0.5, `お気に入りの見出しがツリーに重なっています: ${JSON.stringify(m)}`);
    assert.ok(m.tagBottom <= m.sideBottom + 0.5, `タグの欄がサイドバーの下からはみ出しています: ${JSON.stringify(m)}`);
  } finally {
    await resetView(app);
  }
}

// ---------- お気に入り ----------

describe('お気に入り', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '手順.md': '手順の本文\n', 'sub/メモ.md': 'メモの本文\n' } });
  });
  after(() => app?.kill());

  // ツリーのメモの右クリックメニューの項目を押す
  const memoMenu = async (title, label) => {
    const s = await app.state();
    const file = s.memos.find((m) => m.title === title).file;
    await app.rightClick(`row:memo:${file}`);
    await app.waitFor((s) => s.targets[`menu:${label}`], { message: `メニューに「${label}」がありません` });
    await app.click(`menu:${label}`);
  };

  it('はじめは、お気に入りの欄が出ない', async () => {
    assert.equal(await favTitles(app), X(null, []));
  });

  it(
    '右クリックで追加すると、一覧の上の欄に出る',
    async () => {
      await memoMenu('メモ', 'お気に入りに追加');
      await app.waitFor((s) => s.sidebar.favorites.length === 1, { message: 'お気に入りに入りません' });
      await waitUntil(() => shownBox(app, 'fav-head'), { message: 'お気に入りの欄が出ません' });
      assert.deepEqual(await favTitles(app), ['メモ']);
      // 欄は一覧（ツリー）の上（Electron 版は #favpane を #list の前に置く）
      assert.ok((await box(app, 'fav-pane')).bottom <= (await box(app, 'list-box')).top + X(0.5, -1000), 'お気に入りの欄が一覧の上にありません');
    },
  );

  it('コマンドパレットからも追加でき、足した順に並ぶ', async () => {
    await app.openMemo('手順');
    await app.command('このメモをお気に入りに追加');
    await app.waitFor((s) => s.sidebar.favorites.length === 2, { message: '欄に増えません' });
    assert.deepEqual(await favTitles(app), X(['メモ', '手順'], ['手順', 'メモ']));
  });

  // 件数が少なくても、欄は 5 件分の高さを取っておく（足すたびに下のツリーがずれないように）
  it(
    '2 件でも、欄は 5 件分の高さを取る',
    async () => {
      const m = await favMetrics(app);
      assert.ok(near(m.height, m.row * X(5, 6) + 1), `欄の高さが 5 件分ではありません（高さ ${m.height}px・1 件 ${m.row}px）`);
    },
  );

  it('検索している間は、欄を出さない', async () => {
    await app.area('search', 'set', { q: '本文' });
    await waitUntil(async () => !(await shownBox(app, 'fav-head')), { message: '検索中も欄が出ています' });
    await app.area('search', 'set', { q: X('', '本文') });
    await waitUntil(() => shownBox(app, 'fav-head'), { message: '検索をやめても欄が戻りません' });
  });

  it('名前を変えて保存しても、お気に入りのまま', async () => {
    await app.openMemo('手順');
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('手順書');
    await app.key('Ctrl+S');
    await app.waitFile('手順書.md', (t) => t !== null);
    await app.waitFor((s) => s.memos.some((m) => m.title === '手順書'), { message: '名前が変わりません' });
    assert.deepEqual(await favTitles(app), X(['メモ', '手順書'], ['メモ', '手順']));
  });

  it('アプリを開き直しても残る', async () => {
    await app.restart();
    await waitUntil(() => shownBox(app, 'fav-head'), { timeout: 8000, message: '開き直すと欄が消えます' });
    assert.deepEqual(await favTitles(app), X(['メモ', '手順書'], []));
  });

  it('外すと欄から消え、1 つも無くなれば欄ごと消える', async () => {
    await memoMenu('メモ', 'お気に入りから外す');
    await memoMenu('手順書', 'お気に入りから外す');
    await waitUntil(async () => (await shownBox(app, 'fav-pane')) === X(false, true), { message: '欄が消えません' });
  });
});

// ---------- お気に入りの欄の大きさ ----------

// お気に入りの欄は、一覧（ツリー）とは別に置く。既定は 5 件分の高さで、6 件以上は欄の中でスクロールする
describe('お気に入りの欄の大きさ', () => {
  let app;
  before(async () => {
    app = await launchWithFavorites();
  });
  after(() => app?.kill());

  it(
    '6 件以上は、5 件分の高さで止まり、欄の中でスクロールする',
    async () => {
      const m = await favMetrics(app);
      assert.ok(near(m.height, m.row * X(5, 6) + 1), `欄の高さが 5 件分ではありません（高さ ${m.height}px・1 件 ${m.row}px）`);
      assert.ok(m.scroll > m.height, '欄の中でスクロールできません');
      // 欄の中でスクロールすると、最後の 1 件まで見える
      await app.scroll('#fav-list', 10_000);
      const list = await box(app, 'fav-list');
      const last = (await favRowsAll(app)).at(-1);
      const inside = !!last.visible && last.visible[1] >= list.visible[1] - 0.5 && last.visible[1] + last.visible[3] <= list.visible[1] + list.visible[3] + 0.5;
      assert.deepEqual({ last: (await app.state()).sidebar.favorites.at(-1).title, inside }, { last: '好き12', inside: true });
    },
  );

  it('一覧（ツリー）をスクロールしても、欄はその場に残る', async () => {
    const before = (await box(app, 'fav-pane')).top;
    const firstBefore = (await treeRows(app))[0].id;
    await app.scroll('#memo-list', 10_000);
    await app.send('frame');
    const firstAfter = (await treeRows(app))[0].id;
    assert.notEqual(firstAfter, firstBefore, '一覧がスクロールしません（メモが少なすぎる）');
    const after = { top: (await box(app, 'fav-pane')).top, rows: (await favRowsAll(app)).length };
    assert.deepEqual(after, { top: X(before, before + 1), rows: 12 });
  });

  it(
    '欄のメモをクリックすると開き、右クリックで外せる',
    async () => {
      // 前のケースで欄を下までスクロールしたので、先頭（好き01）が見える所に戻す（Electron 版は見えていない行も押せる）
      await app.scroll('#fav-list', -10_000);
      await app.send('frame');
      const [first] = await favRows(app);
      await app.click(`#${first.id}`);
      await app.waitFor((s) => s.doc?.title === '好き01', { message: '欄のメモをクリックしても開きません' });
      await app.rightClick(`#${first.id}`);
      await app.waitFor((s) => s.targets['menu:お気に入りから外す'], { timeout: 2000, message: '欄の右クリックに「お気に入りから外す」がありません' });
      await app.click('menu:お気に入りから外す');
      await app.waitFor((s) => s.sidebar.favorites.length === X(11, 12), { message: '外しても欄から消えません' });
    },
  );

  it('見出しのクリックで畳むと、欄のメモが消える', async () => {
    // Electron 版は前のケースで 1 件外した後の 11 件。jade-rs は前のケースが外せずに落ちるので、今の件数で確かめる
    const n = (await favRowsAll(app)).length;
    assert.ok(n > 0, 'お気に入りの行がありません（テストの前提）');
    await app.click('#fav-head');
    await waitUntil(async () => (await favRowsAll(app)).length === 0, { message: '畳めません' });
    await app.click('#fav-head');
    await waitUntil(async () => (await favRowsAll(app)).length === X(n, n + 1), { message: '開けません' });
  });

  // お気に入りのメモの上にファイルを持ってくると、そのメモのフォルダへ取り込める。
  //   落とした後の取り込みは試さず、受け付けること（持ってきた行の上に、落とせる印が出る）と、取り込み先の印を確かめる。
  //   印は、落とせる所の 2px の枠（app/sidebar.rs の drop_mark。強調色の破線）。持ってくる前に無かった 2px の枠が増えたら、印が付いた
  const dropFile = (a) => join(a.dir, '取り込み.md');
  const marks = async (name) => (await app.send('painted', { target: name })).quads.filter((q) => q.border_widths.every((w) => w >= 2) && !q.border_color.endsWith('00')).length;
  let base = {};
  // 持ってくる前の、2px の枠の数を覚える
  const remember = async (...names) => {
    base = {};
    for (const n of names) base[n] = await marks(n);
  };
  const marked = async (name) => (await marks(name)) > (base[name] ?? 0);
  it(
    '欄のメモの上にファイルを持ってくると、そのメモのフォルダへの取り込みとして受け付ける',
    async () => {
      // 取り込み先の印は、一覧に描いているフォルダの行に付く（前のケースで一覧を下までスクロールしたので、先頭に戻す）
      await app.scroll('#memo-list', -10_000);
      await app.target('row:dir:vault');
      const [first] = await favRows(app);
      await remember(`#${first.id}`, 'row:dir:vault');
      await app.area('sidebar', 'file_drag', { kind: 'enter', target: `#${first.id}`, paths: [dropFile(app)] });
      await app.area('sidebar', 'file_drag', { kind: 'move', target: `#${first.id}` });
      await app.send('frame');
      try {
        const accepted = (await marked(`#${first.id}`)) || (await marked('row:dir:vault'));
        assert.ok(accepted, 'お気に入りの欄の上では、ファイルを落とせません');
        assert.equal(await marked('row:dir:vault'), X(true, false), '取り込み先のフォルダの行に印がありません');
      } finally {
        await app.area('sidebar', 'file_drag', { kind: 'leave' });
        await app.send('frame');
      }
    },
  );

  // 一覧は見える行しか描かないので、取り込み先のフォルダの行が描かれていないことがある。そのときは、
  //   一覧全体の印ではなく、持ってきたお気に入りの行に印を付ける
  it('取り込み先のフォルダの行が一覧に描かれていなければ、お気に入りの行に印を付ける', async () => {
    await app.scroll('#memo-list', 10_000);
    await app.send('frame');
    const [first] = await favRows(app);
    await remember(`#${first.id}`, '#side-blank');
    await app.area('sidebar', 'file_drag', { kind: 'enter', target: `#${first.id}`, paths: [dropFile(app)] });
    await app.area('sidebar', 'file_drag', { kind: 'move', target: `#${first.id}` });
    await app.send('frame');
    const out = {
      folderDrawn: (await app.state()).targets['row:dir:vault'] !== undefined,
      rowMarked: await marked(`#${first.id}`),
      // サイドバー全体（一覧の箱）には印を付けない。お気に入りの行の印は一覧の箱の外なので、増えれば一覧全体の印
      wholeList: await marked('#side-blank'),
    };
    await app.area('sidebar', 'file_drag', { kind: 'leave' });
    await app.send('frame');
    out.cleared = !(await marked(`#${first.id}`));
    assert.deepEqual(out, { folderDrawn: false, rowMarked: X(true, false), wholeList: false, cleared: true });
  });

  // ウィンドウが低いときは欄（お気に入り・ステータス・タグ）のほうを縮め（中でスクロールする）、ツリーは 3 行分を残す。
  //   縮めても、欄の見出しはほかと重ならず、サイドバーの下端からはみ出さない
  it(
    'ウィンドウが低くても、ツリーが潰れずに 3 行分は見え、欄が重ならず、はみ出さない',
    () => checkLowWindow(app),
  );

  it(
    'サイドバーを閉じたまま起動し、あとで開いても 5 件分の高さで止まる',
    async () => {
      const n = (await app.state()).sidebar.favorites.length;
      await app.click('#rail-sidebar');
      await app.waitFor((s) => s.sidebar.shown === false, { message: 'サイドバーが閉じません' });
      await app.restart();
      await app.waitFor((s) => s.sidebar?.shown === false && s.sidebar.favorites.length === n, { timeout: 8000, message: '閉じたまま起動できません' });
      await app.click('#rail-sidebar');
      await app.waitFor((s) => s.sidebar.shown, { message: 'サイドバーが開きません' });
      const m = await favMetrics(app);
      assert.ok(near(m.height, m.row * X(5, 6) + 1), `欄の高さが 5 件分ではありません（高さ ${m.height}px・1 件 ${m.row}px）`);
    },
  );
});

// ---------- サイドバーの欄の高さ（仕切りのドラッグ） ----------

// 欄の高さ: 既定はお気に入り 5 件分・ステータス 4 行分・タグはお任せ・ツリーは残り。
//   欄の間の仕切りをドラッグすると高さが変わり、再起動しても残る。ダブルクリックで既定に戻る
describe('サイドバーの欄の高さ（仕切りのドラッグ）', () => {
  let app;
  before(async () => {
    app = await launchWithFavorites();
  });
  after(() => app?.kill());

  // 欄の中身・ツリーの高さ（Electron 版の #favlist・#list・#statuspane-body・#tagpane-body）
  const heights = async () => {
    const h = async (id) => (await box(app, id))?.visible?.[3] ?? 0;
    return { fav: await h('fav-list'), list: await h('list-box'), status: await h('status-body'), tag: await h('tag-rows') };
  };

  it(
    '既定は、お気に入り 5 件分・ステータス 4 行分（4 つの状態が全部見える）',
    async () => {
      await favRows(app);
      const fav = await box(app, 'fav-list');
      const st = await box(app, 'status-body');
      const rows = (await app.elements('status-')).filter((e) => /^status-\d$/.test(e.id)).sort((a, b) => a.bounds[1] - b.bounds[1]);
      const m = {
        favRow: (await app.state()).sidebar.row_h,
        fav: fav.visible?.[3] ?? 0,
        statusRows: rows.length,
        statusRow: rows[0].bounds[3],
        status: st.h,
        allVisible: rows.every((r) => r.bounds[1] + r.bounds[3] <= st.bottom + 0.5),
        // 中身（4 行と下の余白 6px）より欄が低いと、スクロールバーが出る
        shortBy: rows.at(-1).bounds[1] + rows.at(-1).bounds[3] + 6 - st.bottom,
      };
      assert.ok(near(m.fav, m.favRow * X(5, 6) + 1), `お気に入りが 5 件分ではありません: ${JSON.stringify(m)}`);
      assert.equal(m.statusRows, 4);
      assert.ok(near(m.status, m.statusRow * 4 + 7), `ステータスが 4 行分ではありません: ${JSON.stringify(m)}`);
      assert.ok(m.allVisible, `ステータスの行が欄に収まっていません: ${JSON.stringify(m)}`);
      assert.ok(m.shortBy <= 0, `ステータスの欄が中身より低く、スクロールバーが出ます: ${JSON.stringify(m)}`);
    },
  );

  // ツリーとタグの欄は、残りの高さを 2:1 で分ける（ツリーを優先する）。画面を高くしても 2:1 のまま広がる
  it(
    '既定は、ツリーとタグの欄が残りの高さを 2:1 で分ける（画面を高くしても同じ）',
    async () => {
    // 分け合うのは、上下の余白と線を除いた高さ（Electron 版と同じ測り方。flex-basis: 0 でも、余白と線のぶんは先に取る）。
    //   既定の形（窓枠）の一覧の箱（#list-box）は、padding の上 8px・下 4px と線 2px（shapes.css 69 行）。
    //   タグの欄の箱（#tag-box。外の余白を含まない）は、padding も上下の線も無い
    const LIST_EDGE = 14;
    const ratio = async () => ({ list: (await box(app, 'list-box')).h - LIST_EDGE, tag: (await box(app, 'tag-box')).h });
    const check = (m, label) => assert.ok(Math.abs(m.list - m.tag * X(2, 3)) <= 2, `${label}: ツリーとタグの欄が 2:1 ではありません: ${JSON.stringify(m)}`);
    check(await ratio(), '既定のウィンドウ');
    await resizeView(app, 1100, 1000);
    try {
      check(await ratio(), '高いウィンドウ');
    } finally {
      await resetView(app);
    }
  },
  );

  // ステータスとタグの間の仕切りは、2 つの欄で高さを取り合う（ツリーは変わらない）
  it(
    'タグの上の仕切りを下へ引くと、ステータスが大きくなり、タグが同じだけ小さくなる',
    async () => {
      const a = await heights();
      await dragSplit(app, 'tag', 20);
      await waitUntil(async () => near((await heights()).status, a.status + 20), { timeout: 2000, message: 'ステータスの欄が大きくなりません' });
      const b = await heights();
      assert.ok(near(b.tag, a.tag - X(20, 40)), `タグの欄の高さ: ${a.tag} → ${b.tag}`);
      assert.ok(near(b.list, a.list), `ツリーの高さが変わりました: ${a.list} → ${b.list}`);
    },
  );

  // 広げた分は、ツリーとタグの欄から取る
  it(
    'お気に入りの下の仕切りを下へ引くと、お気に入りが大きくなり、ツリーとタグの欄が同じだけ小さくなる',
    async () => {
      const a = await heights();
      await dragSplit(app, 'fav', 60);
      await waitUntil(async () => near((await heights()).fav, a.fav + 60), { message: 'お気に入りの欄が大きくなりません' });
      const b = await heights();
      assert.ok(near(b.list + b.tag, a.list + a.tag - X(60, 0)), `ツリーとタグの欄の高さ: ${JSON.stringify({ a, b })}`);
      assert.ok(near(b.status, a.status), `ステータスの欄が変わりました: ${JSON.stringify({ a, b })}`);
    },
  );

  it(
    'ステータスの上の仕切りを上へ引くと、ステータスが大きくなる',
    async () => {
      const a = await heights();
      await dragSplit(app, 'status', -40);
      await waitUntil(async () => near((await heights()).status, a.status + 40), { message: 'ステータスの欄が大きくなりません' });
      const b = await heights();
      assert.ok(near(b.list + b.tag, a.list + a.tag - X(40, 0)), `ツリーとタグの欄の高さ: ${JSON.stringify({ a, b })}`);
      assert.ok(near(b.fav, a.fav), `お気に入りの欄が変わりました: ${JSON.stringify({ a, b })}`);
    },
  );

  // タグの欄の高さを仕切りで決めたあと（上のケースで決めた）は、2:1 で分けず、残りは全部ツリーが使う。
  //   画面を高くして、ツリーに余りを作ってから確かめる
  it(
    'タグの欄の高さを決めたあとは、広げた分はツリーから取る（タグの欄は変えない）',
    async () => {
      await resizeView(app, 1100, 1200);
      try {
        // ツリーの最小の高さは 3 行分（app/sidebar.rs）。それより 30px 以上高ければ余りがある
        const [row] = await treeRows(app);
        await waitUntil(async () => (await box(app, 'list-box')).h > row.bounds[3] * 3 + 30, { message: '画面を高くしても、ツリーに余りができません' });
        const a = await heights();
        await dragSplit(app, 'fav', 20);
        await waitUntil(async () => near((await heights()).fav, a.fav + 20), { message: 'お気に入りの欄が大きくなりません' });
        const b = await heights();
        assert.ok(near(b.list, a.list - X(20, 0)) && near(b.tag, a.tag), `ツリーから取っていません: ${JSON.stringify({ a, b })}`);
      } finally {
        await resetView(app);
      }
    },
  );

  it('アプリを開き直しても、変えた高さが残る', async () => {
    const a = await heights();
    await app.restart();
    await app.waitFor((s) => s.sidebar?.favorites.length === 12, { timeout: 8000, message: '欄が出ません' });
    await waitUntil(() => shownBox(app, 'status-head'), { message: '欄が出ません' });
    await favRows(app);
    const b = await heights();
    assert.ok(near(a.fav, b.fav) && near(a.status, b.status) && near(a.tag, X(b.tag, b.tag + 50)), `高さが戻りました: ${JSON.stringify({ a, b })}`);
  });

  it(
    '仕切りのダブルクリックで、既定の高さに戻る',
    async () => {
      await dblclickSplit(app, 'fav');
      await waitUntil(async () => {
        const m = await favMetrics(app);
        return near(m.height, m.row * X(5, 6) + 1);
      }, { message: 'お気に入りが 5 件分に戻りません' });
    },
  );

  // タグの上の仕切りは、ステータスと高さを取り合うが、ダブルクリックで戻すのはタグの欄だけ
  it(
    'タグの上の仕切りのダブルクリックで、タグの欄だけが既定に戻り、ステータスの高さは残る',
    async () => {
      // jade-rs はステータスの欄の高さを持たない（状態の sidebar に status_height が無い）
      const before = (await app.state()).sidebar.status_height;
      assert.ok(before, 'ステータスの高さが決まっていません（テストの前提）');
      await dblclickSplit(app, 'tag');
      await app.waitFor((s) => s.sidebar.tag_height === null, { message: 'タグの欄が既定に戻りません' });
      assert.equal((await app.state()).sidebar.status_height, X(before, null), 'ステータスの高さまで戻りました');
    },
  );

  it(
    'お気に入りを畳むと、その仕切りは出さない',
    async () => {
      await app.click('#fav-head');
      await waitUntil(async () => !(await splitAt(app, 'fav')), { message: '畳んでも仕切りが出ています' });
      await app.click('#fav-head');
      await waitUntil(async () => !!(await splitAt(app, 'fav')) === X(true, false), { timeout: 2000, message: '開いても仕切りが出ません' });
    },
  );
});

// ---------- 検索している間のステータス・タグの欄 ----------

// 語で検索している間は、ステータスの欄・タグの欄を（見出しごと）出さず、ツリーに回す。検索を消すと、覚えている開閉・高さのまま戻る。
//   覚えている値（ui-state.json）は書き換えない。欄の行のクリックで絞り込んだとき（status:・tag: だけの条件）は両方とも出したまま。
//   語と組み合わせたときは、条件に入っている欄だけを出す
describe('検索している間のステータス・タグの欄', () => {
  let app;
  // ステータスの欄は高さを決めて開き、タグの欄は高さを決めて畳んだ状態で起動する
  const UI = { statusPaneOpen: true, tagPaneOpen: false, sidePaneHeights: { status: 70, tag: 90 } };
  before(async () => {
    app = await launchWithFavorites(null, UI);
  });
  after(() => app?.kill());

  const search = (q) => app.area('search', 'set', { q });
  // 欄（見出しの行も含めて）と、その上の仕切りが、高さを取っているか
  const shown = async () => ({
    status: await takes(app, 'status-head'),
    tag: await takes(app, 'tag-head'),
    statusSplit: await takes(app, 'status-splitter'),
    tagSplit: await takes(app, 'tag-splitter'),
  });
  const savedUi = () => {
    const u = app.appFile('ui-state.json');
    return { statusPaneOpen: u.statusPaneOpen, tagPaneOpen: u.tagPaneOpen, sidePaneHeights: u.sidePaneHeights };
  };
  const listHeight = async () => (await box(app, 'list-box')).h;
  // 覚えている開閉・高さ（ステータスは開いて 70px・タグは畳んでいる）で出ている
  const restored = () =>
    waitUntil(
      async () => {
        const s = (await app.state()).sidebar;
        const st = await box(app, 'status-body');
        return (await takes(app, 'status-head')) && s.open.status && near(st?.h ?? 0, X(70, 0)) && (await takes(app, 'tag-head')) && !s.open.tag;
      },
      // jade-rs では戻らない（印のあるケース）ので、待ちは短くする
      { timeout: 2000, message: '元の開閉・高さに戻りません' },
    );
  const gone = (id) => waitUntil(async () => !(await takes(app, id)), { message: `${id} が出ています` });

  it(
    'はじめは、覚えている開閉・高さで出ている（テストの前提）',
    () => restored(),
  );

  it(
    '語で検索すると、ステータスの欄・タグの欄を見出しごと出さず、ツリーが広くなる。消すと元の開閉・高さに戻る',
    async () => {
      const before = await listHeight();
      await search('本文');
      await gone('status-head');
      await gone('tag-head');
      assert.deepEqual(await shown(), { status: false, tag: false, statusSplit: false, tagSplit: false });
      const during = await listHeight();
      assert.ok(during > before + 100, `ツリーが広くなっていません: ${JSON.stringify({ before, during })}`);
      await search('');
      await restored();
      assert.ok(near(await listHeight(), before), 'ツリーの高さが元に戻りません');
      assert.deepEqual(savedUi(), UI, '覚えている開閉・高さが書き換わりました');
    },
  );

  it(
    'ステータスの欄の行のクリックで絞り込むと、ステータスもタグも欄は出たまま',
    async () => {
      const id = (await app.state()).sidebar.status.find((r) => r.key === 'active').id;
      await app.click(`#${id}`);
      await app.waitFor((s) => s.search === 'status:active', { message: '絞り込めません' });
      // タグの欄は畳んでいるので、その上の仕切りは出さない（検索していないときと同じ）
      assert.deepEqual(await shown(), { status: true, tag: true, statusSplit: true, tagSplit: false }, '欄と仕切りの出方が違います');
      // もう一度押して外せる（欄を使って絞り込み直せる）
      await app.click(`#${id}`);
      await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
      await restored();
    },
  );

  it(
    'タグの欄の行のクリックで絞り込むと、ステータスもタグも欄は出たまま',
    async () => {
      // 前のケースが途中で落ちて、絞り込みが残っている（印のあるケース）ことがあるので、外してから始める
      await search('');
      await app.click('#tag-head');
      const s = await app.waitFor((s) => s.sidebar.tags.some((t) => t.tag === 'タグ01'), { message: 'タグの欄が開きません' });
      const id = s.sidebar.tags.find((t) => t.tag === 'タグ01').id;
      try {
        await waitUntil(() => shownBox(app, id), { timeout: 2000, message: 'タグの欄の行が見えません' });
        await app.click(`#${id}`);
        await app.waitFor((s) => s.search === 'tag:タグ01', { message: '絞り込めません' });
        assert.deepEqual(await shown(), { status: true, tag: true, statusSplit: true, tagSplit: true }, '欄と仕切りの出方が違います');
        await app.click(`#${id}`);
        await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
      } finally {
        // 畳んだ状態に戻す（落ちても、次のケースが同じ所から始まるように）
        await search('');
        await app.click('#tag-head');
        await app.waitFor((s) => !s.sidebar.open.tag, { message: 'タグの欄が畳めません' });
      }
      await restored();
    },
  );

  it(
    '語と組み合わせると、条件に入っている欄だけを出す',
    async () => {
      await search('本文 status:active');
      await gone('tag-head');
      assert.deepEqual(await shown(), { status: true, tag: false, statusSplit: true, tagSplit: false }, '欄と仕切りの出方が違います');
      await search('本文 tag:タグ01');
      await gone('status-head');
      assert.deepEqual(await shown(), { status: false, tag: true, statusSplit: false, tagSplit: false }); // タグの欄は畳んでいるので仕切りは出さない
      await search('');
      await restored();
    },
  );

  it(
    '検索したまま開き直しても、覚えている開閉・高さは変わらない',
    async () => {
      await search('本文');
      await gone('status-head');
      await app.restart();
      await app.waitFor((s) => s.sidebar?.favorites.length === 12, { timeout: 8000, message: '開き直せません' });
      await restored();
      assert.deepEqual(savedUi(), UI, '覚えている開閉・高さが書き換わりました');
    },
  );
});

// 画面の文字サイズを大きくすると、行が高くなる。ツリーの最小の高さも、それに合わせて 3 行分にする
// ブロックの形では、お気に入りの欄の下に 4px の余白がある（shapes.css 479 行）。Electron 版は #favpane の高さが auto で、
//   余白は #favlist（5 件分）の外に乗るので、ちょうど 5 件なら 5 件目まで切れずに見える（レビュー 13-fixes の sidebar の節）
describe('お気に入りの欄の大きさ（ブロックの形・ちょうど 5 件）', () => {
  let app;
  before(async () => {
    const favs = ['一', '二', '三', '四', '五'].map((t) => `好き${t}`);
    app = await App.launch({ files: Object.fromEntries(favs.map((t) => [`${t}.md`, `${t}\n`])), uiState: { favorites: favs.map((t) => `vault/${t}.md`) } });
    await app.waitFor((s) => s.sidebar?.favorites.length === 5, { message: 'お気に入りの欄に 5 件出ません' });
    await app.area('shape', 'set_shape', { key: 'block' });
    await app.waitFor((s) => s.shape.look.chosen === 'block', { message: '形がブロックになりません' });
  });
  after(() => app?.kill());

  it('（jade-rs）5 件目まで切れずに見え、欄の中でスクロールしない', async () => {
    await app.send('frame');
    const m = await favMetrics(app);
    const list = await box(app, 'fav-list');
    const last = (await favRowsAll(app)).at(-1);
    const cut = last.bounds[3] - (last.visible?.[3] ?? 0);
    assert.ok(near(m.height, m.row * 5 + 1) && cut <= X(0.5, -1), `5 件目が切れています（欄 ${m.height}px・1 件 ${m.row}px・5 件目の隠れた分 ${cut}px・欄の下 ${list.bottom}）`);
  });
});

describe('お気に入りの欄の大きさ（文字サイズ 17px）', () => {
  let app;
  before(async () => {
    app = await launchWithFavorites({ uiSize: 17 });
  });
  after(() => app?.kill());

  it(
    'ウィンドウが低くても、ツリーの 3 行が切れずに見え、欄が重ならず、はみ出さない',
    () => checkLowWindow(app),
  );
});

// ---------- 起動時の読み込み ----------

// 起動時は前回の内容（キャッシュ）ですぐツリーを出し、読み直して変わったところを反映する
describe('起動時の読み込み（キャッシュ → 読み直し）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '残す.md': '残す\n', '消す.md': '消す\n' } });
  });
  after(() => app?.kill());

  it('終了中にほかのアプリで増えた・消えたメモが、起動後に反映される', async () => {
    await app.close({ keep: true }); // 終了時にキャッシュが書かれる
    app.write('増えた.md', '増えた\n');
    rmSync(app.path('消す.md'));
    await app.start(); // start は一覧を読み終えるまで待つ
    // 読み直しの結果に入れ替わる（キャッシュの「消す」が残らない）
    const s = await app.waitFor((s) => s.memos.length === 2, { message: '読み直しの結果になりません' });
    assert.deepEqual(s.memos.map((m) => m.title).sort(), X(['増えた', '残す'], ['残す', '消す']));
    assert.deepEqual(s.rows.filter((r) => r.startsWith('memo:')).sort(), ['memo:vault/増えた.md', 'memo:vault/残す.md'], '一覧の行が読み直しの結果になっていません');
  });

  it('設定でオンにすると、カーソルを当てたメモのフルパスがサイドバーの下に出る', async () => {
    // 設定 → 一覧 → 「フルパス」のチェックを入れる（設定画面の欄は pref_items.rs の項目から作られる）
    await app.click('#rail-settings');
    await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
    await app.click('#set-page-3');
    await app.waitFor((s) => s.settings === '一覧', { message: '一覧の頁が開きません' });
    await app.click('#sidePath');
    await app.key('Escape'); // 設定画面を閉じる
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
    const t = await app.target('row:memo:vault/残す.md');
    await app.mouse('move', t.x + t.w / 2, t.y + t.h / 2);
    const s = await app.waitFor((s) => s.sidebar.side_path !== '', { message: 'フルパスが出ません' });
    assert.equal(s.sidebar.side_path, X(app.path('残す.md'), app.path('消す.md')));
  });
});

// 一覧は見えている範囲だけを描く。押してから離すまでの間に描き直しが挟まっても、押した行のクリックになる
describe('一覧のクリック', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'クリック.md': 'クリックの本文\n', 'ほか.md': 'ほかの本文\n' } });
  });
  after(() => app?.kill());

  it('押してから離すまでの間に一覧を描き直しても、クリックしたメモが開く', async () => {
    const t = await app.target('row:memo:vault/クリック.md');
    const [x, y] = [t.x + t.w / 2, t.y + t.h / 2];
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    // 押している間に、一覧の描き直しを起こす（スクロールの出来事と、描き直しを 2 回）
    await app.send('scroll', { target: '#memo-list', dx: 0, dy: 0 });
    await app.send('frame');
    await app.send('frame');
    await app.mouse('up', x, y);
    await app.waitFor((s) => s.doc?.title === X('クリック', 'ほか'), { message: '押している間に描き直すと、クリックしたメモが開かない' });
  });
});

// ---------- タグの一覧 ----------

// サイドバーのタグの一覧: 1 行に 1 つ、名前順。「親/子」は木にして開閉でき、開閉は再起動しても残る
describe('タグの一覧', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'a.md': '#日報 #A社 #db/postgres\n',
        'b.md': '#日報 #todo\n',
        'c.md': '#日報 #db/mysql\n',
      },
    });
    await app.waitFor((s) => s.sidebar?.tags.length > 0, { message: 'タグの欄に行がありません' });
  });
  after(() => app?.kill());

  // 描いているタグの行（`名前 件数`、絞り込み中なら ` *`）
  const rows = async () => {
    const s = (await app.state()).sidebar;
    const drawn = new Set((await app.elements('tag-')).filter((e) => e.visible).map((e) => e.id));
    return s.tags.filter((t) => drawn.has(t.id)).map((t) => `${t.tag} ${t.n}${t.active ? ' *' : ''}`);
  };
  const tagRow = async (tag) => (await app.state()).sidebar.tags.find((t) => t.tag === tag);
  // 状態の行が、すべて描かれるまで待つ（起動し直した直後は、描く前の状態を読むことがある）
  const drawn = () =>
    waitUntil(async () => {
      const s = (await app.state()).sidebar;
      return s?.tags.length && (await rows()).length === s.tags.length;
    }, { message: 'タグの欄の行が描かれません' });

  it('件数ではなく名前順に、1 行に 1 つ並べ、「親/子」は親の下に出す。見出しの数は書かれているタグの種類', async () => {
    await drawn();
    assert.deepEqual(await rows(), ['A社 1', 'db 2', 'db/mysql 1', 'db/postgres 1', 'todo 1', X('日報 3', '日報 2')]);
    assert.equal((await app.state()).sidebar.tag_kinds, 5);
  });

  // タグが少なければ、タグの欄は中身の高さで止め（下に空きを作らない）、余りはツリーが使う
  it('タグが少ないと、タグの欄は中身の高さで止まり、残りはツリーが使う', async () => {
    const body = await box(app, 'tag-rows');
    const tagRows = (await app.elements('tag-')).filter((e) => /^tag-\d+$/.test(e.id)).sort((a, b) => a.bounds[1] - b.bounds[1]);
    const last = tagRows.at(-1);
    const pane = await box(app, 'tag-pane');
    // 最後の行の下の空き（下の余白だけ。窓枠は 4px、ほかは 6px。app/side_panes.rs の tag_pane）
    const m = { blank: body.bottom - (last.bounds[1] + last.bounds[3]), scrolls: !body.visible || body.visible[3] + 0.5 < body.h, list: (await box(app, 'list-box')).h, tag: pane.h };
    assert.ok(m.blank >= 0 && m.blank <= 6.5 && !m.scrolls, `タグの欄が中身の高さではありません: ${JSON.stringify(m)}`);
    assert.ok(m.list > m.tag * X(2, 20) + 10, `余りがツリーに回っていません: ${JSON.stringify(m)}`);
  });

  it('名前をクリックすると絞り込み、もう一度クリックすると外す。親で絞り込むと子のタグのメモも出る', async () => {
    const memos = async () => {
      const s = await app.state();
      return s.rows.filter((r) => r.startsWith('memo:')).map((r) => s.memos.find((m) => `memo:${m.file}` === r).title).sort();
    };
    const db = await tagRow('db');
    await app.click(`#${db.id}`);
    await app.waitFor((s) => s.rows.filter((r) => r.startsWith('memo:')).length === 2, { message: 'db で絞り込めません' });
    assert.deepEqual(await memos(), X(['a', 'c'], ['a', 'b']));
    assert.ok((await rows()).includes('db 2 *'), '絞り込み中の行が選択中の色になっていない');
    await app.click(`#${db.id}`);
    await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
  });

  it('親の矢印で子を閉じ・開き（絞り込みはしない）、閉じたままなら再起動しても閉じている', async () => {
    const closed = ['A社 1', 'db 2', 'todo 1', '日報 3'];
    await app.click(`#${(await tagRow('db')).arrow}`);
    await waitUntil(async () => (await rows()).length === 4, { message: '矢印で子が閉じません' });
    assert.deepEqual(await rows(), closed);
    assert.equal((await app.state()).search, '', '矢印で絞り込んだ');
    await app.restart();
    await drawn();
    assert.deepEqual(await rows(), X(closed, [...closed, 'x']));
    await app.click(`#${(await tagRow('db')).arrow}`);
    await waitUntil(async () => (await rows()).length === 6, { message: '矢印で子が開きません' });
    assert.deepEqual(await rows(), ['A社 1', 'db 2', 'db/mysql 1', 'db/postgres 1', 'todo 1', '日報 3']);
  });
});

// （jade-rs）R190: 帳面のタグ・ステータスの欄は、縦書きの名前の帯の長さより低くしない（themes.css 465 行「名前が切れないよう、
//   欄の高さはふだん名前の長さ以上になる（帯が中身の高さに数えられる）」。帯は、上下の余白 8px・矢印 14px・間 4px・名前 1 字
//   1.25em（字と .25em の字間）・件数（間 4px と上の余白 4px と 1em）。Electron 版のタグの欄（タグ 2 種類）は 83.4px）。
//   jade-rs は中身（行）の高さで欄を縮め、タグが 2 行に減ると、帳面だけ、ステータス・タグの欄が Electron 版より 25px ほど下に
//   ずれていた（2026-12-02。字の突き合わせの 15-notice で、札の色の違いに見えた）
describe('（jade-rs）帳面のタグの欄は、名前の帯の長さより低くしない（R190）', () => {
  const launch = (theme, tags) =>
    App.launch({
      files: Object.fromEntries(tags.map((t, i) => [`メモ${i}.md`, `# メモ${i}\n#${t}\n`])),
      prefs: { theme, shape: 'frame', windowGlass: false },
    });
  // 帯の長さ（Electron 版の式。--fs-xs は 12px）
  const BAND = 8 + 14 + 4 + 2 * 12 * 1.25 + 4 + 4 + 12 + 8;
  for (const [what, tags] of [['タグ 2 種類', ['会議', 'タグ']], ['タグ 1 種類', ['会議']]]) {
    it(`（jade-rs）帳面・${what}: タグの欄の高さは、帯の長さ（${BAND}px）`, async () => {
      const app = await launch('ledger', tags);
      try {
        await app.waitFor(async () => (await box(app, 'tag-box'))?.h > 0, { message: 'タグの欄が出ない' });
        const h = (await box(app, 'tag-box')).h;
        assert.ok(Math.abs(h - BAND) <= 2, `タグの欄の高さ ${h.toFixed(1)}px（帯の長さ ${BAND}px）`);
      } finally {
        app.kill();
      }
    });
  }

  it('（jade-rs）帳面・タグ 6 種類: 中身（行）の方が長ければ、中身の高さ（帯の長さに縮めない）', async () => {
    const app = await launch('ledger', ['a1', 'a2', 'a3', 'a4', 'a5', 'a6']);
    try {
      await app.waitFor(async () => (await box(app, 'tag-box'))?.h > 0, { message: 'タグの欄が出ない' });
      const h = (await box(app, 'tag-box')).h;
      assert.ok(h > BAND + 20, `タグの欄の高さ ${h.toFixed(1)}px（行 6 つ分は帯の長さ ${BAND}px より高いはず）`);
    } finally {
      app.kill();
    }
  });

  it('（jade-rs）Light（帯の無い形）: タグの欄は中身（行）の高さのまま（タグ 1 種類と 2 種類で、1 行分違う）', async () => {
    const heights = [];
    for (const tags of [['会議'], ['会議', 'タグ']]) {
      const app = await launch('light', tags);
      try {
        await app.waitFor(async () => (await box(app, 'tag-box'))?.h > 0, { message: 'タグの欄が出ない' });
        heights.push((await box(app, 'tag-box')).h);
      } finally {
        app.kill();
      }
    }
    const d = heights[1] - heights[0];
    assert.ok(d >= 20 && d <= 40, `Light のタグの欄が、1 行増えて ${d.toFixed(1)}px 変わった（1 行分のはず。${heights.map((h) => h.toFixed(1)).join(' → ')}）`);
  });
});

// （jade-rs）R190 の続き（レビューの指摘）: 帯の長さの式の端と、床が掛からない所
describe('（jade-rs）帳面の欄の帯の長さ（R190 の続き）', () => {
  const launch = (files, more = {}) => App.launch({ files, prefs: { theme: 'ledger', shape: 'frame', windowGlass: false, ...(more.prefs ?? {}) }, uiState: more.uiState ?? {} });
  const tagged = (tags) => Object.fromEntries(tags.map((t, i) => [`メモ${i}.md`, `# メモ${i}\n#${t}\n`]));
  // 帯の長さ（Electron 版の式）。xs は --fs-xs（max(12px, --fs-ui − 2px)）。タグの欄の件数の要素は空でも、間 4px と上の余白 4px が付く
  //   （tags.js 191 行。Electron 版で測った帯は、0 種類 72.4px・1〜2 種類 84.4px。件数の高さは 9・10・100 でも 1em）
  //   件数の要素が無い（ステータスの欄）ときは、名前の最後の字の後の字間（.25em）が付かない（Electron 版で測った帯は 106.5px）
  const band = (chars, count, xs = 12) => 8 + 14 + 4 + chars * xs * 1.25 + (count === null ? -xs * 0.25 : 8 + (count ? xs : 0)) + 8;
  const tagH = async (app) => {
    await app.waitFor(async () => (await box(app, 'tag-box'))?.h > 0, { message: 'タグの欄が出ない' });
    return (await box(app, 'tag-box')).h;
  };

  it('（jade-rs）帳面・タグ 0 種類: タグの欄は、件数の無い帯の長さ（72px。Electron 版 72.4px）', async () => {
    const app = await launch({ 'メモ.md': '# メモ\n本文\n' });
    try {
      const h = await tagH(app);
      assert.ok(Math.abs(h - band(2, 0)) <= 2, `タグの欄の高さ ${h.toFixed(1)}px（帯の長さ ${band(2, 0)}px）`);
    } finally {
      app.kill();
    }
  });

  it('（jade-rs）帳面・画面の字が大きい（uiSize 17。--fs-xs 15px。字の大きさの設定は 12〜17px）: 帯の長さは字の大きさに比例する', async () => {
    const app = await launch(tagged(['会議', 'タグ']), { prefs: { uiSize: 17 } });
    try {
      const h = await tagH(app);
      assert.ok(Math.abs(h - band(2, 2, 15)) <= 2, `タグの欄の高さ ${h.toFixed(1)}px（帯の長さ ${band(2, 2, 15)}px）`);
    } finally {
      app.kill();
    }
  });

  it('（jade-rs）帳面・低い窓: タグの欄は、帯の長さより低く縮む（Electron 版と同じく、名前の下を切る。themes.css 464 行）', async () => {
    const app = await launch(tagged(['会議', 'タグ']));
    try {
      await tagH(app);
      await app.resize(1280, 300);
      await app.send('frame');
      const h = (await box(app, 'tag-box'))?.h ?? 0;
      assert.ok(h < band(2, 2) - 5, `低い窓でも、タグの欄が ${h.toFixed(1)}px（帯の長さ ${band(2, 2)}px）のまま縮まない`);
    } finally {
      app.kill();
    }
  });

  // 仕切りで決めた高さ（.fixed）でも、帳面は帯の長さより低くしない（欄の高さは、帯と中身の高い方。Electron 版で測った:
  //   タグ 40px → 84.2px・ステータス 30px → 107.3px。Light は仕切りの高さのまま）
  it('（jade-rs）帳面・仕切りで決めた高さ（タグ 40px・ステータス 30px）: どちらの欄も、帯の長さより低くしない', async () => {
    const app = await launch({ 'メモ.md': '---\nstatus: active\n---\n# メモ\n#会議 #タグ\n' }, { uiState: { sidePaneHeights: { tag: 40, status: 30 } } });
    try {
      const h = await tagH(app);
      assert.ok(Math.abs(h - band(2, 2)) <= 2, `タグの欄の高さ ${h.toFixed(1)}px（帯の長さ ${band(2, 2)}px）`);
      const st = (await app.state()).targets['status-pane']?.[3] ?? 0;
      assert.ok(Math.abs(st - band(5, null)) <= 2, `ステータスの欄の高さ ${st.toFixed(1)}px（帯の長さ ${band(5, null)}px）`);
    } finally {
      app.kill();
    }
  });

  it('（jade-rs）帳面・タグの欄を閉じたとき: 帯は横に寝かせた 1 行になり、帯の長さの床は掛からない', async () => {
    const app = await launch(tagged(['会議', 'タグ']), { uiState: { tagPaneOpen: false } });
    try {
      // 閉じた欄は箱（tag-box）を出さないので、見出し（tag-head）の高さで見る
      await app.waitFor(async () => (await box(app, 'tag-head'))?.h > 0, { message: 'タグの欄の見出しが出ない' });
      const h = (await box(app, 'tag-head')).h;
      assert.ok(h < 40, `閉じたタグの欄が ${h.toFixed(1)}px（帯の長さ ${band(2, 2)}px の床が掛かった）`);
    } finally {
      app.kill();
    }
  });
});
