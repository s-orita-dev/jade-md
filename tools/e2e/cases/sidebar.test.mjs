// Electron 版の test/e2e/sidebar.test.js を書き起こしたもの。サイドバー（お気に入り・タグ・ステータス・フォルダ）
//   jade-rs のサイドバーは、検索の欄より下が 1 本の一覧（2026-12-22。app/side_list.rs）。Electron 版の欄の高さ・仕切り・欄の中の
//   スクロールは無いので、それだけを見るケースは無くした（docs/parity-e2e.tsv の n/a の行）。要素の id:
//     お気に入りの見出し → #fav-head、行 → #fav-<メモの番号>、ステータス → #status-head・#status-<番号>、
//     タグ → #tag-head・#tag-<番号>・#tag-more、一覧 → #list-box。上の行の並びは、状態の sidebar.heads
import assert from 'node:assert/strict';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, waitUntil, withApp, X } from '../lib.mjs';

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
const heads = async (app) => (await app.state()).sidebar.heads;
// 一覧の中を dy だけ送る
const scrollList = async (app, dy) => {
  await app.scroll('#list-box', dy);
  await app.send('frame');
};

const near = (a, b, d = 1) => Math.abs(a - b) <= d;
// 一覧の一番下の行のメモ
const lastMemo = async (app) => `row:${(await app.state()).rows.at(-1)}`;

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
  if (!(await shownBox(app, 'fav-head'))) return null;
  return (await app.state()).sidebar.favorites.map((f) => f.title);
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

// 見えている行（上の行・見出し・ツリーの行）が、上から重ならずに並ぶか。重なっている組を返す
async function overlaps(app) {
  const rows = (await app.elements(''))
    .filter((e) => /^(new-memo|status-head|tag-head|tag-more|fav-head|(status|tag|fav|dir|tree-memo)-\d+)$/.test(e.id) && e.visible)
    .sort((a, b) => a.bounds[1] - b.bounds[1]);
  assert.ok(rows.length > 5, '行が見えていません（テストの前提）');
  return rows.slice(1).flatMap((r, i) => (r.bounds[1] + X(0.5, -1000) >= rows[i].bounds[1] + rows[i].bounds[3] ? [] : [`${rows[i].id} と ${r.id}`]));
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
      assert.ok((await box(app, 'fav-head')).bottom <= (await app.target('row:dir:vault')).y + X(0.5, -1000), 'お気に入りがフォルダの上にありません');
    },
  );

  it('コマンドパレットからも追加でき、足した順に並ぶ', async () => {
    await app.openMemo('手順');
    await app.command('このメモをお気に入りに追加');
    await app.waitFor((s) => s.sidebar.favorites.length === 2, { message: '欄に増えません' });
    assert.deepEqual(await favTitles(app), X(['メモ', '手順'], ['手順', 'メモ']));
  });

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
    await waitUntil(async () => (await shownBox(app, 'fav-head')) === X(false, true), { message: '欄が消えません' });
  });
});

// ---------- お気に入りの行 ----------

