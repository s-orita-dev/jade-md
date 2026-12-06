// Electron 版の test/e2e/share.test.js を書き起こしたもの。共有モード（ウェブ会議の画面共有向け）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, known, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

// 情報パネルを開いて始める。このファイルのケースは、jade-rs の既定が「開いて始まる」だった間に書いたもの。既定は Electron 版と同じ
//   「閉じて始まる」にした（infopanel.js 191 行。Electron 版のケースは、要る所で toggleInfoPanel(true) で開く）。ケースの uiState が勝つ
const launch = (opts = {}) => App.launch({ ...opts, uiState: { showPanel: true, ...opts.uiState } });

// Electron 版の #sidebar・#rail・.topbar・#infopanel・#btn-share-stop にあたる、jade-rs の要素の id
const SIDEBAR = '#memo-list';
const RAIL = '#rail-sidebar';
const TOPBAR = '#tab-strip-l';
const INFOPANEL = '#side-panel';
const STOP = '#share-stop';

// 起動してからのお知らせの数（Electron 版は #toast の文字を空にしてから待つ。jade-rs の notices は出た順のすべてなので、ここから後ろを見る）
//   出ているお知らせは先に消す（同じ文がもう一度出たのを見るため。Electron 版の toast.textContent = ''）
const mark = async (app) => {
  await app.area('share', 'clear_notice');
  return (await app.state()).notices.length;
};
const waitNotice = (app, text, since = 0, opts = {}) =>
  app.waitFor((s) => s.notices.slice(since).some((t) => t.includes(text)), { message: `「${text}」の知らせが出ません`, ...opts });

// Ctrl+P（Ctrl+Shift+P ならコマンド）の候補の文字を集めて、閉じる
const paletteItems = async (app, combo) => {
  await app.key(combo);
  const s = await app.waitFor((s) => s.focus === 'quick' && s.palette, { message: 'パレットが開きません' });
  await app.key('Escape');
  await app.waitFor((s) => s.quick === null, { message: 'パレットが閉じません' });
  return s.palette.items.map((i) => i.t);
};

// 編集欄で描いた行の文字（Electron 版の .cm-line の textContent）
const drawn = (s) => (s.share.editor?.lines ?? []).map((l) => l.text).join('\n');

// 伏せ字の行が、伏せた字で描かれているか（Electron 版の .cm-secret.cm-masked）。値の字は描かず、伏せた字（•）だけを描く
const masked = (s, value) => {
  const line = (s.share.editor?.lines ?? []).find((l) => l.text.startsWith('password'));
  return !!line && !line.text.includes(value) && line.text.includes('•'.repeat(value.length));
};

