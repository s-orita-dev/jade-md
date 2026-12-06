// マウスで押してカーソルを入れただけでは、本文を縦にスクロールしない（2026-12-04 のユーザーの報告）。
//   見出しの上の余白が画面の上に切れている所で見出しの字を押すと、余白の分だけ本文が送られた。押した所は画面の中にあるので、
//   見せ直す理由が無い。見出しに限らず、一部が切れた段落を押しても同じ
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

// 見出し（h1〜h3）と段落を、1 画面より長く並べた合成のメモ
const PARA = '段落の本文です。押しても本文が動かないことを確かめるための、折り返す長さの文です。'.repeat(4);
const parts = [];
for (let i = 1; i <= 12; i++) {
  parts.push(`# 大きな見出し ${i}`, '', PARA, '', `## 中の見出し ${i}`, '', PARA, '', `### 小さな見出し ${i}`, '', PARA, '');
}
const DOC = parts.join('\n');
const FILES = { '見出しのメモ.md': DOC };
const ixOf = (text) => DOC.split('\n').indexOf(text);

async function state(app) {
  await app.send('frame');
  return (await app.state()).editing;
}
const lineRect = (e, ix) => e.lines.find((l) => l.ix === ix)?.rect;

// 本文を d px だけ下へ送る（ホイールの画素の量）
async function scrollBy(app, d) {
  const [w, h] = (await app.state()).viewport;
  await app.send('scroll', { x: w * 0.5, y: h * 0.5, dx: 0, dy: -d });
}

// 行 ix が一番上の項目になり、その項目の上の端が画面の上から cut px だけ切れた位置まで送る
async function cutTop(app, ix, cut) {
  for (let n = 0; n < 200; n++) {
    const e = await state(app);
    const [top, off] = e.scroll;
    if (top === ix) {
      if (Math.abs(off - cut) < 0.5) return e;
      await scrollBy(app, cut - off);
      continue;
    }
    const r = lineRect(e, ix);
    const first = lineRect(e, top);
    // 目当ての行を描いていれば、その近くまで一度に送り、後は小さく送る
    const d = r && first && top < ix ? Math.max(2, r[1] - first[1] - 40) : top < ix ? 200 : -200;
    await scrollBy(app, d);
  }
  throw new Error(`行 ${ix} を一番上に置けない`);
}

async function clickLine(app, ix, { row = 0 } = {}) {
  const e = await state(app);
  const r = lineRect(e, ix);
  assert.ok(r, `行 ${ix} を描いていない`);
  const [x, y] = [r[0] + 24, r[1] + 8 + row * 24];
  await app.clickAt(x, y);
  return state(app);
}

function same(before, after, what) {
  assert.deepEqual(after.scroll.map((v) => Math.round(v * 10) / 10), before.scroll.map((v) => Math.round(v * 10) / 10), `${what}: 押しただけで本文が送られた（[一番上の行, 切れた量] ${before.scroll} → ${after.scroll}）`);
}

describe('（jade-rs）マウスで押してカーソルを入れただけでは、本文を縦に送らない', () => {
  for (const [name, text] of [
    ['見出し 1', '# 大きな見出し 3'],
    ['見出し 2', '## 中の見出し 3'],
    ['見出し 3', '### 小さな見出し 3'],
  ]) {
    it(`（jade-rs）${name}の上の余白が画面の上に切れていても、見出しの字を押して本文が送られない`, () =>
      withApp({ files: FILES }, async (app) => {
        await app.resize(900, 700);
        await app.openMemo('見出しのメモ');
        const ix = ixOf(text);
        const before = await cutTop(app, ix, 3);
        const after = await clickLine(app, ix);
        same(before, after, name);
      }));
  }

  it('（jade-rs）上が切れた段落の、見えている段を押して本文が送られない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.resize(900, 700);
      await app.openMemo('見出しのメモ');
      const ix = ixOf('## 中の見出し 3') + 2;
      const before = await cutTop(app, ix, 30);
      const after = await clickLine(app, ix, { row: 2 });
      same(before, after, '段落');
    }));

  it('（jade-rs）下が画面の下に切れた段落の、見えている段を押して本文が送られない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.resize(900, 700);
      await app.openMemo('見出しのメモ');
      const h = (await app.state()).viewport[1];
      // 一番下に描いた段落の頭の段が、窓の下の端から 100px 上に来るまで送る（段落の下の段は画面の下に切れる）
      let e = await cutTop(app, ixOf('## 中の見出し 3'), 0);
      const para = (x) => x.lines.filter((l) => l.text.startsWith('段落')).at(-1);
      await scrollBy(app, para(e).rect[1] - (h - 100));
      e = await state(app);
      const last = para(e);
      assert.ok(last.rect[1] + last.rect[3] > h, `段落の下が切れていない（段落 ${last.rect}・窓の高さ ${h}）`);
      const after = await clickLine(app, last.ix);
      same(e, after, '下の段落');
    }));

  it('（jade-rs）帳面でも、見出し 2 の上の余白が切れた所で見出しの字を押して本文が送られない', () =>
    withApp({ files: FILES }, async (app) => {
      await app.resize(900, 700);
      await app.area('shape', 'set_theme', { key: 'ledger' });
      await app.waitFor((s) => s.shape.look.theme === 'ledger', { message: '帳面にならない' });
      await app.openMemo('見出しのメモ');
      const ix = ixOf('## 中の見出し 3');
      const before = await cutTop(app, ix, 3);
      const after = await clickLine(app, ix);
      same(before, after, '帳面の見出し 2');
    }));
});
