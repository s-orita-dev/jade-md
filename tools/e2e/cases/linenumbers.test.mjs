// Electron 版の test/e2e/linenumbers.test.js を書き起こしたもの。行番号（設定 lineNumbers）の縦の位置が、本文の行とそろっていること。
//   Electron 版の不具合: テーマや、行の高さを変える設定を変えた直後に、行番号が本文の行とずれた（CodeMirror の高さの表が古いまま）。
//   Electron 版は、行番号の要素と本文の行の要素の上端（getBoundingClientRect）を比べる。jade-rs は、前の描画での要素の枠
//   （行番号の箱 #ln-num-N・本文の行の箱 #ln-row-N・2 つを並べた行の箱 #ln-line-N。editor/render.rs の with_gutter）を比べ、
//   さらに、描いた番号の字の上端が、どの行でも本文の行の上端から同じ所にあることを見る（描いた結果そのもの）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// 見出し・チェックリスト・コードブロック・箇条書き・長い行（折り返し）を混ぜる。テーマで高さが変わる物を並べる
const LONG = '折り返す長い行。'.repeat(30);
const DOC = [
  '# 見出し 1',
  '',
  '本文の行',
  '',
  '## 見出し 2',
  '',
  '- [ ] チェック 1',
  '- [x] チェック 2',
  '- 箇条書き',
  '',
  '```js',
  'const a = 1;',
  'const b = 2;',
  '```',
  '',
  '### 見出し 3',
  '',
  LONG,
  '',
  '> 引用の行',
  '',
  '最後の行',
  '',
].join('\n');

