// 真ん中・右に寄せた列のセルでも、押した字の所にカーソルが入り、リンクは字の上で押せる。
//   GPUI の TextLayout は、字を寄せて描くのに、位置の計算（押した点 → 字、字 → 点）では寄せを見ていなかった。押した所と違う字の前に
//   入り、リンクは字の無い左の空きで反応し、コードの地が字の左にずれた（2026-12-26、操作の検査で見つけた）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

const DOC = ['前', '', '| 左の列はここ | とても長い見出しの真ん中 | とても長い見出しの右の列 |', '|---|:-:|--:|', '| あいうえお | かきくけこ | さしすせそ |', '| a | [[先]] | `xyz` |', '', '後', ''].join('\n');

// 描いた字 ch の枠（本文の欄の中）
async function glyph(app, ch) {
  const g = (await app.painted('#pane-l')).glyphs.find((x) => x.font?.text === ch);
  assert.ok(g, `「${ch}」が描かれていない`);
  const [x, y, w, h] = g.bounds;
  return { x, y, w, h };
}
async function open(app) {
  await app.resize(1100, 800);
  await app.openMemo('メモ');
  await app.select(DOC.length);
  await app.send('frame');
}

describe('寄せた列のセルの、押した位置', () => {
  for (const [name, ch, want] of [['左', 'う', 'あい*うえお'], ['真ん中', 'く', 'かき*くけこ'], ['右', 'す', 'さし*すせそ']]) {
    it(`（jade-rs）${name}に寄せた列: 字の左半分を押すと、その字の前にカーソルが入る`, () =>
      withApp({ files: { 'メモ.md': DOC } }, async (app) => {
        await open(app);
        const g = await glyph(app, ch);
        await app.clickAt(g.x + 2, g.y + g.h / 2);
        await app.waitFor((s) => s.editing.cell?.focused, { message: 'セルの入力欄が開きません' });
        await app.type('*');
        await app.key('Enter');
        await app.waitFor((s) => s.doc.text.includes('*'), { message: 'セルの値が本文に入りません' });
        const line = (await app.doc()).split('\n')[4];
        assert.ok(line.includes(X(want)), line);
      }));
  }

  it('（jade-rs）真ん中に寄せた列のリンクは、字の上を押すと開く', () =>
    withApp({ files: { 'メモ.md': DOC, '先.md': 'リンク先\n' } }, async (app) => {
      await open(app);
      const g = await glyph(app, '先');
      await app.clickAt(g.x + g.w / 2, g.y + g.h / 2);
      await app.waitFor((s) => s.tabs.some((t) => t.active && t.file.endsWith(X('先.md'))), { message: 'リンク先が開きません' });
    }));

  it('（jade-rs）右に寄せた列のコードの地は、字の後ろにある', () =>
    withApp({ files: { 'メモ.md': DOC } }, async (app) => {
      await open(app);
      const [a, b] = [await glyph(app, 'x'), await glyph(app, 'z')];
      const p = await app.painted('#pane-l');
      const under = p.quads.some((q) => {
        const [x, y, w, h] = q.bounds;
        return x <= a.x && x + w >= b.x + b.w && x > a.x - 12 && x + w < b.x + b.w + 12 && y <= a.y && y + h >= a.y + a.h;
      });
      assert.equal(under, X(true), JSON.stringify({ a, b }));
    }));

  for (const [name, ch, next] of [['真ん中', 'か', 'け'], ['右', 'さ', 'せ']]) {
    it(`（jade-rs）${name}に寄せた列: 編集に入っても、字の横の位置が動かない（↓↑・選択の塗りも寄せた字に合う）`, () =>
      withApp({ files: { 'メモ.md': DOC } }, async (app) => {
        await open(app);
        const before = await glyph(app, ch);
        const end = await glyph(app, next);
        await app.clickAt(before.x + 2, before.y + before.h / 2);
        await app.waitFor((st) => st.editing.cell?.focused, { message: 'セルの入力欄が開きません' });
        const after = await glyph(app, ch);
        assert.ok(Math.abs(after.x - before.x) < X(1), `編集に入ると ${before.x} から ${after.x} へ動いた`);
        // 入力欄の中を押しても、押した字の前に入る
        await app.clickAt(end.x + 2, end.y + end.h / 2);
        await app.type('*');
        await app.key('Enter');
        const line = (await app.waitFor((st) => st.doc.text.includes('*'), { message: 'セルの値が本文に入りません' }).then(() => app.doc())).split('\n')[4];
        assert.ok(line.includes(X('*' + next)), line);
      }));
  }

  it('（jade-rs）セルの中の <br> は改行して見せ、コードの中の <br> はそのまま見せる', () =>
    withApp({ files: { 'メモ.md': '| 列 |\n|---|\n| あ<br>い<BR />う |\n| `<br>` |\n\n後\n' } }, async (app) => {
      await app.openMemo('メモ');
      await app.select(48);
      await app.send('frame');
      const [a, i, u] = [await glyph(app, 'あ'), await glyph(app, 'い'), await glyph(app, 'う')];
      assert.ok(i.y > a.y + 10 && u.y > i.y + 10, X(`段に分かれていない: ${a.y}・${i.y}・${u.y}`));
      const lt = (await app.painted('#pane-l')).glyphs.filter((x) => x.font?.text === '<');
      assert.equal(lt.length, 1, '「<」は、コードの中の 1 つだけ');
    }));
});