describe('共有モード', () => {
  let app;
  // 共有を始める前の、本文の倍率
  let zoomBefore;
  before(async () => {
    app = await launch({
      files: {
        'A社/手順.md': '手順の本文\n\npassword: hunter2\n',
        'A社/sub/補足.md': '補足の本文\n',
        'B社/別件.md': '別件の本文\n',
      },
    });
    // B社のメモを先に閲覧専用にしておく（共有モードを終えても、閲覧専用のまま残ることを確かめる）
    await app.openMemo('別件');
    await app.key('Ctrl+Shift+E');
    await app.openMemo('手順');
    await app.waitFor((s) => s.tabs.length === 2, { message: 'タブが 2 つになりません' });
    zoomBefore = (await app.state()).share.editor.zoom;
  });
  after(() => app?.kill());

  it('F5 で始めると、サイドバー・タブの帯・情報パネルを隠し、終了ボタンを出す', async () => {
    // 始める前は出ている（出ていなければ、下の「隠す」は何も確かめていない）
    for (const id of [SIDEBAR, RAIL, TOPBAR, INFOPANEL]) assert.equal(await app.shown(id), true, `始める前に ${id} が出ていない`);
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    assert.equal(await app.shown(SIDEBAR), X(false, true), 'サイドバーが出ている');
    assert.equal(await app.shown(RAIL), false, '左の帯が出ている');
    assert.equal(await app.shown(TOPBAR), false, 'タブの帯が出ている');
    assert.equal(await app.shown(INFOPANEL), false, '情報パネルが出ている');
    assert.equal(await app.shown(STOP), true, '終了ボタンが無い');
    assert.match((await app.state()).notice ?? '', /共有モードを始めました/);
  });

  it('本文を 150% で出す', async () => {
    assert.equal(zoomBefore, 1, '始める前の倍率が 100% でない');
    assert.equal((await app.state()).share.editor.zoom, X(1.5, 1), '150% になっていない');
  });

  it('打っても本文は変わらず、編集できないことを知らせる', async () => {
    const since = await mark(app);
    await app.select(0);
    await app.keyText('x');
    assert.equal(await app.doc(), X('手順の本文\n\npassword: hunter2\n', 'x手順の本文\n\npassword: hunter2\n'));
    await waitNotice(app, '共有モード中は編集できません', since);
  });

  it('伏せ字は、カーソルを置いても外れない', async () => {
    const pos = (await app.doc()).indexOf('hunter2') + 2;
    await app.select(pos, pos);
    await app.waitFor((s) => s.doc.selection[1] === pos && masked(s, X('hunter2', 'pass')), { message: '伏せ字が外れました' });
  });

  it('Ctrl+P の候補は、始めたときのフォルダ（とその下）のメモだけ', async () => {
    const items = (await paletteItems(app, 'Ctrl+P')).join('\n');
    assert.match(items, /手順/);
    assert.match(items, /補足/);
    assert.doesNotMatch(items, X(/別件/, /手順/));
  });

  it('コマンドパレットには、共有中に使えるコマンドだけを出す', async () => {
    const items = (await paletteItems(app, 'Ctrl+Shift+P')).join('\n');
    assert.match(items, /共有モードを終了/);
    assert.doesNotMatch(items, X(/新規メモ/, /共有モードを終了/));
    assert.doesNotMatch(items, /サイドバーの開閉/);
    assert.doesNotMatch(items, /閲覧専用/);
  });

  // 前のタイトルバーのパンくずは、共有中も出て、押すとパレットが開いた。アプリバーを無くした形（2026-12-02）の場所の行も同じ
  //   （束 A では共有中に場所の行を出さなくなっていた。束 A のレビュー）
  it('（jade-rs）共有中も、開いているメモの場所の行が出て、押すとパレットが開く', async () => {
    assert.ok(await app.shown('#path-row'), '共有中に場所の行が出ない');
    await app.click('#path-row');
    await app.waitFor((s) => s.quick !== null, { message: '場所の行を押しても、パレットが開かない' });
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: 'パレットが閉じない' });
  });

  // 窓枠の形: 枠の上の線は「共有中 ― 終了」のボタンの下を通らない（前は右上で枠を引っ込める幅を目次のボタンの幅で決め打ちにして、
  //   線がボタンの下を通った。2026-12-02 の撮りで見つけた）。今は線を一番上の段の下（サイドバーの検索の欄の上の端の高さ）に下げたので
  //   引っ込めず、左上から右上まで 1 本で通る（2026-12-02 のユーザーの決め）
  it('（jade-rs）共有中、窓枠の上の線は「共有中 ― 終了」のボタンの下を通らず、左上は引っ込めない', async () => {
    await app.send('frame');
    await app.send('frame');
    const b = await app.target('#share-stop');
    const { quads } = await app.send('painted', { x: 0, y: 0, w: 4000, h: 60 });
    const overlapX = (q) => q.bounds[0] < b.x + b.w && q.bounds[0] + q.bounds[2] > b.x;
    const inY = (y) => y > b.y + 0.5 && y < b.y + b.h - 0.5;
    // ボタンの中を横切る線: 上の辺に枠線のある四角（ボタンの自分の枠は除く）か、細い塗りの帯
    const own = (q) => Math.abs(q.bounds[0] - b.x) < 1 && Math.abs(q.bounds[2] - b.w) < 1;
    const cross = quads.filter((q) => overlapX(q) && !own(q) && ((q.border_widths[0] > 0 && inY(q.bounds[1])) || (q.background && q.bounds[3] <= 1.5 && q.bounds[2] > 4 && inY(q.bounds[1]))));
    assert.deepEqual(cross.map((q) => q.bounds.map(Math.round)), [], '枠の上の線が、共有の終了のボタンの下を通る');
    // 左上: 枠の上の辺は、窓の左の端の近く（引っ込めていない）から始まる
    const topLeft = quads.filter((q) => q.border_widths[0] > 0 && q.bounds[0] < 20 && q.bounds[1] > 30 && q.bounds[1] < 42);
    assert.ok(topLeft.length > 0, '共有中なのに、枠の左上を引っ込めている');
  });

  it('サイドバー・情報パネルの開閉のキーは効かない', async () => {
    await app.key('Ctrl+Shift+B');
    await app.key('Ctrl+Shift+O');
    assert.equal(await app.shown(SIDEBAR), X(false, true));
    assert.equal(await app.shown(INFOPANEL), false);
  });

  it('もう一度 F5 で終えると、元の画面・倍率・閲覧専用の状態に戻る', async () => {
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    assert.equal(await app.shown(SIDEBAR), X(true, false));
    assert.equal(await app.shown(TOPBAR), true);
    assert.equal(await app.shown(STOP), false);
    assert.equal((await app.state()).share.editor.zoom, zoomBefore, '倍率が戻らない');
    // 手順（もとは編集できた）は編集できる。別件（先に閲覧専用にした）は閲覧専用のまま
    assert.equal((await app.state()).doc.locked, false);
    await app.key('Ctrl+1');
    await app.waitFor((s) => s.doc?.title === '別件', { message: '別件のタブに移れません' });
    assert.equal((await app.state()).doc.locked, X(true, false));
    // Ctrl+P の候補も、すべてのメモに戻る
    assert.match((await paletteItems(app, 'Ctrl+P')).join('\n'), /別件/);
  });

  it('メモを開いていないときは始められず、そのことを知らせる', async () => {
    await app.key('Ctrl+W');
    await app.key('Ctrl+W');
    await app.waitFor((s) => s.tabs.length === 0, { message: 'タブが閉じません' });
    const since = await mark(app);
    await app.key('F5');
    await waitNotice(app, '開いてから', since);
    assert.equal((await app.state()).share.sharing, X(false, true));
  });

  it('共有モードは覚えず、再起動するとふつうの画面で始まる', async () => {
    await app.openMemo('補足');
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    await app.restart();
    assert.equal((await app.state()).share.sharing, X(false, true));
    // 起動し直した直後は、一覧の読み込みが済んでもサイドバーを描く前のことがある（負荷が高いとき）。描くまで待つ
    await waitUntil(() => app.shown(SIDEBAR), { message: '起動し直した後にサイドバーが出ない' });
  });
});

