// （jade-rs）ドラッグで選ぶ間、マウスを本文の見える所の上・下の端の近く（6px の内側）か外に置くと、縦に送り続けて選択を伸ばす。
//   手本は CodeMirror 6 の MouseSelection（@codemirror/view の move・setScrollSpeed・scroll）: 50ms ごとに、端からはみ出した量 × 0.7 + 8px を
//   送り（dragScrollSpeed。dragScrollMargin は 6）、送った後のマウスの下の字まで選択を伸ばす。マウスを動かさなくても続け、離すと止まる。
//   前の jade-rs は横（折り返さない設定。nowrap.test.mjs）だけで、縦は送らず、1 画面より長い範囲をドラッグで選べなかった（docs/cm-parity.md の
//   「手ざわり」の表。CodeMirror は 1 秒で 160px〜、jade-rs は 0px）。
//   押しただけ（動かさずに離す）では、端の近くでも送らない（2026-12-04 の決め。click-no-scroll.test.mjs）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const FENCE = '```';
// 1 画面より長い本文。途中にコードブロックと表を置き、ドラッグがまたぐ
const LINES = [];
for (let i = 1; i <= 300; i++) {
  if (i === 20) LINES.push(`${FENCE}js`, 'const a = 1;', 'const b = 2;', FENCE);
  if (i === 30) LINES.push('| 列 | 値 |', '| --- | --- |', '| あ | 1 |', '| い | 2 |');
  LINES.push(`行 ${i} の本文`);
}
const DOC = `# 長い\n${LINES.join('\n')}\n`;
const FILES = { '長い.md': DOC };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// 1 回（50ms）に送る量（@codemirror/view の dragScrollSpeed）
const speed = (outside) => Math.max(0, outside) * 0.7 + 8;

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}

// 見えている行 ix の、真ん中の高さの点（字の上）
function rowPoint(e, ix) {
  const r = e.lines.find((l) => l.ix === ix)?.rect;
  assert.ok(r, `行 ${ix} を描いていない`);
  return { x: r[0] + 30, y: r[1] + r[3] / 2 };
}

const head = (e) => e.selections[0][1];
const anchor = (e) => e.selections[0][0];

async function openLong(app) {
  await app.openMemo('長い');
  await app.waitFor((s) => s.editing?.lines.length > 10, { message: '長いメモが開きません' });
  return editing(app);
}

// 本文の位置 pos の行を、一番上の方へ送っておく（カーソルを置いて、見える所へ送らせてから、行を一番上へ）
async function scrollToLine(app, text) {
  await app.select(DOC.indexOf(text));
  const e = await editing(app);
  const [w] = (await app.state()).viewport;
  const r = rowPoint(e, e.lines.find((l) => l.text === text).ix);
  await app.send('scroll', { x: w * 0.5, y: r.y, dx: 0, dy: -(r.y - e.viewport_y[0] - 100) });
  return editing(app);
}

// 置いたままの間に送った量を測る（時間あたりの量と、1 回の量で割り切れるか）
async function measure(app, ms) {
  const s0 = (await app.state()).editing;
  const t0 = performance.now();
  await sleep(ms);
  const s1 = (await app.state()).editing;
  const t1 = performance.now();
  return { s0, s1, d: s1.scroll_px - s0.scroll_px, ms: t1 - t0 };
}

function checkRate(m, per, what) {
  const expect = (per * m.ms) / 50;
  // 時計は始めた時から 50ms ごとの期限で刻む（drag_select.rs）。混んだ PC での遅れを見込み、8 割から 1.1 倍までを許す
  assert.ok(
    Math.abs(m.d) >= expect * X(0.8, 3) && Math.abs(m.d) <= expect * 1.1,
    `${what}: ${Math.round(m.ms)}ms で ${m.d.toFixed(1)}px 送った（CodeMirror の式では 1 回 ${per}px・${Math.round(expect)}px）`,
  );
  // 1 回に送る量は、はみ出した量で決まる（端で止まらない限り、送った量は 1 回の量の倍数）
  const k = Math.abs(m.d) / per;
  assert.ok(Math.abs(k - Math.round(k)) < 0.05, `${what}: 送った量 ${m.d.toFixed(1)}px が、1 回の量 ${per}px の倍数でない`);
}

