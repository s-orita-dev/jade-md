// 設定「長い行を枠の中で折り返す」（lineWrap。jade-rs だけ。2026-12-03 のユーザーの決め）。
//   オフのとき、手本は CodeMirror 6 から EditorView.lineWrapping を外した動き（Electron 版は mdeditor.js 144 行で、いつも折り返す）。
//   読むだけの面（ヘルプなど）と書き留め窓は、設定によらずいつも折り返す。閲覧専用に切り替えたメモは、ふつうのメモなので設定に従う
import assert from 'node:assert/strict';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const FILES = { 'メモ.md': '# メモ\n本文\n' };

// 長い行（1280px の窓では何段にもなる。cm-parity の試作と同じ並び）。本文の位置は、ファイルの頭からの UTF-16
//   （編集欄は題の行も持つ）。行は 0 が題、1 が「一」、2・3 が長い行、4 が「短い」
const LONG = 'abcdefghij '.repeat(60);
const BODY = `# 長い\n一\n${LONG}\n${LONG}\n短い\n`;
const LONG_FILES = { '長い.md': BODY };
const L1 = BODY.indexOf(LONG); // 1 本目の長い行の頭
const L2 = L1 + LONG.length + 1; // 2 本目の長い行の頭
const SHORT = L2 + LONG.length + 1; // 「短い」の行の頭
// コードブロックの囲み（テンプレートの文字の中に書くため）
const FENCE = "```";
// コードブロックの中の長い行
const CODE = `const a = '${LONG}';`;
// 長い行が何画面も続くメモ（PageDown で横に見えるかを見る）
const PAGES = `# 頁\n${Array.from({ length: 200 }, (_, i) => `行 ${i} ${'abcdefghij '.repeat(40)}`).join('\n')}\n`;

// 長い行・その半分の行・長い行の並び（CodeMirror 6 と End・↓・↑・Home の行き先を比べる。tools/cm-parity の Cm.launch({ nowrap: true })
//   で、窓 1000 と 1280 のどちらでも、行の頭から End → ↓ → ↓ → ↑ → Home → End → End が次の MIX_SEQ の位置へ動くのを確かめた。2026-12-03）
const HALF = 'abcdefghij '.repeat(30);
const MIX = `# 混ぜ\n一\n${LONG}\n${HALF}\n${LONG}\n短い\n`;
const M1 = MIX.indexOf(LONG);
const MH = M1 + LONG.length + 1; // 半分の行の頭
const M3 = MH + HALF.length + 1; // 2 本目の長い行の頭
const MIX_SEQ = [
  ['End', M1 + LONG.length],
  ['ArrowDown', MH + HALF.length],
  ['ArrowDown', M3 + LONG.length],
  ['ArrowUp', MH + HALF.length],
  ['Home', MH],
  ['End', MH + HALF.length],
  ['End', MH + HALF.length],
];
// 長い行の右の方にだけある言葉（本文の中の検索で、横に送るかを見る）
const FIND = `# 探す\n一\n${LONG}かくれんぼ\n短い\n`;
const FIND_AT = FIND.indexOf('かくれんぼ');
// 分割の右のペインに開くメモ
const OTHER = `# 別\n一\n${LONG}\n`;

// 文の途中に置く小さな画像
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

// メモを開き、行の枠が落ち着くまで待つ（開いた直後は、前の描画の幅で紙の余白を決めていて、次のコマで行の左の端と幅が
//   変わる。render.rs の page_pad）。変わる前の枠で測ると、カーソルの位置の確かめがずれる
async function openLong(app, name = '長い') {
  await app.openMemo(name);
  await app.waitFor((s) => s.editing?.lines.length >= 5, { message: '長い行のメモが開きません' });
  let last = null;
  for (let same = 0; same < 3; ) {
    const b = JSON.stringify(await app.target('#ln-2'));
    same = b === last ? same + 1 : 0;
    last = b;
    await new Promise((r) => setTimeout(r, 100));
  }
}

// カーソル（本文の位置 pos）が、行の見えている枠（#ln-2 の左右）の中に描かれているか。外れていれば、その様子を返す。
//   打った字の入った配置での確かめは、描いた次のコマに走る（input.rs の check_caret_shown）ので、少しの間（0.5 秒）待つ
async function caretShown(app, pos, rowName = '#ln-2') {
  let why = null;
  for (let i = 0; i < 10; i++) {
    const row = await app.target(rowName);
    const p = await app.point(pos);
    why = !p ? `カーソルの行を描いていません（${pos}）` : p.x >= row.x && p.x <= row.x + row.w ? null : `カーソル x=${p.x} が見える所 ${row.x}〜${row.x + row.w} の外`;
    if (!why) return null;
    await new Promise((r) => setTimeout(r, 50));
  }
  return why;
}

