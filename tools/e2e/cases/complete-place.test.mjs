// （jade-rs）本文の入力候補の窓（[[ のリンク・/ の書式・# のタグ）の置き場所。docs/ui-findings.md の 3。R182
//   本文の最後の行（窓の下の方）で出すと、窓がカーソルの行の上に重なり、打っている字を隠した。/ の窓は窓の下の端で切れた。
//   Electron 版（CodeMirror の候補の窓）と同じく、下に入らなければ上へ向きを替え、打っている行を隠さず、窓からはみ出さない
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';
import { tabStripProblems } from '../tabstrip.mjs';

// 60 行のメモ（Ctrl+End で最後の行が窓の下の方に来る）
const LONG = ['# 長い', '', ...Array.from({ length: 60 }, (_, i) => `行 ${i + 1}`), ''].join('\n');

// 折り返す長い行（全角の「あ」）の前に、短い行を 3 行置く（長い行を窓の上の方に置き、窓を低くして真ん中に来るようにする）
const WRAP = ['# 折り返す', '', ...Array.from({ length: 3 }, (_, i) => `短い行 ${i + 1}`), 'あ'.repeat(150), ''].join('\n');

// 候補の一覧の枠（全体と、窓の中で見えている所）と、カーソルの行
async function geometry(app) {
  const b = await app.bounds('#complete-list');
  assert.ok(b?.visible, '候補の窓が出ません');
  const s = await app.state();
  const caret = await app.point(s.doc.selection[1]);
  assert.ok(caret, 'カーソルの場所を読めません');
  const [x, y, w, h] = b.bounds;
  return { box: { x, y, w, h }, visible: b.visible, caret, viewport: s.viewport };
}

// 窓が、カーソルの行に重ならず、窓の中に収まっていること
function assertPlaced(g, what) {
  const { box, caret, viewport } = g;
  const top = box.y;
  const bottom = box.y + box.h;
  const lineTop = caret.y;
  const lineBottom = caret.y + caret.h;
  assert.ok(bottom <= lineTop || top >= lineBottom, `${what}: 候補の窓（${top}〜${bottom}）が打っている行（${lineTop}〜${lineBottom}）に重なっています`);
  assert.ok(top >= 0 && bottom <= viewport[1], `${what}: 候補の窓（${top}〜${bottom}）が窓（高さ ${viewport[1]}）からはみ出しています`);
  assert.ok(box.x >= 0 && box.x + box.w <= viewport[0], `${what}: 候補の窓（左 ${box.x}・幅 ${box.w}）が窓の横からはみ出しています`);
  // 見えている所が全体と同じ（窓や囲む欄で切られていない）。小数の丸めの差は見ない
  const full = [box.x, box.y, box.w, box.h];
  assert.ok(
    g.visible.every((v, k) => Math.abs(v - full[k]) < 0.5),
    `${what}: 候補の窓の一部が切れています（見えている所 ${JSON.stringify(g.visible)}・全体 ${JSON.stringify(full)}）`,
  );
}

