// （jade-rs）PageUp は、まだ測っていない行が上にあっても、1 画面ぶん（見えている高さ − 5px）だけ動く。
//   Ctrl+End・遠い所へ置いた直後は、上の行の多くをまだ測っていない。PageUp で上へ送ると、送った先の上の行を新しく測るので、
//   一覧の高さの和（scroll_px_offset_for_scrollbar）が、送った量より多く変わる。前はその差を送った量とみなし、新しく測った
//   分だけ上の字にカーソルを置き、そこへ画面も送ったので、1 回で 2 画面動いた（400 行で 399 → 350 → 301。2026-12-03 の控え）。
//   CodeMirror 6 は、1 画面の高さ（cursorPageUp の pageInfo）だけ動く
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const BODY = Array.from({ length: 400 }, (_, i) => `行 ${i} の本文`).join('\n');
const DOC = `# 長い\n${BODY}\n`;
const FILES = { '長い.md': DOC };

const lineOf = (pos) => DOC.slice(0, pos).split('\n').length - 1;

async function caret(app) {
  await app.send('frame');
  const s = (await app.state()).editing;
  const head = s.selections[0][1];
  const p = await app.point(head);
  return { line: lineOf(head), y: p?.y ?? null, vp: s.viewport_y };
}

// 1 画面の行の数（見えている高さ − 5px を、行の高さ 28.8 で割る。visual::page_height）
const pageLines = (vp) => (vp[1] - vp[0] - 5) / 28.8;

async function pressAndCheck(app, what) {
  const a = await caret(app);
  assert.ok(a.y !== null, `${what}: カーソルが描かれていない`);
  await app.key('PageUp');
  const b = await caret(app);
  const moved = a.line - b.line;
  const expect = pageLines(a.vp);
  assert.ok(Math.abs(moved - expect) <= X(1.5, -1), `${what}: PageUp で ${moved} 行動いた（1 画面は ${expect.toFixed(1)} 行。${a.line} → ${b.line}）`);
  // 動いたカーソルは、押す前と同じ画面の高さに来る（@codemirror/commands の scrollIntoView の y: "start"）
  assert.ok(b.y !== null && Math.abs(b.y - a.y) <= 29, `${what}: カーソルの画面の高さが変わった（${a.y} → ${b?.y}）`);
}

describe('（jade-rs）まだ測っていない行が上にあるときの PageUp', () => {
  it('（jade-rs）Ctrl+End の直後の PageUp は、1 画面ぶん上へ動く。続けて押しても 1 画面ずつ', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('長い');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.key('Ctrl+End');
      await pressAndCheck(app, '1 回目');
      await pressAndCheck(app, '2 回目');
      await pressAndCheck(app, '3 回目');
    }));

  it('（jade-rs）遠い行に置いた直後（選択の命令で見せた）の PageUp も、1 画面ぶん上へ動く', () =>
    withApp({ files: FILES }, async (app) => {
      await app.openMemo('長い');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.select(DOC.indexOf('行 300 の本文'));
      await pressAndCheck(app, '1 回目');
      await pressAndCheck(app, '2 回目');
    }));

  // 少し流してカーソルを画面の外へ出してから押しても、画面の中から押したときと同じ行に着く（CodeMirror 6 も同じ行。2026-12-03 の
  //   控えの 2 件目。前は、画面の外からは見せ直す送りで上の行を測ってから押すので 1 画面、中からは 2 画面動き、着く行が違った）
  it('（jade-rs）少し流してカーソルを画面の外へ出してから押した PageUp は、画面の中から押したときと同じ行に着く', async () => {
    const land = async (wheel) => {
      let line = null;
      await withApp({ files: FILES }, async (app) => {
        await app.openMemo('長い');
        await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
        await app.select(DOC.indexOf('行 300 の本文'));
        await app.send('frame');
        if (wheel) {
          const [w, h] = (await app.state()).viewport;
          await app.send('scroll', { x: w / 2, y: h / 2, dx: 0, dy: wheel });
          await app.send('frame');
          const p = await app.point(DOC.indexOf('行 300 の本文'));
          const vp = (await app.state()).editing.viewport_y;
          assert.ok(!p || p.y >= vp[1], 'カーソルが画面の外へ出ていない');
        }
        await app.key('PageUp');
        line = (await caret(app)).line;
      });
      return line;
    };
    const inside = await land(0);
    const outside = await land(60);
    assert.equal(outside, X(inside, -1), `画面の外から押すと着く行が違う（中から ${inside}・外から ${outside}）`);
  });
});