describe('お気に入りの欄の大きさ', () => {
  let app;
  before(async () => {
    app = await launchWithFavorites();
  });
  after(() => app?.kill());

  it('（jade-rs）12 件とも 1 本の一覧に並び、ツリーと一緒に送られる', async () => {
    assert.deepEqual((await heads(app)).filter((h) => h.startsWith('fav:')), X(FAVS, []).map((t) => `fav:vault/${t}.md`));
    const top = (await favRows(app))[0].bounds[1];
    await scrollList(app, 100);
    assert.ok(near((await favRows(app))[0].bounds[1], top - X(100, 0), 2), 'お気に入りが一覧と一緒に送られません');
    // 一番下まで送ると、ツリーの最後のメモが見え、お気に入りは上に隠れる
    await scrollList(app, 10_000);
    assert.ok(await app.shown(await lastMemo(app)), '一番下まで送れません');
    assert.equal((await favRowsAll(app)).filter((e) => e.visible).length, 0);
    await scrollList(app, -10_000);
    assert.equal((await app.state()).sidebar.top, 0);
  });

  it(
    '欄のメモをクリックすると開き、右クリックで外せる',
    async () => {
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
  //   印は、落とせる所の 1px の破線の枠（app/sidebar.rs の drop_mark。2026-12-21 から 1px）。持ってくる前に無かった枠が増えたら、印が付いた
  const dropFile = (a) => join(a.dir, '取り込み.md');
  const marks = async (name) => (await app.send('painted', { target: name })).quads.filter((q) => q.border_widths.every((w) => w >= 1) && !q.border_color.endsWith('00')).length;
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
      // 取り込み先の印は、見えているフォルダの見出しに付く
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
    // お気に入りの下にある「フォルダ」の見出しが、窓の下に隠れる高さにする
    await resizeView(app, 1000, 300);
    await app.send('frame');
    const [first] = await favRows(app);
    const side = await box(app, 'side-blank');
    await remember(`#${first.id}`);
    await app.area('sidebar', 'file_drag', { kind: 'enter', target: `#${first.id}`, paths: [dropFile(app)] });
    await app.area('sidebar', 'file_drag', { kind: 'move', target: `#${first.id}` });
    await app.send('frame');
    const out = {
      folderDrawn: await app.shown('row:dir:vault'),
      rowMarked: await marked(`#${first.id}`),
      // 一覧全体には印を付けない（一覧と同じ幅の枠が無い）
      wholeList: (await app.painted('#side-blank')).quads.some((q) => q.border_widths.every((w) => w >= 1) && !q.border_color.endsWith('00') && q.bounds[2] >= side.w - 2),
    };
    await app.area('sidebar', 'file_drag', { kind: 'leave' });
    await app.send('frame');
    out.cleared = !(await marked(`#${first.id}`));
    await resetView(app);
    assert.deepEqual(out, { folderDrawn: false, rowMarked: X(true, false), wholeList: false, cleared: true });
  });

  it('（jade-rs）ウィンドウが低くても、行が重ならず、送れば最後のメモまで見える', async () => {
    await resizeView(app, 1000, 480);
    try {
      assert.deepEqual(await overlaps(app), []);
      await scrollList(app, 10_000);
      const last = await app.target(await lastMemo(app));
      const list = await box(app, 'list-box');
      assert.ok(last.y + last.h <= list.bottom + 0.5, '最後のメモが下に切れています');
      await scrollList(app, -10_000);
    } finally {
      await resetView(app);
    }
  });

  it('（jade-rs）サイドバーを閉じたまま起動し、あとで開いても、先頭から全部並ぶ', async () => {
    const n = (await app.state()).sidebar.favorites.length;
    await app.click('#rail-sidebar');
    await app.waitFor((s) => s.sidebar.shown === false, { message: 'サイドバーが閉じません' });
    await app.restart();
    await app.waitFor((s) => s.sidebar?.shown === false && s.sidebar.favorites.length === n, { timeout: 8000, message: '閉じたまま起動できません' });
    await app.click('#rail-sidebar');
    await app.waitFor((s) => s.sidebar.shown, { message: 'サイドバーが開きません' });
    assert.equal((await favRows(app)).length, X(n, 0));
    assert.equal((await app.state()).sidebar.top, 0);
  });
});

// ---------- 検索している間の、ステータス・タグの行 ----------

