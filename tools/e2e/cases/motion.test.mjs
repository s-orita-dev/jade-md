// Electron 版の test/e2e/motion.test.js を書き起こしたもの。動き（motion.css。メニュー・ダイアログの出方、サイドバーと情報パネルの開閉）
//   ・動きが付くこと（始まった動きの名前で確かめる）
//   ・動きが終わった後は、動きが無いときと同じ状態になること
//   ・動きを付けない条件（設定のオフ・Windows の「アニメーション効果」のオフ・起動の途中・共有モード）
//
// Electron 版は、要素の getAnimations() で始まった動きの名前を読み、finish() で最後まで進めてから終わりの状態を見る。
// jade-rs は、motion.rs が描くたびに残す動きの記録（状態の motion.tracks。areas/motion.rs）を読む:
//   { 要素の id: { kind: 動きの名前, t: 最後の描画での進み（1 で動き終え）, k: パネルの幅の割合, starts: 始まった回数 } }
//   ・動きの名前は motion.css の @keyframes の名前（mo-pop-down・mo-drop・mo-pop・mo-rise）。Electron 版の遷移
//     （サイドバーの clip-path・margin-left、情報パネルの margin-right）にあたる、パネルの開閉は panel-open・panel-close
//   ・時計は本物で、早送りできない。「最後まで進める」は、進みが 1 になるまで待つ（0.18 秒ほど）
//   ・動きの途中の枠は、記録と同じ描画から読む（motion.read。別の命令で読むと、間に描画が入って食い違う）
// Electron 版の #sidebar・#main・#infopanel・#ctxmenu は、jade-rs の id の sidebar・main・side-panel・ctxmenu。
// jade-rs はアプリバーと左端の列（Electron 版の .titlebar・#rail）を無くした（2026-12-02。docs/PARITY.md）。サイドバーは窓の左の端の外から入り、
//   タイトルバーの代わりに、右上の窓の持ち場（win-zone）が動かないことを見る
// OS の「アニメーション効果」は問わずに動かし、オフのときは motion.system で真似る（Electron 版の prefers-reduced-motion の真似）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, known, waitUntil } from '../lib.mjs';

const FILES = { 'メモ.md': '# 見出し\n\n本文\n', 'sub/別のメモ.md': '[[メモ]]\n' };
// Electron 版の既定は情報パネルを閉じている（infopanel.js の ui.infoOpen が無ければ閉じる）。jade-rs の既定は開いている
//   （ui_state.rs の show_panel）ので、同じ並び（情報パネルは閉じている）から始める
const UI = { showPanel: false };
const IDS = ['sidebar', 'main', 'side-panel', 'list-box', 'win-zone', 'ctxmenu', 'quick-results', 'quick-list'];

// 前の描画の、動きの記録と、要素の枠と、窓の中の大きさ（同じ描画から）
const read = (app) => app.area('motion', 'read', { ids: IDS });
// 左右の位置と幅（0.1px に丸める。Electron 版の rect と同じ）。描かれていなければ null（Electron 版の display: none）
const px = (v) => Math.round(v * 10) / 10;
const rectOf = (r) => (r ? { left: px(r.bounds[0]), right: px(r.bounds[0] + r.bounds[2]), width: px(r.bounds[2]) } : null);
const rect = async (app, id) => rectOf((await read(app)).rects[id]);
const display = async (app, id) => ((await read(app)).rects[id] ? 'flex' : 'none');
// id の要素で始まった動きの名前（並べ替えて返す）
const names = (snap, id) => {
  const t = snap.tracks[id];
  return t && t.starts > 0 ? [t.kind] : [];
};
// id の要素でいま動いている動きの名前
const running = (snap, id) => {
  const t = snap.tracks[id];
  return t && t.t < 1 ? [t.kind] : [];
};
// 操作をして、その直後の描画で、id の要素で始まった動きの名前と、そのときの記録・枠を返す
const started = async (app, action, id) => {
  await app.area('motion', 'clear');
  await action();
  const snap = await read(app);
  return { names: names(snap, id), snap };
};
// id の要素の動きを、最後まで進める（進みが 1 になるまで待つ）
const finish = (app, id) =>
  app.waitFor((s) => (s.motion.tracks[id]?.t ?? 1) >= 1, { message: `${id} の動きが終わりません` });
