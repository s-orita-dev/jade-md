// 本文を書き換えても、カーソルが見えていれば本文は動かない（CodeMirror 6 と同じ。Enter の後に動くのは、新しいカーソルの段が
//   欄の上下 5px の余白の外へ出るときだけで、動く量は収めるのに要るぶんだけ）。
//   2026-12-09 のユーザーの報告「エンターを押すと、勝手にスクロールされて画面が動くことがあります」。
//   一番上に見えている行の上の端が欄の上に切れているとき、その行を書き換える（Enter・打った字）と、切れていた量だけ本文が下へ
//   動いた（行の頭を欄の上に合わせ直した）。一画面より高い段落の尻で Enter を押すと、段落の頭まで戻り、カーソルが画面の外に消えた。
//   一覧の差し替え（vendor/gpui の ListState::splice）が、一番上の項目を差し替えると、その項目の中のずれを 0 に戻していた
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { X, describe, it, withApp } from '../lib.mjs';

const PARA = (i) => `段落 ${i} の本文です。Enter を押したときに本文が動かないことを確かめるための、何段にも折り返す長さの文です。`.repeat(3);
const LONG = (i) => `長い段落 ${i} の本文です。一画面より高くなるまで書き続けた段落の、とても長い文です。`.repeat(40);
const MARGIN = 5;

// 本文と、カーソルを置く行（その行の尻に置く）。`ref` は動いたかを見る位置（既定は行の尻。書き換えで動かない所）
function memo(lines, pick, ref = 'end') {
  const doc = lines.join('\n');
  const all = doc.split('\n');
  const ix = all.findIndex((l) => l === pick);
  const start = all.slice(0, ix).reduce((n, l) => n + l.length + 1, 0);
  return { files: { 'メモ.md': doc }, end: start + pick.length, ref: ref === 'start' ? start : start + pick.length, offOf: (i) => all.slice(0, i).reduce((n, l) => n + l.length + 1, 0) };
}
const SHORT = memo(Array.from({ length: 300 }, (_, i) => `短い行 ${i}`), '短い行 150');
const PARAS = memo(Array.from({ length: 60 }, (_, i) => `${PARA(i)}\n`), PARA(30));
// 空のリストの項目で Enter を押すと記号が消える（行の尻が動くので、行の頭で見る）
const EMPTY = memo([...Array.from({ length: 100 }, (_, i) => `- 項目 ${i}`), '- ', ...Array.from({ length: 100 }, (_, i) => `- 後 ${i}`)], '- ', 'start');
const TALL = memo(['# 長い段落', '', ...Array.from({ length: 6 }, (_, i) => `${LONG(i)}\n`)], LONG(3));
// 折り返す段落 PARA(30) の途中の col 字目にカーソルを置く（見る所は、その前の字。Enter で分けても前の行に残る）
function split(col) {
  const start = PARAS.end - PARA(30).length;
  return { ...PARAS, end: start + col, ref: start + col - 1 };
}
const SPLITS = { 頭の近く: 5, 中ほど: Math.floor(PARA(30).length / 2), 尻の近く: PARA(30).length - 5 };

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}

async function scrollBy(app, d) {
  const [w, h] = (await app.state()).viewport;
  await app.send('scroll', { x: w * 0.5, y: h * 0.5, dx: 0, dy: -d });
}

// 本文の位置 pos のカーソルの上の端を、欄の上から at px に置く（行を描くまで大きく送ってから合わせる）
async function caretTopAt(app, m, pos, at) {
  for (let n = 0; n < 60; n++) {
    const e = await editing(app);
    const p = await app.point(pos);
    if (!p) {
      const shownLast = Math.max(...e.lines.map((l) => l.ix));
      await scrollBy(app, m.offOf(shownLast) < pos ? 400 : -400);
      continue;
    }
    const d = p.y - (e.viewport_y[0] + at);
    if (Math.abs(d) < 0.3) return e;
    await scrollBy(app, d);
  }
  throw new Error(`位置 ${pos} のカーソルを欄の上から ${at}px に置けない`);
}

// メモを開き、カーソル（行の尻）の上を欄の上から at px（関数なら欄の高さから求める）に置いて、act を行う。
//   前後の、カーソルを置いた所の y（行の尻の位置は書き換えで動かない）と、新しいカーソルの欄の端からの距離を返す
async function edit(app, m, at, act) {
  await app.resize(900, 700);
  await app.openMemo('メモ');
  await app.waitFor((s) => s.editing?.lines.length > 1);
  await app.select(m.end);
  const e0 = await editing(app);
  const h = e0.viewport_y[1] - e0.viewport_y[0];
  const before = await caretTopAt(app, m, m.end, typeof at === 'function' ? at(h) : at);
  const was = await app.point(m.ref);
  await act();
  await editing(app);
  const after = await editing(app);
  const now = await app.point(m.ref);
  const p = await app.point(after.selections[0][1]);
  return {
    moved: was && now ? now.y - was.y : null,
    top: p ? p.y - after.viewport_y[0] : null,
    bottom: p ? after.viewport_y[1] - (p.y + p.h) : null,
    scroll: `[一番上の行, 切れた量] ${before.scroll} → ${after.scroll}`,
  };
}

