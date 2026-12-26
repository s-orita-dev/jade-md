// （jade-rs）浮く物（メニュー・選択欄の一覧・箱）の作りと位置、スクロールする欄の中身の幅（2026-12-22 に、設定の画面を実機で見て見つけた）。
//   ・浮く物は、角丸 12px・枠の線・浮く物の地（--panel）。中の行は角丸 8px（shape.rs の menu_box・menu_row）
//   ・選択欄の一覧は、欄の左右の端とそろう
//   ・スクロールする欄の中身の幅は、マウスを動かしても変わらない（バーは、乗せている間だけ中身の上に重ねる。scrollbar.rs）
import assert from 'node:assert/strict';
import { describe, it, withApp, waitUntil, X } from '../lib.mjs';

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><rect width="200" height="120" fill="#3a7"/></svg>';
const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n![絵](絵.svg)\n\n後\n';
const near = (a, b, e = 1) => Math.abs(a - b) <= e;
const radius = (q) => Math.max(...q.corner_radii);
const lined = (q) => q.border_widths.some((w) => w > 0) && !!q.border_color && !q.border_color.endsWith('00');

const openSettings = async (app) => {
  await app.key('Ctrl+,');
  await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
};

// 設定の選択欄 key を、本文の見える所まで送って、その名前を返す
async function reveal(app, key) {
  for (let i = 0; i < 30; i++) {
    const [name, b] = Object.entries((await app.state()).targets).find(([t]) => t.startsWith(`select:${key}:`));
    const body = await app.target('#set-body');
    if (b[1] >= body.y && b[1] + b[3] <= body.y + body.h) return name;
    await app.scroll('#set-body', 120);
    await app.send('frame');
  }
  throw new Error(`選択欄 ${key} が見える所に来ない`);
}

// 行 row を含む浮く箱（行より大きい、いちばん小さい不透明な地）と、マウスを乗せた行の地を見る。違う所を返す
async function floatProblems(app, name, row) {
  const r = await app.target(row);
  await app.hover(r.x + r.w / 2, r.y + r.h / 2);
  await app.send('frame');
  const { quads } = await app.painted({ x: 0, y: 0, w: 4000, h: 4000 });
  const panel = (await app.state()).look.colors.panel;
  const holds = ([x, y, w, h]) => x <= r.x + 1 && y <= r.y + 1 && x + w >= r.x + r.w - 1 && y + h >= r.y + r.h - 1;
  const isRow = ([x, y, w, h]) => near(x, r.x, 1.5) && near(y, r.y, 1.5) && near(w, r.w, 2) && near(h, r.h, 2);
  const box = quads.filter((q) => q.background && holds(q.bounds) && !isRow(q.bounds)).sort((a, b) => a.bounds[2] * a.bounds[3] - b.bounds[2] * b.bounds[3])[0];
  const on = quads.filter((q) => q.background && !q.background.endsWith('00') && isRow(q.bounds)).at(-1);
  assert.ok(box, `${name}: 箱の地が無い`);
  const out = [];
  if (!near(radius(box), X(12, 0))) out.push(`${name}: 箱の角丸が ${radius(box)}px`);
  if (box.background !== panel) out.push(`${name}: 箱の地が ${box.background}（浮く物の地は ${panel}）`);
  if (!quads.some((q) => lined(q) && q.bounds.every((v, i) => near(v, box.bounds[i])))) out.push(`${name}: 箱の枠の線が無い`);
  if (!on) out.push(`${name}: マウスを乗せた行に地が無い`);
  else if (!near(radius(on), X(8, 0))) out.push(`${name}: 行の角丸が ${radius(on)}px`);
  return out;
}

describe('（jade-rs）浮く物の作り', () => {
  it('（jade-rs）選択欄の一覧・表のメニュー・画像のメニュー・拡大表示のメニューは、角丸 12px の枠のある箱で、行は 8px', () =>
    withApp({ files: { 'メモ.md': DOC, '絵.svg': SVG }, prefs: { appearance: 'dark', windowGlass: false } }, async (app) => {
      const problems = [];
      await openSettings(app);
      await app.click('select:md-scheme:テーマの色');
      problems.push(...(await floatProblems(app, '選択欄の一覧', 'choice:md-scheme:Dusk')));
      await app.key('Escape');
      await app.key('Escape');
      await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });

      await app.openMemo('メモ');
      await app.select(DOC.length);
      await app.send('frame');
      const cells = (await app.state()).editing.cells;
      const c = cells[Object.keys(cells).at(-1)];
      await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
      problems.push(...(await floatProblems(app, '表のメニュー', '#table-menu-0')));
      // 外（サイドバーの下の空き）を押して閉じる（Esc で閉じることは menu-escape.test.mjs が見る）
      await app.clickAt(140, 700);
      await waitUntil(async () => !(await app.shown('#table-menu-0')), { message: '表のメニューが閉じません' });

      const image = `#image-${Buffer.byteLength(DOC.slice(0, DOC.indexOf('![')))}`;
      await app.rightClick(image);
      problems.push(...(await floatProblems(app, '画像のメニュー', '#image-menu-9')));
      await app.clickAt(140, 700);
      await waitUntil(async () => !(await app.shown('#image-menu-9')), { message: '画像のメニューが閉じません' });
      await app.click(image, { clicks: 2 });
      await app.rightClick('#lightbox-stage');
      problems.push(...(await floatProblems(app, '拡大表示のメニュー', '#lightbox-menu-0')));
      assert.deepEqual(problems, []);
    }));

  it('（jade-rs）選択欄の一覧は、欄の左右の端とそろい、欄のすぐ下に出る', () =>
    withApp({ files: { 'メモ.md': 'x\n' } }, async (app) => {
      await openSettings(app);
      const problems = [];
      for (const key of ['appearance', 'md-scheme', 'uiFont']) {
        const name = await reveal(app, key);
        const face = await app.target(name);
        await app.click(name);
        const list = await app.target('#set-select-box');
        // 欄の枠の線 1px の分は、測る所で違う
        const got = [list.x - face.x, list.x + list.w - (face.x + face.w)];
        if (!got.every((d) => near(d, X(0, 9), 1.5))) problems.push(`${key}: 左 ${got[0].toFixed(1)}px・右 ${got[1].toFixed(1)}px ずれている`);
        const below = list.y - (face.y + face.h);
        const above = face.y - (list.y + list.h);
        if (!near(Math.max(below, above), 4, 2)) problems.push(`${key}: 欄との間が ${Math.max(below, above).toFixed(1)}px`);
        await app.key('Escape');
      }
      assert.deepEqual(problems, []);
    }));
});

