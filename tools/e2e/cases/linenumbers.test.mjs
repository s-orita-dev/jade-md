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