describe('検索している間のステータス・タグの欄', () => {
  let app;
  // ステータスは開き、タグは畳んだ形で起動する。前の版の開閉・高さの鍵も入れておく
  const OLD = { statusPaneOpen: false, tagPaneOpen: true, sidePaneHeights: { status: 70, tag: 90 } };
  before(async () => {
    app = await launchWithFavorites(null, { sideStatusOpen: true, sideTagsOpen: false, ...OLD });
  });
  after(() => app?.kill());

  const search = (q) => app.area('search', 'set', { q });
  // お気に入りより上の行
  const nav = async () => (await heads(app)).filter((h) => !h.startsWith('fav'));
  const STATUS = ['status:active', 'status:on-hold', 'status:done', 'status:dropped'];
  const USUAL = ['new', 'status-head', ...STATUS, 'tag-head'];
  const is = (want, message) => waitUntil(async () => JSON.stringify(await nav()) === JSON.stringify(want), { message }).catch(async (e) => assert.deepEqual(await nav(), want, e.message));

  it('はじめは、覚えている開閉・高さで出ている（テストの前提）', () => is(X(USUAL, []), '覚えた開閉になりません'));

  it('（jade-rs）語で検索すると、ステータスもタグも見出しごと出さない。消すと元の開閉に戻り、覚えた値も前の版の鍵も変わらない', async () => {
    await search('本文');
    await is(X(['new'], USUAL), '検索中もステータスかタグが出ています');
    await search('');
    await is(USUAL, '元の開閉に戻りません');
    await app.click('#tag-head');
    await app.click('#tag-head');
    const u = await waitUntil(() => app.appFile('ui-state.json'));
    assert.deepEqual({ statusPaneOpen: u.statusPaneOpen, tagPaneOpen: u.tagPaneOpen, sidePaneHeights: u.sidePaneHeights }, OLD);
  });

  it('ステータスの欄の行のクリックで絞り込むと、ステータスもタグも欄は出たまま', async () => {
    const id = (await app.state()).sidebar.status.find((r) => r.key === 'active').id;
    await app.click(`#${id}`);
    await app.waitFor((s) => s.search === 'status:active', { message: '絞り込めません' });
    await is(X(USUAL, []), '絞り込むと行が消えます');
    await app.click(`#${id}`);
    await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
  });

  it('タグの欄の行のクリックで絞り込むと、ステータスもタグも欄は出たまま', async () => {
    await app.click('#tag-head');
    const id = (await app.state()).sidebar.tags.find((t) => t.tag === 'タグ01').id;
    await app.click(`#${id}`);
    await app.waitFor((s) => s.search === 'tag:タグ01', { message: '絞り込めません' });
    // 畳んでも、絞り込み中のタグだけは残る（押して外せる）
    await app.click('#tag-head');
    await is(X([...USUAL, 'tag:タグ01'], USUAL), '畳むと、絞り込み中のタグが見えません');
    await app.click(`#${id}`);
    await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
    await is(USUAL, '外したタグが残っています');
  });

  it('語と組み合わせると、条件に入っている欄だけを出す', async () => {
    await search('本文 status:active');
    await is(['new', 'status-head', ...X(STATUS, [])], '条件に入っている方だけになりません');
    await search('本文 tag:タグ20');
    await is(['new', 'tag-head', 'tag:タグ20'], '条件に入っている方だけになりません');
    await search('');
    await is(USUAL, '元の開閉に戻りません');
  });

  it('検索したまま開き直しても、覚えている開閉・高さは変わらない', async () => {
    await search('本文');
    await is(['new'], '検索中もステータスかタグが出ています');
    await app.restart();
    await app.waitFor((s) => s.sidebar?.favorites.length === 12, { timeout: 8000, message: '開き直せません' });
    await is(X(USUAL, []), '開閉が変わりました');
  });
});

// ---------- 1 本の一覧 ----------

