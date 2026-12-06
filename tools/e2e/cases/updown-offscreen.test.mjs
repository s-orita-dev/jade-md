// （jade-rs）↑↓ で、見える所の外にある折り返した段落へ入るときも、1 つ隣の見た目の段（折り返した段）へ、同じ横の位置で動く。
//   前は、隣の行を描いていない（見える所の外）と、論理行の同じ列へ動いたので、上の外の段落へ ↑ で入ると、段落の最後の段ではなく
//   頭の段へ飛んだ（2026-12-04 の直しの途中の控え）。CodeMirror 6 は moveVertically で、隣の見た目の段へ動く
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

// 窓 1200×760 で 10 段ほどに折り返す段落
const PARA = 'あいうえおかきくけこさしすせそたちつてと'.repeat(25);
const SHORT = Array.from({ length: 30 }, (_, i) => `短い行 ${i}`);
const ASCII = 'abcdefghijklmnopqrst';
const DOC = `# 段落\n${SHORT.join('\n')}\n${ASCII}\n${PARA}\n次の行\n${SHORT.join('\n')}\n`;
const FILES = { '段落.md': DOC };
const P0 = DOC.indexOf(PARA);
const P1 = P0 + PARA.length;

async function editing(app) {
  await app.send('frame');
  return (await app.state()).editing;
}

// 本文の行（頭の字）が、見える所の上の端から dy の所に来るまで送る
async function putRowAt(app, text, dy, edge) {
  for (let n = 0; n < 20; n++) {
    const e = await editing(app);
    const row = e.lines.find((l) => l.text === text);
    assert.ok(row, `「${text}」の行を描いていない`);
    const at = edge === 'top' ? row.rect[1] - e.viewport_y[0] : row.rect[1] + row.rect[3] - e.viewport_y[1];
    if (Math.abs(at - dy) < 0.5) return e;
    const [w, h] = (await app.state()).viewport;
    await app.send('scroll', { x: w / 2, y: h / 2, dx: 0, dy: -(at - dy) });
  }
  throw new Error(`「${text}」の行を置けない`);
}

describe('（jade-rs）見える所の外の、折り返した段落への ↑↓', () => {
  it('（jade-rs）段落の尻が見える所の上の端のすぐ上にあるとき、次の行から ↑ で、段落の最後の段へ動く', () =>
    withApp({ files: FILES }, async (app) => {
      await app.resize(1200, 760);
      await app.openMemo('段落');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.select(DOC.indexOf('次の行'));
      // 「次の行」を見える所の一番上に置く（段落の全部が、上の端の外）
      await putRowAt(app, '次の行', 0, 'top');
      const before = await app.point(DOC.indexOf('次の行'));
      await app.key('ArrowUp');
      const e = await editing(app);
      const head = e.selections[0][1];
      // 最後の段の頭（行の頭と同じ横の位置）。最後の段は 1 段に入る字の数（窓 1200 で 50 字ほど）より短い
      assert.ok(head > P1 - X(60, -1) && head <= P1, `段落の最後の段へ動かない: ${head}（段落は ${P0}〜${P1}）`);
      const p = await app.point(head);
      assert.ok(p && Math.abs(p.x - before.x) <= 2, `横の位置が変わった: ${before.x} → ${p?.x}`);
      // カーソルは見える所に入る（CodeMirror と同じく、上へ 5px の余白を取って送る）
      assert.ok(p.y >= e.viewport_y[0] - 0.5, `カーソルが見える所の上の外: ${p.y} < ${e.viewport_y[0]}`);
    }));

  it('（jade-rs）段落の頭が見える所の下の端のすぐ下にあるとき、前の行から ↓ で、段落の最初の段の同じ横の位置へ動く', () =>
    withApp({ files: FILES }, async (app) => {
      await app.resize(1200, 760);
      await app.openMemo('段落');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      const at = DOC.indexOf(ASCII) + ASCII.length;
      await app.select(at);
      // 半角の行の尻を、見える所の一番下に置く（段落の全部が、下の端の外）
      await putRowAt(app, ASCII, 0, 'bottom');
      const before = await app.point(at);
      await app.key('ArrowDown');
      const e = await editing(app);
      const head = e.selections[0][1];
      assert.ok(head >= P0 && head < P0 + X(60, 0), `段落の最初の段へ動かない: ${head}（段落は ${P0}〜${P1}）`);
      const p = await app.point(head);
      // 全角の字は半角の 2 倍ほどの幅なので、列で動くと横の位置が大きくずれる。見た目の位置で動けば、字の幅の半分ほどしかずれない
      assert.ok(p && Math.abs(p.x - before.x) <= 10, `横の位置が変わった: ${before.x} → ${p?.x}（${head - P0} 字目）`);
    }));
});

// （jade-rs）表・コードブロック・見出し・折り返した段落の混じるメモで、見える所の上の端で ↑ を押し続けても、隣の行を描くための
//   その場の描き直しは、たまにしか起きない。上の端のカーソルの行の上の余白（表の行・コードの行・見出し）が 5px の余白より広いと、
//   隣の行は見える所の外で描かれない。前は押すたびにその場で描き直し、83% の ↑ が 1 回の描画ぶん重かった（1 回 1.5ms → 3.0ms。
//   レビュー。2026-12-06）。その場で描いた行の配置を、続けて押す ↑↓ に使い回す
describe('（jade-rs）上の端で ↑ を押し続けたときの、その場の描き直し', () => {
  const FENCE = '```';
  const MIXED_PARA = 'あいうえおかきくけこさしすせそ abc def ghi たちつてと'.repeat(12);
  const parts = ['# 混ぜた'];
  for (let k = 0; k < 12; k++) {
    parts.push(`短い ${k}-1`, MIXED_PARA, `短い ${k}-2`, '| 列 | 値 |', '| --- | --- |');
    for (let r = 0; r < 12; r++) parts.push(`| あ${r} | ${r} |`);
    parts.push(`短い ${k}-3`, `${FENCE}js`, 'const a = 1;', 'const bb = 22;', FENCE, `- 箇条 ${k}`, `## 見出し ${k}`, '');
  }
  const MIXED = parts.join('\n') + '\n';

  it('（jade-rs）表・コード・見出しの混じるメモで上の端から ↑ を押し続けても、その場で描き直すのは 4 回に 1 回より少ない', () =>
    withApp({ files: { '混ぜた.md': MIXED } }, async (app) => {
      await app.resize(1200, 760);
      await app.openMemo('混ぜた');
      await app.waitFor((s) => s.editing?.lines.length > 2, { message: 'メモが開きません' });
      await app.key('Ctrl+End');
      await app.send('frame');
      // 1 回の ↑ で描いたコマの数（いちばん少ない数より多ければ、その場で描き直した）
      const counts = [];
      let last = MIXED.length;
      for (let i = 0; i < 240; i++) {
        const f0 = (await app.state()).frames;
        await app.key('ArrowUp');
        const s = await app.state();
        counts.push(s.frames - f0);
        last = s.editing.selections[0][1];
      }
      // 初めの 1 画面ぶん（見える所の中を上る）は数えない
      const tail = counts.slice(40);
      const base = Math.min(...tail);
      const extra = tail.filter((n) => n > base).length;
      assert.ok(last < MIXED.length / 2, `上へ動かない（${last}）`);
      assert.ok(extra / tail.length < X(0.25, 0), `その場の描き直しが多い: ${extra} / ${tail.length} 回`);
    }));
});