describe('行番号が本文の行とそろう（テーマ・設定を変えた直後も）', () => {
  let app;
  before(async () => {
    // Electron 版は窓を 1200×1800 にして文書の全体を 1 画面に入れる。jade-rs の E2E の窓は 1280×800 で決め打ちなので、
    //   画面に出ている行だけを比べる（比べた数が 10 を下回れば、Electron 版と同じく落ちる）
    app = await App.launch({ files: { 'サンプル.md': DOC }, prefs: { theme: 'dark', lineNumbers: true, activeLine: true } });
    await app.openMemo('サンプル');
    // カーソルを先頭に置き、本文にフォーカスする（jade-rs のカーソルの行の強調は、本文にフォーカスがあるときだけ）
    await app.select(0);
    await app.target('#ln-num-0');
  });
  after(() => app?.kill());

  const setPrefs = (prefs) => app.setPrefs(prefs);
  // 描画を 2 回待つ（Electron 版と同じ。1 回目で設定を反映した描画、2 回目は、その結果で描き直した後を見る）
  const frames = async () => {
    await app.send('frame');
    await app.send('frame');
  };
  // 行番号と本文の行の上端のずれ（1px を超えるもの）。カーソルの行の強調は、強調した番号と強調した行が同じ行か
  async function misaligned() {
    const els = await app.elements('ln-');
    const top = new Map(); // 'num-3' → 上端
    const box = new Map();
    for (const e of els) {
      const m = /^ln-(num|row|line)-(\d+)$/.exec(e.id);
      // 窓で切れていない（すべて見えている）物だけ比べる。切れた行は、字が描かれていないことがある
      if (!m || !e.visible || Math.abs(e.visible[3] - e.bounds[3]) > 0.5 || Math.abs(e.visible[1] - e.bounds[1]) > 0.5) continue;
      top.set(`${m[1]}-${m[2]}`, e.bounds[1]);
      box.set(`${m[1]}-${m[2]}`, e.bounds);
    }
    const bad = [];
    let compared = 0;
    // 描いた番号の字: 番号の箱の中の字の上端 − 本文の行の上端（どの行でも同じになるはず）
    const glyphOffsets = [];
    for (const [k, t] of top) {
      if (!k.startsWith('num-')) continue;
      const n = Number(k.slice(4));
      if (!top.has(`row-${n}`)) continue;
      // 上下が窓で切れている行は比べない（見えている枠しか無い）
      const [, , , h] = box.get(k);
      if (h <= 0) continue;
      compared++;
      const d = t - top.get(`row-${n}`);
      if (Math.abs(d) > 1) bad.push(`${n + 1} 行目: ${d.toFixed(1)}px`);
    }
    // 字の上端は、窓の中で全部の行が入る所を 1 回で読む（行ごとに読むと遅い）
    const nums = [...box.entries()].filter(([k]) => k.startsWith('num-'));
    if (nums.length) {
      const x0 = Math.min(...nums.map(([, b]) => b[0]));
      const x1 = Math.max(...nums.map(([, b]) => b[0] + b[2]));
      const y0 = Math.min(...nums.map(([, b]) => b[1]));
      const y1 = Math.max(...nums.map(([, b]) => b[1] + b[3]));
      const p = await app.send('painted', { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
      for (const [k, b] of nums) {
        const n = Number(k.slice(4));
        if (!top.has(`row-${n}`)) continue;
        // 箱の中に左上がある字（透明な字は除く）のうち、いちばん上のもの
        const gs = p.glyphs.filter((g) => !g.color.endsWith('00') && g.bounds[0] >= b[0] - 0.5 && g.bounds[0] < b[0] + b[2] && g.bounds[1] >= b[1] - 0.5 && g.bounds[1] < b[1] + b[3]);
        if (!gs.length) {
          bad.push(`${n + 1} 行目: 番号の字が描かれていない`);
          continue;
        }
        glyphOffsets.push([n, Math.min(...gs.map((g) => g.bounds[1])) - top.get(`row-${n}`)]);
      }
    }
    if (glyphOffsets.length) {
      const base = glyphOffsets[0][1];
      for (const [n, off] of glyphOffsets) if (Math.abs(off - base) > 1) bad.push(`${n + 1} 行目: 番号の字が ${(off - base).toFixed(1)}px ずれている`);
    }
    // カーソルの行の強調: 強調した番号（カーソルの行の番号の箱）と強調した行（本文の行の箱）の上端の差。
    //   強調が描かれていなければ null（Electron 版の .cm-activeLine・.cm-activeLineGutter が無いとき）
    const s = await app.state();
    const head = s.doc?.selection?.[1] ?? 0;
    const k = (s.doc?.text ?? '').slice(0, head).split('\n').length - 1;
    let activeDiff = null;
    if (top.has(`num-${k}`) && top.has(`row-${k}`) && box.has(`line-${k}`)) {
      const line = box.get(`line-${k}`);
      const q = (await app.send('painted', { x: line[0], y: line[1], w: line[2], h: line[3] })).quads;
      // 強調の地（行の箱いっぱいの四角）か、帳面の罫（行の下の 1px の線）
      const lit = q.some((x) => x.background && Math.abs(x.bounds[1] - line[1]) <= 1 && Math.abs(x.bounds[3] - line[3]) <= 1 && Math.abs(x.bounds[2] - line[2]) <= 1)
        || (s.theme === 'ledger' && q.some((x) => x.background && x.bounds[3] <= 1.5 && Math.abs(x.bounds[1] + x.bounds[3] - (line[1] + line[3])) <= 1));
      if (lit) activeDiff = top.get(`num-${k}`) - top.get(`row-${k}`);
    }
    return { compared, bad, activeDiff };
  }
  async function assertAligned(label) {
    await frames();
    const r = await misaligned();
    assert.ok(r.compared >= X(10, 1000), `${label}: 比べた行番号が少なすぎます（${r.compared}）`);
    assert.deepEqual(r.bad, [], `${label}: 行番号が本文の行とずれています（行番号の上端 − 本文の行の上端）`);
    assert.ok(r.activeDiff !== null && Math.abs(r.activeDiff) <= 1, `${label}: カーソルの行の強調で、強調した番号と強調した行がずれています（${r.activeDiff}px）`);
  }

  it('起動した直後はそろっている', async () => {
    await assertAligned('起動の直後（dark）');
  });

  // テーマの切り替え（帳面は書体・見出しの下の余白を変える。5 テーマを一巡する。jade-rs は Jade・Deep Jade を出さない）
  const THEME_STEPS = [
    ['dark', 'ledger'],
    ['ledger', 'light'],
    ['light', 'solarized-osaka'],
    ['solarized-osaka', 'solarized-okinawa'],
    ['solarized-okinawa', 'ledger'],
    ['ledger', 'dark'],
  ];
  for (const [from, to] of THEME_STEPS) {
    it(`テーマを ${from} → ${to} に切り替えた直後もそろっている`, async () => {
      await setPrefs({ theme: from });
      assert.equal((await app.state()).theme, from, `テーマが ${from} になりません`);
      await assertAligned(`${from} にした直後`);
      await setPrefs({ theme: to });
      assert.equal((await app.state()).theme, to, `テーマが ${to} になりません`);
      await assertAligned(`${from} → ${to}`);
    });
  }

  // テーマ以外の、行の高さ・折り返しを変える設定（設定画面・コマンドパレットで変えると、すぐ反映される物）。
  //   「文字間」（letterSpacing）は jade-rs に無い設定（R09）で、値を入れても本文は変わらない
  const PREF_STEPS = [
    ['本文の文字サイズ', { docSize: 22 }, { docSize: 16 }],
    ['行間', { lineHeight: 2.4 }, { lineHeight: 1.8 }],
    ['文字間', { letterSpacing: 0.2 }, { letterSpacing: 0.02 }],
    ['ページの幅', { pageFit: false, pageWidth: 500 }, { pageFit: true, pageWidth: 900 }],
    ['本文の書体', { docFont: 'MS Gothic' }, { docFont: '' }],
    ['本文の英字の書体', { docFontLatin: 'Courier New' }, { docFontLatin: '' }],
    ['見出しの大きさ', { titleSize: 40 }, { titleSize: 28 }],
    ['Markdown の記号を常に表示する', { alwaysShowMarks: true }, { alwaysShowMarks: false }],
    // 形（窓枠 ⇄ ブロック）: 編集欄の枠・上の余白・状態の表示の置き場所が変わる
    ['形', { shape: 'block' }, { shape: 'frame' }],
  ];
  for (const [name, on, off] of PREF_STEPS) {
    it(`${name}を変えた直後もそろっている`, async () => {
      await setPrefs({ theme: 'dark' });
      await assertAligned(`${name}: 変える前`);
      await setPrefs(on);
      await assertAligned(`${name}: 変えた直後`);
      await setPrefs(off);
      await assertAligned(`${name}: 戻した直後`);
    });
  }

  // 形をブロックにしたまま、帳面（形は帳面で固定）へ行き来する: 画面の形が ブロック → 帳面 → ブロック と変わる
  it('形をブロックにしたまま、テーマを帳面へ行き来した直後もそろっている', async () => {
    await setPrefs({ theme: 'dark', shape: 'block' });
    await assertAligned('ブロック・dark');
    await setPrefs({ theme: 'ledger' });
    await assertAligned('ブロック → 帳面');
    await setPrefs({ theme: 'light' });
    await assertAligned('帳面 → ブロック・light');
    await setPrefs({ theme: 'dark', shape: 'frame' });
    await assertAligned('窓枠・dark に戻した直後');
  });

  // 本文の倍率（Ctrl+; ・Ctrl+- ・Ctrl+ホイール・右下の倍率の表示）
  it('本文の倍率を変えた直後もそろっている', async () => {
    const zoom = async (step) => Math.round((await app.zoom(step)) * 100);
    await setPrefs({ theme: 'dark' });
    await assertAligned('倍率: 変える前');
    assert.equal(await zoom(1), 110, '倍率が 110% になりません');
    await assertAligned('倍率: 110% にした直後');
    await zoom(-1);
    assert.equal(await zoom(-1), 90, '倍率が 90% になりません');
    await assertAligned('倍率: 90% にした直後');
    await zoom(0);
    await assertAligned('倍率: 100% に戻した直後');
  });

  // 共有モードに入ると、倍率が 150%（共有モードの既定）になり、終えると元に戻る
  it('共有モードに入った直後と、終えた直後もそろっている', async () => {
    await setPrefs({ theme: 'dark' });
    await assertAligned('共有モード: 入る前');
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    await assertAligned('共有モード: 入った直後（150%）');
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    await assertAligned('共有モード: 終えた直後');
  });
});

// 行番号の欄の幅（2026-12-08 のユーザーの報告: 149 行のメモで、99 行目までと 100 行目からで本文の左の端が段々になり、
//   番号の右の端もそろわなかった）。CodeMirror 6 の lineNumbers は、欄の幅を最後の行の番号の桁（9 を桁の数だけ並べた
//   見えない番号。@codemirror/view の maxLineNumber・initialSpacer）で決め、全部の行で同じにする。番号は右にそろえる
//   （.cm-lineNumbers .cm-gutterElement の text-align: right。最小の幅は style.css 452 行の min-width: 2.5em）
describe('行番号の欄の幅が、全部の行で同じ（桁が変わる所でも本文が段々にならない）', () => {
  let app;
  // n 行のメモ（1 行目は題の見出し。最後に改行を付けないので、編集欄の行の数は n）。long の行（1 から数える）は長い行
  const memo = (n, long = 0) =>
    Array.from({ length: n }, (_, i) => (i === 0 ? '# 番号' : i + 1 === long ? '折り返す長い行。'.repeat(40) : `行 ${i + 1}`)).join('\n');
  // 本文の位置: ix 行目（0 から）の頭
  const lineStart = (text, ix) => text.split('\n').slice(0, ix).reduce((a, l) => a + l.length + 1, 0);
  before(async () => {
    app = await App.launch({ files: { '番号.md': memo(5) }, prefs: { theme: 'dark', lineNumbers: true, activeLine: true } });
    await app.openMemo('番号');
  });
  after(() => app?.kill());

  // 本文を text にし、ix 行目にカーソルを置いて（見える所へ送る）、行の枠が落ち着くまで待つ
  async function show(text, ix) {
    await app.loadDoc(text);
    await app.select(lineStart(text, ix));
    await app.target(`#ln-num-${ix}`);
    await app.send('frame');
    await app.send('frame');
  }
  // ix 行目の、番号の箱の右の端・本文の行の箱の左の端・番号の箱の幅
  async function edges(ix) {
    const n = await app.target(`#ln-num-${ix}`);
    const r = await app.target(`#ln-row-${ix}`);
    return { numRight: n.x + n.w, rowLeft: r.x, numW: n.w, rowRight: r.x + r.w, rowH: r.h };
  }
  // a 行目と b 行目で、番号の右の端と本文の左の端がそろっているか
  async function assertSame(a, b, label) {
    const [ea, eb] = [await edges(a), await edges(b)];
    assert.ok(Math.abs(ea.rowLeft - eb.rowLeft) <= 0.5, `${label}: 本文の左の端が ${a + 1} 行目 ${ea.rowLeft} と ${b + 1} 行目 ${eb.rowLeft} で違う（欄の幅 ${ea.numW} / ${eb.numW}）`);
    assert.ok(Math.abs(ea.numRight - eb.numRight) <= 0.5, `${label}: 番号の右の端が ${a + 1} 行目 ${ea.numRight} と ${b + 1} 行目 ${eb.numRight} で違う`);
    return [ea, eb];
  }

  it('（jade-rs）99 行までのメモは、欄の幅が 5 行のメモと同じ（2.5em のまま）', async () => {
    await show(memo(5), 0);
    const small = await edges(0);
    await show(memo(99), 98);
    const [, e99] = await assertSame(89, 98, '99 行');
    assert.ok(Math.abs(e99.rowLeft - small.rowLeft) <= 0.5, `99 行のメモの本文の左の端 ${e99.rowLeft} が、5 行のメモ ${small.rowLeft} と違う`);
  });

  it('（jade-rs）120 行のメモで、99 行目と 100 行目の本文の左の端・番号の右の端がそろう', async () => {
    await show(memo(120), 99);
    await assertSame(98, 99, '120 行');
    // 画面に出ている全部の行で、本文の左の端が 1 つ
    const els = await app.elements('ln-row-');
    const lefts = new Set(els.filter((e) => e.visible).map((e) => e.bounds[0].toFixed(1)));
    assert.equal(lefts.size, 1, `本文の左の端が ${[...lefts].join('・')} と分かれている`);
  });

  it('（jade-rs）1,050 行のメモで、999 行目と 1000 行目がそろう', async () => {
    await show(memo(1050), 999);
    await assertSame(998, 999, '1,050 行');
  });

  it('（jade-rs）行が 99 → 100 → 99 と増減すると、全部の行が一緒に動く', async () => {
    const t99 = memo(99);
    await show(t99, 98);
    const before = await edges(97);
    // 最後の行の末尾で改行して 100 行にする
    await app.select(t99.length);
    await app.key('Enter');
    await app.waitFor((s) => s.doc?.text.split('\n').length === 100, { message: '100 行になりません' });
    await app.send('frame');
    await app.send('frame');
    const [e98] = await assertSame(97, 99, '100 行にした直後');
    assert.ok(e98.rowLeft > before.rowLeft + 0.5, `100 行にしても、98 行目の本文が右へ動かない（${before.rowLeft} → ${e98.rowLeft}）`);
    await app.key('Backspace');
    await app.waitFor((s) => s.doc?.text.split('\n').length === 99, { message: '99 行に戻りません' });
    await app.send('frame');
    await app.send('frame');
    const back = await edges(97);
    assert.ok(Math.abs(back.rowLeft - before.rowLeft) <= 0.5, `99 行に戻しても、98 行目の本文が元の所に戻らない（${before.rowLeft} → ${back.rowLeft}）`);
  });

  it('（jade-rs）100 行目より後ろの長い行は、紙の右の端までで折り返す', async () => {
    const text = memo(120, 105);
    await show(text, 104);
    const [, long] = await assertSame(103, 104, '長い行');
    const short = await edges(103);
    assert.ok(Math.abs(long.rowRight - short.rowRight) <= 0.5, `長い行の右の端 ${long.rowRight} が、短い行 ${short.rowRight} と違う`);
    assert.ok(long.rowH > short.rowH * 2, `長い行が折り返していない（高さ ${long.rowH}）`);
  });

  // 倍率・折り返さない設定・帳面のテーマでも、欄の幅は全部の行で同じ（カーソルのある 100 行目は太字の番号で強調する）
  const VARIANTS = [
    ['倍率 110%', async () => app.zoom(1), async () => app.zoom(0)],
    ['倍率 90%', async () => { await app.zoom(-1); }, async () => app.zoom(0)],
    ['折り返さない', () => app.setPrefs({ lineWrap: false }), () => app.setPrefs({ lineWrap: true })],
    ['帳面のテーマ', () => app.setPrefs({ theme: 'ledger' }), () => app.setPrefs({ theme: 'dark' })],
  ];
  for (const [name, on, off] of VARIANTS) {
    it(`（jade-rs）${name}でも、99 行目と 100 行目がそろう`, async () => {
      await on();
      try {
        await show(memo(120), 99);
        await assertSame(98, 99, name);
      } finally {
        await off();
      }
    });
  }
});