describe('（jade-rs）1 本の一覧', () => {
  const TAGS = Array.from({ length: 12 }, (_, i) => `印${pad(i + 1)}`);
  const FILES = { 'a.md': `---\nstatus: active\n---\n${TAGS.map((t) => `#${t}`).join(' ')}\n`, 'sub/b.md': 'b\n' };

  it('（jade-rs）初めはステータスもタグも畳み、お気に入りが無ければ見出しも出さない。前の版の開閉の値は使わない', () =>
    withApp({ files: FILES, uiState: { statusPaneOpen: true, tagPaneOpen: true } }, async (app) => {
      assert.deepEqual(await heads(app), X(['new', 'status-head', 'tag-head'], []));
    }));

  it('（jade-rs）タグは初めの 8 個と「ほか N 個を表示」。押すと全部出て、畳んで開くと 8 個に戻る。絞り込み中のタグは 9 個目より後でも出る', () =>
    withApp({ files: FILES }, async (app) => {
      const tags = async () => (await heads(app)).filter((h) => h.startsWith('tag:') || h.startsWith('tag-more'));
      const of = (list) => list.map((t) => `tag:${t}`);
      const first = [...of(TAGS.slice(0, 8)), X('tag-more:4', 'tag-more:3')];
      await app.click('#tag-head');
      assert.deepEqual(await tags(), first);
      await app.area('search', 'set', { q: 'tag:印12' });
      await app.waitFor((s) => s.search === 'tag:印12');
      assert.deepEqual(await tags(), [...of(TAGS.slice(0, 8)), 'tag:印12', 'tag-more:3']);
      await app.area('search', 'set', { q: '' });
      await app.click('#tag-more');
      assert.deepEqual(await tags(), of(TAGS));
      await app.click('#tag-head');
      assert.deepEqual(await tags(), []);
      await app.click('#tag-head');
      assert.deepEqual(await tags(), first);
      // 開閉は覚える
      await app.restart();
      assert.deepEqual(await tags(), first);
    }));

  // 画面に出ている文字（1 行につないだ物）
  const textOf = async (app, name) => (await app.painted(name)).glyphs.filter((g) => g.font && !g.color.endsWith('00')).sort((a, b) => a.bounds[0] - b.bounds[0]).map((g) => g.font.text).join('');

  it('（jade-rs）ルートが 1 つなら見出しは「フォルダ」、2 つなら名前。どちらも、押して開閉・置き先・右クリックのメニューが効く', async () => {
    for (const names of [['仕事'], ['仕事', '私用']]) {
      await withApp({ roots: names.map((name) => ({ name, files: { '甲.md': 'a\n' } })) }, async (app) => {
        for (const n of names) assert.equal(await textOf(app, `row:dir:${n}`), X(names.length > 1 ? n : 'フォルダ', ''));
        const last = names.at(-1);
        const memo = `row:memo:${last}/甲.md`;
        assert.ok(await app.shown(memo));
        await app.click(`row:dir:${last}`);
        await waitUntil(async () => !(await app.shown(memo)), { message: '見出しを押しても畳めません' });
        assert.equal((await app.state()).focus_folder, X(last, null), '置き先になりません');
        await app.click(`row:dir:${last}`);
        await waitUntil(() => app.shown(memo), { message: '見出しを押しても開きません' });
        await app.rightClick(`row:dir:${last}`);
        await app.waitFor((s) => s.targets['menu:サイドバーから外す'], { message: '見出しの右クリックに、ルートのメニューが出ません' });
        await app.key('Escape');
        // 名前の欄（新規フォルダ）は、置き先のルートの中に出る
        await app.click('#new-folder');
        const input = await app.target('#tree-input');
        const root = await app.target(`row:dir:${last}`);
        assert.ok(near(input.y, root.y + root.h, 3), '名前の欄が、置き先のルートのすぐ下に出ません');
        await app.key('Escape');
      });
    }
  });

  // 2026-12-27 のユーザーの決め: 前は一覧の「新規メモ」だけが名前の欄を出し、設定の「保存先」も見なかった
  it('（jade-rs）一覧の「新規メモ」は、タブの＋と同じく、名前を聞かずに新しいメモを開き、すぐ本文に打てる', async () => {
    for (const [prefs, dir] of [[null, 'sub'], [{ newMemoFolder: 'vault/受信' }, '受信']]) {
      for (const [button, title] of [['#tab-new-1', 'タブから'], ['#new-memo', '一覧から']]) {
        await withApp({ files: { ...FILES, '受信/c.md': 'c\n' }, prefs }, async (app) => {
          await app.click('row:dir:vault/sub');
          await app.waitFor((s) => s.focus_folder === 'vault/sub', { message: 'sub が置き先になりません（前提）' });
          await app.click(button);
          const s = await app.waitFor((s) => s.tree_input || (s.doc && s.focus === 'editor'), { message: `${button}: 新しいメモの本文にフォーカスが来ません` });
          assert.ok(!s.tree_input, `${button}: 一覧に名前の欄が出ました`);
          assert.equal(s.tabs.length, X(1, 2), `${button}: 新しいメモのタブが 1 つ開きません`);
          await app.type(title);
          await app.key('Ctrl+S');
          await app.waitFor((s) => s.doc?.file === `vault/${dir}/${title}.md` && !s.doc.dirty, { message: `${button}: 「${dir}」に保存されません` });
        });
      }
    }
  });

  // 一覧の「新規メモ」が名前の欄を出さなくなったので、名前を先に決めて作る道はコマンドパレットだけになった
  it('（jade-rs）コマンドパレットの「新規メモ（名前を決めて作成）」は、選択中のフォルダに名前の欄を出し、その名前のメモを作って開く', () =>
    withApp({ files: FILES }, async (app) => {
      await app.click('row:dir:vault/sub');
      await app.waitFor((s) => s.focus_folder === 'vault/sub', { message: 'sub が置き先になりません（前提）' });
      await app.command('新規メモ（名前を決めて作成）');
      await app.waitFor((s) => s.tree_input, { message: '一覧に名前の欄が出ません' });
      await app.type('決めた名前');
      await app.key('Enter');
      const want = X('vault/sub/決めた名前.md', 'vault/決めた名前.md');
      await app.waitFor((s) => s.doc?.file === want, { message: `「${want}」が開きません` });
      assert.ok(app.exists('sub/決めた名前.md'), 'sub に 決めた名前.md が無い');
    }));

  it('（jade-rs）見出しの上にファイルを持ってくると、そのルートへの取り込みとして受け付ける', () =>
    withApp({ files: FILES }, async (app) => {
      const dashed = async () => (await app.painted('row:dir:vault')).quads.filter((q) => q.border_widths.every((w) => w >= 1) && !q.border_color.endsWith('00')).length;
      const before = await dashed();
      await app.area('sidebar', 'file_drag', { kind: 'enter', target: 'row:dir:vault', paths: [app.path('a.md')] });
      await app.area('sidebar', 'file_drag', { kind: 'move', target: 'row:dir:vault' });
      await app.send('frame');
      const during = await dashed();
      await app.area('sidebar', 'file_drag', { kind: 'leave' });
      assert.ok(during > before + X(0, 100), '見出しに取り込み先の印が付きません');
    }));

  it('（jade-rs）件数は、マウスを乗せた行にだけ出る', () =>
    withApp({ files: FILES }, async (app) => {
      const row = 'row:dir:vault/sub';
      await app.mouse('move', 700, 400);
      await app.send('frame');
      assert.equal(await textOf(app, row), 'sub');
      const b = await app.target(row);
      await app.mouse('move', b.x + 40, b.y + b.h / 2);
      await app.send('frame');
      assert.equal(await textOf(app, row), X('sub1', 'sub'));
    }));

  it('（jade-rs）上の行（新規メモ・タグなど）を押しても置き先は変わらず、右クリックで一覧のメニューは出ない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.click('row:dir:vault/sub');
      for (const id of ['#tag-head', '#status-head']) {
        await app.click(id);
        assert.equal((await app.state()).focus_folder, X('vault/sub', null));
        await app.rightClick(id);
        await app.send('frame');
        assert.deepEqual(Object.keys((await app.state()).targets).filter((t) => t.startsWith('menu:')), []);
      }
    }));

  it('（jade-rs）行の左右の余白を押しても、その高さのメモが開く。↓ で選んだメモは、見える所まで送られる', () => {
    const files = Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`m${pad(i)}.md`, `${i}\n`]));
    return withApp({ files }, async (app) => {
      const list = await box(app, 'list-box');
      const row = await app.target('row:memo:vault/m03.md');
      await app.clickAt(list.x + 2, row.y + row.h / 2);
      await app.waitFor((s) => s.doc?.title === X('m03', 'm04'), { message: '左の余白を押しても開きません' });
      await app.key('Ctrl+Shift+F');
      await app.key('ArrowDown', 45);
      const s = await app.waitFor((s) => Number(s.doc?.title.slice(1)) > 30, { message: '↓ でメモが開きません' });
      const b = await app.target(`row:memo:vault/${s.doc.title}.md`);
      assert.ok(b.y >= list.y && b.y + b.h <= list.bottom, '開いたメモの行が見えていません');
    });
  });

  it('（jade-rs）送った後でフォルダを開閉しても、見えている所は動かない', () => {
    const files = Object.fromEntries(Array.from({ length: 80 }, (_, i) => [`d${pad(i >> 2)}/m${pad(i)}.md`, `${i}\n`]));
    return withApp({ files }, async (app) => {
      await scrollList(app, 1200);
      const list = await box(app, 'list-box');
      const [first, dir] = [(await treeRows(app))[1], (await treeRows(app)).filter((e) => e.id.startsWith('dir-') && e.visible[1] > list.y + 200)[0]];
      await app.click(`#${dir.id}`);
      await app.send('frame');
      const after = await box(app, first.id);
      assert.ok(near(after.y, first.bounds[1] + X(0, 50), 1), `${first.bounds[1]} → ${after.y}`);
    });
  });
});

