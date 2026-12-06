// キーでカーソルを動かしたとき、行（項目）の全部ではなく、カーソル（の段）が見えるだけ送る。CodeMirror 6 の scrollIntoView と同じく
//   y は nearest、カーソルの四角の上下に 5px の余白（@codemirror/view の scrollIntoView の yMargin: 5）。
//   前は行が 1 画面に収まれば行の全部を見せ、見出しの上の余白が 3px 切れているだけで、↑ で見出しに入ると 3px 送った。
//   折り返して何段もある段落へ ↓ で入ると、段落の全部が見えるまで送った（2026-12-04 のユーザーの報告の続き）。
//   CodeMirror 6 の実測（tools/cm-parity の Electron 版の欄、900×700）:
//     見出し 1〜3 の上の余白を 3px 切った所へ ↑ → 送らない。字が 4px 切れていれば、カーソルの上が欄の上から 5px の所まで送る。
//     下で切れた段落の頭の段へ ↓（段は見えている）→ 送らない。
//     カーソルの段の下が欄の下から 2px・0px・-3px → 欄の下から 5px の所まで送る（上も同じ）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const PARA = '段落の本文です。キーで動いても本文が余計に動かないことを確かめるための、折り返す長さの文です。'.repeat(4);
const parts = [];
for (let i = 1; i <= 12; i++) {
  parts.push(`# 大きな見出し ${i}`, '', PARA, '', `## 中の見出し ${i}`, '', PARA, '', `### 小さな見出し ${i}`, '', PARA, '');
}
const DOC = parts.join('\n');
const FILES = { '見出しのメモ.md': DOC };
const LINES = DOC.split('\n');
const ixOf = (text) => LINES.indexOf(text);
// 行 ix の頭の、本文の位置（UTF-16。字はどれも BMP）
const off = (ix) => LINES.slice(0, ix).reduce((n, l) => n + l.length + 1, 0);
const MARGIN = 5;

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}
const head = (e) => e.selections[0][1];

// 本文を d px だけ下へ送る（ホイールの画素の量）
async function scrollBy(app, d) {
  const [w, h] = (await app.state()).viewport;
  await app.send('scroll', { x: w * 0.5, y: h * 0.5, dx: 0, dy: -d });
}

// 本文の位置 pos のカーソルの上の端を、欄の上から at px に置く（行を描くまで大きく送ってから合わせる）
async function caretTopAt(app, pos, at) {
  for (let n = 0; n < 40; n++) {
    const e = await editing(app);
    const p = await app.point(pos);
    if (!p) {
      const shownLast = Math.max(...e.lines.map((l) => l.ix));
      await scrollBy(app, off(shownLast) < pos ? 400 : -400);
      continue;
    }
    const d = p.y - (e.viewport_y[0] + at);
    if (Math.abs(d) < 0.3) return { e, p };
    await scrollBy(app, d);
  }
  throw new Error(`位置 ${pos} のカーソルを欄の上から ${at}px に置けない`);
}

async function open(app) {
  await app.resize(900, 700);
  await app.openMemo('見出しのメモ');
}

// キーを押し、スクロールの位置・カーソルの位置を前と比べる
async function press(app, key) {
  const before = await editing(app);
  await app.key(key);
  const after = await editing(app);
  const p = await app.point(head(after));
  return { before, after, p, top: p.y - after.viewport_y[0], bottom: after.viewport_y[1] - (p.y + p.h) };
}

const same = (r, what) =>
  assert.deepEqual(r.after.scroll.map((v) => Math.round(v * 10) / 10), r.before.scroll.map((v) => Math.round(v * 10) / 10), `${what}: 送った（[一番上の行, 切れた量] ${r.before.scroll} → ${r.after.scroll}）`);

describe('（jade-rs）キーでカーソルを動かすと、カーソルが見えるだけ送る（行の全部は見せない。CodeMirror 6 と同じ）', () => {
  for (const [name, text] of [
    ['見出し 1', '# 大きな見出し 3'],
    ['見出し 2', '## 中の見出し 3'],
    ['見出し 3', '### 小さな見出し 3'],
  ]) {
    it(`（jade-rs）${name}の上の余白だけが欄の上に切れている所へ ↑ で入っても、送らない`, () =>
      withApp({ files: FILES }, async (app) => {
        await open(app);
        const ix = ixOf(text);
        await app.select(off(ix + 1));
        // 見出しの字のカーソルを欄の上から 8px に置く（余白は欄の上に切れ、字とその上の 5px は見えている）
        await caretTopAt(app, off(ix), 8);
        const r = await press(app, 'ArrowUp');
        assert.ok(head(r.after) >= off(ix) && head(r.after) <= off(ix) + text.length, `見出しに入らない（${head(r.after)}）`);
        same(r, name);
      }));
  }

  it('（jade-rs）見出し 2 の字が欄の上に 4px 切れている所へ ↑ で入ると、カーソルの上が欄の上から 5px の所まで送る（行の全部は見せない）', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const ix = ixOf('## 中の見出し 3');
      await app.select(off(ix + 1));
      await caretTopAt(app, off(ix), -4);
      const r = await press(app, 'ArrowUp');
      assert.ok(Math.abs(r.top - MARGIN) <= 0.6, `カーソルの上が欄の上から ${r.top}px（期待: ${MARGIN}px）`);
    }));

  it('（jade-rs）下の端で切れた、何段もある段落の頭の段へ ↓ で入っても、段が見えていれば送らない', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const ix = ixOf('## 中の見出し 3') + 2;
      await app.select(off(ix - 1));
      const { e } = await caretTopAt(app, off(ix), 0);
      // 段落の頭の段を、欄の下から 60px 上に置く（段落の残りの段は欄の下に切れる）
      const h = e.viewport_y[1] - e.viewport_y[0];
      await caretTopAt(app, off(ix), h - 60);
      const r = await press(app, 'ArrowDown');
      assert.ok(head(r.after) >= off(ix), '段落に入らない');
      same(r, '下で切れた段落');
    }));

  for (const gap of [2, 0, -3]) {
    it(`（jade-rs）↓ で移った段の下が欄の下から ${gap}px なら、欄の下から 5px の所まで送る`, () =>
      withApp({ files: FILES }, async (app) => {
        await open(app);
        const ix = ixOf('## 中の見出し 4') + 2;
        await app.select(off(ix));
        const { e, p } = await caretTopAt(app, off(ix), 200);
        const h = e.viewport_y[1] - e.viewport_y[0];
        // 2 段目のカーソルの下（= 1 段目の上 + 段の高さ 2 つ）を、欄の下から gap px に置く
        await caretTopAt(app, off(ix), h - gap - 2 * p.h);
        const r = await press(app, 'ArrowDown');
        assert.ok(Math.abs(r.bottom - MARGIN) <= 0.6, `カーソルの下が欄の下から ${r.bottom}px（期待: ${MARGIN}px）`);
      }));

    it(`（jade-rs）↑ で移った段の上が欄の上から ${gap}px なら、欄の上から 5px の所まで送る`, () =>
      withApp({ files: FILES }, async (app) => {
        await open(app);
        const ix = ixOf('## 中の見出し 4') + 2;
        await app.select(off(ix));
        await app.key('ArrowDown');
        const second = head(await editing(app));
        const { p } = await caretTopAt(app, second, 200);
        await caretTopAt(app, second, gap + p.h);
        const r = await press(app, 'ArrowUp');
        assert.ok(Math.abs(r.top - MARGIN) <= 0.6, `カーソルの上が欄の上から ${r.top}px（期待: ${MARGIN}px）`);
      }));
  }
});