describe('（jade-rs）ドラッグで選ぶ間の縦の自動スクロール', () => {
  it('（jade-rs）下の端の外にマウスを置いたままにすると、CodeMirror と同じ速さで下へ送り続けて選択を伸ばし、離すと止まる', () =>
    withApp({ files: FILES }, async (app) => {
      const e0 = await openLong(app);
      const p = rowPoint(e0, 3);
      await app.mouse('down', p.x, p.y);
      const a0 = anchor(await editing(app));
      await app.mouse('move', p.x, p.y + 20);
      const out = 30;
      await app.mouse('move', p.x, e0.viewport_y[1] + out);
      const m = await measure(app, 1000);
      checkRate(m, speed(out), '下の端の外');
      assert.ok(head(m.s1) > head(m.s0), `送っても選択の尻が伸びない: ${head(m.s0)} → ${head(m.s1)}`);
      assert.equal(anchor(m.s1), a0, '選択の始まりが動いた');
      await app.mouse('up', p.x, e0.viewport_y[1] + out);
      const e1 = await editing(app);
      // コードブロックと表をまたいで選んでも、始まりは押した所のまま、尻は表より後
      assert.equal(anchor(e1), a0, '離したら選択の始まりが動いた');
      assert.ok(head(e1) > DOC.indexOf('| い | 2 |'), `表をまたいで選べていない: 尻 ${head(e1)}`);
      // 離すと止まり、描き直しも止まる
      const f0 = (await app.state()).frames;
      await sleep(300);
      const s = await app.state();
      assert.equal(s.editing.scroll_px, e1.scroll_px, '離しても送り続ける');
      assert.ok(s.frames - f0 <= 1, `離した後も描き直しが続く（${s.frames - f0} コマ）`);
      assert.equal(await app.doc(), DOC, '本文が変わった');
    }));

  it('（jade-rs）上の端の外にマウスを置いたままにすると、上へ送り続けて選択を伸ばす', () =>
    withApp({ files: FILES }, async (app) => {
      await openLong(app);
      const e0 = await scrollToLine(app, '行 150 の本文');
      const ix = e0.lines.find((l) => l.text === '行 150 の本文').ix;
      const p = rowPoint(e0, ix);
      await app.mouse('down', p.x, p.y);
      const a0 = anchor(await editing(app));
      await app.mouse('move', p.x, p.y - 20);
      const out = 20;
      await app.mouse('move', p.x, e0.viewport_y[0] - out);
      const m = await measure(app, 1000);
      checkRate(m, speed(out), '上の端の外');
      assert.ok(m.d < 0, `上へ送らない: ${m.d}`);
      assert.ok(head(m.s1) < head(m.s0), `送っても選択の頭が上へ伸びない: ${head(m.s0)} → ${head(m.s1)}`);
      assert.equal(anchor(m.s1), a0, '選択の始まりが動いた');
      await app.mouse('up', p.x, e0.viewport_y[0] - out);
    }));

  it('（jade-rs）端の 6px の内側に置いたままにすると、1 回 8px ずつ送る。真ん中へ戻すと止まる', () =>
    withApp({ files: FILES }, async (app) => {
      const e0 = await openLong(app);
      const p = rowPoint(e0, 3);
      await app.mouse('down', p.x, p.y);
      await app.mouse('move', p.x, p.y + 20);
      await app.mouse('move', p.x, e0.viewport_y[1] - 3);
      const m = await measure(app, 1000);
      checkRate(m, 8, '下の端の内側');
      const mid = (e0.viewport_y[0] + e0.viewport_y[1]) / 2;
      await app.mouse('move', p.x, mid);
      const s0 = (await editing(app)).scroll_px;
      await sleep(300);
      assert.equal((await editing(app)).scroll_px, s0, '真ん中へ戻しても送り続ける');
      await app.mouse('up', p.x, mid);
    }));

  it('（jade-rs）窓の外へ出ても押している間は送り続け、離した知らせが来なくても、ボタンを押さずに動かせば止まる', () =>
    withApp({ files: FILES }, async (app) => {
      const e0 = await openLong(app);
      const [, h] = (await app.state()).viewport;
      const p = rowPoint(e0, 3);
      await app.mouse('down', p.x, p.y);
      await app.mouse('move', p.x, p.y + 20);
      await app.mouse('move', p.x, h + 100);
      const m = await measure(app, 500);
      assert.ok(m.d > X(0, 1e9), `窓の外に置いたままで送らない: ${m.d}`);
      // 窓の外で離した知らせが来ない（Alt+Tab で窓を離れて離した）。次に窓の中をボタンを押さずに動かす
      app.pressed = null;
      await app.hover(p.x, p.y);
      const s0 = (await editing(app)).scroll_px;
      const f0 = (await app.state()).frames;
      await sleep(300);
      const s = await app.state();
      assert.equal(s.editing.scroll_px, s0, 'ボタンを押さずに動かしても送り続ける');
      assert.ok(s.frames - f0 <= 1, `止めた後も描き直しが続く（${s.frames - f0} コマ）`);
    }));

  it('（jade-rs）押しただけ（動かさずに離す）では、下の端の近くでも送らない', () =>
    withApp({ files: FILES }, async (app) => {
      const e0 = await openLong(app);
      const x = rowPoint(e0, 3).x;
      const y = e0.viewport_y[1] - 3;
      await app.mouse('down', x, y);
      // OS は、動かさなくても同じ位置の動いた知らせを送ることがある
      await app.mouse('move', x, y);
      await sleep(300);
      await app.mouse('up', x, y);
      assert.equal((await editing(app)).scroll_px, X(e0.scroll_px, -1), '押しただけで送った');
    }));

  it('（jade-rs）Shift+クリックで選んでから下の端の外へ引いても、選択の始まりは前のカーソルのまま', () =>
    withApp({ files: FILES }, async (app) => {
      await openLong(app);
      const start = DOC.indexOf('行 2 の本文');
      await app.select(start);
      const e0 = await editing(app);
      const p = rowPoint(e0, 5);
      await app.mouse('down', p.x, p.y, { mods: 'Shift' });
      await app.mouse('move', p.x, p.y + 20);
      await app.mouse('move', p.x, e0.viewport_y[1] + 20);
      const h0 = head(await editing(app));
      await sleep(400);
      await app.mouse('up', p.x, e0.viewport_y[1] + 20);
      const e1 = await editing(app);
      assert.equal(anchor(e1), X(start, -1), 'Shift+クリックの始まりが動いた');
      assert.ok(e1.scroll_px > e0.scroll_px, `下へ送らない: ${e0.scroll_px} → ${e1.scroll_px}`);
      assert.ok(head(e1) > h0, `送っても選択の尻が伸びない: ${h0} → ${head(e1)}`);
    }));
});