describe('（jade-rs）スクロールする欄の中身の幅は、マウスを動かしても変わらない', () => {
  const many = Object.fromEntries(Array.from({ length: 80 }, (_, i) => [`メモ${String(i).padStart(2, '0')}.md`, `本文 #タグ${i}\n`]));
  // 出した直後の右の端と、欄にマウスを乗せて描き直した後の右の端を比べる
  async function shift(app, name, inner) {
    const right = async () => {
      const b = (await app.bounds(inner)).bounds;
      return b[0] + b[2];
    };
    await app.target(inner);
    const before = await right();
    const b = await app.target(inner);
    for (const dx of [0, 3]) {
      await app.hover(b.x + b.w / 2 + dx, b.y + b.h / 2);
      await app.send('frame');
    }
    const after = await right();
    return near(before, after + X(0, 5), 0.5) ? [] : [`${name}: 右の端が ${before.toFixed(1)} → ${after.toFixed(1)}`];
  }

  it('（jade-rs）設定の本文・メモの一覧・タグの欄・パレット・選択欄の一覧', () =>
    withApp({ files: many, uiState: { sideTagsOpen: true } }, async (app) => {
      const problems = [];
      problems.push(...(await shift(app, 'メモの一覧', 'row:memo:vault/メモ03.md')));
      const tag = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id) && e.visible);
      problems.push(...(await shift(app, 'タグの欄', `#${tag.id}`)));
      await app.key('Ctrl+Shift+P');
      await app.target('#quick-list');
      problems.push(...(await shift(app, 'パレット', '#quick-2')));
      await app.key('Escape');
      await openSettings(app);
      problems.push(...(await shift(app, '設定の本文', '#md-color-reset-0')));
      await app.click(await reveal(app, 'uiFont'));
      await app.target('#set-select-list');
      const choice = Object.keys((await app.state()).targets).filter((t) => t.startsWith('choice:uiFont:'))[2];
      problems.push(...(await shift(app, '選択欄の一覧', choice)));
      assert.deepEqual(problems, []);
    }));
});

// バーは行の上に重なるので、バーの上の右クリックを行が受けないようにする（scrollbar.rs の right_on_bar）。
//   メモの一覧は shape.test.mjs の「一覧のスクロールバーの右クリック」が見る
describe('（jade-rs）スクロールバーの上の右クリックは、下の行のメニューを出さない', () => {
  const files = Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`メモ${String(i).padStart(2, '0')}.md`, `本文 語 #タグ${i}\n`]));
  const favorites = Object.keys(files).map((f) => `vault/${f}`);
  it('（jade-rs）検索の結果・お気に入り・タグの欄で、行の上なら出て、バーの上なら出ない', () =>
    withApp({ files, uiState: { favorites: favorites.slice(0, 4), sideTagsOpen: true } }, async (app) => {
      const menus = async () => Object.keys((await app.state()).targets).filter((t) => t.startsWith('menu:')).map((t) => t.slice(5));
      const rowMenu = (list) => list.some((t) => /メモを削除|タグの名前を変える/.test(t));
      const problems = [];
      const check = async (name, box, row) => {
        const b = await app.target(box);
        const r = await app.target(row);
        const y = r.y + r.h / 2;
        // 行の真ん中と、バーの溝（欄の右の端から 5px）
        for (const [where, x, want] of [['行', r.x + r.w / 2, true], ['バー', b.x + b.w - 5, false]]) {
          await app.hover(x, y);
          await app.send('frame');
          await app.clickAt(x, y, { button: 'right' });
          await app.send('frame');
          const got = rowMenu(await menus());
          if (got !== X(want, !want)) problems.push(`${name}の${where}: 行のメニューが${got ? '出た' : '出ない'}`);
          await app.key('Escape');
          await waitUntil(async () => !(await menus()).length, { message: 'メニューが閉じません' });
        }
      };
      await check('お気に入り', '#list-box', 'fav-row:1');
      const tag = (await app.elements('tag-')).filter((e) => /^tag-\d+$/.test(e.id) && e.visible)[1];
      await check('タグの欄', '#list-box', `#${tag.id}`);
      await app.key('Ctrl+Shift+F');
      await app.type('語');
      await app.waitFor((s) => s.search === '語', { message: '検索にならない' });
      await waitUntil(() => app.shown('row:memo:vault/メモ03.md'), { message: '検索の結果が出ない' });
      await check('検索の結果', '#side-blank', 'row:memo:vault/メモ03.md');
      assert.deepEqual(problems, []);
    }));
});