describe('共有モード中の編集を「本文だけ編集できる」にしたとき', () => {
  let app;
  const BODY = '手順の本文\n\npassword: hunter2\n';
  before(async () => {
    app = await launch({
      prefs: { shareEdit: 'body' },
      files: {
        'A社/手順.md': '---\ntags: [手順書]\n---\n' + BODY,
        'A社/補足.md': '補足の本文 #A社タグ\n',
        'B社/別件.md': '別件の本文 #B社秘密タグ\n',
      },
    });
    // 補足を先に閲覧専用にしておく（共有中も、閲覧専用のまま残ることを確かめる）
    await app.openMemo('補足');
    await app.key('Ctrl+Shift+E');
    await app.openMemo('手順');
    await app.waitFor((s) => s.tabs.length === 2, { message: 'タブが 2 つになりません' });
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
  });
  after(() => app?.kill());

  const completion = async () => ((await app.state()).share.editor.completion ?? []).join('\n');

  it('本文は編集できる', async () => {
    assert.equal((await app.state()).doc.locked, false);
    await app.setDoc(BODY, 0);
    await app.keyText('x');
    assert.equal(await app.doc(), X('x' + BODY, BODY));
    assert.ok((await app.state()).notices.some((t) => /本文は編集できます/.test(t)), '始めた知らせに「本文は編集できます」が無い');
  });

  it('タイトルは変えられず、タグ欄も出さない', async () => {
    assert.equal((await app.state()).lock.title_editable, X(false, true), 'タイトルを書き換えられる');
    assert.equal(await app.shown('#tag-add'), false, 'タグ欄が出ている');
    // 題の欄を押して打っても、題は変わらない（前は書き換えられ、Ctrl+S でファイルの名前まで変わった）
    await app.click('title');
    await app.type('改');
    assert.equal((await app.state()).doc.title, '手順', 'タイトルを書き換えられた');
    await app.key('Ctrl+S');
    assert.equal(app.exists('A社/手順.md'), true, 'ファイルの名前が変わった');
  });

  it('伏せ字は、カーソルを置いても外れない', async () => {
    const pos = (await app.doc()).indexOf('hunter2') + 2;
    await app.select(pos, pos);
    await app.waitFor((s) => s.doc.selection[1] === pos && masked(s, X('hunter2', 'pass')), { message: '伏せ字が外れました' });
    // 伏せ字の値を書き換えても、伏せたまま
    await app.keyText('Z');
    assert.match(await app.doc(), /huZnter2/);
    await app.waitFor((s) => masked(s, X('huZnter2', 'hunter2')), { message: '伏せ字が外れました' });
  });

  it('# の入力候補に、共有範囲外（B社）のタグを出さない', async () => {
    // 「#」だけ打つと、すべてのタグが候補に出る（絞り込み前の一覧で確かめる）
    await app.setDoc('メモ ');
    await app.type('#');
    await app.waitFor((s) => s.share.editor.completion?.some((t) => t.includes('A社タグ')), { message: '# の候補が出ません' });
    assert.doesNotMatch(await completion(), X(/B社秘密タグ/, /A社タグ/));
    await app.key('Escape');
  });

  it('[[ の入力候補に、共有範囲外（B社）のメモを出さない', async () => {
    await app.setDoc('');
    await app.type('[[');
    await app.waitFor((s) => s.share.editor.completion?.some((t) => t.includes('補足')), { message: '[[ の候補が出ません' });
    assert.doesNotMatch(await completion(), X(/別件/, /補足/));
    await app.key('Escape');
  });

  it('画像・ファイルへのリンクの挿入では、ファイルを選ぶ画面を開かない', async () => {
    await app.setDoc('');
    await app.type('/画像');
    await app.waitFor((s) => s.share.editor.completion !== null, { message: '/ の候補が出ません' });
    const since = await mark(app);
    await app.key('Enter');
    await waitNotice(app, X('ファイルを選ぶ画面を開けません', '画像を選びました'), since, { message: '知らせが出ません' });
  });

  it('もとから閲覧専用にしていたタブは、閲覧専用のまま', async () => {
    await app.key('Ctrl+1');
    await app.waitFor((s) => s.doc?.title === '補足', { message: '補足のタブに移れません' });
    assert.equal((await app.state()).doc.locked, X(true, false));
    const since = await mark(app);
    await app.select(0);
    await app.keyText('x');
    assert.equal(await app.doc(), '補足の本文 #A社タグ\n');
    await waitNotice(app, '共有モード中は解除できません', since, { message: '知らせが出ません' });
  });

  it('共有を終えると、タイトル・タグ欄が戻り、伏せ字もカーソルの行で外れる', async () => {
    await app.key('Ctrl+2');
    await app.waitFor((s) => s.doc?.title === '手順', { message: '手順のタブに移れません' });
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    assert.equal((await app.state()).lock.title_editable, X(true, false));
    assert.equal(await app.shown('#tag-add'), true, 'タグ欄が戻らない');
    await app.setDoc(BODY);
    const pos = (await app.doc()).indexOf('hunter2') + 2;
    await app.select(pos, pos);
    await app.waitFor((s) => s.doc.selection[1] === pos && drawn(s).includes(X('password: hunter2', 'password: ••')), { message: '伏せ字が外れません' });
  });
});

