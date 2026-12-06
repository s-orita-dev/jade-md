// 運んでいる間に出す札（タブ・お気に入り）の字の色・字体・大きさ。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   2.0.0 で、暗いテーマで札の字が黒く潰れていた（札は GPUI がアプリの根の外で描くので、根の字の色・字体・大きさを受け継がない）。
//   Electron 版のタブの札は、ブラウザーが作るタブそのものの写しで、字はタブと同じ色（style.css 375 行・nav.js 444 行）。
//   お気に入りの札は jade-rs だけの物なので、タブの札に合わせる。
//   押す・動かす（ボタンを押したまま）で運び始め、離す前に、マウスの近くに描いた字（app.painted の glyphs）を読む
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';

// テーマの --text（themes.css 42・109・143 行。dark は jade-rs で Slate の字に上書き: apps/jade-gpui/themes/overrides.css）
const THEMES = { dark: '#edebe6', 'solarized-osaka': '#9fabad' };
const TITLE = '運ぶ札';
const center = (b) => [b.x + b.w / 2, b.y + b.h / 2];

// name を押して、本文の下の方（字の無い所）まで運び、マウスの近くの字を返す。最後に、押した所へ戻して離す。
//   GPUI は Escape では運ぶのをやめず、離したときだけやめる（vendor/gpui/src/window.rs 3770 行あたり）。本文の上で離すと、
//   タブは落とす先の面（分割していなければ左右の半分。panes.rs の DropZone）が働いて分割になるので、押した所で離す
//   （タブは自分の上、お気に入りは自分の行の上に落とすので、並びは変わらない）
async function ghostGlyphs(app, name) {
  const [x, y] = center(await app.target(name));
  const main = await app.target('#main');
  const [tx, ty] = [main.x + main.w / 2, main.y + main.h - 120];
  await app.mouse('move', x, y);
  await app.mouse('down', x, y);
  // GPUI は、押したまま少し動かすと運び始める
  await app.mouse('move', x + 8, y + 8);
  await app.mouse('move', tx, ty);
  await app.send('frame');
  const p = await app.painted({ x: tx - 200, y: ty - 60, w: 400, h: 120 });
  await app.mouse('move', x, y);
  await app.mouse('up', x, y);
  await app.send('frame');
  // ペインの数（palette.test.mjs と同じ口）。押した所で離したので、分割にならない
  assert.equal(await app.area('palette', 'panes'), 1, '離した後に、ペインが分割された');
  return p.glyphs.filter((g) => g.font);
}
const uniq = (list) => [...new Set(list)];

for (const [theme, text] of Object.entries(THEMES)) {
  describe(`運ぶ札の字（${theme}）`, () => {
    let app;
    before(async () => {
      app = await App.launch({
        files: { [`ノート/${TITLE}.md`]: `# ${TITLE}\n`, 'ノート/b.md': '# b\n' },
        prefs: { theme, windowGlass: false },
        uiState: { showPanel: false, favorites: [`vault/ノート/${TITLE}.md`] },
      });
      await app.openMemo(TITLE);
      await app.waitFor((s) => s.sidebar?.favorites.length === 1, { message: 'お気に入りの欄に出ません' });
    });
    after(() => app?.kill());

    it(`（jade-rs）タブを運ぶ札の字は、テーマの字の色（${text}）で、タブと同じ字体・大きさ`, async () => {
      const tab = (await app.painted('#tab-l-0')).glyphs.filter((g) => g.font);
      assert.ok(tab.length >= TITLE.length, 'タブの字がありません');
      const g = await ghostGlyphs(app, '#tab-l-0');
      assert.equal(g.length, TITLE.length, `札の字の数が ${TITLE.length} でない（${g.length}）`);
      assert.deepEqual(uniq(g.map((x) => x.color)), [`${text}ff`], '札の字の色');
      assert.deepEqual(uniq(g.map((x) => `${x.font.family} ${x.font.size}`)), uniq(tab.map((x) => `${x.font.family} ${x.font.size}`)), '札の字体・大きさがタブと違う');
    });

    it(`（jade-rs）お気に入りを運ぶ札の字は、テーマの字の色（${text}）で、タブの札と同じ字体・大きさ`, async () => {
      const tab = (await app.painted('#tab-l-0')).glyphs.filter((g) => g.font);
      const row = (await app.elements('fav-')).find((e) => /^fav-\d+$/.test(e.id) && e.visible);
      assert.ok(row, 'お気に入りの行がありません');
      const g = await ghostGlyphs(app, `#${row.id}`);
      assert.equal(g.length, TITLE.length, `札の字の数が ${TITLE.length} でない（${g.length}）`);
      assert.deepEqual(uniq(g.map((x) => x.color)), [`${text}ff`], '札の字の色');
      assert.deepEqual(uniq(g.map((x) => `${x.font.family} ${x.font.size}`)), uniq(tab.map((x) => `${x.font.family} ${x.font.size}`)), '札の字体・大きさがタブと違う');
    });
  });
}
