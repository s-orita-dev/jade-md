// Electron 版の test/e2e/pointer.test.js を書き起こしたもの。文字の上のポインター（I ビーム）を、縁取り付きの自前の画像にしていること。
//   Windows 標準の I ビームは細く、背景の色を反転して描くので、暗いテーマ・半透明のテーマで背景に埋もれて見えなくなる。
//   Electron 版は CSS の cursor の指定と、画像が読めることを確かめる。jade-rs は、マウスをその場所に置いたときに、
//   窓が OS に頼むポインターの形を読む（areas/pointer.rs。CSS の名前にして返す: default・text・pointer）。
//   GPUI のポインターは形の種類だけで、画像を指定できない（R64）ので、3 件とも落ちると分かっている
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, waitUntil } from '../lib.mjs';

const DOC = ['# 見出し', '', '本文と [[リンク]] の行', '', '- [ ] タスク', '', '| 列A | 列B |', '|---|---|', '| 1 | 2 |', '', '<details><summary>折りたたみ</summary>中身</details>', '', '最後の行', ''].join('\n');

// 自前の画像・ホットスポット（画像の中の、指す点）・画像が使えないときの標準の I ビーム、の並び
const IBEAM = /^url\("[^"]*\/renderer\/cursor-text\.svg"\) (\d+) (\d+), text$/;