describe('共有モード中は、共有範囲外のメモを開かない', () => {
  let app;
  const LINE = '手順の本文 [[別件]] [[まだ無いメモ]] #顧客\n';
  before(async () => {
    app = await launch({
      prefs: { previewTabs: false }, // 一覧から開いたメモを仮開きにしない（タブを 2 つ残す）
      files: {
        'A社/手順.md': LINE,
        'B社/別件.md': '別件の本文 #顧客\n',
      },
    });
    await app.openMemo('別件');
    await app.openMemo('手順');
    await app.waitFor((s) => s.tabs.length === 2, { message: 'タブが 2 つになりません' });
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
  });
  after(() => app?.kill());

  // 範囲の外のメモ（B社/別件）が画面に出ているか。ペインは 1 つなので、出しているメモで見る
  const outsideShown = async () => ((await app.state()).doc?.file ?? '').startsWith('vault/B社/');
  const title = async () => (await app.state()).doc?.title;
  // 本文の中の text（target はその中の押す所）の真ん中の場所。カーソルは末尾の空の行に置き、押す行は記号を隠した見た目にする
  // （Electron 版のケースは、リンクの要素を押す。jade-rs は前の描画での文字の枠から場所を求める）
  const spotOf = async (text, target = text) => {
    const doc = await app.doc();
    const at = doc.indexOf(text) + text.indexOf(target);
    assert.ok(at >= 0, `本文に「${text}」が無い`);
    await app.select(doc.length);
    // カーソルを動かした後の描画で、押す行の記号が隠れて枠が決まるのを待つ
    const b = await waitUntil(async () => {
      const r = await app.area('share', 'range', { from: at, to: at + target.length });
      return r && r.w > 0 && (await app.state()).doc.selection[1] === doc.length ? r : null;
    }, { message: `「${target}」の枠が無い` });
    return [b.x + b.w / 2, b.y + b.h / 2];
  };

  it('Ctrl+1 で、範囲外のタブに移らない', async () => {
    const since = await mark(app);
    await app.key('Ctrl+1');
    await waitNotice(app, X('共有範囲外のメモは、共有モード中は開けません', '別件を開きました'), since);
    assert.equal(await title(), '手順');
    assert.equal(await outsideShown(), false);
  });

  it('戻る（Alt+←）で、範囲外のメモに戻らない', async () => {
    const since = await mark(app);
    await app.key('Alt+ArrowLeft');
    await waitNotice(app, '共有範囲外のメモは、共有モード中は開けません', since);
    assert.equal(await title(), X('手順', '別件'));
    assert.equal(await outsideShown(), false);
  });

  it('[[リンク]] をクリックしても、範囲外のメモを開かない', async () => {
    const [x, y] = await spotOf('[[別件]]', '別件');
    const since = await mark(app);
    await app.clickAt(x, y);
    await waitNotice(app, '共有範囲外のメモは、共有モード中は開けません', since);
    assert.equal(await title(), X('手順', '別件'));
    assert.equal(await outsideShown(), false);
  });

  it('まだ無いメモへの [[リンク]] をクリックしても、メモを作らない', async () => {
    const [x, y] = await spotOf('[[まだ無いメモ]]', 'まだ無いメモ');
    const since = await mark(app);
    await app.clickAt(x, y);
    await waitNotice(app, 'リンク先のメモを作れません', since);
    assert.equal((await app.state()).memos.some((m) => m.title === 'まだ無いメモ'), X(false, true));
    assert.equal(app.exists('A社/まだ無いメモ.md') || app.exists('まだ無いメモ.md'), false, 'メモのファイルができた');
    assert.equal(await title(), '手順');
  });

  it('本文のタグの右クリックに「タグの名前を変える」を出さない', async () => {
    const [x, y] = await spotOf('#顧客', '顧客');
    await app.clickAt(x, y, { button: 'right' });
    await app.waitFor((s) => s.share.editor.menu, { message: '右クリックのメニューが出ません' });
    // メニューの項目の文字は読めないので、項目の数で見る。共有中は「#顧客 で絞り込む」の 1 つだけで、
    // 共有していなければ「タグの名前を変える…」と区切りが続く（editor/context_menu.rs の entries。単体テストあり）
    assert.equal(await app.shown('#ctx-item-0-0'), true, '「で絞り込む」が無い');
    assert.equal(await app.shown('#ctx-item-0-1'), X(false, true), '「で絞り込む」の後ろに項目がある（タグの名前を変える）');
    await app.key('Escape');
  });

  it('タブを閉じたとき、隣が範囲外のタブなら移らず空画面にする', async () => {
    await app.key('Ctrl+W');
    await app.waitFor((s) => !s.tabs.some((t) => t.file === 'vault/A社/手順.md'), { message: 'タブが閉じません' });
    assert.equal(await outsideShown(), X(false, true));
  });
});