// タグ・ステータスの行を押して絞り込んだとき、押した行を同じ高さに残し、結果も見せる（side_list.rs の keep_pressed_row）。
//   前は、検索が変わるたびに一覧を先頭へ戻していて、下の方のタグを押すと、押した行も結果も見えなくなった（2026-12-22 のレビュー）
describe('（jade-rs）行を押して絞り込んだときの、一覧の送り方', () => {
  const FILES = Object.fromEntries(Array.from({ length: 80 }, (_, i) => [`m${pad(i)}.md`, `---\nstatus: ${['active', 'on-hold', 'done', 'dropped'][i % 4]}\n---\n#札${pad(i % 40)}${i < 40 ? ' #札05' : ''}\n`]));
  // （札05 は 40 件に付ける。結果が短くて一覧が送れなくなる場合と分けるため）
  const tagId = async (app, tag) => `#${(await app.state()).sidebar.tags.find((t) => t.tag === tag).id}`;
  // 押して、絞り込みが変わるのを待ち、描き終える
  const press = async (app, id, want) => {
    const y = (await app.target(id)).y;
    await app.click(id);
    await app.waitFor((s) => s.search === want, { message: `検索が「${want}」にならない` });
    await app.send('frame');
    await app.send('frame');
    return y;
  };
  const inView = async (app, name) => {
    const list = await box(app, 'list-box');
    const b = (await app.bounds(name))?.bounds;
    return !!b && b[1] >= list.y - 0.5 && b[1] + b[3] <= list.bottom + 0.5;
  };
  const open = { sideStatusOpen: true, sideTagsOpen: true };

  it('（jade-rs）全部出したタグの下の方を押すと、8 個と押したタグに畳み直し、押した行も最初の結果も見える', () =>
    withApp({ files: FILES, uiState: { sideTagsOpen: true } }, async (app) => {
      await app.click('#tag-more');
      await scrollList(app, 700);
      const id = await tagId(app, '札35');
      await press(app, id, 'tag:札35');
      assert.deepEqual((await heads(app)).filter((h) => h.startsWith('tag')), ['tag-head', ...Array.from({ length: 8 }, (_, i) => `tag:札${pad(i)}`), X('tag:札35', ''), 'tag-more:31']);
      assert.ok(await inView(app, id), '押したタグが見えない');
      assert.ok(await inView(app, 'row:memo:vault/m35.md'), '最初の結果が見えない');
    }));

  for (const h of [800, 420]) {
    it(`（jade-rs）窓の高さ ${h}px: 押したタグは同じ高さに残り、もう一度押して外しても、一覧は先頭へ飛ばない`, () =>
      withApp({ files: FILES, uiState: open }, async (app) => {
        await app.resize(1000, h);
        await scrollList(app, 130);
        const id = await tagId(app, '札05');
        const y = await press(app, id, 'tag:札05');
        const at = (await app.target(id)).y;
        // 結果を見せるために上へ送ることはあるが、下へはずれない
        assert.ok(at <= y + X(1, -1000), `押した行が ${y} → ${at}`);
        assert.ok(await inView(app, id), '押したタグが見えない');
        assert.ok(await inView(app, 'row:memo:vault/m00.md'), '最初の結果が見えない');
        const top = (await app.state()).sidebar.top;
        assert.ok(top > 0, '先頭へ戻っている');
        const before = await press(app, id, '');
        assert.ok(near((await app.target(id)).y, before + X(0, 50), 1), '外すと、押した行の高さが変わる');
        assert.equal((await app.state()).sidebar.top, top);
      }));

    it(`（jade-rs）窓の高さ ${h}px: ステータスの行を押しても、外しても、押した行は見えたまま`, () =>
      withApp({ files: FILES, uiState: { sideStatusOpen: true } }, async (app) => {
        await app.resize(1000, h);
        await scrollList(app, 40);
        const id = '#status-2';
        const y = await press(app, id, 'status:done');
        assert.ok((await app.target(id)).y <= y + X(1, -1000));
        assert.ok(await inView(app, id), '押した行が見えない');
        assert.ok(await inView(app, 'row:memo:vault/m02.md'), '最初の結果が見えない');
        assert.ok((await app.state()).sidebar.top > 0, '先頭へ戻っている');
        const before = await press(app, id, '');
        assert.ok(near((await app.target(id)).y, before, 1), '外すと、押した行の高さが変わる');
      }));
  }

  it('（jade-rs）右クリックの「#タグ で絞り込む」でも、押したタグが見える。検索欄に字を打ったときは先頭へ戻る', () =>
    withApp({ files: FILES, uiState: { sideTagsOpen: true } }, async (app) => {
      await app.click('#tag-more');
      await scrollList(app, 700);
      const id = await tagId(app, '札35');
      await app.rightClick(id);
      const s = await app.waitFor((s) => Object.keys(s.targets).some((t) => /^menu:.*絞り込む/.test(t)), { message: 'メニューが出ない' });
      await app.click(Object.keys(s.targets).find((t) => /^menu:.*絞り込む/.test(t)));
      await app.waitFor((s) => s.search === 'tag:札35', { message: '絞り込まない' });
      await app.send('frame');
      assert.ok(await inView(app, id), '押したタグが見えない');
      await app.area('search', 'set', { q: '' });
      await scrollList(app, 900);
      assert.ok((await app.state()).sidebar.top > 0);
      await app.key('Ctrl+Shift+F');
      await app.type('m');
      await app.waitFor((s) => s.search === 'm');
      await app.send('frame');
      assert.equal((await app.state()).sidebar.top, X(0, 1));
    }));
});