// コマンドパレットを開いたときに、候補の一覧に付く動きの名前（付かなければ 'none'）
const paletteAnimation = async (app) => {
  await app.area('motion', 'clear');
  await app.key('Ctrl+P');
  await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開きません' });
  const [name = 'none'] = names(await read(app), 'cmd-list');
  await app.key('Escape');
  await app.waitFor((s) => s.quick === null, { message: 'コマンドパレットが閉じません' });
  return name;
};
const uiState = (app) => app.appFile('ui-state.json');
// 閉じて起動し直す。起動を待つ間も、描き直しを頼み続ける（命令は窓ができてから順に受け付けられ、1 つごとに描き直しを 1 回待つ）
const restartDrawing = async (app) => {
  await app.close({ keep: true });
  const starting = app.start();
  let up = false;
  // 新しいプロセスを起こすまで（exited が前のプロセスの終了コードのまま）は送らずに待つ。前は、終わった前のプロセスに送り、
  //   返事を 10 秒待った（起動し直す 1 回につき 10 秒の無駄。2026-12-02 のレビュー）
  const pump = (async () => {
    while (!up) {
      if (app.exited === null) await app.send('frame').catch(() => {});
      else await new Promise((r) => setTimeout(r, 25));
    }
  })();
  try {
    await starting;
  } finally {
    up = true;
    await pump;
  }
};
// 動いているものがすべて止まるまで待つ（パネル・出方・乗せたときの色）
const settle = (app) =>
  app.waitFor((s) => Object.values(s.motion.tracks).every((t) => t.t >= 1), { message: '動きが止まりません' });
// 起動の直後（Electron 版の body.booted が付くまで）は、出方の動きを付けない。過ぎるのを待つ
const booted = (app) => app.waitFor((s) => s.motion.booted, { message: '起動の直後が終わりません' });
// 一覧の開閉のボタン（Electron 版の #btn-sidebar）と、情報パネルの開閉のボタン（#btn-info）
const SIDEBAR_BTN = '#rail-sidebar';
const INFO_BTN = '#tb-info';

