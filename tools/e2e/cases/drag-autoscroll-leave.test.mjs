// （jade-rs）ドラッグで選びながら本文の下の端の外へ送っている間に、キーで別のペイン・設定・パレット・ヘルプへ移るか、窓が外れて
//   からボタンを離しても、自動スクロールの時計は止まり、戻っても送らず選択も伸ばさない。タブ・メモを移るときは
//   drag-autoscroll-hidden で見る。離した知らせが届かないまま時計だけが回る道が、ほかの形でも残らないことを見る（レビュー。2026-12-06）。
//   確認の画面（JadeApp::ask）はキーだけで開く道が無いので、ここでは見ていない
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const LINES = [];
for (let i = 1; i <= 300; i++) LINES.push(`行 ${i} の本文`);
const DOC = `# 長い\n${LINES.join('\n')}\n`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}

// 長いメモの本文（左のペインの編集欄）の状態。分割の間は、もう片方のペインが前の編集欄になることがあるので、ファイルで選ぶ
async function longBody(app) {
  await app.send('frame');
  const s = await app.state();
  return s.doc?.file === 'vault/長い.md' ? s.editing : null;
}

async function framesIn(app, ms) {
  const f0 = (await app.state()).frames;
  await sleep(ms);
  return (await app.state()).frames - f0;
}

const CASES = [
  ['Ctrl+\\ で右に分けたペイン', (app) => app.key('Ctrl+\\'), (app) => app.key('Ctrl+Alt+Left')],
  ['Ctrl+, の設定', (app) => app.key('Ctrl+,'), (app) => app.key('Escape')],
  ['Ctrl+Shift+P のコマンドパレット', (app) => app.key('Ctrl+Shift+P'), (app) => app.key('Escape')],
  ['F1 のヘルプのタブ', (app) => app.key('F1'), (app) => app.key('Ctrl+W')],
  ['窓が外れる（最小化と同じく、窓が前でなくなる）', (app) => app.activate(false), (app) => app.activate(true)],
];

describe('（jade-rs）ドラッグの自動スクロールの間に、キーで別の所へ移ったとき', () => {
  for (const [name, leave, back] of CASES) {
    it(`（jade-rs）${name}へ移ってボタンを離すと、時計が止まり、戻っても送らず選択も伸ばさない`, () =>
      withApp({ files: { '長い.md': DOC } }, async (app) => {
        await app.openMemo('長い');
        await app.waitFor((s) => s.editing?.lines.length > 10, { message: '長いメモが開きません' });
        const e0 = await editing(app);
        const r = e0.lines.find((l) => l.ix === 3).rect;
        const p = { x: r[0] + 30, y: r[1] + r[3] / 2 };
        const out = { x: p.x, y: e0.viewport_y[1] + 30 };
        await app.mouse('down', p.x, p.y);
        await app.mouse('move', p.x, p.y + 20);
        await app.mouse('move', out.x, out.y);
        await sleep(200);
        assert.ok((await editing(app)).scroll_px > e0.scroll_px, '下の端の外に置いても送り始めない');
        await leave(app);
        await sleep(100);
        await app.mouse('up', out.x, out.y);
        await sleep(150);
        // 移った先（パレットの絞り込みの印など）が描き直すことがあるので、2 コマまでは許す
        const away = await framesIn(app, 500);
        assert.ok(away <= X(2, -1), `離した後も、描き直し続ける（500ms で ${away} コマ）`);
        await back(app);
        await app.waitFor((s) => s.doc?.file === 'vault/長い.md' && s.editing, { message: '長いメモへ戻れません' });
        const e1 = await longBody(app);
        await sleep(400);
        const e2 = await longBody(app);
        assert.ok(e1 && e2, '長いメモの本文が見えない');
        assert.equal(e2.scroll_px, X(e1.scroll_px, -1), `戻ると、ボタンを離しているのに送り続ける（${e1.scroll_px} → ${e2.scroll_px}）`);
        assert.deepEqual(e2.selections, e1.selections, `戻ると、ボタンを離しているのに選択が伸びる（${e1.selections[0]} → ${e2.selections[0]}）`);
        assert.equal(await app.doc(), DOC, '本文が変わった');
      }));
  }
});
