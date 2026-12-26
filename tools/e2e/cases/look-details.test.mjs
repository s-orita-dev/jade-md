// （jade-rs）見た目の細かい所（2026-12-22 に、ホームページの絵を撮って見つけた）。
//   ・塗った箱・ボタンの上の印と字は、地と見分けられる（Stone Dark の強調色はほぼ白なので、白い印が見えなかった）
//   ・検索・絞り込みの行は、ふつうの一覧の行と同じ角丸で、ステータスの印と題の高さがそろう
//   ・入力欄の枠は 1 本（枠のある入力欄を、枠のある箱で包まない）
import assert from 'node:assert/strict';
import { describe, it, withApp, waitUntil, X } from '../lib.mjs';

const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const lum = (h) => {
  const [r, g, b] = rgb(h).map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a, b) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
const inside = (b, [x, y, w, h], e = 1) => b[0] >= x - e && b[1] >= y - e && b[0] + b[2] <= x + w + e && b[1] + b[3] <= y + h + e;
const mid = (b) => b[1] + b[3] / 2;
const solid = (c) => !!c && c.endsWith('ff');
// 4 辺に線のある四角（行の下の区切りの線などは数えない）
const lined = (q) => q.border_widths.every((w) => w > 0) && !!q.border_color && !q.border_color.endsWith('00');
const all = (app) => app.painted({ x: 0, y: 0, w: 4000, h: 4000 });

for (const look of ['light', 'dark']) {
  describe(`（jade-rs）塗った物の上の印と字（${look}）`, () => {
    it('（jade-rs）チェックの印と、危険のボタンの字は、地との比が 3:1 以上', () =>
      withApp({ files: { 'ノート/メモ.md': '- [x] 済んだもの\n- [ ] まだ\n\n後\n' }, prefs: { appearance: look, windowGlass: false } }, async (app) => {
        const problems = [];
        // 範囲 b の中の、塗った四角（大きさは size で選ぶ）と、その中の印・字の比
        const check = async (name, b, size) => {
          const { quads, glyphs } = await all(app);
          const fill = quads.filter((q) => solid(q.background) && inside(q.bounds, b) && size(q.bounds)).at(-1);
          assert.ok(fill, `${name}: 塗った四角が無い`);
          const marks = glyphs.filter((g) => inside(g.bounds, fill.bounds) && g.order >= fill.order && !g.color.endsWith('00'));
          assert.ok(marks.length, `${name}: 印・字が無い`);
          const ratio = Math.min(...marks.map((g) => contrast(g.color, fill.background)));
          if (ratio < X(3, 30)) problems.push(`${name}: ${ratio.toFixed(2)}:1（地 ${fill.background}・字 ${marks[0].color}）`);
        };
        const box = (b) => [b.x, b.y, b.w, b.h];
        await app.openMemo('メモ');
        await app.select(24);
        await app.mouse('move', 700, 700);
        await app.send('frame');
        const ln = await app.target('#ln-0');
        const task = () => check('チェックリストの印', [ln.x - 40, ln.y, ln.w + 40, ln.h], (b) => b[2] < 20 && b[2] > 8 && Math.abs(b[2] - b[3]) < 2);
        await task();
        // 書式の色で、箱の色（リスト・タグ）を明るい色・暗い色に変えても見える
        for (const accent of ['#ffe08a', '#1a2a6c']) {
          await app.setPrefs({ mdColors: { [`stone-${look}`]: { accent } } });
          await app.send('frame');
          await task();
        }
        await app.setPrefs({ mdColors: {} });

        // オンのチェックボックスの見本にする（既定はオフ）
        await app.setPrefs({ pageFit: true });
        await app.key('Ctrl+,');
        await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
        await app.click('#set-page-1');
        await app.send('frame');
        await check('設定のチェックボックス', box(await app.target('#pageFit')), (b) => Math.abs(b[2] - 16) < 1);
        await app.key('Escape');
        await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });

        await app.rightClick('row:dir:vault/ノート');
        await app.click('menu:フォルダを削除');
        const del = await app.target('ask:削除する');
        await app.mouse('move', 640, 780);
        await app.send('frame');
        await check('危険のボタン', [del.x - 2, del.y - 2, del.w + 4, del.h + 4], (b) => b[2] > 40);
        await app.key('Escape');
        assert.deepEqual(problems, []);
      }));
  });
}