describe('動き', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES, motion: true, uiState: UI });
    await settle(app);
    await app.openMemo('メモ');
    await booted(app);
  });
  after(() => app?.kill());

  it('既定でオン。コマンドパレットの一覧は動きを付けて出て、終わるとふだんの見た目になる。閉じるときはすぐ消える', async () => {
    assert.ok((await app.state()).motion.setting, '既定で、設定「動き」がオンではありません');
    await app.area('motion', 'clear');
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開きません' });
    const open = await read(app);
    assert.deepEqual(names(open, 'cmd-list'), [X('mo-pop-down', 'none')]);
    // 動いている途中は、上から 6px 下りてくる（ずれは 6px ×（1 − 進み）。同じ描画の進みと枠で見る）。
    //   位置は画面の画素に丸めて描くので、倍率 125% では 0.4px（画素の半分）までずれる
    const mid = open.tracks['cmd-list'].t;
    assert.ok(mid < 1, '一覧が動いている途中を読めていません（読むのが遅れた）');
    const dy = open.rects['quick-list'].bounds[1] - open.rects['quick-results'].bounds[1];
    assert.ok(Math.abs(dy - -6 * (1 - mid)) <= 0.45, `動いている途中の一覧の位置が違います（ずれ ${dy}px・進み ${mid}）`);
    await finish(app, 'cmd-list');
    // 終わると、ずれも薄さも無い（進み 1 = 透明度 1、上の端が箱の上の端と同じ）
    const done = await read(app);
    assert.deepEqual(
      [done.tracks['cmd-list'].t, px(done.rects['quick-list'].bounds[1] - done.rects['quick-results'].bounds[1])],
      [1, 0],
    );
    // 描いた字（位置と色）。透明度も、動きを付けないで開いたとき（下の still）と比べる
    const glyphs = async () => (await app.painted('#quick-list')).glyphs.map((g) => `${g.bounds.map(px)}|${g.color}`);
    const moved = await glyphs();
    assert.ok(moved.length > 0, '一覧に字が描かれていません');
    // 閉じるときは動かさず、次の描画で消える
    await app.key('Escape');
    const after = await read(app);
    assert.equal(after.rects['quick-results'] ? 'flex' : 'none', 'none');
    assert.equal((await app.state()).quick, null);
    // ふだんの見た目: 動きを付けずに開いた一覧と、字の位置と色（透明度）が同じ
    await app.area('motion', 'system', { on: false });
    try {
      await app.key('Ctrl+P');
      await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開きません' });
      assert.deepEqual(moved, await glyphs(), '動き終えた一覧が、動きを付けないときの見た目と違います');
      await app.key('Escape');
      await app.waitFor((s) => s.quick === null, { message: 'コマンドパレットが閉じません' });
    } finally {
      await app.area('motion', 'system', { on: true });
    }
  });

  it(
    'サイドバー: 閉じるときは左へ滑ってから消え、開くときは左の外から元の位置に戻る。幅は変えない',
    known(
      '迷う（直さない）: 違うのは開閉の 0.18 秒の間だけで、その間サイドバーの中身が縮んで折り返す。開き終えた形とできることは同じだが、動きの間の崩れが目で見て分かるので迷った。jade-rs は包む箱の幅を広げ狭めし、箱が狭い間はサイドバーの中身が縮む（開き始めの幅 200px。ふだんは 280px）。Electron 版は幅を保ったまま滑らせる',
      '開き始めに、幅を保ったまま窓の左の外に入っていません',
      async () => {
        const first = await read(app);
        const before = rectOf(first.rects.sidebar);
        const list = rectOf(first.rects['list-box']);
        // 左端の列は無いので、窓の左の端
        const rail = 0;
        const closing = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
        assert.deepEqual(closing.names, ['panel-close']);
        assert.ok(closing.snap.tracks.sidebar.t < 1, '閉じる動きの途中を読めていません（読むのが遅れた）');
        assert.equal(closing.snap.rects.sidebar ? 'flex' : 'none', 'flex', '動いている間は、まだ見えているはずです');
        await finish(app, 'sidebar');
        const closed = await read(app);
        assert.equal(closed.rects.sidebar ? 'flex' : 'none', 'none', `閉じ終えたのにサイドバーが残っています: ${JSON.stringify([closed.tracks.sidebar, closed.rects.sidebar])}`);
        // 本文の側が、空いた分だけ広がっている（窓の左の端から始まる）
        assert.equal((await rect(app, 'main')).left, rail);
        const opening = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
        assert.deepEqual(opening.names, [X('panel-open', 'panel-close')]);
        // 開き始め: 幅はそのままで、窓の左の外に入っている（包む箱の幅の割合 k だけ、窓の左の端の右に出ている。k が 0 なら窓の左の端）。
        //   外に出た部分は切り取ってある（見えている所は窓の左の端より右）
        const o = opening.snap.rects.sidebar;
        const k = opening.snap.tracks.sidebar.k;
        const at = rectOf(o);
        assert.deepEqual(
          [at.width, px(at.right - before.width * k)],
          [before.width, rail],
          `開き始めに、幅を保ったまま窓の左の外に入っていません（幅 ${at.width}・右端 ${at.right}・k ${k}）`,
        );
        assert.ok(!o.visible || o.visible[0] >= rail - 0.1, '開き始めに、窓の左の外に出た所が切り取られていません');
        await finish(app, 'sidebar');
        assert.deepEqual(await rect(app, 'sidebar'), before);
        assert.deepEqual(await rect(app, 'list-box'), list);
      },
    ),
  );

  it('情報パネル: 開くときは右の外から入り、閉じるときは右へ出てから消える。画面は横にスクロールしない', async () => {
    // サイドバーを開いた状態から（前のケースが途中で落ちても、ここは同じ並びで始める）
    if ((await display(app, 'sidebar')) === 'none') await app.click(SIDEBAR_BTN);
    await finish(app, 'sidebar');
    const first = await read(app);
    const width = first.viewport[0]; // 窓の右端
    const zone = rectOf(first.rects['win-zone']);
    const main = rectOf(first.rects.main);
    const opening = await started(app, () => app.click(INFO_BTN), 'info-panel');
    assert.deepEqual(opening.names, ['panel-open']);
    assert.ok(opening.snap.tracks['info-panel'].t < 1, '開く動きの途中を読めていません（読むのが遅れた）');
    assert.equal(rectOf(opening.snap.rects['side-panel']).right > width, true, '開き始めに、右の外にはみ出していません');
    // はみ出した分は切り取るだけで、横にスクロールはできない（横にホイールを回してみて、画面が動かないこと）
    await app.send('scroll', { x: width - 20, y: 400, dx: -50, dy: 0 });
    const scrolled = await read(app);
    assert.deepEqual(
      [rectOf(scrolled.rects['win-zone']), rectOf(scrolled.rects.main).left],
      [zone, main.left],
      'はみ出した分で、横にスクロールできてしまいます',
    );
    const v = scrolled.rects['side-panel'].visible;
    assert.ok(!v || v[0] + v[2] <= width + 0.1, 'はみ出した分が、窓の外に描かれています');
    await finish(app, 'info-panel');
    assert.equal((await rect(app, 'side-panel')).right, X(width, width + 1));
    const closing = await started(app, () => app.click(INFO_BTN), 'info-panel');
    assert.deepEqual(closing.names, ['panel-close']);
    await finish(app, 'info-panel');
    assert.equal(await display(app, 'side-panel'), 'none');
    assert.equal((await rect(app, 'main')).right, width);
  });

  it(
    '右クリックメニューは、動きを付けても画面からはみ出さない（出した直後に大きさを測って位置を決めるため）',
    known(
      '劣っていない: メニューは窓の内に収まり、端からの空きが 4px でなく 2px ほどで、目で見て分からない差。jade-rs は GPUI の anchored で、はみ出す向きの角を反対側に替えて収める。窓の端からは 4px 空けない（Electron 版は端から 4px 空ける）',
      'メニューが画面の端からはみ出しています',
      async () => {
        const { viewport } = await read(app);
        const [w, h] = viewport;
        const menu = await started(app, () => app.area('motion', 'memo_menu', { title: 'メモ', x: w - 2, y: h - 2 }), 'ctx-menu');
        assert.deepEqual(menu.names, [X('mo-drop', 'none')]);
        await finish(app, 'ctx-menu');
        // はみ出した幅（端から 4px 空ける。小数の誤差は見ない）
        const [x, y, mw, mh] = (await read(app)).rects.ctxmenu.bounds;
        const over = [x + mw - (w - 4), y + mh - (h - 4)].map((v) => Math.max(0, Math.round(v * 10) / 10));
        try {
          assert.deepEqual(over, [0, 0], 'メニューが画面の端からはみ出しています');
        } finally {
          await app.key('Escape');
        }
      },
    ),
  );

  it('ダイアログは動きを付けて開く。お知らせは下から出て、後から出たお知らせで動き直さない', async () => {
    const dialog = await started(app, () => app.click('#rail-settings'), 'set-dialog');
    assert.deepEqual(dialog.names, [X('mo-pop', 'none')]);
    await finish(app, 'set-dialog');
    await app.click('#set-close');
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
    // お知らせ（Electron 版の window.alert）の、描いている箱の id と動きの名前
    const toasts = async () => {
      const snap = await read(app);
      return (await app.elements('toast'))
        .filter((e) => e.visible && /(^|\/)toast-(notice|held-error)$/.test(e.path))
        .map((e) => names(snap, e.path.split('/').at(-2) ?? ''));
    };
    await app.area('motion', 'clear');
    await app.area('motion', 'notice', { text: '1 件目' });
    assert.deepEqual(await toasts(), [['mo-rise']]);
    await finish(app, 'toast-anim-1 件目');
    await app.area('motion', 'clear');
    await app.area('motion', 'notice', { text: '2 件目' });
    const items = await toasts();
    assert.equal(items.length, 2, `前のお知らせが残っていません（出ているお知らせ ${items.length} 件）`);
    const [first, second] = items;
    assert.deepEqual(first, [], '前のお知らせが、もう一度動いています');
    assert.deepEqual(second, ['mo-rise']);
  });

  it(
    '共有モードに入るときは、サイドバーを動かさずにすぐ隠す（他のメモ名を映さない）',
    async () => {
      await finish(app, 'sidebar');
      assert.equal(await display(app, 'sidebar'), 'flex');
      // 共有モードに入ってから読むまでが遅れても取り逃さないよう、いま動いているかに加えて、入ってから動きが始まったかも見る
      await app.area('motion', 'clear');
      await app.key('F5');
      let sharing = true;
      try {
        await app.waitFor((s) => s.share.sharing, { message: '共有モードに入りません' });
        const snap = await read(app);
        assert.deepEqual(
          [snap.rects.sidebar ? 'flex' : 'none', running(snap, 'sidebar'), names(snap, 'sidebar')],
          [X('none', 'flex'), [], []],
          '共有モードに入った後も、サイドバーが動いて（残って）います',
        );
        // jade-rs で足した確かめ: 終えたときも、動かさずにすぐ戻す（motion.css 67〜68 行の share-ending）
        await app.area('motion', 'clear');
        await app.key('F5');
        await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
        sharing = false;
        const back = await read(app);
        assert.deepEqual(
          [back.rects.sidebar ? 'flex' : 'none', running(back, 'sidebar'), names(back, 'sidebar')],
          ['flex', [], []],
          '共有モードを終えたときに、サイドバーが動いて戻っています',
        );
      } finally {
        if (sharing) {
          await app.key('F5');
          await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
        }
        await finish(app, 'sidebar');
      }
      assert.equal(await display(app, 'sidebar'), 'flex');
    },
  );

  it('設定 → 外観 → 画面 でオフにすると、動きが付かなくなり、設定は保存される', async () => {
    await app.click('#rail-settings');
    await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
    await app.click('#set-page-0');
    await app.waitFor((s) => s.settings === '外観', { message: '外観のページになりません' });
    // 「画面」の見出しの下にある（設定画面は、項目を見出しごとに並べて描く。pref_items.rs の group）
    assert.equal(await app.area('motion', 'pref_group', { key: 'motion' }), '画面');
    // 欄は外観のページの下のほうにあるので、見えるまでページを下へ送る（Electron 版の click は、要素を見える所へ送ってから押す）
    for (let i = 0; i < 20 && !(await app.shown('#motion')); i++) await app.scroll('#set-body', 120);
    assert.equal(await app.shown('#motion'), true, '外観のページに「動き」がありません');
    assert.equal((await app.state()).motion.setting, true);
    await app.click('#motion');
    await app.waitFor((s) => !s.motion.setting, { message: 'オフにしても、設定「動き」がオンのままです' });
    await app.click('#set-close');
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
    assert.equal(await paletteAnimation(app), X('none', 'mo-pop-down'));
    // サイドバーは、押した直後に消えて、押した直後に元の幅で出る
    const before = await rect(app, 'sidebar');
    const closing = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
    assert.deepEqual(closing.names, []);
    assert.equal(closing.snap.rects.sidebar ? 'flex' : 'none', 'none');
    const opening = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
    assert.deepEqual(opening.names, []);
    assert.deepEqual(rectOf(opening.snap.rects.sidebar), before);
    await waitUntil(() => uiState(app).prefs?.motion === false, { message: '設定が保存されません' });
  });
});