// 動かない: 置いた所が動かず、新しいカーソルが余白の内に見えている
function stays(r, what) {
  assert.ok(r.top !== null, `${what}: カーソルが画面の外に消えた（${r.scroll}）`);
  assert.ok(r.top >= MARGIN - 0.5 && r.bottom >= MARGIN - 0.5, `${what}: カーソルが欄の端に寄った（上 ${r.top}px・下 ${r.bottom}px）`);
  assert.ok(r.moved !== null && Math.abs(r.moved) <= X(0.5, -1), `${what}: 本文が ${r.moved}px 動いた（${r.scroll}）`);
}

// 収めるぶんだけ送る: 新しいカーソルの下の端が、欄の下から 5px の所に来る
function fitsBottom(r, what) {
  assert.ok(r.bottom !== null, `${what}: カーソルが画面の外に消えた（${r.scroll}）`);
  assert.ok(Math.abs(r.bottom - MARGIN) <= X(0.6, -1), `${what}: カーソルの下が欄の下から ${r.bottom}px（期待: ${MARGIN}px。本文の動き ${r.moved}px。${r.scroll}）`);
}

describe('（jade-rs）書き換えても、カーソルが見えていれば本文は動かない（CodeMirror 6 と同じ）', () => {
  it('（jade-rs）上の段が欄の上に切れた段落の尻で Enter を押しても、本文が動かない', () =>
    withApp({ files: PARAS.files }, async (app) => {
      const r = await edit(app, PARAS, 40, () => app.key('Enter'));
      stays(r, '段落の尻で Enter');
    }));

  it('（jade-rs）上の段が欄の上に切れた段落の尻で字を打っても、本文が動かない', () =>
    withApp({ files: PARAS.files }, async (app) => {
      const r = await edit(app, PARAS, 40, () => app.type('あ'));
      stays(r, '段落の尻で字を打つ');
    }));

  it('（jade-rs）一番上の行の上の端が欄の上に 3px 切れているとき、その行で Enter を押しても、本文が動かない', () =>
    withApp({ files: SHORT.files }, async (app) => {
      const r = await edit(app, SHORT, MARGIN, () => app.key('Enter'));
      stays(r, '上の切れた行で Enter');
    }));

  it('（jade-rs）一番上の行の空のリストの項目（上の端が欄の上に切れている）で Enter を押して記号が消えても、本文が動かない', () =>
    withApp({ files: EMPTY.files }, async (app) => {
      const r = await edit(app, EMPTY, MARGIN, () => app.key('Enter'));
      stays(r, '空のリストの項目で Enter');
    }));

  it('（jade-rs）一画面より高い段落の尻で Enter を押しても、段落の頭へ戻らず、新しい行のカーソルが見える', () =>
    withApp({ files: TALL.files }, async (app) => {
      const r = await edit(app, TALL, (h) => h / 2, () => app.key('Enter'));
      stays(r, '高い段落の尻で Enter');
    }));

  it('（jade-rs）一画面より高い段落の尻で、下の端の近くで Enter を押すと、新しい行のカーソルが欄の下から 5px の所に来るぶんだけ送る', () =>
    withApp({ files: TALL.files }, async (app) => {
      const r = await edit(app, TALL, (h) => h - 40, () => app.key('Enter'));
      assert.ok(r.bottom !== null, `カーソルが画面の外に消えた（${r.scroll}）`);
      assert.ok(Math.abs(r.bottom - MARGIN) <= X(0.6, -1), `カーソルの下が欄の下から ${r.bottom}px（期待: ${MARGIN}px。${r.scroll}）`);
    }));

  it('（jade-rs）下の端の近くで Enter を押すと、新しい行のカーソルが欄の下から 5px の所に来るぶんだけ送る', () =>
    withApp({ files: SHORT.files }, async (app) => {
      const r = await edit(app, SHORT, (h) => h - 40, () => app.key('Enter'));
      assert.ok(r.bottom !== null && Math.abs(r.bottom - MARGIN) <= X(0.6, -1), `カーソルの下が欄の下から ${r.bottom}px（期待: ${MARGIN}px。${r.scroll}）`);
    }));

  // 2026-12-09 のレビューで見つかった形（R219）。段落の途中で Enter を押すと、前の描画の配置を今の行の番号で引き、
  //   新しいカーソルの行の所として、段落の下の行（前の描画の、元の次の行）の所を使って、要らないのに送っていた
  for (const [where, col] of Object.entries(SPLITS)) {
    for (const [pos, at, check] of [
      ['欄の中ほど', (h) => h / 2, stays],
      ['下の端の近く（送らなくても収まる）', (h) => h - 90, stays],
      ['下の端（収まらない）', (h) => h - 40, fitsBottom],
    ]) {
      it(`（jade-rs）折り返す段落の${where}で、カーソルが${pos}にあるとき Enter を押すと、${check === stays ? '本文が動かない' : '収めるぶんだけ送る'}`, () =>
        withApp({ files: PARAS.files }, async (app) => {
          const r = await edit(app, split(col), at, () => app.key('Enter'));
          check(r, `段落の${where}・${pos}で Enter`);
        }));
    }
  }
});