describe('共有モード中の分割表示は、操作中のペインだけを出す', () => {
  let app;
  before(async () => {
    app = await launch({
      prefs: { previewTabs: false },
      files: { 'A社/手順.md': '手順の本文\n', 'B社/別件.md': '別件の本文\n' },
    });
    await app.openMemo('別件');
    await app.openMemo('手順');
    await app.key('Ctrl+\\');
    await app.waitFor((s) => s.share.split, { message: '分割されません' });
    // 分割すると、操作中のタブ（手順）がもう一方のペインへ移り、元のペインには残ったタブ（別件）が出る
    await app.waitFor((s) => s.doc?.title === '手順', { message: '手順が操作中のペインにありません' });
    assert.equal(await shownPanes(), 2, '共有前に、両方のペインが見えていない');
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
  });
  after(() => app?.kill());

  // 出ているペインの数（Electron 版の .pane の offsetParent）
  const shownPanes = async () => (await app.shown('#pane-l')) + (await app.shown('#pane-r'));
  // 範囲の外のメモ（別件）が映っているか。別件はもう一方のペインにあるので、ペインが 2 つ出ていれば映っている
  const outsideShown = async () => (await shownPanes()) === 2 || ((await app.state()).doc?.file ?? '').startsWith('vault/B社/');

  it('操作中のペインだけを出し、範囲外のメモは映らない', async () => {
    assert.equal(await shownPanes(), X(1, 2));
    assert.equal(await app.shown('#pane-divider'), false);
    assert.equal(await outsideShown(), false);
  });

  it('Ctrl+Alt+← / → で、ほかのペインへ移らない', async () => {
    const since = await mark(app);
    await app.key('Ctrl+Alt+ArrowLeft');
    await app.key('Ctrl+Alt+ArrowRight');
    await waitNotice(app, 'ほかのペインに移れません', since, { message: '知らせが出ません' });
    assert.equal(await shownPanes(), X(1, 2));
    assert.equal(await outsideShown(), false);
  });

  it('共有を終えると、両方のペインが戻る', async () => {
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    assert.equal(await shownPanes(), X(2, 1));
    assert.equal(await outsideShown(), true);
  });
});