describe('入力候補の窓の置き場所', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '長い.md': LONG,
        'リンク先.md': '# リンク先\n',
        'もう一つ.md': '# もう一つ\n',
        '折り返す.md': WRAP,
        // / の補完の折り返しのケースが使う（前のケースが [[ を打った後の本文に頼らない）
        '折り返す2.md': WRAP.replace('# 折り返す', '# 折り返す2'),
        'メモメモメモメモメモ.md': '# メモメモメモメモメモ\n',
      },
    });
    await app.openMemo('長い');
  });
  after(() => app?.kill());

  async function openAtEnd(text) {
    await app.key('Ctrl+End');
    await app.key('Enter');
    await app.type(text);
    await app.target('#complete-list');
  }
  async function closeAndUndo() {
    await app.key('Escape');
    await app.key('Ctrl+Z');
  }

  it('（jade-rs）本文の最後の行で [[ の候補を出すと、上へ向きを替え、打っている行を隠さない', async () => {
    await openAtEnd('[[');
    const g = await geometry(app);
    assert.ok(g.box.y + g.box.h <= g.caret.y, '下に入らないのに、上へ向きを替えていません');
    assertPlaced(g, '[[');
    await closeAndUndo();
  });

  it('（jade-rs）本文の最後の行で / の候補を出すと、窓の下の端で切れず、打っている行を隠さない', async () => {
    await openAtEnd('/');
    assertPlaced(await geometry(app), '/');
    await closeAndUndo();
  });

  it('（jade-rs）本文の頭で候補を出すと、カーソルの行の下に出す', async () => {
    await app.key('Ctrl+Home');
    await app.key('End');
    await app.key('Enter');
    await app.type('/');
    const g = await geometry(app);
    assert.ok(g.box.y >= g.caret.y + g.caret.h, '上に空きが無いのに、下に出していません');
    assertPlaced(g, '頭の /');
    await closeAndUndo();
  });

  it('（jade-rs）低い窓・大きい字でも、候補の窓は窓の中に収まり、打っている行を隠さない', async () => {
    await app.resize(760, 420);
    await app.zoom(1);
    await app.zoom(1);
    try {
      await openAtEnd('/');
      assertPlaced(await geometry(app), '低い窓の /');
      await closeAndUndo();
    } finally {
      await app.zoom(0);
      await app.resize(...app.viewport0);
    }
  });

  it('（jade-rs）候補の窓の向きは開いた時に決め、打ち続けて行が折り返しても上下に跳ねない', async () => {
    await app.openMemo('折り返す');
    // 字の位置は前の描画から読むので、開いたメモを描き終えるまで待つ
    await app.send('frame');
    const doc = (await app.state()).doc.text;
    const start = doc.indexOf('あ');
    // 長い行が 1 段目から 2 段目へ折り返す所（2 段目の頭の位置）
    const y0 = (await app.point(start)).y;
    let wrap = start;
    while ((await app.point(wrap + 1)).y === y0) wrap += 1;
    wrap += 1;
    assert.ok(wrap - start > 20, `長い行の 1 段目が短すぎます（${wrap - start} 字。テストの前提）`);
    // 折り返しの 4 字前にカーソルを置き、窓の高さを、行の下の空きが上の空きより少しだけ広くなるようにする。
    //   ここで [[ を打つと候補は下に出る。続けて打つと字が 2 段目へ折り返し、行が 1 段下がって、下と上の空きが入れ替わる
    await app.select(wrap - 4);
    const c0 = await app.point(wrap - 4);
    const [w] = (await app.state()).viewport;
    await app.resize(w, Math.round(2 * c0.y + c0.h + 20));
    try {
      await app.type('[[');
      await app.target('#complete-list');
      const side = async () => {
        const g = await geometry(app);
        return { below: g.box.y >= g.caret.y + g.caret.h, caretY: g.caret.y };
      };
      const first = await side();
      // 前提: 下に一覧が丸ごとは入らない（入るなら、空きを比べずにいつも下に出す）
      const g0 = await geometry(app);
      const listCap = Math.min(360, g0.viewport[1] * 0.5);
      assert.ok(
        g0.viewport[1] - (g0.caret.y + g0.caret.h) - 10 < listCap + 28,
        `下に一覧が丸ごと入ります（テストの前提。窓の高さ ${g0.viewport[1]}・行 ${g0.caret.y}）`,
      );
      let moved = false;
      for (const ch of 'メモメモメモ') {
        await app.type(ch);
        const now = await side();
        moved ||= now.caretY > first.caretY;
        assert.equal(
          now.below,
          first.below,
          `打っている間に、候補の窓が${first.below ? '下から上' : '上から下'}へ跳ねました（カーソルの段 ${first.caretY} → ${now.caretY}）`,
        );
      }
      assert.ok(moved, '打っても行が折り返しませんでした（テストの前提）');
      await app.key('Escape');
    } finally {
      await app.resize(...app.viewport0);
    }
  });

  // 一覧が上限の高さに届く補完（/ の書式の一覧）でも、打ち続けて行が折り返したときに跳ねない。一覧が上下どちらにも丸ごとは
  //   入らない場面。7a093cef（「丸ごと入らなければ、広い方へ返す」）で、折り返して上下の空きが入れ替わるたびに返った
  //   （ui-fix3 のレビューの重要。[[ の 8 件は丸ごと入るので、上のケースでは見えなかった）
  it('（jade-rs）一覧が上下どちらにも丸ごと入らない / の補完でも、打ち続けて行が折り返したときに上下に跳ねない', async () => {
    await app.openMemo('折り返す2');
    await app.send('frame');
    const doc = (await app.state()).doc.text;
    const start = doc.indexOf('あ');
    const y0 = (await app.point(start)).y;
    let wrap = start;
    while ((await app.point(wrap + 1)).y === y0) wrap += 1;
    wrap += 1;
    await app.select(wrap - 4);
    const c0 = await app.point(wrap - 4);
    const [w] = (await app.state()).viewport;
    await app.resize(w, Math.round(2 * c0.y + c0.h + 20));
    try {
      await app.type(' /');
      await app.target('#complete-list');
      const side = async () => {
        const g = await geometry(app);
        return { below: g.box.y >= g.caret.y + g.caret.h, caretY: g.caret.y, h: g.box.h };
      };
      const first = await side();
      let moved = false;
      let shrunk = false;
      for (const ch of 'コードブロック') {
        await app.type(ch);
        const now = await side();
        const listCap = Math.min(360, (await app.state()).viewport[1] * 0.5);
        // 前提: 一覧が空きに合わせて縮んでいる（丸ごとは入らない）
        shrunk ||= now.h < listCap - 1;
        moved ||= now.caretY > first.caretY;
        assert.equal(
          now.below,
          first.below,
          `打っている間に、候補の窓が${first.below ? '下から上' : '上から下'}へ跳ねました（カーソルの段 ${first.caretY} → ${now.caretY}・一覧 ${first.h} → ${now.h}）`,
        );
      }
      assert.ok(moved, '打っても行が折り返しませんでした（テストの前提）');
      assert.ok(shrunk, '一覧が丸ごと入っていて、縮んでいません（テストの前提）');
      await app.key('Escape');
    } finally {
      await app.resize(...app.viewport0);
    }
  });
});
// （jade-rs）上に出した入力候補の窓が、タブの帯・タイトルバーに掛からない（無作為の操作の種 303。2026-12-02 の親の決めで、
//   Electron 版（CodeMirror の候補の窓は、窓の全体を空きにする）とわざと違える。docs/PARITY.md）。候補の窓は、下に丸ごと入らず
//   上の方が広い所で上に出る。低い窓で、その境目のすぐ下の行に出すと、窓の上の端（窓枠の「入力候補」の札）がタブの題に重なった
//   （種 303 は、前に上に出した向きを保っていたので、600px の窓で起きた。決まった手順では、最小の高さ 480px の窓で同じ形を作る）
describe('入力候補の窓の置き場所（タブの帯の下）', () => {
  const files = { '上の方.md': ['# 上の方', '', ...Array.from({ length: 30 }, (_, i) => `行 ${i + 1}`), ''].join('\n') };
  for (let i = 1; i <= 16; i++) files[`リンク先${i}.md`] = `# リンク先${i}\n`;
  let app;
  before(async () => {
    app = await App.launch({ files });
    await app.openMemo('上の方');
  });
  after(() => app?.kill());

  it('（jade-rs）1000×480 の窓で、上に向きを替える境目のすぐ下の行で [[ の候補を出しても、タブの帯に掛からず、帯の約束が成り立つ', async () => {
    await app.resize(1000, 480);
    await app.send('frame');
    const [, vh] = (await app.state()).viewport;
    const caretNow = async () => app.point((await app.state()).doc.selection[1]);
    // 候補の窓の高さを、頭の行で（下に出して）測る
    await app.key('Ctrl+Home');
    await app.key('End');
    await app.type(' [[');
    const probe = await app.target('#complete-list');
    await app.key('Escape');
    await app.key('Ctrl+Z');
    await app.waitFor((s) => !s.doc.dirty, { message: '前提: 測るために打った字が戻らない' });
    // 下に丸ごと入らなくなる最初の行へ（行の下 + 2px + 窓の高さ + 窓の端の 8px が、窓の高さを超える）
    let c = await caretNow();
    for (let i = 0; i < 40 && c.y + c.h + 2 + probe.h + 8 <= vh; i++) {
      await app.key('ArrowDown');
      c = await caretNow();
    }
    // そこから 1 行ずつ下りて、上に向きを替える最初の行を探す（下に丸ごと入らなくても、下の方が広い間は下に出る。
    //   一番上の段・場所の行の高さで、本文の上の端が変わると、境目の行も変わる。アプリバーを無くした形。R195）
    let y = 0;
    let h = 0;
    let caret = c;
    for (let i = 0; i < 20; i++) {
      await app.key('End');
      await app.type(' [[');
      await app.target('#complete-list');
      await app.send('frame');
      [, y, , h] = (await app.bounds('#complete-list')).bounds;
      caret = await caretNow();
      if (y + h <= caret.y) break;
      await app.key('Escape');
      await app.key('Ctrl+Z');
      await app.waitFor((s) => !s.doc.dirty, { message: '前提: 打った字が戻らない' });
      await app.key('ArrowDown');
    }
    assert.ok(y + h <= caret.y, `前提: 候補の窓が上に出ていない（窓 ${y}〜${y + h}・行 ${caret.y}）`);
    const strip = (await app.elements('tab-strip-l')).find((e) => e.id === 'tab-strip-l' && e.visible);
    assert.ok(strip, 'タブの帯が見えない');
    const stripBottom = strip.visible[1] + strip.visible[3];
    // 窓枠の名前の札は、窓の上の線から 8px 上へ出る
    assert.ok(y - 8 >= stripBottom, `候補の窓（上の端 ${y}。札は 8px 上）が、タブの帯（下の端 ${stripBottom}）に掛かっている`);
    assert.deepEqual(await tabStripProblems(app), [], '候補の窓を開いたまま、タブの帯の約束が破れた');
    await app.key('Escape');
  });
});