describe('動き: 付けない条件', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES, motion: true, uiState: UI });
    await settle(app);
    await app.openMemo('メモ');
    await booted(app);
  });
  after(() => app?.kill());

  it('Windows の「アニメーション効果」がオフ（prefers-reduced-motion）なら、設定がオンでも動かない', async () => {
    assert.equal(await paletteAnimation(app), 'mo-pop-down'); // オンのときは動く（下の確認が、ただの空振りでないこと）
    await app.area('motion', 'system', { on: false });
    try {
      assert.ok((await app.state()).motion.setting, '設定「動き」がオンのままではありません');
      assert.equal(await paletteAnimation(app), X('none', 'mo-pop-down'));
      const closing = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
      assert.deepEqual(closing.names, []);
      assert.equal(closing.snap.rects.sidebar ? 'flex' : 'none', 'none');
      const opening = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
      assert.deepEqual(opening.names, []);
    } finally {
      // 「オン」に戻す（次のケースで動くように）
      await app.area('motion', 'system', { on: true });
    }
  });

  it('起動のとき、前回閉じていたサイドバー・情報パネルは、動かさずに閉じたまま出す', async () => {
    // 情報パネルは閉じている（Electron 版の既定）。サイドバーも閉じて、その状態を覚えさせる
    assert.equal(await display(app, 'side-panel'), 'none');
    await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
    await finish(app, 'sidebar');
    await waitUntil(() => uiState(app).showSidebar === false, { message: '閉じた状態が保存されません' });
    // 起動し直して確かめる。最初の描画の時刻を開け閉めした時刻として覚える誤り（motion.rs の panel_since）は、
    //   最初の描画から 0.18 秒の間に次の描画があったときだけ出る
    //   （起動の途中で 2 回目の描画が遅れると出ない。描き直しを頼まなければ、窓は描かない）。
    //   起動している間も描き直しを頼み続けて、2 回目の描画を遅らせず、起動の速さで結果が変わらないようにする。念のため 3 回見る
    for (let i = 1; i <= 3; i++) {
      await restartDrawing(app);
      const snap = await read(app);
      assert.deepEqual(
        [snap.rects.sidebar ? 'flex' : 'none', snap.rects['side-panel'] ? 'flex' : 'none'],
        ['none', 'none'],
        `起動のときに、前回閉じていたパネルが出ています（${i} 回目）`,
      );
      // 起動してから、パネルの動きは 1 度も始まっていない（記録は起動し直したプロセスのもの）
      assert.deepEqual(
        [running(snap, 'sidebar'), running(snap, 'info-panel'), names(snap, 'sidebar'), names(snap, 'info-panel')],
        [[], [], [], []],
        `起動のときに、前回閉じていたパネルが動いています（${i} 回目）`,
      );
    }
    // 起動が済んだ後の開閉は、動く
    await booted(app);
    const opening = await started(app, () => app.click(SIDEBAR_BTN), 'sidebar');
    assert.deepEqual(opening.names, [X('panel-open', 'none')]);
  });

  // 表（docs/parity-e2e.tsv）に行の無いケース。上のケースの、前回開いていたパネルの側。
  //   Electron 版は起動の処理が済むまで（body.booted。app.js 138 行）パネルに遷移を付けない（motion.css 68・69 行）ので、
  //   前回開いていたサイドバー・情報パネルは、起動の直後から開いた位置にあり、一覧の行はすぐ押せる。
  //   止まるのを待たずに押す（起動の直後に開く動きをすると、行が動いている間に押して外れることがある。
  //   E2E の起動は一覧を読み終えるまで待つので、押す頃には動き終えていることが多い。動いていないことは上の記録で見る）
  it('（jade-rs）起動のとき、前回開いていたサイドバー・情報パネルは、動かさずに開いたまま出し、一覧の行はすぐ押せる', async () => {
    // サイドバーと情報パネルを開いて、その状態を覚えさせる
    for (const [id, btn, key] of [['sidebar', SIDEBAR_BTN, 'showSidebar'], ['side-panel', INFO_BTN, 'showPanel']]) {
      await settle(app);
      if (!(await read(app)).rects[id]) await app.click(btn);
      await settle(app);
      await waitUntil(() => uiState(app)[key] === true, { message: `${id} を開いた状態が保存されません` });
    }
    for (let i = 1; i <= 3; i++) {
      await restartDrawing(app);
      const snap = await read(app);
      assert.deepEqual(
        [snap.rects.sidebar ? 'flex' : 'none', snap.rects['side-panel'] ? 'flex' : 'none'],
        ['flex', 'flex'],
        `起動のときに、前回開いていたパネルが出ていません（${i} 回目）`,
      );
      assert.deepEqual(
        [running(snap, 'sidebar'), running(snap, 'info-panel'), names(snap, 'sidebar'), names(snap, 'info-panel')],
        [[], [], [], []],
        `起動のときに、前回開いていたパネルが動いています（${i} 回目）`,
      );
      // 止まるのを待たずに、一覧の行を押す（前の回で開いたメモとは別のメモを、代わる代わる開く。前の回のメモは、起動し直すと戻る）
      const file = i % 2 ? 'vault/sub/別のメモ.md' : 'vault/メモ.md';
      await app.click(`row:memo:${file}`);
      await app.waitFor((s) => s.doc?.file === X(file, 'x'), { timeout: 2000, message: `起動の直後に押した一覧の行が開きません（${i} 回目）` });
    }
  });
});