describe('（jade-rs）お気に入りの並べ替え', () => {
  it('（jade-rs）行を下へ・上へドラッグすると、その順に並び、開き直しても残る', async () => {
    const names = ['甲', '乙', '丙', '丁'];
    const files = Object.fromEntries(names.map((n) => [`${n}.md`, `${n}\n`]));
    await withApp({ files, uiState: { favorites: names.map((n) => `vault/${n}.md`) } }, async (app) => {
      const drag = async (from, to) => {
        const mid = (b) => [b.x + 60, b.y + b.h / 2];
        const [a, b] = [mid(await app.target(`fav-row:${from}`)), mid(await app.target(`fav-row:${to}`))];
        await app.mouse('move', ...a);
        await app.mouse('down', ...a);
        for (let i = 1; i <= 4; i++) await app.mouse('move', a[0], a[1] + ((b[1] - a[1]) * i) / 4);
        await app.mouse('up', ...b);
        await app.send('frame');
      };
      const order = async () => (await heads(app)).filter((h) => h.startsWith('fav:')).map((h) => h.slice(-4, -3)).join('');
      assert.equal(await order(), '甲乙丙丁');
      await drag(0, 2);
      assert.equal(await order(), X('乙丙甲丁', '甲乙丙丁'));
      await drag(3, 0);
      assert.equal(await order(), '丁乙丙甲');
      await app.restart();
      assert.equal(await order(), '丁乙丙甲');
    });
  });
});