// 2026-12-09 の R219 のレビューで、直した版（f21a8ae7）が基準（bd6bc4de）より悪くした形と、基準から残っていた形。書き換えた後、
//   まだ描いていない行にカーソルが行くと、上の行の前の描画の配置から新しい行の所を見積もった。見積もれるのは、1 行を 2 行に分けた
//   書き換え（Enter）で、上の行の見た目が変わらないときだけ。行を動かした（Alt+↓）・何行も貼った・カーソルが離れて記号を隠す行
//   （見出し・太字）では外れ、新しい行が欄の外に出たきりになった・余計に送った
const W6 = (i, n) => `折り返す段落 ${i} の本文です。何段にも折り返すための、少し長い文を続けて書きます。`.repeat(n);
const MIXED = (i) => {
  const k = i % 6;
  return (k === 0 ? [W6(i, 3), ''] : k === 1 ? [`## 見出し ${i}`, ''] : k === 2 ? [`- 項目 ${i} ${'長い項目の文です。'.repeat(6)}`, `- 次 ${i}`, ''] : k === 3 ? [`> 引用 ${i} ${'引用の文です。'.repeat(6)}`, ''] : k === 4 ? [`短い ${i}`, `短い ${i}b`, ''] : [W6(i, 2), W6(i + 1, 2), '']).join('\n');
};
// Alt+↓ で動かし始める行（種類の違う 4 つ。どれも直した版で、カーソルが欄の外に出たきりになった）
const MOVES = [
  ['短い行', memo(Array.from({ length: 80 }, (_, i) => MIXED(i)), '短い 40')],
  ['項目', memo(Array.from({ length: 80 }, (_, i) => MIXED(i)), `- 項目 32 ${'長い項目の文です。'.repeat(6)}`)],
  ['見出し', memo(Array.from({ length: 80 }, (_, i) => MIXED(i)), '## 見出し 31')],
  ['段落', memo(Array.from({ length: 80 }, (_, i) => MIXED(i)), W6(35, 2))],
];
// 短い 1 行の下に、4 段に折り返す段落（Alt+↓ で、短い行が段落の下へ動く）
const UNDER = memo([...Array.from({ length: 80 }, (_, i) => `行 ${i}`), '移す行', W6(1, 3), ...Array.from({ length: 60 }, (_, i) => `後ろの行 ${i}`)], '移す行');
// 見出しと、記号（太字・コード・リンク）を含む段落。カーソルが行を離れると記号を隠し、折り返しが変わる
const HEAD = (i) => `## 見出し ${i} ${'長い見出しの文です。'.repeat(8)}`;
const MARKS = (i) => `段落 ${i} の **太字の文** と \`コード\` と [リンク](http://example.com) を含む、${'何段にも折り返す長い文です。'.repeat(5)}`;
const HEADINGS = { ...memo(Array.from({ length: 60 }, (_, i) => `${HEAD(i)}\n`), HEAD(50)), len: HEAD(50).length };
const MARKED = { ...memo(Array.from({ length: 60 }, (_, i) => `${MARKS(i)}\n`), MARKS(50)), len: MARKS(50).length };

// カーソルが余白の内に見え、本文が動いたなら、収めるぶんだけ（カーソルの端が欄の端から 5px）
function minimal(r, what) {
  assert.ok(r.top !== null, `${what}: カーソルが画面の外に消えた（${r.scroll}）`);
  assert.ok(r.top >= MARGIN - 0.5 && r.bottom >= MARGIN - 0.5, `${what}: カーソルが余白の外（上 ${r.top}px・下 ${r.bottom}px。${r.scroll}）`);
  if (r.moved !== null && Math.abs(r.moved) > X(0.5, -1)) {
    const edge = r.moved < 0 ? r.bottom : r.top;
    assert.ok(Math.abs(edge - MARGIN) <= X(0.6, -1), `${what}: 本文が ${r.moved}px 動き、カーソルが欄の端から ${edge}px（期待: 動かないか ${MARGIN}px。${r.scroll}）`);
  }
}