describe('共有モード中は、共有範囲外のメモ名を通知に出さない', () => {
  let app;
  before(async () => {
    app = await launch({
      files: {
        'A社/手順.md': 'A社の本文\n',
        'B社/非公開案件.md': 'B社の本文\n',
      },
    });
    // B社のメモに未保存の編集を残したまま、A社のメモで共有モードを始める
    await app.openMemo('非公開案件');
    await app.setDoc('編集中の本文\n');
    await app.openMemo('手順');
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
  });
  after(() => app?.kill());

  it('共有範囲外（B社）のメモが外部更新されても、メモ名を出さない', async () => {
    const since = await mark(app);
    app.write('B社/非公開案件.md', '外で書き換えた本文\n');
    const s = await waitNotice(app, '他のアプリで更新されました', since, { timeout: EXTERNAL_TIMEOUT, message: '知らせが出ません' });
    const text = s.notices.slice(since).filter((t) => t.includes('他のアプリで更新されました')).join('\n');
    assert.doesNotMatch(text, X(/非公開案件/, /共有範囲外のメモ/));
    assert.match(text, /共有範囲外のメモ/);
  });

  it('共有を終えると、ふつうにメモ名を出す', async () => {
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    await app.openMemo('非公開案件'); // 編集中のタブを操作中にし、次の外部更新を別のアプリ扱いにする
    await app.openMemo('手順');
    const since = await mark(app);
    app.write('B社/非公開案件.md', 'さらに外で書き換えた本文\n');
    await waitNotice(app, X('「非公開案件」が他のアプリで更新されました', '「共有範囲外のメモ」が他のアプリで更新されました'), since, {
      timeout: EXTERNAL_TIMEOUT,
      message: '知らせが出ません',
    });
  });
});

describe('共有モード中の文書内検索は、伏せ字を検索欄の初期値にしない', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'A社/手順.md': '手順の本文\n\npassword: hunter2\n' } });
    await app.openMemo('手順');
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
  });
  after(() => app?.kill());

  it('伏せ字の値を選んで Ctrl+F しても、検索欄に平文で入らない', async () => {
    const pos = (await app.doc()).indexOf('hunter2');
    await app.select(pos, pos + 'hunter2'.length);
    await app.key('Ctrl+F');
    const s = await app.waitFor((s) => s.share.editor.find !== null, { message: '検索欄が開きません' });
    assert.equal(s.share.editor.find, X('', 'hunter2'));
    await app.key('Escape');
    await app.waitFor((s) => s.share.editor.find === null, { message: '検索欄が閉じません' });
  });

  it('伏せ字と重ならない選択なら、ふつうに検索欄の初期値になる', async () => {
    const pos = (await app.doc()).indexOf('手順の本文');
    await app.select(pos, pos + '手順の本文'.length);
    await app.key('Ctrl+F');
    const s = await app.waitFor((s) => s.share.editor.find !== null, { message: '検索欄が開きません' });
    assert.equal(s.share.editor.find, X('手順の本文', ''));
  });
});
