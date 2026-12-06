// （jade-rs）ドラッグで選びながら本文の下の端の外へ送っている間に、キー（Ctrl+N・Ctrl+P）で別のメモのタブへ移ってボタンを離すと、
//   隠れた編集欄の自動スクロールの時計が止まらない（レビューで見つけた。2026-12-06）。離した知らせは、隠れた編集欄には届かない。
//   隠れている間も 50ms ごとに窓をその場で描き直し（測った行の尻に着くまで。300 行で約 2 秒、20 コマ/秒）、元のタブへ戻ると、
//   ボタンを離しているのに送り続けて選択を伸ばす（マウスを動かすまで）。続けて打つと、伸びた選択を置き換える。
//   CodeMirror 6 の MouseSelection は、ボタンを離した知らせを document で受けるので、どの面に移っても止まる
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const LINES = [];
for (let i = 1; i <= 300; i++) LINES.push(`行 ${i} の本文`);
const DOC = `# 長い\n${LINES.join('\n')}\n`;
const FILES = { '長い.md': DOC };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}

async function framesIn(app, ms) {
  const f0 = (await app.state()).frames;
  await sleep(ms);
  return (await app.state()).frames - f0;
}

describe('（jade-rs）ドラッグの自動スクロールの間に、別のタブへ移ったとき', () => {
  for (const [name, leave] of [
    ['Ctrl+N で新しいメモ', (app) => app.key('Ctrl+N')],
    ['Ctrl+P で別のメモ', async (app) => {
      await app.key('Ctrl+P');
      await app.type('短い');
      await sleep(300);
      await app.key('Enter');
    }],
  ]) {
    it(`（jade-rs）${name}へ移ってボタンを離すと、隠れた編集欄は送るのをやめ、戻っても送らず選択も伸ばさない`, () =>
      withApp({ files: { ...FILES, '短い.md': '# 短い\n本文\n' } }, async (app) => {
        await app.openMemo('長い');
        await app.waitFor((s) => s.editing?.lines.length > 10, { message: '長いメモが開きません' });
        const e0 = await editing(app);
        const r = e0.lines.find((l) => l.ix === 3).rect;
        const p = { x: r[0] + 30, y: r[1] + r[3] / 2 };
        await app.mouse('down', p.x, p.y);
        await app.mouse('move', p.x, p.y + 20);
        await app.mouse('move', p.x, e0.viewport_y[1] + 30);
        await sleep(200);
        assert.ok((await editing(app)).scroll_px > e0.scroll_px, '下の端の外に置いても送り始めない');
        await leave(app);
        await app.waitFor((s) => s.doc?.file !== 'vault/長い.md', { message: '別のメモへ移らない' });
        await app.mouse('up', p.x, e0.viewport_y[1] + 30);
        await sleep(150);
        const hidden = await framesIn(app, 500);
        assert.ok(hidden <= X(1, -1), `離した後も、隠れた編集欄が描き直し続ける（500ms で ${hidden} コマ）`);
        await app.key('Ctrl+Shift+Tab');
        await app.waitFor((s) => s.doc?.file === 'vault/長い.md', { message: '長いメモへ戻れません' });
        const e1 = await editing(app);
        await sleep(400);
        const e2 = await editing(app);
        assert.equal(e2.scroll_px, X(e1.scroll_px, -1), `戻ると、ボタンを離しているのに送り続ける（${e1.scroll_px} → ${e2.scroll_px}）`);
        assert.deepEqual(e2.selections, e1.selections, `戻ると、ボタンを離しているのに選択が伸びる（${e1.selections[0]} → ${e2.selections[0]}）`);
        assert.equal(await app.doc(), DOC, '本文が変わった');
      }));
  }
});