describe('（jade-rs）設定「長い行を枠の中で折り返す」', () => {
  it('（jade-rs）既定では折り返す', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('メモ');
      assert.equal((await app.state()).editing.wrap, true);
    }));

  it('（jade-rs）オフにすると、メモの編集欄は折り返さない。閲覧専用に切り替えても同じで、ヘルプは折り返す', () =>
    withApp({ files: FILES, prefs: { lineWrap: false } }, async (app) => {
      await app.openMemo('メモ');
      assert.equal((await app.state()).editing.wrap, false, 'メモの編集欄が折り返す');
      await app.key('Ctrl+Shift+E');
      await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
      assert.equal((await app.state()).editing.wrap, false, '閲覧専用に切り替えたメモが折り返す');
      await app.key('F1');
      const s = await app.waitFor((s) => s.doc?.file === 'ヘルプ' && s.editing?.lines.length > 0, { message: 'ヘルプが開きません' });
      assert.equal(s.editing.wrap, true, 'ヘルプ（読むだけの面）が折り返さない');
    }));

  it('（jade-rs）オフにすると、長い行を 1 段で描く（オンなら何段にも折り返す）', async () => {
    const heights = {};
    for (const lineWrap of [true, false]) {
      await withApp({ files: LONG_FILES, prefs: { lineWrap } }, async (app) => {
        await openLong(app);
        heights[lineWrap] = { short: (await app.target('#ln-1')).h, long: (await app.target('#ln-2')).h };
      });
    }
    assert.ok(heights.true.long > 2 * heights.true.short, `折り返す設定で、長い行が何段にもならない: ${JSON.stringify(heights.true)}`);
    assert.ok(Math.abs(heights.false.long - heights.false.short) < 1, `折り返さない設定で、長い行が 1 段の高さでない: ${JSON.stringify(heights.false)}`);
  });

  // 送る量は、カーソルが端から 5px の内側に来る最小の動きで、一番長い行の尻（の 2px 後ろ）が右の端に来た所で頭打ち。
  //   CodeMirror 6 では中身の幅が一番長い行の尻で決まるので、行末のカーソルは右の端から 2px の所に来る
  //   （cm-parity の ?nowrap=1 で、幅 1000 の欄の x=998 に来ることを確かめた。2026-12-03）
  it('（jade-rs）End で行末が見えるまで横に送り、Home で行頭へ戻す（CodeMirror 6 と同じく、行末のカーソルは右の端から 2px）', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L1 + 300);
      assert.equal(await caretShown(app, L1 + 300), null, '選んだ所が見えない');
      await app.key('End');
      const end = L1 + LONG.length;
      assert.deepEqual((await app.state()).editing.selections[0], [end, end]);
      assert.equal(await caretShown(app, end), null, 'End の後の行末が見えない');
      const row = await app.target('#ln-2');
      const pe = await app.point(end);
      assert.ok(Math.abs(row.x + row.w - 2 - pe.x) < 1, `行末のカーソルが右の端から 2px の所にない: x=${pe.x} 右の端=${row.x + row.w}`);
      await app.key('Home');
      assert.deepEqual((await app.state()).editing.selections[0], [L1, L1]);
      assert.equal(await caretShown(app, L1), null, 'Home の後の行頭が見えない');
    }));

  it('（jade-rs）横に送った後の ↓ は、次の長い行の同じ列へ動き、同じ x に描く', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L1 + 500);
      const before = await app.point(L1 + 500);
      await app.key('ArrowDown');
      assert.deepEqual((await app.state()).editing.selections[0], [L2 + 500, L2 + 500], '↓ で同じ列へ動かない');
      const after = await app.point(L2 + 500);
      assert.ok(Math.abs(after.x - before.x) < 1, `↓ の前後で x が違う: ${before.x} → ${after.x}`);
    }));

  it('（jade-rs）横に送った後の ↓ で短い行へ動くと、行末が見えるまで左へ戻す', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L2 + LONG.length);
      await app.key('ArrowDown');
      const at = SHORT + '短い'.length;
      assert.deepEqual((await app.state()).editing.selections[0], [at, at], '短い行の行末へ動かない');
      assert.equal(await caretShown(app, at), null, '短い行のカーソルが見えない');
    }));

  it('（jade-rs）横に送った後のクリックは、押した字の所にカーソルを置く', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L1 + LONG.length);
      const pos = L1 + LONG.length - 20;
      const p = await app.point(pos);
      assert.equal(await caretShown(app, pos), null, '押す字が見えない');
      await app.clickAt(p.x + 1, p.y + p.h / 2);
      await app.waitFor((s) => s.editing.selections[0][0] === pos, { message: `押した所（${pos}）にカーソルが来ない` });
    }));

  it('（jade-rs）行末で打ち続けても、カーソルが見えるまで横に送る', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L1 + LONG.length);
      for (let i = 0; i < 30; i++) await app.type('x');
      const at = L1 + LONG.length + 30;
      assert.deepEqual((await app.state()).editing.selections[0], [at, at]);
      assert.equal(await caretShown(app, at), null, '打った後のカーソルが見えない');
    }));

  it('（jade-rs）設定画面の「本文」の頁の「折り返し」で切り替えると、開いているメモの長い行がすぐ 1 段になり、戻すと折り返す', () =>
    withApp({ files: LONG_FILES }, async (app) => {
      await openLong(app);
      const one = (await app.target('#ln-1')).h;
      const long = async () => (await app.target('#ln-2')).h;
      assert.ok((await long()) > 2 * one, '既定で長い行が折り返さない');
      const toggle = async () => {
        await app.key('Ctrl+,');
        await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
        await app.click('#set-page-1');
        await app.waitFor((s) => s.settings === '本文', { message: '設定の「本文」の頁が開きません' });
        for (let i = 0; i < 20 && !(await app.shown('#lineWrap')); i++) await app.scroll('#set-body', 200);
        await app.click('#lineWrap');
        await app.key('Escape');
        await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
      };
      await toggle();
      await app.waitFor((s) => s.editing.wrap === false, { message: '設定を切っても、編集欄が折り返す' });
      let h = await long();
      for (let i = 0; i < 20 && Math.abs(h - one) >= 1; i++) {
        await new Promise((r) => setTimeout(r, 50));
        h = await long();
      }
      assert.ok(Math.abs(h - one) < 1, `設定を切っても、長い行が 1 段にならない（高さ ${h}、1 段 ${one}）`);
      await toggle();
      await app.waitFor((s) => s.editing.wrap === true, { message: '設定を戻しても、編集欄が折り返さない' });
    }));

  // 前は、行の頭の近くで End を押すと、見える所の右の端の字で止まった（input.rs の visual_row が、ずらした行の箱の右の端を
  //   「段の終わり」と読んだ。1f7f9b7d のレビュー）。窓 1000 と 1280 のどちらでも、CodeMirror 6 と同じ所へ動く
  for (const w of [1280, 1000]) {
    it(`（jade-rs）窓 ${w}: 行の頭から End → ↓ → ↓ → ↑ → Home → End → End が、CodeMirror 6 と同じ所へ動き、カーソルがいつも見える`, () =>
      withApp({ files: { '混ぜ.md': MIX }, prefs: { lineWrap: false } }, async (app) => {
        if (w !== 1280) await app.resize(w, 800);
        await openLong(app, '混ぜ');
        await app.select(M1 + 3);
        for (const [key, want] of MIX_SEQ) {
          await app.key(key);
          const at = (await app.state()).editing.selections[0];
          assert.deepEqual(at, [want, want], `${key} の後の位置`);
          assert.equal(await caretShown(app, want), null, `${key} の後のカーソルが見えない`);
        }
      }));
  }

  // 前は、本文の中の検索（Ctrl+F → Enter）で行の右の方の当たりへ移っても、横に送らなかった（find_bar.rs の reveal_find_match が
  //   縦だけを流した。1f7f9b7d のレビュー）
  it('（jade-rs）本文の中の検索で、長い行の右の方の当たりへ移ると、当たりが見えるまで横に送る', () =>
    withApp({ files: { '探す.md': FIND }, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app, '探す');
      await app.select(0);
      await app.key('Ctrl+F');
      await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開きません' });
      await app.type('かくれんぼ');
      await app.waitFor((s) => s.editing?.find?.count === 1, { message: '一致が 1 つになりません' });
      await app.key('Enter');
      await app.waitFor((s) => s.editing.selections[0][0] === FIND_AT, { message: '当たりを選びません' });
      assert.equal(await caretShown(app, FIND_AT + 'かくれんぼ'.length), null, '当たりが見えない');
    }));

  // 分割した 2 つのペインは、横のスクロールをそれぞれに持つ（片方で End を押しても、もう片方は動かない）
  // 行は、ペインの中の本文（スクロールバーの部品 page-sb で包む。scrollbar.rs の page）の中にある
  it('（jade-rs）分割した右のペインで End を押すと、右のペインの中で行末が見え、左のペインに戻って End を押すと左の中で見える', () =>
    withApp({ files: { ...LONG_FILES, '別.md': OTHER }, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.key('Ctrl+\\');
      await app.openMemo('別');
      await app.target('#pane-r/page-sb/ln-2');
      const rEnd = OTHER.indexOf(LONG) + LONG.length;
      await app.select(rEnd - LONG.length + 3);
      await app.key('End');
      assert.deepEqual((await app.state()).editing.selections[0], [rEnd, rEnd]);
      assert.equal(await caretShown(app, rEnd, '#pane-r/page-sb/ln-2'), null, '右のペインの行末が、右のペインの中に見えない');
      // 左のペインの長い行の頭を押して、左へ移る（右のペインの横のスクロールは左に移らない）
      const left = await app.target('#pane-l/page-sb/ln-2');
      await app.clickAt(left.x + 20, left.y + left.h / 2);
      await app.waitFor((s) => s.doc?.file === 'vault/長い.md', { message: '左のペインへ移りません' });
      await app.key('End');
      const lEnd = L1 + LONG.length;
      assert.deepEqual((await app.state()).editing.selections[0], [lEnd, lEnd]);
      assert.equal(await caretShown(app, lEnd, '#pane-l/page-sb/ln-2'), null, '左のペインの行末が、左のペインの中に見えない');
    }));
  // ホイール（Shift+ホイール・横のホイール）で本文を横に動かす。カーソルは動かさない。右は一番長い行の尻（の 2px 後ろ）が
  //   右の端に来た所、左は行の頭で止まる（CodeMirror 6 は中身の幅までしか送れない）
  it('（jade-rs）Shift+ホイールで本文を横に動かし、一番長い行の尻と行の頭で止まる。カーソルは動かない', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      await app.select(L1 + 3);
      const row = await app.target('#ln-2');
      const px = async () => (await app.state()).editing.hscroll.px;
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 3, { mods: 'Shift' });
      await app.send('frame');
      assert.ok((await px()) > 0, 'Shift+ホイールで横に動かない');
      assert.deepEqual((await app.state()).editing.selections[0], [L1 + 3, L1 + 3], 'ホイールでカーソルが動いた');
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      const end = await app.point(L1 + LONG.length);
      assert.ok(end && Math.abs(row.x + row.w - 2 - end.x) < 1, `いちばん右まで送っても、長い行の尻が右の端から 2px の所にない: ${JSON.stringify(end)} 右の端=${row.x + row.w}`);
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, -300, { mods: 'Shift' });
      await app.send('frame');
      assert.equal(await px(), 0, 'いちばん左まで戻しても、行の頭で止まらない');
    }));

  // PR 1 のレビューの指摘: 閲覧専用にすると、リンクの URL などの記号が隠れて行が短くなる。前は、横に送った量と一番広い幅が
  //   そのまま残り、本文が左へ外れて空白に見えた
  it('（jade-rs）記号を常に見せる設定で横に送ったまま閲覧専用にしても、縮んだ行に合わせて戻り、本文が見える', () => {
    const doc = `# 縮む\n一\n[文字](https://example.com/${'a'.repeat(600)})\n二\n三\n`;
    return withApp({ files: { '縮む.md': doc }, prefs: { lineWrap: false, alwaysShowMarks: true } }, async (app) => {
      await openLong(app, '縮む');
      const row = await app.target('#ln-2');
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      assert.ok((await app.state()).editing.hscroll.px > 500, '横に送れていない');
      await app.click('#tab-lock-1');
      await app.waitFor((s) => s.doc?.locked && s.editing.hscroll.px === 0 && s.editing.hscroll.widest[0] < s.editing.hscroll.width, {
        message: '閲覧専用にして行が縮んでも、横にずれたまま',
      });
    });
  });

  // 追加のレビューの指摘: 文の途中に画像がある行の幅を測っていなかった（observe_widest）ので、行が長いままでも行の頭へ戻した
  it('（jade-rs）文の途中に画像がある長い行を横に送ったまま、閲覧専用にしても、設定を変えても、見ている所が戻らない', () => {
    const doc = `# 画像\n一\n文 ![](p.png) ${LONG}\n二\n三\n`;
    return withApp({ files: { '画像.md': doc, 'p.png': PNG }, prefs: { lineWrap: false, alwaysShowMarks: true } }, async (app) => {
      await openLong(app, '画像');
      const row = await app.target('#ln-2');
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 10, { mods: 'Shift' });
      await app.send('frame');
      const before = (await app.state()).editing.hscroll.px;
      assert.ok(before > 100, `横に送れていない（${before}）`);
      await app.click('#tab-lock-1');
      await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
      await app.holds((s) => Math.abs(s.editing.hscroll.px - before) < 1, { message: '閲覧専用にすると、長いままの行が横に戻った' });
      await app.setPrefs({ lineHeight: 2.4 });
      await app.holds((s) => Math.abs(s.editing.hscroll.px - before) < 1, { message: '設定を変えると、長いままの行が横に戻った' });
    });
  });

  // PC の画面での確認で見つかった: 画像か式で分けた短い行が見えているだけで、縮んだ行に合わせて戻らず、本文が全部空白になった
  it('（jade-rs）文の途中に画像がある短い行が見えていても、閲覧専用で縮んだ行に合わせて戻り、本文が見える', () => {
    const doc = `# 混ざり\n一\n[文字](https://example.com/${'a'.repeat(500)})\n文の途中に ![](p.png) 画像がある短い行\n三\n`;
    return withApp({ files: { '混ざり.md': doc, 'p.png': PNG }, prefs: { lineWrap: false, alwaysShowMarks: true } }, async (app) => {
      await openLong(app, '混ざり');
      const row = await app.target('#ln-2');
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      assert.ok((await app.state()).editing.hscroll.px > 500, '横に送れていない');
      await app.click('#tab-lock-1');
      await app.waitFor((s) => s.doc?.locked && s.editing.hscroll.px === 0, { message: '閲覧専用にして行が縮んでも、横にずれたまま' });
    });
  });

  // レビューの指摘: 横に送っている間は、画像で分けた塊が 1 段に並んで長く見える。並んだ尻で測ると、頭まで戻らなかった
  it('（jade-rs）画像の前後の文字がそれぞれ枠に収まるなら、横に送ったまま閲覧専用にすると、行の頭まで戻る', () => {
    const part = 'abcdefghij '.repeat(8); // 1 つなら枠（約 700px）に収まり、2 つ並ぶとはみ出す
    const doc = `# 塊\n一\n[文字](https://example.com/${'a'.repeat(500)})\n${part}![](p.png)${part}\n三\n`;
    return withApp({ files: { '塊.md': doc, 'p.png': PNG }, prefs: { lineWrap: false, alwaysShowMarks: true } }, async (app) => {
      await openLong(app, '塊');
      const row = await app.target('#ln-2');
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      assert.ok((await app.state()).editing.hscroll.px > 500, '横に送れていない');
      await app.click('#tab-lock-1');
      await app.waitFor((s) => s.doc?.locked && s.editing.hscroll.px === 0, { message: '閲覧専用にしても、行の頭まで戻らない' });
    });
  });

  // Ctrl+A は、選択の頭（本文の尻）へ横に送らない（CodeMirror 6 の selectAll は scrollIntoView しない）
  it('（jade-rs）Ctrl+A では横に送らない（本文の尻が長い行でも）', () =>
    withApp({ files: { '尻.md': `# 尻\n一\n${LONG}\n二\n${LONG}` }, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app, '尻');
      await app.select(`# 尻\n一\n`.length + 3);
      await app.send('frame');
      await app.key('Ctrl+A');
      await new Promise((r) => setTimeout(r, 300));
      assert.equal((await app.state()).editing.hscroll.px, 0, 'Ctrl+A で横に送った');
    }));

  // 横のスクロールバー（CodeMirror 6 の欄の下の横のバー）。はみ出す行があるときだけ出し、溝を押すとその向きへ送り、
  //   つまみを運ぶと運んだ分だけ送る
  it('（jade-rs）はみ出す行があると、本文の下に横のスクロールバーを出し、溝を押すと右へ送る。折り返す設定では出さない', async () => {
    await withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      const bar = await app.target('#body-hbar');
      const thumb = await app.target('#body-hbar-thumb');
      assert.ok(thumb.w < bar.w, `つまみが溝より短くない: ${thumb.w} / ${bar.w}`);
      await app.clickAt(bar.x + bar.w - 4, bar.y + bar.h / 2);
      await app.send('frame');
      assert.ok((await app.state()).editing.hscroll.px > 0, '溝の右を押しても右へ送らない');
      const t0 = await app.target('#body-hbar-thumb');
      const [cx0, cy0] = [t0.x + t0.w / 2, t0.y + t0.h / 2];
      await app.mouse('down', cx0, cy0);
      await app.mouse('move', cx0 - 300, cy0);
      await app.mouse('move', cx0 - 2000, cy0);
      await app.mouse('up', cx0 - 2000, cy0);
      await app.send('frame');
      assert.equal((await app.state()).editing.hscroll.px, 0, 'つまみを左の端まで運んでも、行の頭へ戻らない');
    });
    await withApp({ files: LONG_FILES }, async (app) => {
      await openLong(app);
      assert.equal((await app.elements('body-hbar')).filter((e) => e.visible).length, 0, '折り返す設定で横のスクロールバーが出た');
    });
  });
  // ドラッグで選ぶ間、見える所の右の端（から 6px 以内）かその外にマウスを置いたままにすると、50ms ごとに横に送り、選択の頭も
  //   付いてくる（CodeMirror 6 の MouseSelection。@codemirror/view の dragScrollMargin は 6、dragScrollSpeed は 8 ＋ 0.7 × はみ出した px）。
  //   真ん中へ戻すと止まり、左の端へ寄せると左へ送って行の頭で止まる。CodeMirror 6 は、マウスで選ぶ間はカーソルを追って横に送らない
  //   （select.pointer は scrollIntoView しない）ので、置いたままにしなければ動かない
  it('（jade-rs）ドラッグで選ぶ間、右の端にマウスを置いたままにすると横に送り続けて選択を伸ばし、左の端では行の頭まで戻す', () =>
    withApp({ files: LONG_FILES, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app);
      const row = await app.target('#ln-2');
      const y = row.y + row.h / 2;
      const px = async () => (await app.state()).editing.hscroll.px;
      const head = async () => Math.max(...(await app.state()).editing.selections[0]);
      await app.mouse('down', row.x + 40, y);
      await app.mouse('move', row.x + 200, y);
      await app.mouse('move', row.x + row.w - 2, y);
      const [t0, h0] = [await px(), await head()];
      await new Promise((r) => setTimeout(r, 600));
      const [t1, h1] = [await px(), await head()];
      assert.ok(t1 - t0 >= 40, `右の端に置いたままにしても横に送らない: ${t0} → ${t1}`);
      assert.ok(h1 > h0, `横に送っても選択の頭が付いてこない: ${h0} → ${h1}`);
      await app.mouse('move', row.x + row.w / 2, y);
      const t2 = await px();
      await new Promise((r) => setTimeout(r, 300));
      assert.equal(await px(), t2, '真ん中へ戻しても横に送り続ける');
      await app.mouse('move', row.x + 2, y);
      await app.waitFor((s) => s.editing.hscroll.px === 0, { message: '左の端に置いたままにしても、行の頭まで戻らない' });
      await app.mouse('up', row.x + 2, y);
      assert.ok(Math.min(...(await app.state()).editing.selections[0]) >= L1, '選択の始まりが長い行の外へ動いた');
    }));
  // 図・式・HTML のブロック（rich_view.rs の画像の行）も、本文と一緒に横に動かし、幅は変えない（2026-12-03 のユーザーの決め:
  //   ブロックは中身と一緒に横に動かす・幅は今のまま）。CodeMirror 6 でも、ブロックの部品は中身（.cm-content）の中にあり、一緒に動く
  it('（jade-rs）横に送ると、図のブロックも同じだけ左へ動き、幅は変わらない', () =>
    withApp({ files: { '図.md': `# 図\n一\n${LONG}\n\n${FENCE}mermaid\ngraph LR\n  A[始め] --> B[終わり]\n${FENCE}\n短い\n` }, prefs: { lineWrap: false } }, async (app) => {
      await openLong(app, '図');
      await app.select(L1 + 3);
      // 見えている枠（[x, y, w, h]）を { x, y, w, h } にする
      const frame = async () => {
        const v = (await app.elements('rich-block')).find((e) => e.visible)?.visible;
        return v && { x: v[0], y: v[1], w: v[2], h: v[3] };
      };
      // 図の絵を描き終えた枠を測る。混んでいると、先に「図を描いています…」の狭い枠を描き、絵が出ると枠の幅と x が変わる
      //   （レビューで、同時に 8 で回すと、描き終える前の枠〔幅 125.6〕を拾って落ちた）。枠の中に絵が描かれ、枠が 2 回続けて
      //   同じになるまで待つ
      let last = null;
      const f0 = await waitUntil(async () => {
        const f = await frame();
        const drawn = f && (await app.painted(f)).images.length > 0;
        const same = drawn && last && last.x === f.x && last.w === f.w;
        last = drawn ? f : null;
        return same ? f : null;
      }, { timeout: 20000, message: '図の絵が描かれない（描いても枠が落ち着かない）' });
      const row = await app.target('#ln-2');
      // 1 目盛り（100px）だけ送る。3 目盛り（300px）では、ブロックの左が見える所の外へ出て、見えている枠が欠ける
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 1, { mods: 'Shift' });
      await app.send('frame');
      const px = (await app.state()).editing.hscroll.px;
      assert.ok(px > 0, 'Shift+ホイールで横に動かない');
      const f1 = await frame();
      assert.ok(f1 && Math.abs(f0.x - px - f1.x) < 1, `図のブロックが本文と一緒に動かない: x ${f0.x} → ${f1?.x}（送った量 ${px}）`);
      assert.ok(Math.abs(f0.w - f1.w) < 1, `図のブロックの幅が変わった: ${f0.w} → ${f1.w}`);
    }));
  // コードブロックのコピーのボタンは、横に送っても見える所の右の端に留め、押せばコピーする（2026-12-03 の親の決め。CodeMirror 6 は
  //   中身の右の端に置き、中身と一緒に動くが、押せる物が送らないと見えないのは使い心地で劣るので合わせない。docs/cm-parity.md）
  it('（jade-rs）横に送っても、コードブロックのコピーのボタンは見える所の右の端に留まり、押すとコピーする', () =>
    withApp({ files: { 'コ.md': `# コ\n一\n${FENCE}js\n${CODE}\n${FENCE}\n短い\n` }, prefs: { lineWrap: false } }, async (app) => {
      await app.openMemo('コ');
      await app.waitFor((s) => s.editing?.lines.length >= 5, { message: 'メモが開きません' });
      await app.select('# コ\n'.length);
      await app.send('frame');
      const button = async () => {
        const v = (await app.elements('code-copy')).find((e) => e.visible)?.visible;
        return v && { x: v[0], y: v[1], w: v[2], h: v[3] };
      };
      let b0 = null;
      for (let i = 0; i < 50 && !b0; i++) {
        b0 = await button();
        if (!b0) await new Promise((r) => setTimeout(r, 100));
      }
      assert.ok(b0, 'コピーのボタンが描かれない');
      const row = await app.target('#ln-3');
      await new Promise((r) => setTimeout(r, 200));
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      const px = (await app.state()).editing.hscroll.px;
      assert.ok(px > 1000, `長いコードの行の尻まで送れない: ${px}`);
      const b1 = await button();
      // 配置は装置のピクセルにそろえるので、送った量の端数で 1 ピクセル（窓の倍率 1.25 で 0.8）揺れる。中身と一緒に動けば、送った量
      //   （数千 px）だけずれる
      assert.ok(b1 && Math.abs(b1.x - b0.x) < 1.5,`横に送ると、コピーのボタンが動いた: ${b0.x} → ${b1?.x}`);
      assert.ok(b1.x + b1.w <= row.x + row.w && b1.x + b1.w >= row.x + row.w - 12, `コピーのボタンが見える所の右の端にない: ${JSON.stringify(b1)} 右の端=${row.x + row.w}`);
      await app.clickAt(b1.x + b1.w / 2, b1.y + b1.h / 2);
      await app.waitFor((s) => s.clipboard === CODE, { message: '押してもコードブロックの中身がクリップボードに入りません' });
    }));
  // 画面の外のカーソルからの PageDown（main の e16872ee で、命令の中でカーソルを動かし切る形 draw_now に直った）。折り返さないときも、
  //   押した直後に打った字は行き先に続けて入り、行き先の行の右の方でも、カーソルが横にも見える所まで送る（follow_head_x と見張り）
  it('（jade-rs）右の方のカーソルを画面の外へ流してから PageDown を押し、すぐ打つと、字は行き先に入り、カーソルが横にも見える', () =>
    withApp({ files: { '頁.md': PAGES }, prefs: { lineWrap: false } }, async (app) => {
      await app.openMemo('頁');
      await app.waitFor((s) => s.editing?.lines.length >= 5, { message: 'メモが開きません' });
      const at = PAGES.indexOf('\n', PAGES.indexOf('行 3 ')) - 5;
      await app.select(at);
      await app.send('frame');
      await new Promise((r) => setTimeout(r, 300));
      assert.ok((await app.state()).editing.hscroll.px > 0, '右の方のカーソルへ横に送らない');
      const [w, h] = (await app.state()).viewport;
      await app.wheelAt(w * 0.65, h * 0.5, 5);
      await app.send('frame');
      assert.equal(await app.point(at), null, `ホイールで流しても、カーソル（${at}）が画面に残っている`);
      await app.key('PageDown');
      const right = (await app.state()).editing.selections[0][1];
      await app.type('][(~');
      await app.type('|]!');
      const doc = await app.doc();
      assert.ok(right > PAGES.indexOf('行 10 '), `PageDown の直後に、カーソルが下へ動いていない（${right}）`);
      assert.equal(doc, PAGES.slice(0, right) + '][(~|]!' + PAGES.slice(right), `PageDown の直後に打った字が、行き先（${right}）に続けて入らない`);
      const line = doc.slice(0, right).split('\n').length - 1;
      assert.equal(await caretShown(app, right + '][(~|]!'.length, `#ln-${line}`), null, 'PageDown の行き先で打ったカーソルが、横に見えない');
    }));
  // カーソルを動かした後の見張り（input.rs の check_caret_x。描いた次のコマでカーソルへ横を送る）が、その前に人が横に送った所を
  //   カーソルへ送り返さない。前は、コードブロックの囲みの行（入るまで描いていない行）へカーソルを置いた直後に Shift+ホイールで
  //   送ると、次のコマで見張りがカーソルの所（左の端）へ戻した（300 目盛りでも 43px に止まった。2026-12-03）
  it('（jade-rs）コードブロックの囲みの行にカーソルを置いた直後に Shift+ホイールで送っても、カーソルの所へ送り返さない', () =>
    withApp({ files: { 'コ.md': `# コ\n一\n${FENCE}js\n${CODE}\n${FENCE}\n短い\n` }, prefs: { lineWrap: false } }, async (app) => {
      await app.openMemo('コ');
      await app.waitFor((s) => s.editing?.lines.length >= 5, { message: 'メモが開きません' });
      await app.send('frame');
      await new Promise((r) => setTimeout(r, 300));
      const row = await app.target('#ln-3');
      // 囲みの行（```js）の「js」の前。コマを待たずに送る
      await app.select(`# コ\n一\n${FENCE}`.length);
      await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 300, { mods: 'Shift' });
      await app.send('frame');
      await new Promise((r) => setTimeout(r, 300));
      const px = (await app.state()).editing.hscroll.px;
      assert.ok(px > 1000, `Shift+ホイールで送った所から、カーソルの所へ送り返した: ${px}`);
    }));
  // 窓枠の言語付きのコードブロックは、言語の名前とコピーのボタンを、箱の上の線に乗せて行の上へはみ出して描く（render.rs の code_lang・
  //   code_copy）。折り返さないときに行を切る箱（body_clip）が、はみ出した上半分を切っていた（2026-12-03 に親が実機で見つけた）
  for (const wrap of [true, false]) {
    it(`（jade-rs）${wrap ? '折り返すとき' : '折り返さないとき'}、窓枠のコードブロックの上の線に乗せた言語の名前とコピーのボタンを、上で切らずに描く`, () =>
      withApp({ files: { 'コ.md': `# コ
一
${FENCE}js
const a = 1;
${FENCE}
短い
` }, prefs: { lineWrap: wrap } }, async (app) => {
        await app.openMemo('コ');
        await app.waitFor((s) => s.editing?.lines.length >= 5, { message: 'メモが開きません' });
        // カーソルを題の行に置き、囲みの行を隠して、言語の名前とボタンを出す
        await app.select(1);
        for (const id of ['code-lang', 'code-copy']) {
          const el = await waitUntil(async () => (await app.elements(id)).find((e) => e.visible), { timeout: 5000, message: `${id} が描かれない` });
          const [, by, , bh] = el.bounds;
          const [, vy, , vh] = el.visible;
          assert.ok(Math.abs(vy - by) < 0.5 && Math.abs(vh - bh) < 0.5, `${id} の上が切れている: 箱 y=${by} 高さ ${bh}、見える所 y=${vy} 高さ ${vh}`);
        }
      }));
  }
  // 行番号を出しているとき、本文の行は番号の欄の右で切る（CodeMirror 6 の .cm-gutters と同じく、番号は動かない）。図のブロックも
  //   同じ所で切り、横に送っても番号の欄の上に描かない（2026-12-03 に親が実機で見つけ、直すと決めた）
  it('（jade-rs）行番号を出しているとき、横に送った図のブロックは、番号の欄の右で切れる', () =>
    withApp({ files: { '図.md': `# 図
一
${LONG}

${FENCE}mermaid
graph LR
  A[始め] --> B[終わり]
${FENCE}
短い
` }, prefs: { lineWrap: false, lineNumbers: true } }, async (app) => {
      await openLong(app, '図');
      await app.select(L1 + 3);
      const frame = async () => (await app.elements('rich-block')).find((e) => e.visible);
      let last = null;
      const f0 = await waitUntil(async () => {
        const f = await frame();
        const v = f && { x: f.visible[0], y: f.visible[1], w: f.visible[2], h: f.visible[3] };
        const drawn = v && (await app.painted(v)).images.length > 0;
        const same = drawn && last && last.bounds[0] === f.bounds[0] && last.bounds[2] === f.bounds[2];
        last = drawn ? f : null;
        return same ? f : null;
      }, { timeout: 20000, message: '図の絵が描かれない（描いても枠が落ち着かない）' });
      // 番号の欄の右の端（本文の行 2 の番号）
      const num = await app.target('#ln-num-2');
      const gutterRight = num.x + num.w;
      // 図の左の端が番号の欄の下へ入り、右の端はまだ見えるまで送る
      const want = f0.bounds[0] - gutterRight + f0.bounds[2] / 2;
      const row = await app.target('#ln-2');
      await waitUntil(async () => {
        if ((await app.state()).editing.hscroll.px >= want) return true;
        await app.wheelAt(row.x + row.w / 2, row.y + row.h / 2, 1, { mods: 'Shift' });
        await app.send('frame');
        return false;
      }, { timeout: 10000, message: `図の半分まで送れない（${want}px）` });
      await app.send('frame');
      const f1 = await frame();
      assert.ok(f1, '送ると図のブロックが見えなくなった');
      assert.ok(f1.bounds[0] < gutterRight, `図の左の端が番号の欄の下へ入っていない（確かめになっていない）: ${f1.bounds[0]} / 欄の右 ${gutterRight}`);
      assert.ok(f1.visible[0] >= gutterRight - 0.5, `図のブロックを番号の欄の上に描いている: 見える所の左 ${f1.visible[0]}、番号の欄の右 ${gutterRight}`);
    }));
});
