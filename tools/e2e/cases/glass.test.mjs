// すりガラス（windowGlass）の地の重なり。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   すりガラスの間は地色が半透明なので、同じ所に地を 2 回塗ると、そこだけ濃くなり、後ろが透けなくなる（R92）。
//   Electron 版は、タブの帯の空き所がタイトルバーと同じ色になる（どちらも --bar-bg を 1 回。.content の --bg は本文の欄だけ。
//   themes.css 282〜290 行、shapes.css 151 行）。2026-11-30 に Electron 版と並べて撮り、どの組でも一致した（tools/visual/glass.ps1）。
//   画面の色（OS が後ろを重ねた色）は E2E では見えないので、描いた四角を描いた順に重ねた色（selection.colors。下地は DWM の下地の単色）で比べる
//   アプリバーを無くした形（2026-12-02。docs/PARITY.md）では、タイトルバーの代わりに、一番上の段の空き所どうし（タブの帯の空き所・
//   窓の持ち場の左の掴み代・左上のトグルの右）を比べる。窓枠の本文の枠は一番上の段の下から始まる（前は、持ち場の所で枠を引っ込める地を
//   帯の地の上に重ねて塗り、二重に塗るとそこだけ色がずれた）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// 明暗の 2 つ（2026-12-21 から、テーマは Stone Light・Stone Dark だけ）
const CASES = ['light', 'dark'].map((look) => ({ look, theme: `stone-${look}` }));

describe('すりガラスの地の重なり', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '# メモ\n本文\n' } });
    await app.openMemo('メモ');
    // サイドバーを閉じて、左上のトグルの右（左の持ち場の所の帯）も比べる
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => s.sidebar?.shown === false, { message: 'サイドバーが閉じない（前提）' });
  });
  after(() => app?.kill());

  for (const c of CASES) {
    it(`（jade-rs）${c.look}: 一番上の段の空き所は、タブの帯・窓の持ち場の左・トグルの右のどこも同じ色（地を二重に塗らない）`, async () => {
      await app.setPrefs({ appearance: c.look, windowGlass: true });
      await app.waitFor((s) => s.theme === c.theme, { message: 'テーマが変わる' });
      await app.send('frame');
      const zone = await app.target('#win-zone');
      const toggle = await app.target('#rail-sidebar');
      const strip = await app.target('#tab-strip-l');
      const main = await app.target('#main');
      // 窓の持ち場の左の掴み代・トグルの右・タブの並びの右の、＋ ボタンより先の空き所（どれも段の上の方。窓枠の線より上）
      const gripPt = [zone.x - 20, 4];
      const cornerPt = [toggle.x + toggle.w + 3, 4];
      const stripPt = [Math.max(strip.x + strip.w + 80, main.x + main.w * 0.5), 4];
      // 後ろが黒のときと白のとき（地を重ねた数が違うと、どちらかで色がずれる）
      for (const base of [[0, 0, 0], [255, 255, 255]]) {
        const [tab, grip, corner] = await app.area('selection', 'colors', { points: [stripPt, gripPt, cornerPt], base });
        for (const [name, c] of [['窓の持ち場の左', grip], ['トグルの右', corner]]) {
          const d = Math.max(...c.map((v, i) => Math.abs(v - tab[i])));
          assert.ok(d <= X(2, -1), `後ろが ${base}: ${name} ${c} がタブの帯 ${tab} と違う（差 ${d}）`);
        }
      }
    });

    // 紙の下に窓の地を敷いたら、半透明の地が 2 枚重なって、紙がほとんど透けなくなった（2026-12-22 のレビュー）
    it(`（jade-rs）${c.look}: 本文の紙は、紙の地 1 枚ぶんの濃さで透ける`, async () => {
      await app.setPrefs({ appearance: c.look, windowGlass: true });
      await app.waitFor((s) => s.theme === c.theme, { message: 'テーマが変わる' });
      await app.send('frame');
      const paper = await app.target('#page-sb');
      const at = await app.pixels({ x: paper.x + paper.w / 2, y: paper.y + paper.h * 0.6, w: 4, h: 4 });
      const alpha = parseInt(at.at(1, 1).slice(7, 9), 16);
      // 紙の地（theme_table.rs の GLASS_THEMES の bg）の不透明度は、Light が d1、Dark が db
      assert.ok(alpha <= 0xe0, `紙の不透明度が ${alpha.toString(16)}（2 枚重なっている）`);
    });
  }
});