describe('（jade-rs）検索・絞り込みの行', () => {
  it('（jade-rs）選んだ行の角丸と、ステータスの印と題の高さの差は、ふつうの一覧の行と同じ', () =>
    withApp({ files: { 'a/漢字題.md': '---\nstatus: active\n---\n本文 #印\n', 'a/漢字二.md': '---\nstatus: on-hold\n---\n本文 #印\n' } }, async (app) => {
      await app.openMemo('漢字題');
      const row = 'row:memo:vault/a/漢字題.md';
      const read = async () => {
        await app.mouse('move', 700, 700);
        await app.send('frame');
        const r = await app.target(row);
        const { quads, glyphs } = await all(app);
        const b = [r.x, r.y, r.w, r.h];
        // 選んだ行の地は半透明（選んだ行の色は、下の地に重ねる色）
        const bg = quads.filter((q) => q.background && !q.background.endsWith('00') && inside(q.bounds, b, 1.5) && q.bounds[3] >= r.h - 3).at(-1);
        assert.ok(bg, '選んだ行の地が無い');
        const title = glyphs.find((g) => g.font?.text === '漢' && inside(g.bounds, b));
        const icon = glyphs.filter((g) => !g.font?.text && inside(g.bounds, b)).sort((p, q) => p.bounds[0] - q.bounds[0])[0];
        assert.ok(title && icon, '題かステータスの印が無い');
        return { radius: Math.max(...bg.corner_radii), dy: mid(icon.bounds) - mid(title.bounds) };
      };
      const list = await read();
      const problems = [];
      for (const query of ['tag:印', '本文']) {
        await app.key('Ctrl+Shift+F');
        await app.key('Ctrl+A');
        await app.type(query);
        await app.waitFor((s) => s.search === query, { message: `「${query}」で絞り込まない` });
        await waitUntil(() => app.shown(row), { message: '行が出ない' });
        const got = await read();
        if (Math.abs(got.radius - X(list.radius, 0)) > 0.5) problems.push(`${query}: 角丸 ${got.radius}px（一覧は ${list.radius}px）`);
        if (Math.abs(got.dy - X(list.dy, 9)) > 1.5) problems.push(`${query}: 印と題の高さの差 ${got.dy.toFixed(1)}px（一覧は ${list.dy.toFixed(1)}px）`);
      }
      assert.deepEqual(problems, []);
    }));
});

describe('（jade-rs）入力欄の枠', () => {
  it('（jade-rs）変数を入れてコピー・名前の変更・設定の入力欄は、枠が 1 本', () =>
    withApp({ files: { 'メモ.md': '```\nab {{host=qzx}}\n```\n\n後\n' } }, async (app) => {
      const problems = [];
      // 字 word を囲む、枠の線のある四角の数（入力欄の高さまでの物。同じ枠を辺ごとに描いた物は 1 つと数える）
      const check = async (name, word) => {
        await app.send('frame');
        const { quads, glyphs } = await all(app);
        // 同じ字が見本などにも出るので、いちばん多く囲まれた物を見る
        const count = (g) => new Set(quads.filter((q) => lined(q) && q.bounds[3] < 60 && inside(g.bounds, q.bounds)).map((q) => q.bounds.map(Math.round).join())).size;
        const n = Math.max(0, ...glyphs.filter((x) => x.font?.text === word).map(count));
        if (n !== X(1, 0)) problems.push(`${name}: 枠が ${n} 本`);
      };
      await app.openMemo('メモ');
      const copy = (await app.elements('code-copy')).find((e) => e.visible);
      await app.click(`#${copy.id}`);
      await app.target('#vars-dialog');
      await check('変数を入れてコピー', 'q');
      await app.key('Escape');
      await app.command('このメモの名前を変更');
      await app.type('ZQ');
      await check('名前の変更', 'Q');
      await app.key('Escape');
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
      await app.click('#set-page-5');
      await app.target('#set-body');
      await check('設定の文字の欄', '\\');
      await app.click('#set-page-1');
      await check('設定の数の欄', '6');
      assert.deepEqual(problems, []);
    }));
});
