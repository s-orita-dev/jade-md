// Electron 版の test/e2e/lock.test.js を書き起こしたもの。閲覧専用（タブごと。鍵ボタン・Ctrl+Shift+E・再起動後も残る）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, known, waitUntil } from '../lib.mjs';

describe('閲覧専用', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '手順書.md': '---\ntags: [infra]\n---\n## 見出し\n\n**太字**の手順\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n手順の本文\n',
        '作業記録.md': '記録\n',
      },
    });
  });
  after(() => app?.kill());

  // 操作中のペインの鍵のボタン（Electron 版の .pane.active .btn-lock。ペインが 1 つのときは左のペインの id）
  const LOCK = '#tab-lock-1';
  const tabId = async () => `#tab-l-${(await app.state()).tabs.findIndex((t) => t.active)}`;

  // 操作中のペインの様子（Electron 版の look()）
  const look = async () => {
    const s = await app.state();
    // タイトルの下のタグの札と「＋」（サイドバーのタグの欄にも同じ形の id があるので、ペインの中のものだけ）
    const tags = (await app.elements('tag')).filter((e) => /(^|\/)pane-/.test(e.path) && /^tag-(\d+|add)$/.test(e.id) && e.visible);
    // マウスを鍵のボタンから外す（乗せていると、乗せたときの色で描く）
    await app.mouse('move', 5, 400);
    const glyphs = (await app.painted(LOCK)).glyphs;
    return {
      readOnly: s.doc.locked,
      tabLocked: s.lock.tabs[s.tabs.findIndex((t) => t.active)],
      status: s.lock.status,
      titleReadOnly: !s.lock.title_editable,
      tagsHidden: tags.length === 0,
      // 押してある見た目（Electron 版の aria-pressed）: 鍵の印を強調色で描く。（jade-rs）印は字の強調色（--accent-text。R173）
      button: String(glyphs.length > 0 && glyphs.every((g) => g.color === s.lock.accent_text)),
    };
  };
  // 本文の末尾にカーソルを置く
  const toEnd = async () => app.select((await app.doc()).length);

  it('鍵ボタンで閲覧専用になり、本文・タイトル・タグを書き換えられなくなる', async () => {
    await app.openMemo('手順書');
    const before = await look();
    assert.equal(before.readOnly, false);
    // 閲覧専用にする前は、タグも鍵の押していない見た目も出ている（出ていなければ、下の「隠す」は何も確かめていない）
    assert.equal(before.tagsHidden, false, '閲覧専用にする前にタグが出ていない');
    assert.equal(before.button, 'false', '閲覧専用にする前に、鍵が押してある見た目');
    await app.click(LOCK);
    await app.waitFor((s) => s.doc.locked, { message: '閲覧専用になりません' });
    assert.deepEqual(await look(), { readOnly: true, tabLocked: X(true, false), status: '閲覧専用', titleReadOnly: true, tagsHidden: true, button: 'true' });
  });

  // カーソルを word の中に置いて、そのときの見た目（記号が出ている行・表が表の見た目か）を返す
  const cursorOn = async (word) => {
    const at = (await app.doc()).indexOf(word) + 1;
    await app.select(at);
    // カーソルを置いた後の描画を待つ（Electron 版は 150ms 寝る）
    const s = await app.waitFor((s) => s.doc.selection[1] === at && s.lock.editor.lines.length > 0, { message: 'カーソルが動きません' });
    const text = s.lock.editor.lines.map((l) => l.text).join('\n');
    return { heading: text.includes('## '), bold: text.includes('**'), table: await app.shown('#jade-table-row-4') };
  };

  it('閲覧専用では、カーソルを置いても記号に戻らない（見出し・太字・表）', async () => {
    assert.equal((await cursorOn('見出し')).heading, X(false, true), '見出しの ## が出た');
    assert.equal((await cursorOn('太字')).bold, false, '太字の ** が出た');
    assert.equal((await cursorOn('| a')).table, true, '表が記号に戻った');
  });

  it('カーソルを置いたまま閲覧専用を切り替えると、すぐに記号が出る・消える', async () => {
    assert.equal((await cursorOn('太字')).bold, X(false, true), '閲覧専用で太字の ** が出た');
    await app.click(LOCK); // 解除
    await app.waitFor((s) => !s.doc.locked, { message: '解除できません' });
    assert.equal((await cursorOn('太字')).bold, true, '編集できるときは、カーソルの行の記号が出るはず');
    await app.click(LOCK); // もう一度閲覧専用に。描き直しを待って、カーソルの行の記号が消えたことを見る
    await app.waitFor((s) => s.doc.locked && !s.lock.editor.lines.map((l) => l.text).join('\n').includes('**'), {
      message: '閲覧専用に戻しても、カーソルの行の記号が残った',
    });
  });

  // jade-rs で足したケース（動きは Electron 版の reveal.js 33 行と同じだが、Electron 版の E2E には無い）。2026-12-27 に直すまでは、「記号を常に表示する」がオンだと、閲覧専用でも ## や ** が出たままだった
  it('（jade-rs）記号を常に表示する設定でも、閲覧専用の間は記号を隠し、解除するとすぐに出る', async () => {
    const lineTexts = (s) => s.lock.editor.lines.map((l) => l.text).join('\n');
    if (!(await app.state()).doc.locked) await app.key('Ctrl+Shift+E');
    await app.select((await app.doc()).length); // 見出し・太字の行からカーソルを離す
    await app.command('Markdown の記号を常に表示する');
    await app.waitFor((s) => s.editing?.prefs.alwaysShowMarks, { message: '記号を常に表示になりません' });
    const hidden = (s) => s.doc.locked && lineTexts(s).includes('見出し') && !lineTexts(s).includes('## ') && !lineTexts(s).includes('**');
    const shown = (s) => !s.doc.locked && lineTexts(s).includes('## 見出し') && lineTexts(s).includes('**太字**');
    await app.waitFor(hidden, { message: '閲覧専用なのに、記号が出ている' });
    await app.click(LOCK); // 解除
    await app.waitFor(shown, { message: '解除しても、記号が出ない' });
    await app.click(LOCK); // もう一度閲覧専用に
    await app.waitFor(hidden, { message: '閲覧専用に戻しても、記号が残った' });
    await app.command('Markdown の記号をカーソルの所だけ表示する');
    await app.waitFor((s) => !s.editing?.prefs.alwaysShowMarks, { message: '設定が戻りません' });
  });

  // 以前は、表を描き直さなかったため、閲覧専用にしても「Markdown で編集」が残っていた
  it('表の「Markdown で編集」は、閲覧専用で消え、解除すると出る', async () => {
    // 閲覧専用で、カーソルが表の外にある所から始める
    if (!(await app.state()).doc.locked) await app.key('Ctrl+Shift+E');
    await app.select(0);
    await app.target('#jade-table-row-4');
    const hasMd = () => app.shown('#jade-table-md-4');
    assert.equal(await hasMd(), X(false, true), '閲覧専用なのに出ている');
    await app.click(LOCK); // 解除
    await waitUntil(hasMd, { message: '解除しても出ない' });
    await app.click(LOCK); // もう一度閲覧専用に
    await waitUntil(async () => !(await hasMd()), { message: '閲覧専用にしても消えない' });
  });

  it('打っても本文は変わらず、閲覧専用であることを一度だけ知らせる', async () => {
    const before = await app.doc();
    // Electron 版は出ているお知らせを数える。jade-rs の notices は出た順のすべてなので、打つ前までの分を除いて数える
    const seen = (await app.state()).notices.length;
    await toEnd();
    await app.keyText('abc');
    assert.equal(await app.doc(), before, '閲覧専用なのに書き換わった');
    const once = (s) => s.notices.slice(seen).filter((t) => t.includes('閲覧専用')).length === X(1, 2);
    await app.waitFor(once, { message: '知らせが出ない（または何度も出た）' });
    // 後から 2 回目が出ないこと（waitFor は 1 回目が出た時点で返る）
    await app.holds(once, { message: '知らせが 2 回以上出た' });
  });

  it('書式のショートカット（Ctrl+B）など、プログラムからの書き換えも止まる', async () => {
    const before = await app.doc();
    await app.select(0, 3);
    await app.key('Ctrl+B');
    assert.equal(await app.doc(), X(before, `**${before.slice(0, 3)}**${before.slice(3)}`));
  });

  // 選んでいる文字（本文の選択）
  const selected = async () => {
    const s = await app.state();
    const [a, b] = s.doc.selection;
    return s.doc.text.slice(Math.min(a, b), Math.max(a, b));
  };
  // x1 から x2 まで、y の高さで左のボタンでドラッグする（Electron 版の lib.js の drag と同じく、間を 5 回に分けて動かす）
  const drag = async (x1, x2, y) => {
    await app.mouse('move', x1, y);
    await app.mouse('down', x1, y);
    for (let i = 1; i <= 5; i++) await app.mouse('move', x1 + ((x2 - x1) * i) / 5, y);
    await app.mouse('up', x2, y);
  };
  // 表のセル（#jade-table-row-<行の番号>/jade-table-cell-<列の番号>。frontmatter を除いた本文の、見出しの行は 4 行目、値の行は 6 行目）
  const cell = (row, col) => `#jade-table-row-${row === 0 ? 4 : 6}/jade-table-cell-${col}`;
  // セルの文字の左端と右端（描いた字の枠。Electron 版は range.selectNodeContents(td.firstChild) の枠）
  const cellText = async (row, col) => {
    const g = (await app.painted(cell(row, col))).glyphs.map(({ bounds: [x, y, w, h] }) => ({ x, y, w, h }));
    assert.ok(g.length > 0, `セル (${row}, ${col}) に字が無い`);
    const top = Math.min(...g.map((b) => b.y));
    const bottom = Math.max(...g.map((b) => b.y + b.h));
    return { x1: Math.min(...g.map((b) => b.x)), x2: Math.max(...g.map((b) => b.x + b.w)), y: (top + bottom) / 2 };
  };

  // 以前は、コピーボタンのある値のセル（2列目以降）しかコピーできず、見出し・1列目の文字は選べなかった
  it('表: どのセルの文字も、ドラッグで選んで Ctrl+C でコピーできる（本文・表の見た目は変わらない）', async () => {
    const before = await app.doc();
    await app.select(0); // カーソルを表の外に置き、表の見た目にする
    // セルの中の、地を塗った四角の数（選んだ文字は選択の色で塗る。Electron 版はブラウザの選択の色）
    const fills = async (row, col) => {
      const c = await app.target(cell(row, col));
      return (await app.painted(cell(row, col))).quads.filter(
        (q) => q.background && q.bounds[0] >= c.x && q.bounds[0] + q.bounds[2] <= c.x + c.w,
      ).length;
    };
    for (const [row, col, want] of [[0, 0, 'a'], [1, 0, '1'], [1, 1, '2']]) {
      const r = await cellText(row, col);
      const filled = await fills(row, col);
      await drag(r.x1 + 1, r.x2 + 2, r.y);
      assert.ok((await fills(row, col)) > filled, `セル (${row}, ${col}) の選んだ文字が塗られていない`);
      assert.equal((await selected()).trim(), X(want, 'x'), `セル (${row}, ${col}) を選べない`);
      await app.setClipboard('');
      await app.key('Ctrl+C');
      assert.equal((await app.clipboard())?.trim(), want, `セル (${row}, ${col}) をコピーできない`);
    }
    assert.equal(await app.doc(), before);
    assert.ok(await app.shown('#jade-table-row-4'), '表が記号に戻った');
  });

  it('文字をドラッグで選んでコピーできる。本文は Markdown のまま、表はセルの文字（見た目どおり）', async () => {
    assert.equal((await look()).readOnly, true);
    // 「**太字**の手順」の行の左端から右端までドラッグする（閲覧専用なので、** を隠した見た目のまま）
    await app.select(0);
    const doc = await app.doc();
    const from = doc.indexOf('**太字**の手順');
    const b = await waitUntil(() => app.area('share', 'range', { from, to: from + '**太字**の手順'.length }), { message: '太字の行が描かれていない' });
    // 右端は文字の右端より先（Electron 版の .cm-line は本文の幅いっぱい）
    await drag(b.x + 3, b.x + b.w + 60, b.y + b.h / 2);
    await app.setClipboard('');
    await app.key('Ctrl+C');
    // 行の左端から選ぶと、隠している先頭の ** の後ろから選ばれる（隠した記号の上にはカーソルを置けないため）。コピーは Markdown のまま
    assert.match((await app.clipboard()) ?? '', X(/太字\*\*の手順$/, /^\*\*太字/));
    // 表の値の行（最後の行）を、左端から右端までドラッグする（Electron 版の tr の枠: 最初のセルの左端から最後のセルの右端まで）
    await app.select(0);
    const left = await app.target(cell(1, 0));
    const right = await app.target(cell(1, 1));
    await drag(left.x + 3, right.x + right.w - 3, left.y + left.h / 2);
    await app.setClipboard('');
    await app.key('Ctrl+C');
    assert.equal(await app.clipboard(), X('1\t2', '1 | 2'), '表のセルの文字をコピーできない');
  });

  // jade-rs で足したケース（Electron 版に無い）。表の行を、セルの外の余白（行の左端・右端）から引いても選べる。
  // 前は、セルの外で押してもカーソルが置かれず、行を端から端まで引いても何も選ばれなかった（ヘルプの表も同じ作り）。
  // 選ぶ範囲は、編集できるときと同じ決まり（R167 のレビュー。Electron 版は閲覧専用でも、表の外の点を CodeMirror が読む）:
  // 左の余白は表の前の行の尻、右の空き・押したまま通る点は、表の上半分なら表の頭、下半分なら表の尻。コピーは原文
  //   （tools/cm-parity/table-points.mjs --locked で Electron 版に流して確かめた。2026-12-02）。
  //   2026-11-29〜12-01 は、行の頭・終わりのセルの端に当て、その行のセルの文字（1\t2）をコピーしていた
  it('（jade-rs）表の行を、セルの外の余白から端から端まで引くと、表の原文を選んでコピーできる', async () => {
    await app.select(0);
    const row = await app.target('#jade-table-row-6');
    await drag(row.x + 3, row.x + row.w - 3, row.y + row.h / 2);
    await app.setClipboard('');
    await app.key('Ctrl+C');
    const table = '| a | b |\n| - | - |\n| 1 | 2 |';
    assert.equal(await app.clipboard(), X(`\n${table}`, ''), '行を端から端まで引いても、表の原文をコピーできない');
    // 下の行の右の空きから見出しの行の左の余白へ、行をまたいで引くと、表の尻から頭まで
    const head = await app.target('#jade-table-row-4');
    const [x1, y1, x2, y2] = [row.x + row.w - 3, row.y + row.h / 2, head.x + 3, head.y + head.h / 2];
    await app.mouse('move', x1, y1);
    await app.mouse('down', x1, y1);
    for (let i = 1; i <= 5; i++) await app.mouse('move', x1 + ((x2 - x1) * i) / 5, y1 + ((y2 - y1) * i) / 5);
    await app.mouse('up', x2, y2);
    await app.setClipboard('');
    await app.key('Ctrl+C');
    assert.equal(await app.clipboard(), table, '行をまたいで引いても、表の原文をコピーできない');
  });

  // jade-rs で足したケース（Electron 版に無い）。前は、ドラッグの途中で本文の文字の欄より右（右の余白・スクロールバーの上）へ出ると、
  // 行がマウスの動きを受けず、選択が止まった（押したまま余白へ一気に動かすと、選択が空のまま）。CodeMirror は、ドラッグの間は
  // どこで動かしても選択が付いてくる
  it('（jade-rs）ドラッグで本文の欄の右の余白まで動かしても、選択が付いてくる', async () => {
    await app.select(0);
    const doc = await app.doc();
    const from = doc.indexOf('**太字**の手順');
    const b = await waitUntil(() => app.area('share', 'range', { from, to: from + '**太字**の手順'.length }), { message: '太字の行が描かれていない' });
    const pane = await app.target('#pane-l');
    const y = b.y + b.h / 2;
    // 文字の左端で押し、ペインの右端の手前（本文の欄の右の余白）へ一気に動かして離す
    await app.mouse('move', b.x + 1, y);
    await app.mouse('down', b.x + 1, y);
    await app.mouse('move', pane.x + pane.w - 20, y);
    await app.mouse('up', pane.x + pane.w - 20, y);
    assert.match(await selected(), X(/の手順$/, /^$/), '右の余白まで動かしても、行末まで選べない');
    // 余白のまま下の行の高さへ動かすと、その行の末尾まで選ぶ
    const below = doc.indexOf('手順の本文');
    const c = await waitUntil(() => app.area('share', 'range', { from: below, to: below + '手順の本文'.length }), { message: '本文の行が描かれていない' });
    await app.mouse('move', b.x + 1, y);
    await app.mouse('down', b.x + 1, y);
    await app.mouse('move', pane.x + pane.w - 20, c.y + c.h / 2);
    await app.mouse('up', pane.x + pane.w - 20, c.y + c.h / 2);
    assert.match(await selected(), /手順の本文$/, '余白で下の行へ動かしても、その行まで選べない');
  });

  it('閲覧専用はタブごと: ほかのタブは編集できる（閲覧専用のタブは、仮開きでも入れ替わらずに残る）', async () => {
    await app.openMemo('作業記録');
    assert.equal((await look()).readOnly, false);
    assert.equal((await app.state()).tabs.length, X(2, 1), '閲覧専用のタブが、仮開きとして入れ替わって閉じた');
    await toEnd();
    await app.keyText('!');
    assert.equal(await app.doc(), '記録\n!');
    await app.key('Ctrl+Z');
  });

  it('再起動しても閲覧専用のまま。Ctrl+Shift+E で解除すると編集できる', async () => {
    await app.openMemo('手順書');
    await app.restart();
    await app.waitFor((s) => s.doc?.title === '手順書', { timeout: 8000, message: '手順書のタブが戻りません' });
    assert.equal((await look()).readOnly, X(true, false), '再起動で閲覧専用が外れた');
    await app.key('Ctrl+Shift+E');
    const after = await look();
    assert.equal(after.readOnly, false);
    assert.equal(after.tabLocked, false);
    await toEnd();
    await app.keyText('x');
    assert.match(await app.doc(), /x$/, '解除しても編集できない');
  });

  // 履歴の「この版に戻す」は、閲覧専用のタブでは押せない（以前は、戻っていないのに「戻しました」と出ていた）
  it('履歴: タブの右クリックから開け、閲覧専用のタブでは「この版に戻す」を押せない', async () => {
    await app.key('Ctrl+S'); // 前のテストで足した「x」を保存して、戻せる版を作る
    await app.waitFile('手順書.md', (t) => t?.endsWith('x'));
    const saved = await app.doc();
    await app.key('Ctrl+Shift+E'); // 閲覧専用にする
    await app.waitFor((s) => s.doc.locked, { message: '閲覧専用になりません' });
    const openFromTab = async () => {
      await app.rightClick(await tabId());
      await app.click('menu:このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === 'history' && s.lock.history, { message: '履歴が開かない' });
    };
    await openFromTab();
    const h = (await app.state()).lock.history;
    assert.equal(h.restorable, X(false, true), '閲覧専用なのに押せる');
    assert.equal(h.reason, true, '押せない理由が出ていない');
    // 押しても戻らず、画面も閉じない（Electron 版の disabled のボタン）
    await app.click('#hist-restore');
    assert.equal(await app.doc(), saved, '閲覧専用なのに戻った');
    assert.equal((await app.state()).modal, 'history', '閲覧専用で押すと、履歴の画面が閉じた');
    await app.click('#hist-close');
    await app.waitFor((s) => s.modal === null, { message: '履歴の画面が閉じない' });

    await app.key('Ctrl+Shift+E'); // 解除すると戻せる
    await app.waitFor((s) => !s.doc.locked, { message: '解除できません' });
    await openFromTab();
    assert.equal((await app.state()).lock.history.reason, false);
    await app.click('#hist-restore');
    await app.waitFor((s) => s.modal === null, { message: '戻した後に履歴の画面が閉じない' });
    assert.notEqual(await app.doc(), saved, '版に戻っていない');
    await app.key('Ctrl+Z'); // 後のテストのために、保存した内容へ戻す
  });

  // 目で見るレビューの D16: 一覧のメモを 1 回押して開き（仮開き）、Ctrl+Shift+E を 2 回・Ctrl+End・打つ、で字が本文に入らなかった。
  //   原因は閲覧専用の切り替えではなく、一覧のクリックの後に、フォーカスが本文に無いこと。Electron 版は、一覧の行を本物の
  //   クリックで押しても、フォーカスは本文のまま（行の li はフォーカスを取らない）で、開いたメモの本文に打てる
  //   （2026-11-30 に Electron 版を CDP の本物のクリックで確かめた。document.activeElement は .cm-content）
  it('（jade-rs）本文で打った後に一覧のメモを押して開き、Ctrl+Shift+E を 2 回・Ctrl+End と打つと、開いたメモの本文の末尾に入る', async () => {
    await app.openMemo('作業記録');
    await app.waitFor((s) => s.doc?.title === '作業記録' && !s.doc.locked, { message: '作業記録が開きません' });
    // 本文にカーソルを置いて（フォーカスを本文へ）、打てることを確かめる
    await toEnd();
    await app.keyText('P');
    assert.match(await app.doc(), /P$/, '本文で打てない');
    await app.key('Ctrl+Z');
    // 一覧のメモを本物のクリックで 1 回押す。ここから先はキーだけで操作する（app.select は本文へフォーカスを移すので使わない）
    await app.click('row:memo:vault/手順書.md');
    await app.waitFor((s) => s.doc?.title === '手順書', { message: '手順書が開きません' });
    const before = await app.doc();
    const focusAfterClick = (await app.state()).focus;
    // 前のケースで閲覧専用のことがあるので、2 回押した後は閲覧専用でない方にそろえる
    await app.key('Ctrl+Shift+E');
    await app.key('Ctrl+Shift+E');
    if ((await app.state()).doc.locked) await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => !s.doc.locked, { message: '閲覧専用が戻りません' });
    await app.key('Ctrl+End');
    await app.keyText('Q');
    await waitUntil(async () => (await app.doc()) === `${before}Q`, {
      message: `打った字が開いたメモの本文の末尾に入らない（一覧を押した後のフォーカス: ${focusAfterClick}）`,
    });
    await app.key('Ctrl+Z');
  });
});