describe('文字の上のポインター（I ビーム）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': DOC, 'リンク.md': 'x\n' } });
    await app.openMemo('メモ');
    // カーソルを最後の行に置いて、表・HTML のブロックを部品の表示にする
    await app.select(DOC.length);
    await app.target('#jade-table-row-8/jade-table-cell-0');
    // HTML のブロックは、描く仕組み（crate::webview）の画像ができてから部品の表示に替わる（editor/rich_view.rs の html_row。
    //   できるまでは文字の行のまま）。Electron 版と同じく、部品（.cm-htmlblock）になるのを待つ。表より後になることが多く、
    //   待たずに読むと、文字の行を読むか（軽いとき）、読む間に画像に替わって文字の位置が無くなる（重いとき）
    await htmlBlock();
  });
  after(() => app?.kill());

  // 部品の表示の HTML のブロック: 枠（#rich-block-<位置>。Electron 版の .cm-htmlblock）と、
  //   その中の summary の押せる所（#rich-block-<位置>/html-hit-0。Electron 版の .cm-htmlblock summary）
  async function htmlBlock() {
    return waitUntil(async () => {
      const frame = (await app.elements('rich-block')).find((e) => e.visible);
      const summary = (await app.elements('html-hit')).find((e) => e.visible && frame && e.path.startsWith(`${frame.path}/`));
      return frame && summary ? { frame: frame.visible, summary: summary.visible } : null;
    }, { message: 'HTML のブロックが部品になりません' });
  }

  // マウスを (x, y) に置いたときのポインター
  async function cursorAt(x, y) {
    // ボタンを押さずに動かす。lib.mjs の app.mouse は button を既定で 'left' にして送り、押したままの移動（ドラッグ）になるので、
    //   button を付けずに命令を直に送る（app/e2e/mod.rs の mouse: button が無ければ pressed_button は None）
    await app.send('mouse', { kind: 'move', x, y });
    return (await app.state()).pointer.cursor;
  }
  // 名前の付いた所（#id・押す所の名前）の真ん中
  async function cursorOn(name) {
    const b = await app.target(name);
    return cursorAt(b.x + b.w / 2, b.y + b.h / 2);
  }
  // 本文の文字 text（n 番目の出現）の真ん中。本文の文字は要素ではないので、文字の位置から点を求める（areas/wikiheading.rs の point）
  async function cursorOnText(text, dx = 0) {
    const from = DOC.indexOf(text);
    assert.ok(from >= 0, `本文に「${text}」がありません`);
    const a = await app.point(from);
    const b = await app.point(from + text.length);
    assert.ok(a && b, `「${text}」の位置が分かりません`);
    return cursorAt((a.x + b.x) / 2 + dx, a.y + a.h / 2);
  }
  // HTML のブロック（<details> の行）の、summary の字の所。HTML のブロックは WebView2 が画にするまで記号のまま字で描き、
  //   画になると字の行が無くなる（早い遅いで、字の行を測ったり測れなかったりした）。画になるのを待ち、画の左の字の所を指す
  async function cursorOnHtmlBlock() {
    const img = await waitUntil(
      async () => (await app.state()).editing.lines.every((l) => l.ix !== 10) && (await app.painted('#pane-l')).images[0],
      { timeout: 15000, message: 'HTML のブロックが画になりません' },
    );
    const [x, y, w, h] = img.bounds;
    return cursorAt(x + Math.min(40, w / 2), y + Math.min(12, h / 2));
  }
  // 設定画面を開く（閉じるのは呼んだ側）
  async function openSettings() {
    await app.click('#rail-settings');
    await app.waitFor((s) => s.modal === 'settings', { message: '設定画面が開きません' });
  }
  // 開いた設定画面で、文字サイズ（画面）の行まで送って、つまみと数の欄の枠を返す
  async function uiSize() {
    for (let i = 0; i < 20 && !(await app.shown('#uiSize-slider')); i++) await app.scroll('#set-body', 200);
    const slider = await app.target('#uiSize-slider');
    // 数の欄は id が無い。スライダーの右に 12px あけて、幅 72px の欄を置く（app/settings.rs の Kind::Number { slider: true }）
    return { slider, num: { x: slider.x + slider.w + 12, y: slider.y, w: 72, h: slider.h } };
  }
  async function closeSettings() {
    await app.key('Escape');
    await app.waitFor((s) => s.modal !== 'settings', { message: '設定画面が閉じません' });
  }

  it(
    '文字を書く・選ぶ場所（本文・表・HTML のブロック・入力欄）は、自前の I ビーム',
    known('劣っていない: OS 標準の I ビームは Windows では地の色を反転して描くので、暗いテーマでも埋もれない。文字の上は OS 標準の I ビーム（GPUI の CursorStyle に画像のポインターが無い。editor/render.rs・text_input.rs）。R64', '本文（編集欄）のポインター', async () => {
      // どの場所も見つけてから、Electron 版と同じ順に比べる（最初の場所で落ちても、ほかの場所を探す所まで通す）
      const got = {};
      // 本文（.cm-content）: 行の文字の右の、空いた所
      got.本文 = await cursorOnText('最後の行', 200);
      got.本文の行 = await cursorOnText('本文と');
      got.表のセル = await cursorOn('#jade-table-row-8/jade-table-cell-0');
      got['HTML のブロック'] = await cursorOnHtmlBlock();
      got.タイトル欄 = await cursorOn('#title-field');
      await app.openFilter();
      got['一覧の検索欄'] = await cursorOn('#search-field');
      await app.key('Ctrl+F');
      got['メモ内の検索欄'] = await cursorOn('#find-input');
      await app.key('Escape');
      // コマンドパレットの欄（#quick-input）。アプリバーを無くした形では、操作中のペインの場所の行に重ねて出る（app/titlebar.rs の render_pane_palette）
      await app.key('Ctrl+Shift+P');
      await app.waitFor((s) => s.focus === 'quick', { message: 'コマンドパレットが開きません' });
      const input = await app.target('#quick-input');
      got.コマンドパレット = await cursorAt(input.x + input.w / 2, input.y + input.h / 2);
      await app.key('Escape');
      await openSettings();
      const { num } = await uiSize();
      got['設定の数値の欄'] = await cursorAt(num.x + num.w / 2, num.y + num.h / 2);
      await closeSettings();
      const where = { 本文: '編集欄', 本文の行: '本文の行', 表のセル: '表示中の表のセル', 'HTML のブロック': '部品の表示の details の枠', タイトル欄: '#title-field', '一覧の検索欄': '#search-field', 'メモ内の検索欄': '#find-input', コマンドパレット: 'Ctrl+Shift+P の欄', '設定の数値の欄': '文字サイズの数の欄' };
      for (const [name, cursor] of Object.entries(got)) assert.match(cursor, IBEAM, `${name}（${where[name]}）のポインター`);
    }),
  );

  it(
    '押せる部品（リンク・チェックボックス）と、文字を入れない入力欄は、これまでどおり',
    known('劣っていない: チェックボックス（本文のタスク・設定のすりガラス）の上の形の差だけで、押せる・選べることは同じ。本文のチェックボックス（☐）の上は I ビームのまま（docs/parity-css.tsv 192 行）、設定のすりガラスのチェックボックスは指の形。R64', 'タスクのチェックボックスのポインター', async () => {
      await app.select(DOC.length);
      const got = {};
      got.link = await cursorOnText('リンク');
      got.task = await cursorOnText('[ ]');
      got.summary = await cursorOnHtmlBlock();
      await openSettings();
      got.glass = await cursorOn('#windowGlass');
      const { slider } = await uiSize();
      got.range = await cursorAt(slider.x + slider.w / 2, slider.y + slider.h / 2);
      await closeSettings();
      assert.equal(got.link, 'pointer', 'リンクのポインター');
      assert.equal(got.task, 'pointer', 'タスクのチェックボックスのポインター');
      assert.equal(got.summary, 'pointer', 'HTML のブロックの summary のポインター');
      assert.equal(got.range, 'default', 'つまみ（range）');
      assert.equal(got.glass, 'default', 'チェックボックス');
    }),
  );

  it(
    '画像が読める。ホットスポットが画像の中にある',
    known('劣っていない: 自前の画像のポインターは GPUI に無いが、見え方の差だけで、指す・選ぶことは同じ。自前のポインターの画像が無い（GPUI が画像のポインターを扱えない）。R64', '自前の画像の指定がありません', async () => {
      const cursor = await cursorOnText('本文と');
      const m = /^url\("([^"]+)"\) (\d+) (\d+)/.exec(cursor);
      const info = m ? { x: Number(m[2]), y: Number(m[3]) } : { error: `自前の画像の指定がありません（${cursor}）` };
      assert.equal(info.error, undefined, info.error);
      // 画像の大きさは、指定があるときに読む（jade-rs に画像の指定が無いので、ここまで来ない）
      assert.fail('画像の大きさを読む口がありません');
    }),
  );
});