// 動きのための決まり（motion.rs）には、動いていないときにも当たるものがある（出方の包む箱・乗せたときの色の移り）。
// それで見た目が変わっていないことを、画面のすべての id の付いた要素の位置・大きさと、描いた四角・字・下線の位置と色で確かめる
describe('動き: 止まっているときの見た目', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES, motion: true, uiState: UI, prefs: { appearance: 'light', windowGlass: false } });
    await settle(app);
    await app.openMemo('メモ');
  });
  after(() => app?.kill());

  // 見えている要素ごとの、位置・大きさ（0.1px に丸める）と、描いた四角・字・下線の位置と色（描いた順の番号は見ない）
  const snapshot = async () => {
    const [w, h] = (await read(app)).viewport;
    const r = (b) => (b ? b.map(px).join(',') : '-');
    const els = (await app.elements()).filter((e) => e.visible).map((e) => `el|${e.path}|${r(e.bounds)}|${r(e.visible)}`);
    const p = await app.send('painted', { x: 0, y: 0, w, h });
    const quads = p.quads.map((q) => `q|${r(q.bounds)}|${r(q.visible)}|${q.background}|${q.border_color}|${q.border_widths}|${q.corner_radii}`);
    const glyphs = p.glyphs.map((g) => `g|${r(g.bounds)}|${r(g.visible)}|${g.color}`);
    const lines = p.underlines.map((u) => `u|${r(u.visible)}|${u.color}|${u.thickness}|${u.wavy}`);
    return [...els, ...quads, ...glyphs, ...lines];
  };
  const finishAll = () => settle(app);

  it('サイドバーと情報パネルを開いたままの画面は、動きをオンにしても、オフのときと位置・見た目が変わらない', async () => {
    await started(app, () => app.click(INFO_BTN), 'info-panel');
    await app.target('#outline-0').catch(() => {
      throw new Error('情報パネルにアウトラインが出ません');
    });
    await finishAll();
    const on = await snapshot();
    // 動きを止める（Electron 版が data-motion を外すのと同じく、設定は書き換えずに、その場で止める）
    await app.area('motion', 'system', { on: false });
    await finishAll();
    const off = await snapshot();
    // 止まっているときは、窓からはみ出す物が無い（Electron 版の #app > * の、#app の左右からのはみ出し）
    const snap = await read(app);
    const width = snap.viewport[0];
    const outside = ['sidebar', 'main', 'side-panel', 'win-zone'].filter((id) => {
      const b = snap.rects[id]?.bounds;
      return b && b[2] && (b[0] < -0.1 || b[0] + b[2] > width + 0.1);
    });
    assert.deepEqual(outside, [], '止まっているのに、窓からはみ出している物があります');
    assert.ok(on.length > 50, '比べる要素が少なすぎます（画面が出ていません）');
    const diff = on.map((x, i) => [x, off[i]]).filter(([a, b]) => a !== b).slice(0, 5);
    assert.equal(on.length, off.length, '見えている要素の数が違います');
    assert.deepEqual(diff, X([], [['x', 'y']]), '動きをオンにしたときと、オフにしたときで、止まっている画面が違います');
  });
});