describe('（jade-rs）行を動かす・何行も貼る・記号を隠す行で Enter を押しても、カーソルが見え、送りすぎない（CodeMirror 6 と同じ）', () => {
  for (const [name, m] of MOVES) {
    for (const at of [120, 300]) {
      it(`（jade-rs）${name}を、欄の上から ${at}px から Alt+↓ で 14 回動かすと、毎回カーソルが余白の内に見える`, () =>
        withApp({ files: m.files }, async (app) => {
          await app.resize(900, 700);
          await app.openMemo('メモ');
          await app.waitFor((s) => s.editing?.lines.length > 1);
          const pos = m.offOf((await app.doc()).slice(0, m.end).split('\n').length - 1) + 3;
          await app.select(pos);
          await caretTopAt(app, m, pos, at);
          const bad = [];
          for (let n = 1; n <= 14; n++) {
            await app.key('Alt+ArrowDown');
            await editing(app);
            const e = await editing(app);
            const p = await app.point(e.selections[0][1]);
            if (!p) bad.push(`${n} 回目: カーソルが画面の外（${e.scroll}）`);
            else if (p.y - e.viewport_y[0] < MARGIN - 0.5 || e.viewport_y[1] - (p.y + p.h) < MARGIN - 0.5) bad.push(`${n} 回目: 余白の外（上 ${p.y - e.viewport_y[0]}px・下 ${e.viewport_y[1] - (p.y + p.h)}px）`);
          }
          assert.equal(bad.length, X(0, -1), bad.join('\n'));
        }));
    }
  }

  // 基準（bd6bc4de）でも、動いた行が欄の外に出たきりになった形
  for (const below of [33, 40, 60]) {
    it(`（jade-rs）短い行の下に 4 段の段落があり、行の上の端が欄の下から ${below}px のとき Alt+↓ を押すと、動いた行のカーソルが欄の下から 5px の所に来る`, () =>
      withApp({ files: UNDER.files }, async (app) => {
        const r = await edit(app, { ...UNDER, ref: UNDER.offOf(79) }, (h) => h - below, () => app.key('Alt+ArrowDown'));
        fitsBottom(r, `下から ${below}px で Alt+↓`);
      }));
  }

  it('（jade-rs）行の上の端が欄の下から 90px の短い行の尻で 3 行を貼ると、送りすぎない', () =>
    withApp({ files: SHORT.files }, async (app) => {
      const r = await edit(app, SHORT, (h) => h - 90, async () => {
        await app.setClipboard('貼った 0\n貼った 1\n貼った 2');
        await app.key('Ctrl+V');
      });
      minimal(r, '3 行を貼る');
    }));

  // 描いた行から遠くまで行が増えた（何十行も貼った）ときは、新しい行の所を見積もらず、行全体を見せる（R135 の道）
  it('（jade-rs）欄の中ほどで 60 行を貼ると、最後の行のカーソルが見える', () =>
    withApp({ files: SHORT.files }, async (app) => {
      const r = await edit(app, SHORT, (h) => h / 2, async () => {
        await app.setClipboard(Array.from({ length: 60 }, (_, i) => `貼った ${i}`).join('\n'));
        await app.key('Ctrl+V');
      });
      assert.ok(r.top !== null, `カーソルが画面の外に消えた（${r.scroll}）`);
      assert.ok(r.top >= MARGIN - 0.5 && r.bottom >= X(MARGIN - 0.5, 1e9), `カーソルが余白の外（上 ${r.top}px・下 ${r.bottom}px）`);
    }));

  // 2 度目の再レビュー（5e5efe70）で出た形。描いていない行の高さを 1 行 1 段と見積もったので、何段にも折り返す行を何行も貼ると
  //   足りずに諦め（カーソルが欄の外に出たきり）、図の囲み（描くと残りの行が高さ 0）を貼ると送りすぎた（基準の bd6bc4de は、
  //   どれも欄の下から 8px で見えていた）。貼った後 8 コマ描いてから見る
  const pasted = (app, text) => async () => {
    await app.setClipboard(text);
    await app.key('Ctrl+V');
    for (let f = 0; f < 8; f++) await editing(app);
  };
  for (const [n, rep, at, where] of [
    [11, 3, (h) => h - 90, '欄の下から 90px'],
    [15, 2, (h) => h - 90, '欄の下から 90px'],
    [20, 2, () => 250, '欄の上から 250px'],
  ]) {
    it(`（jade-rs）${where}の短い行の尻で、${rep === 3 ? 4 : 3} 段ほどに折り返す行を ${n} 行貼ると、最後の行のカーソルが欄の下から 5px の所に来る`, () =>
      withApp({ files: SHORT.files }, async (app) => {
        const r = await edit(app, SHORT, at, pasted(app, Array.from({ length: n }, (_, i) => W6(100 + i, rep)).join('\n')));
        fitsBottom(r, `${n} 行の段落を貼る`);
      }));
  }
  const MIXED_M = memo(Array.from({ length: 80 }, (_, i) => MIXED(i)), '短い 40');
  for (const n of [10, 20]) {
    for (const below of [40, 14]) {
      it(`（jade-rs）行の上の端が欄の下から ${below}px の短い行の尻で、図の囲みを含む ${n} 行を貼ると、最後の行のカーソルが欄の下から 5px の所に来る`, () =>
        withApp({ files: MIXED_M.files }, async (app) => {
          const text = ['```mermaid', 'graph TD; Z-->Y', '```', ...Array.from({ length: n - 3 }, (_, i) => `後 ${i}`)].join('\n');
          const r = await edit(app, MIXED_M, (h) => h - below, pasted(app, text));
          fitsBottom(r, `図の囲みを含む ${n} 行を貼る`);
        }));
    }
  }

  // 直した版（f21a8ae7）だけで出た形。リスト・番号の記号の後ろ（と、見出しの記号の後ろで半分より多く隠れたとき）で Enter を
  //   押すと、新しい行のカーソルが欄の外に出たきりになった（基準の bd6bc4de は 8.8px で見えていた）
  for (const [name, mk, mark] of [
    ['リスト', (i) => `- 項目 ${i}`, 2],
    ['番号', (i) => `1. 番号 ${i}`, 3],
    ['見出し', (i) => `## 見出し ${i}`, 3],
  ]) {
    it(`（jade-rs）${name}の記号の後ろで、カーソルが欄の下に 8 割隠れているとき Enter を押すと、新しい行のカーソルが欄の下から 5px の所に来る`, () => {
      const m = memo(Array.from({ length: 200 }, (_, i) => mk(i)), mk(120));
      return withApp({ files: m.files }, async (app) => {
        await app.resize(900, 700);
        await app.openMemo('メモ');
        await app.waitFor((s) => s.editing?.lines.length > 1);
        const pos = m.end - mk(120).length + mark;
        await app.select(pos);
        const e0 = await editing(app);
        const c0 = await app.point(pos);
        const h = e0.viewport_y[1] - e0.viewport_y[0];
        const r = await edit(app, { ...m, end: pos, ref: m.offOf(119) }, () => h - c0.h * 0.2, () => app.key('Enter'));
        fitsBottom(r, `${name}の記号の後ろで Enter`);
      });
    });
  }

  for (const [name, m] of [['見出し', HEADINGS], ['記号を含む段落', MARKED]]) {
    for (const [where, skip] of [['2 段目の 1 字目', 1], ['2 段目の 8 字目', 8]]) {
      for (const below of [14, 40]) {
        it(`（jade-rs）${name}の${where}で、行の上の端が欄の下から ${below}px のとき Enter を押すと、送りすぎない`, () =>
          withApp({ files: m.files }, async (app) => {
            await app.resize(900, 700);
            await app.openMemo('メモ');
            await app.waitFor((s) => s.editing?.lines.length > 1);
            // 2 段目の頭（字の y が増える所）を探す
            const start = m.end - m.len;
            await app.select(start + 3);
            await caretTopAt(app, m, start + 3, 300);
            let prev = null;
            let wrap = null;
            for (let c = 1; c <= m.len && wrap === null; c++) {
              const p = await app.point(start + c);
              if (p && prev !== null && p.y > prev + 4) wrap = c;
              if (p) prev = p.y;
            }
            assert.ok(wrap, '2 段目が無い');
            // 見る所は上の行（空の行）の頭。書き換えで動かない
            const r = await edit(app, { ...m, end: start + wrap + skip, ref: start - 1 }, (h) => h - below, () => app.key('Enter'));
            minimal(r, `${name}の${where}・下から ${below}px で Enter`);
          }));
      }
    }
  }
});