describe('（jade-rs）字の大きさを変えた後の一覧', () => {
  it('（jade-rs）送った後に字を大きくしても、1 回の大きなホイールで一番下まで届く', () => {
    const files = Object.fromEntries(Array.from({ length: 150 }, (_, i) => [`m${String(i).padStart(3, '0')}.md`, 'x\n']));
    return withApp({ files }, async (app) => {
      for (const size of [17, 12]) {
        await scrollList(app, 20_000);
        await scrollList(app, -20_000);
        await app.setPrefs({ uiSize: size });
        await app.send('frame');
        await scrollList(app, X(20_000, 20));
        assert.ok(await app.shown('row:memo:vault/m149.md'), `${size}px: 一番下に届かない`);
        await scrollList(app, -20_000);
      }
    });
  });
});

describe('お気に入りの欄の大きさ（文字サイズ 17px）', () => {
  it('（jade-rs）文字を大きくしても、行が重ならない', async () => {
    const app = await launchWithFavorites({ uiSize: 17 }, { sideStatusOpen: true, sideTagsOpen: true });
    try {
      assert.deepEqual(await overlaps(app), []);
    } finally {
      await app.kill();
    }
  });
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
    await app.send('scroll', { target: '#list-box', dx: 0, dy: 0 });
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
      uiState: { sideTagsOpen: true },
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