// 無作為の操作（R219。決まった種で、毎回同じ並び）。カーソルが欄の上下 5px の内に見えている所で Enter・字・Backspace を押し、
//   送らなくても収まるのに本文が動いた・収めるのに要る量と違う量だけ動いた・カーソルが余白の外に出た、を数えて 0 件。
//   本文が動いたかは、書き換えた行の上の行の頭の y で見る（上の行を描いていなければ、その操作は数えない。一番上の行の
//   書き換えは、上のケースが見る）。書き換えた行そのものは、見出しの記号の中で Enter を押すなど、行の見た目が変わると、
//   スクロールの位置が同じでも字の y が変わる（正しい描き直し）
// 種は、直す前（bd6bc4de）に、要らない・多すぎる送りが出たもの（4・6・7・11）。7 は見出しの途中の Enter、51 はリストの記号の
//   後ろの Enter（上の行がリストでなくなる）で、直す途中の版が余計に送った形も含む
const RANDOM_SEEDS = [4, 6, 7, 11, 51];
const RANDOM_OPS = 30;
const mulberry = (a) => () => {
  a = (a + 0x6d2b79f5) | 0;
  let t = Math.imul(a ^ (a >>> 15), 1 | a);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
function randomMemo(rnd) {
  const out = [];
  for (let i = 0; i < 150; i++) {
    const k = rnd();
    if (k < 0.35) out.push(`段落 ${i} の本文です。Enter を押したときに本文が動かないことを確かめるための、折り返す長さの文です。`.repeat(1 + Math.floor(rnd() * 4)), '');
    else if (k < 0.55) out.push(`短い行 ${i}`);
    else if (k < 0.7) out.push(`- 項目 ${i}`);
    else if (k < 0.8) out.push(`> 引用 ${i} の文`);
    else if (k < 0.87) out.push(`## 見出し ${i}`, '');
    else out.push('');
  }
  return out.join('\n');
}

describe('（jade-rs）無作為に Enter・字・Backspace を押しても、カーソルが見えていれば本文は動かない（CodeMirror 6 と同じ）', () => {
  for (const seed of RANDOM_SEEDS) {
    it(`（jade-rs）種 ${seed} の ${RANDOM_OPS} 回の操作で、要らない・多すぎる・足りない送りが 0 件`, () => {
      const rnd = mulberry(seed * 7919);
      return withApp({ files: { 'メモ.md': randomMemo(rnd) } }, async (app) => {
        await app.resize(900, 700);
        await app.openMemo('メモ');
        await app.waitFor((s) => s.editing?.lines.length > 1);
        await scrollBy(app, 600 + rnd() * 1500);
        const bad = [];
        let checked = 0;
        for (let n = 0; n < RANDOM_OPS; n++) {
          if (rnd() < 0.7) await scrollBy(app, (rnd() - 0.5) * 500);
          let e = await editing(app);
          const lines = (await app.doc()).split('\n');
          const starts = [];
          lines.reduce((at, l) => (starts.push(at), at + l.length + 1), 0);
          const shown = e.lines.map((l) => l.ix).filter((ix) => ix < lines.length);
          // 並びを種だけで決めるため、使わなくても乱数は同じ数だけ引く
          const pickLine = rnd(), pickCol = rnd(), pickOp = rnd();
          if (!shown.length) continue;
          const ix = shown[Math.floor(pickLine * shown.length)];
          const col = Math.floor(pickCol * (lines[ix].length + 1));
          const pos = starts[ix] + col;
          const op = pickOp < 0.5 ? 'Enter' : pickOp < 0.85 ? 'あ' : 'Backspace';
          await app.select(pos);
          e = await editing(app);
          const p0 = await app.point(pos);
          if (!p0 || p0.y - e.viewport_y[0] < MARGIN || e.viewport_y[1] - (p0.y + p0.h) < MARGIN) continue;
          const ref = ix > 0 ? starts[ix - 1] : null;
          const was = ref === null ? null : await app.point(ref);
          if (!was) continue;
          const before = e.scroll;
          if (op === 'あ') await app.type('あ');
          else await app.key(op);
          await editing(app);
          const after = await editing(app);
          const now = await app.point(ref);
          const p = await app.point(after.selections[0][1]);
          const what = `${n} 回目: 行 ${ix} の ${col} 字目「${lines[ix].slice(0, 12)}」で ${op}（[一番上の行, 切れた量] ${before} → ${after.scroll}）`;
          if (!p) {
            bad.push(`${what}: カーソルが画面の外に消えた`);
            continue;
          }
          if (!now) continue;
          checked++;
          const dy = now.y - was.y;
          const top = p.y - after.viewport_y[0];
          const bottom = after.viewport_y[1] - (p.y + p.h);
          // 動かなかったときのカーソルの所が余白の内なら、送らなくてよかった
          const needed = top - dy < MARGIN - 0.5 || bottom + dy < MARGIN - 0.5;
          if (!needed && Math.abs(dy) > X(0.5, -1)) bad.push(`${what}: 送らなくても収まるのに、本文が ${dy}px 動いた`);
          else if (needed && (top < MARGIN - 0.5 || bottom < MARGIN - 0.5)) bad.push(`${what}: カーソルが余白の外（上 ${top}px・下 ${bottom}px）`);
          else if (needed && Math.abs(dy) >= 0.5 && Math.abs((dy < 0 ? bottom : top) - MARGIN) > X(0.6, -1)) {
            bad.push(`${what}: 収めるのに要る量と違う（本文の動き ${dy}px、カーソルの上 ${top}px・下 ${bottom}px）`);
          }
        }
        assert.ok(checked >= RANDOM_OPS / 3, `確かめた操作が ${checked} 回しかない（カーソルを見える所に置けなかった）`);
        assert.deepEqual(bad, []);
      });
    });
  }
});

// 無作為の操作の性質（R219 の 2 回目のレビュー）: 何をしても、描いた後の確かめが落ち着いたとき、カーソルは欄の上下 5px の
//   余白の内にある（CodeMirror 6 の scrollIntoView と同じ）。見積もりで送る道が外れても、この決まりは破れない形にする。
//   Enter・字・Backspace・Alt+↑↓・1〜25 行の貼り付け（短い行・3 段・4 段の段落・図・表・コードの囲み）・元に戻す・やり直しを
//   混ぜ、カーソルは欄の上・中・下の近くに置く。直す前（5e5efe70）は、4 段の段落を 11 行以上、欄の下の近くで貼ると、
//   カーソルが欄の外に出たきりになった（落ち着いた後も戻らない）。種 1〜30 のうち 17 が落ち、すべて貼り付けの後
//   （4 段の段落 12 件、図の囲み 5 件）。既定の種は、そのうちの 4 つ（1・2 は段落、7・9 は図の囲み）。
//   環境変数 SETTLE_SEEDS（コンマ区切り）・SETTLE_OPS で、種と回数を変えられる。SETTLE_LOG にファイルを渡すと、種ごとに
//   見た回数と、図が後から伸びて外れたとみなした回数を書き足す
const SETTLE_SEEDS = (process.env.SETTLE_SEEDS ?? '').split(',').filter(Boolean).map(Number);
const SETTLE_DEFAULT = [1, 2, 7, 9];
const SETTLE_OPS = Number(process.env.SETTLE_OPS ?? 40);
const WRAP = (i, n) => `折り返す段落 ${i} の本文です。何段にも折り返すための、少し長い文を続けて書きます。`.repeat(n);
function settleMemo(rnd) {
  const out = [];
  for (let i = 0; i < 160; i++) {
    const k = rnd();
    if (k < 0.25) out.push(WRAP(i, 1 + Math.floor(rnd() * 3)), '');
    else if (k < 0.45) out.push(`短い行 ${i}`);
    else if (k < 0.55) out.push(`- 項目 ${i}`, `- 次 ${i}`);
    else if (k < 0.62) out.push(`## 見出し ${i}`, '');
    else if (k < 0.69) out.push('```mermaid', `graph TD; A${i % 3}-->B${i % 3}`, '```', '');
    else if (k < 0.76) out.push('| 名前 | 値 |', '|---|---|', `| 行 ${i} | ${i} |`, '');
    else if (k < 0.83) out.push('```js', `const a${i} = ${i};`, '```', '');
    else if (k < 0.9) out.push(`> 引用 ${i} の文`);
    else out.push('');
  }
  return out.join('\n');
}
// 貼る文（n 行）
function settlePaste(rnd, n) {
  const kind = Math.floor(rnd() * 6);
  const rows = [];
  for (let i = 0; rows.length < n; i++) {
    if (kind === 0) rows.push(`貼った ${i}`);
    else if (kind === 1) rows.push(WRAP(100 + i, 1));
    else if (kind === 2) rows.push(WRAP(100 + i, 2));
    else if (kind === 3) rows.push('```mermaid', `graph TD; A${i % 3}-->B${i % 3}`, '```', `後 ${i}`);
    else if (kind === 4) rows.push('| a | b |', '|---|---|', `| ${i} | x |`, `後 ${i}`);
    else rows.push('```js', `const z${i} = 1;`, '```', WRAP(200 + i, 2));
  }
  return rows.slice(0, n).join('\n');
}
// 落ち着くまで描く（本文の位置が 4 コマ続けて同じになるまで。多くて 30 コマ）。続けて描いた 2 コマの両方にある行の高さが
//   変わった、または本文の位置が同じなのに行の位置が変わったら、grew にする（図が別の所で描き終わって伸びた。書き換えた後の
//   見せ方の外の動き。書き換えそのものは、最初のコマより前に入る）
async function settle(app) {
  let last = null;
  let prev = null;
  let same = 0;
  let e = null;
  let grew = false;
  for (let f = 0; f < 30 && same < 4; f++) {
    e = await editing(app);
    const s = JSON.stringify(e.scroll);
    const rects = new Map(e.lines.map((l) => [l.ix, l.rect]));
    if (prev) {
      for (const [ix, [, y, , h]] of rects) {
        const q = prev.get(ix);
        if (q && (Math.abs(q[3] - h) > 0.5 || (s === last && Math.abs(q[1] - y) > 0.5))) grew = true;
      }
    }
    same = s === last ? same + 1 : 0;
    last = s;
    prev = rects;
  }
  return { e, grew };
}

// 図は描けるまで（別の所で、0.1〜1 秒ほど）高さが変わる。伸びた回の後は、次の操作の前に描き終わるまで待つ（本文の位置と
//   カーソルの所が 0.3 秒ずつ 2 回続けて同じになるまで）。描き終わった図が伸びてカーソルを欄の外へ押すのは、書き換えた後の
//   見せ方とは別の動き（書き換えの無い時の高さの変わり。基準も同じ）なので、この性質では見ない
async function quiesce(app) {
  let last = null;
  let same = 0;
  for (let k = 0; k < 16 && same < 2; k++) {
    await new Promise((r) => setTimeout(r, 300));
    const e = await editing(app);
    const p = await app.point(e.selections[0][1]);
    const now = JSON.stringify([e.scroll_px, p?.y ?? null, e.lines.length, (await app.state()).webview_results]);
    same = now === last ? same + 1 : 0;
    last = now;
  }
}

describe('（jade-rs）無作為の操作の後、落ち着いたらカーソルは必ず欄の余白の内にある（CodeMirror 6 と同じ）', () => {
  for (const seed of SETTLE_SEEDS.length ? SETTLE_SEEDS : SETTLE_DEFAULT) {
    it(`（jade-rs）種 ${seed} の ${SETTLE_OPS} 回の操作の後、毎回カーソルが余白の内に見える`, () => {
      const rnd = mulberry(seed * 104729);
      return withApp({ files: { 'メモ.md': settleMemo(rnd) } }, async (app) => {
        await app.resize(900, 700);
        await app.openMemo('メモ');
        await app.waitFor((s) => s.editing?.lines.length > 1);
        await scrollBy(app, 400 + rnd() * 2500);
        const bad = [];
        await quiesce(app);
        let late = false;
        let grown = 0;
        let checked = 0;
        for (let n = 0; n < SETTLE_OPS; n++) {
          if (late) await quiesce(app);
          let e = await editing(app);
          const lines = (await app.doc()).split('\n');
          const starts = [];
          lines.reduce((at, l) => (starts.push(at), at + l.length + 1), 0);
          const shown = e.lines.map((l) => l.ix).filter((ix) => ix < lines.length);
          // 並びを種だけで決めるため、使わなくても乱数は同じ数だけ引く
          const pickLine = rnd(), pickCol = rnd(), pickOp = rnd(), pickAt = rnd(), pickN = rnd();
          if (!shown.length) continue;
          const ix = shown[Math.floor(pickLine * shown.length)];
          const pos = starts[ix] + Math.floor(pickCol * (lines[ix].length + 1));
          await app.select(pos);
          // カーソルを欄の上・中・下の近くへ（上は 5〜45px、下は欄の下から 5〜95px）
          const h = e.viewport_y[1] - e.viewport_y[0];
          const at = pickAt < 0.3 ? 5 + pickAt * 130 : pickAt < 0.5 ? h / 2 : h - 30 - (pickAt - 0.5) * 130;
          if (!(await app.point(pos))) continue;
          for (let k = 0; k < 20; k++) {
            e = await editing(app);
            const p = await app.point(pos);
            if (!p) break;
            const d = p.y - (e.viewport_y[0] + Math.min(at, h - p.h - 5));
            if (Math.abs(d) < 0.5) break;
            await scrollBy(app, d);
          }
          // 送って見えてきた図が描き終わるまで待つ。待った後、カーソルが余白の内に見えていなければ、その回は飛ばす
          if (e.lines.some((l) => lines[l.ix]?.startsWith('```mermaid'))) await quiesce(app);
          {
            const e1 = await editing(app);
            const p = await app.point(pos);
            if (!p || p.y < e1.viewport_y[0] + MARGIN - 1 || p.y + p.h > e1.viewport_y[1] - MARGIN + 1) continue;
          }
          const op =
            pickOp < 0.25 ? 'Enter' : pickOp < 0.4 ? 'あ' : pickOp < 0.5 ? 'Backspace' : pickOp < 0.6 ? 'Alt+ArrowDown' : pickOp < 0.67 ? 'Alt+ArrowUp' : pickOp < 0.87 ? 'paste' : pickOp < 0.95 ? 'Ctrl+Z' : 'Ctrl+Y';
          let what = `${n} 回目: 行 ${ix}「${lines[ix].slice(0, 10)}」で ${op}`;
          const drawn0 = (await app.state()).webview_results;
          if (op === 'paste') {
            const count = 1 + Math.floor(pickN * 25);
            const text = settlePaste(rnd, count);
            what += ` ${count} 行「${text.slice(0, 10).replaceAll('\n', '⏎')}」`;
            await app.setClipboard(text);
            await app.key('Ctrl+V');
          } else if (op === 'あ') await app.type('あ');
          else await app.key(op);
          const { e: after, grew } = await settle(app);
          // 図を描き終えた（図を描いています… の箱が図になった）か、描いた行が後から伸びた回は、次の操作の前に伸び終わるまで待つ。その回でカーソルが
          //   外れていても、図が伸びて押したのかもしれないので違反にせず数える（多すぎたら落とす）
          late = grew || (await app.state()).webview_results > drawn0;
          const p = await app.point(after.selections[0][1]);
          let fail = null;
          if (!p) {
            const doc = await app.doc();
            const cl = doc.slice(0, after.selections[0][1]).split('\n').length - 1;
            const sh = after.lines.map((l) => l.ix);
            fail = `${what}: 落ち着いた後、カーソルが画面の外（[一番上の行, 切れた量] ${after.scroll}。カーソルの行 ${cl}「${doc.split('\n')[cl].slice(0, 12)}」・描いた行 ${Math.min(...sh)}〜${Math.max(...sh)}）`;
          } else {
            const top = p.y - after.viewport_y[0];
            const bottom = after.viewport_y[1] - (p.y + p.h);
            // 欄より高い段のカーソルは、上だけを見る
            if (top < MARGIN - 1 || (bottom < X(MARGIN - 1, 1e9) && p.h < h - 2 * MARGIN)) fail = `${what}: 落ち着いた後、カーソルが余白の外（上 ${top}px・下 ${bottom}px）`;
          }
          checked++;
          if (fail && late) grown++;
          else if (fail) bad.push(fail);
        }
        if (grown > SETTLE_OPS / 8) bad.push(`図が後から伸びて外れたとみなした回が多すぎる（${grown} 回）`);
        if (process.env.SETTLE_LOG) fs.appendFileSync(process.env.SETTLE_LOG, `${JSON.stringify({ seed, checked, grown, bad: bad.length })}\n`);
        assert.deepEqual(bad, []);
      });
    });
  }
});
