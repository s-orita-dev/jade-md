// Electron 版の test/e2e/shape.test.js のうち、形（窓枠・ブロック・帳面）に縛られない検査を書き起こしたもの。
//   形を角丸の 1 つにしたとき（2026-12-21）にファイルごと消し、形と関係の無い検査もいっしょに消えていた。
//   2026-12-22 に、明暗の 2 つ（Stone Light・Stone Dark）で回す形に写して戻した（前の版は 9aef71a3 の tools/e2e/cases/shape.test.mjs）。
//   Electron 版の題に「形」「${shapeKey}」が残るのは、突き合わせの表（docs/parity-e2e.tsv）と題をそろえるため。
//   ここの shapeKey は、形ではなく明暗（light・dark）
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const LOOKS = ['light', 'dark'];
// 情報パネルを開いて始める（ケースの uiState が勝つ）
const launch = (opts = {}) => App.launch({ ...opts, uiState: { showPanel: true, sideStatusOpen: true, sideTagsOpen: true, ...opts.uiState } });
// 明暗を変えて、色が変わるまで待つ（app/e2e/areas/look.rs の set_appearance）
const setLook = async (app, k) => {
  await app.area('look', 'set_appearance', { key: k });
  await app.waitFor((s) => s.look.theme === `stone-${k}`, { message: `${k} にならない` });
};
// 明暗の 2 つを順に回す。終わったら dark に戻す
async function eachLook(app, fn) {
  for (const k of LOOKS) {
    await setLook(app, k);
    await fn(k);
  }
}
const colors = async (app) => (await app.state()).look.colors;
// 1 画素の論理 px（窓の倍率の逆数）
const pixelOf = async (app) => 1 / (await app.state()).scale;

// ---------- 描いた結果を読む ----------
const near = (a, b, e = 0.75) => Math.abs(a - b) <= e;
const nearBox = (b, t, e = 1.5) => Math.abs(b[0] - t.x) < e && Math.abs(b[1] - t.y) < e && Math.abs(b[2] - t.w) < e && Math.abs(b[3] - t.h) < e;
async function paint(app, name) {
  await app.target(name);
  const [x, y, w, h] = (await app.bounds(name)).bounds;
  return { t: { x, y, w, h }, p: await app.painted(name) };
}
const paintAll = (app) => app.send('painted', { x: 0, y: 0, w: 4000, h: 4000 });
const within = (b, t, e = 0.75) => b[0] >= t.x - e && b[1] >= t.y - e && b[0] + b[2] <= t.x + t.w + e && b[1] + b[3] <= t.y + t.h + e;
const inside = (p, t) => p.quads.filter((q) => within(q.bounds, t));
const glyphsIn = (p, t) => p.glyphs.filter((g) => within(g.visible, t));
const opaque = (c) => !!c && parseInt(c.slice(7, 9), 16) > 0;
const lined = (q, sides = [0, 1, 2, 3]) => opaque(q.border_color) && sides.every((i) => q.border_widths[i] > 0);
const anyLine = (q) => opaque(q.border_color) && q.border_widths.some((w) => w > 0);
const rgba = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(parseInt(h.slice(7, 9), 16) / 255);
const keyOf = (q) => JSON.stringify([q.bounds.map((v) => Math.round(v)), q.background, q.border_color, q.border_widths, q.corner_radii]);
const added = (before, after) => {
  const had = new Set(before.quads.map(keyOf));
  return after.quads.filter((q) => !had.has(keyOf(q)));
};
async function ownQuads(app, id) {
  const t = await app.target(id);
  return (await app.painted(id)).quads.filter((q) => nearBox(q.bounds, t));
}
async function ownBg(app, id) {
  const own = (await ownQuads(app, id)).filter((q) => q.background);
  return own.length ? own[own.length - 1].background : '#00000000';
}

// 状態の印（行の左端の正方形の絵）。sig は色を除いた形（大きさは 2px 刻みに丸める）
function markOf(p, t) {
  const square = (b) => Math.abs(b[2] - b[3]) < 1.2 && b[2] >= 10 && b[2] <= 24;
  const items = p.glyphs.filter((g) => !g.font?.text && square(g.bounds) && within(g.bounds, t, 1));
  if (!items.length) return null;
  const first = items.reduce((a, g) => (g.bounds[0] < a.bounds[0] ? g : a));
  return { kind: 'icon', sig: `アイコン ${Math.round(first.bounds[2] / 2) * 2}×${Math.round(first.bounds[3] / 2) * 2}`, color: first.color };
}

// 設定画面を開いて、ページを出す
const PAGES = { look: 0, editor: 1 };
async function openSettings(app, page) {
  if (!(await app.state()).settings) await app.click('#rail-settings');
  await app.waitFor((s) => s.settings, { message: '設定画面が開かない' });
  await app.click(`#set-page-${PAGES[page]}`);
}
async function closeModal(app) {
  await app.key('Escape');
  await app.waitFor((s) => !s.modal, { message: 'ダイアログが閉じない' });
}
// 取り込みの確認の画面を、ファイルを選んだことにして出す（app/e2e/areas/look.rs の import）
async function openImportOf(app, names) {
  const dir = join(app.dir, 'in');
  mkdirSync(dir, { recursive: true });
  const files = names.map((f) => join(dir, f));
  for (const f of files) writeFileSync(f, 'y\n');
  await app.area('look', 'import', { paths: files });
  await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出ない' });
}
const openImport = (app) => openImportOf(app, ['取り込み一.md', '取り込み二.md']);
async function pickImportRow(app, i) {
  const t = await app.target(`#imp-row-${i}`);
  await app.clickAt(t.x + 4, t.y + t.h / 2);
}
// 履歴に 2 つの版を残す（保存で中身が変わると残る）
async function makeHistory(app) {
  for (const n of [1, 2, 3]) {
    await app.setDoc(`# 見出し\n\n## 二つ目\n\n本文 #タグ${n === 3 ? '' : ` ${n}`}\n`, 0);
    await app.key('Ctrl+S');
    await app.waitFor((s) => s.doc && !s.doc.dirty, { message: '保存が済まない' });
  }
}
async function openHistory(app) {
  await app.command('このメモの履歴（以前の版に戻す）');
  await app.waitFor((s) => s.modal === 'history', { message: '履歴の画面が出ない' });
}

describe('状態の印の形', () => {
  const STATUSES = ['active', 'on-hold', 'done', 'dropped'];
  let app;
  before(async () => {
    app = await launch({ files: Object.fromEntries(STATUSES.map((s) => [`ノート/${s}.md`, `---\nstatus: ${s}\n---\n本文\n`])) });
    for (const s of STATUSES) await app.openMemo(s);
  });
  after(() => app?.kill());

  const toHome = async () => {
    while ((await app.state()).tabs.length) await app.key('Ctrl+W');
    await app.target('#home');
  };
  // 置き場所ごとの 4 つの状態の印の形（色を除く）。絵の線は描いた結果から読めないので、絵の名前（look.marks）を sig に足す
  const marks = async () => {
    const out = { 一覧: {}, ステータスの欄: {}, ホーム: {}, 札: {} };
    await toHome();
    const L = (await app.state()).look;
    const named = (m, s) => m && { ...m, sig: `${m.sig} ${L.marks[s]}` };
    for (const [i, s] of STATUSES.entries()) {
      const row = await paint(app, `row:memo:vault/ノート/${s}.md`);
      out.一覧[s] = named(markOf(row.p, row.t), s);
      const pane = await paint(app, `#status-${i}`);
      out.ステータスの欄[s] = named(markOf(pane.p, pane.t), s);
    }
    for (const [i, file] of L.recent.entries()) {
      const s = STATUSES.find((x) => file.endsWith(`/${x}.md`));
      if (!s || i >= 10) continue;
      const home = await paint(app, `home-row:home-recent:${i}`);
      out.ホーム[s] = named(markOf(home.p, home.t), s);
    }
    for (const s of STATUSES) {
      await app.openMemo(s);
      const chip = await paint(app, '#status-chip');
      out.札[s] = named(markOf(chip.p, chip.t), s);
    }
    return out;
  };

  it('どのテーマでも、一覧・ステータスの欄・札・ホームの印が宣言した形で、4 つの状態が形で見分けられる', async () => {
    const problems = [];
    await eachLook(app, async (look) => {
      const got = await marks();
      for (const [name, by] of Object.entries(got)) {
        if (STATUSES.some((s) => !by[s])) {
          problems.push(`${look}・${name}: 印が無い`);
          continue;
        }
        const sigs = new Set(STATUSES.map((s) => by[s].sig));
        if (sigs.size !== X(4, 1)) problems.push(`${look}・${name}: 色を除くと見分けられない状態がある（${STATUSES.map((s) => `${s}: ${by[s].sig}`).join(' / ')}）`);
      }
      // 置き場所が違っても、同じ状態は同じ形
      for (const s of STATUSES) {
        const sigs = new Set(Object.values(got).map((by) => by[s]?.sig));
        if (sigs.size !== 1) problems.push(`${look}・${s}: 置き場所で形が違う（${[...sigs].join(' / ')}）`);
      }
    });
    assert.deepEqual(problems, []);
  });
});

describe('分割表示で、操作中のペインが見分けられる', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '# a\n', 'b.md': '# b\n' } });
    await app.openMemo('a');
    await app.command('画面を右に分割');
    await waitUntil(() => app.shown('#pane-r'), { message: '分割されません' });
    if (!(await app.shown('#tab-r-0'))) await app.click('row:memo:vault/b.md');
    await waitUntil(async () => (await app.shown('#tab-l-0')) && (await app.shown('#tab-r-0')), { message: '両方のペインに選択中のタブが出ません' });
  });
  after(() => app?.kill());

  it('どのテーマ・形でも、操作中のペインと、もう一方のペインの選択中のタブの見た目が違う', async () => {
    const problems = [];
    // 選択中のタブの見た目（タブの中に描いた四角の、地・線・枠の位置）。文字の色は比べない
    const look = async (name) => {
      if (!(await app.shown(name))) return null;
      const { t, p } = await paint(app, name);
      return JSON.stringify(
        inside(p, t)
          .filter((q) => q.background || anyLine(q))
          .map((q) => [Math.round(q.bounds[0] - t.x), Math.round(q.bounds[1] - t.y), Math.round(q.bounds[2]), Math.round(q.bounds[3]), q.background, anyLine(q) ? q.border_color : null, anyLine(q) ? q.border_widths : null])
          .sort(),
      );
    };
    await app.mouse('move', 640, 700);
    await eachLook(app, async (k) => {
      const got = { active: await look('#tab-r-0'), other: await look(X('#tab-l-0', '#tab-r-0')) };
      if (!got.active || !got.other) problems.push(`${k}: 選択中のタブが両方のペインに無い`);
      else if (got.active === got.other) problems.push(`${k}: 操作中のペインと、もう一方のペインの選択中のタブが同じ見た目（${got.active}）`);
    });
    assert.deepEqual(problems, []);
  });
});

describe('形と、ほかの規則のぶつかり', () => {
  let app;
  before(async () => {
    app = await launch({
      files: {
        'ノート/保留の件.md': '---\nstatus: on-hold\n---\n本文\n',
        'ノート/表.md': '|名前|値|\n|-|-|\n|a|1|\n\n後ろ\n',
      },
    });
  });
  after(() => app?.kill());

  // フォーカスの印: 入力欄の枠の線をフォーカスの色（theme::focus_border）にする。枠を付けない入力欄は、フォーカスしても線も地も付けない
  // 細い棒の印は 3px。カーソル（2px まで）は字の色で、強調色と同じ値のことがあるので、幅で分ける
  const focusMarks = (qs, c) => qs.filter((q) => (anyLine(q) && q.border_color === c.focus) || (q.background === c.accent && q.bounds[2] >= 2.5 && q.bounds[2] <= 3.5));
  const focusCase = async (shapeKey) => {
    await setLook(app, shapeKey);
    await app.openMemo('表');
    await app.click('title');
    await app.waitFor((s) => s.focus === 'other', { message: 'タイトル欄にフォーカスが入らない' });
    const c = await colors(app);
    const title = await paint(app, 'title');
    const qs = inside(title.p, title.t);
    assert.deepEqual(focusMarks(qs, c).length, X(0, 1), 'タイトル欄にフォーカスの印が付く');
    assert.equal(qs.some((q) => q.background && q.bounds[2] > 4), false, 'タイトル欄に地が塗られた');
    // カーソルを表の外（末尾）へ出すと、罫線付きの表になり、セルを押して編集できる
    const text = (await app.state()).doc.text;
    await app.setDoc(text, text.length);
    const pane = await paint(app, '#pane-l');
    const titleBox = await app.target('title');
    // 表は箱で囲まず、行の間の線だけなので、見出しの行の要素の枠で見る
    const head = (await app.elements('jade-table-row-')).filter((e) => e.visible && e.bounds[1] > titleBox.y + titleBox.h).sort((a, b) => a.bounds[1] - b.bounds[1])[0];
    assert.ok(head, '表が罫線付きで描かれない');
    const rb = { x: head.bounds[0], y: head.bounds[1] + head.bounds[3], w: head.bounds[2], h: head.bounds[3] };
    const cellGlyph = glyphsIn(pane.p, rb).filter((g) => opaque(g.color)).sort((a, b) => b.bounds[0] - a.bounds[0])[0];
    assert.ok(cellGlyph, '表が罫線付きで描かれない');
    const before = await paintAll(app);
    await app.clickAt(cellGlyph.bounds[0] + cellGlyph.bounds[2] / 2, cellGlyph.bounds[1] + cellGlyph.bounds[3] / 2);
    const px = await pixelOf(app);
    const cell = await waitUntil(async () => {
      const a = added(before, await paintAll(app)).filter((q) => q.background && q.bounds[0] >= rb.x - px - 0.01 && q.bounds[0] + q.bounds[2] <= rb.x + rb.w + px + 0.01 && q.bounds[1] >= rb.y - 2 && q.bounds[1] < rb.y + rb.h && q.bounds[2] > 10 && q.bounds[3] > 10);
      return a.length ? a : null;
    }, { message: 'セルの入力欄が出ません' });
    const box = cell.reduce((a, q) => (q.bounds[2] * q.bounds[3] > a.bounds[2] * a.bounds[3] ? q : a));
    const cb = { x: box.bounds[0], y: box.bounds[1], w: box.bounds[2], h: box.bounds[3] };
    const marks = focusMarks((await paintAll(app)).quads.filter((q) => within(q.bounds, cb)), c);
    await app.key('Escape');
    assert.equal(marks.length, X(0, 1), '表のセルにフォーカスの印が付く');
  };

  for (const shapeKey of LOOKS) {
    it(`フォーカスの輪は、枠を付けない入力欄（タイトル欄・表のセル）には付かない（${shapeKey}）`, () => focusCase(shapeKey));

    it(`選択中のメモでも、ステータスの印は状態の色のまま（強調色になるのはファイルのアイコンだけ。${shapeKey}）`, async () => {
      await setLook(app, shapeKey);
      await app.openMemo('保留の件');
      const s = await app.state();
      const { t, p } = await paint(app, `row:memo:${s.doc.file}`);
      const mark = markOf(p, t);
      // 一覧はサイドバーなので、保留の色はサイドバーの注意の色（--side-warn）
      assert.equal(mark?.color, X(s.look.colors.side_warn, s.look.colors.accent), '保留の印が状態の色（--side-warn）でない');
    });
  }

  it('一覧の行の左右の端を押しても、その行のメモが開く', async () => {
    for (const k of LOOKS) {
      await setLook(app, k);
      // 一覧（#list-box）の左の端と右の端から 2px の所
      for (const side of ['左', '右']) {
        await app.openMemo('表');
        const list = await app.target('#list-box');
        const row = await app.target('row:memo:vault/ノート/保留の件.md');
        await app.clickAt(side === '左' ? list.x + 2 : list.x + list.w - 2, row.y + row.h / 2);
        await app.waitFor((s) => s.doc?.title === X('保留の件', '無いメモ'), { timeout: 2000, message: `${k}: 行の${side}の端を押しても、メモが開かない` });
      }
    }
  });
});

describe('一覧のスクロールバーの右クリック', () => {
  let app;
  before(async () => {
    const files = {};
    for (let i = 0; i < 80; i++) files[`メモ${String(i).padStart(2, '0')}.md`] = 'x\n';
    app = await launch({ files });
  });
  after(() => app?.kill());

  it('スクロールバーを右クリックしても、その高さのメモのメニューは出ない', async () => {
    for (const k of LOOKS) {
      await setLook(app, k);
      const row = await app.target('row:memo:vault/メモ00.md');
      assert.ok(!(await app.shown('row:memo:vault/メモ79.md')), '一覧がスクロールしない');
      // バーは、一覧に乗せている間だけ出る（scrollbar.rs）。乗せて、描いたバーの横の位置を読む
      await app.mouse('move', row.x + 20, row.y + row.h / 2);
      const bar = await waitUntil(async () => {
        const { t, p } = await paint(app, '#list-box');
        return p.quads.find((q) => q.background && q.bounds[2] <= 12 && q.bounds[3] >= 20 && q.bounds[0] > t.x + t.w / 2) ?? null;
      }, { message: `${k}: スクロールバーが出ない` });
      await app.clickAt(bar.bounds[0] + bar.bounds[2] / 2, row.y + row.h / 2, { button: 'right' });
      await app.waitFor((s) => Object.keys(s.targets).some((t) => t.startsWith('menu:')), { message: '右クリックのメニューが出ません' });
      const items = Object.keys((await app.state()).targets).filter((t) => t.startsWith('menu:')).map((t) => t.slice(5));
      assert.ok(!items.some((t) => t.includes(X('メモを削除', '新規メモ'))), `${k}: メモのメニューが出た: ${items.join(' / ')}`);
      await app.key('Escape');
    }
  });
});

// 要素の中の 16px のチェックボックス: 塗り・枠の色・枠の太さ・角丸
async function checkbox(app, id) {
  const { quads } = await app.painted(id);
  const box = quads.filter((q) => Math.abs(q.bounds[2] - 16) < 0.5 && Math.abs(q.bounds[3] - 16) < 0.5);
  const fill = box.find((q) => q.background);
  const edge = box.find((q) => q.border_widths.some((w) => w > 0));
  assert.ok(fill && edge, `${id}: チェックボックスを描いていない`);
  return { bg: fill.background, border: edge.border_color, width: edge.border_widths[0], radius: fill.corner_radii[0] };
}
// スライダーの線の長さと、強調色で塗った長さ（線の左からの割合）
async function sliderFill(app, key, accent) {
  const { quads } = await app.painted(`#${key}-slider`);
  const t = await app.target(`#${key}-slider`);
  const track = quads.filter((q) => Math.abs(q.bounds[3] - 4) < 0.5 && Math.abs(q.bounds[0] - t.x) < 0.5);
  const whole = track.find((q) => Math.abs(q.bounds[2] - t.w) < 0.5);
  const fill = track.find((q) => q.background === accent);
  assert.ok(whole, `${key}: スライダーの線を描いていない`);
  return Math.round(((fill?.bounds[2] ?? 0) / whole.bounds[2]) * 100);
}
// スライダーのつまみに重ねた層の数（つまみの真ん中を中心にした 16px より大きい塗りの四角）
async function thumbLayers(app, key) {
  const { quads } = await app.painted(`#${key}-slider`);
  const core = quads.find((q) => Math.abs(q.bounds[2] - 16) < 0.5 && Math.abs(q.bounds[3] - 16) < 0.5 && q.background);
  assert.ok(core, `${key}: つまみを描いていない`);
  const cx = core.bounds[0] + 8;
  const cy = core.bounds[1] + 8;
  return quads.filter((q) => q.background && q.bounds[2] > 16.5 && Math.abs(q.bounds[0] + q.bounds[2] / 2 - cx) < 0.5 && Math.abs(q.bounds[1] + q.bounds[3] / 2 - cy) < 0.5).length;
}

describe('ダイアログの部品の形', () => {
  let app;
  before(async () => {
    // 子のタグがあると、タグの名前の変更に「子のタグも変える」のチェックボックスが出る
    app = await launch({ files: { 'a.md': 'x #親 #親/子\n' } });
    // オンのチェックボックスの見本にする（既定はオフ）
    await app.setPrefs({ pageFit: true });
  });
  after(() => app?.kill());

  it('設定画面のセレクト・スライダー・チェックボックスが、テーマの色の形になる。スライダーは値まで強調色で塗る', async () => {
    for (const k of LOOKS) {
      await setLook(app, k);
      await openSettings(app, 'editor');
      const { accent, check } = await colors(app);
      const select = (await ownQuads(app, '#docFont')).some((q) => q.border_widths.some((w) => w > 0));
      const got = {
        select,
        check: !!(await checkbox(app, '#pageFit')),
        checkedBg: (await checkbox(app, '#pageFit')).bg === check,
        pct: `${await sliderFill(app, 'docSize', accent)}%`,
        uncheckedBg: await (async () => {
          await app.scroll('#set-body', 300);
          return (await checkbox(app, '#lineNumbers')).bg !== check;
        })(),
      };
      assert.deepEqual(got, { select: true, check: true, checkedBg: true, uncheckedBg: true, pct: X('40%', '50%') }, k);
      await app.scroll('#set-body', -300);
      const t = await app.target('#docSize-slider');
      await app.clickAt(t.x + t.w - 1, t.y + t.h / 2);
      assert.equal(`${await sliderFill(app, 'docSize', accent)}%`, '100%', k);
      // 値を戻す（左の端から 40% の所。12〜22 の 16）
      await app.clickAt(t.x + t.w * 0.4, t.y + t.h / 2);
      await closeModal(app);
    }
  });

  it('ほかのダイアログ（取り込み・タグの名前の変更）のセレクト・チェックボックスも同じ形', async () => {
    for (const k of LOOKS) {
      await setLook(app, k);
      await openSettings(app, 'editor');
      const on = await checkbox(app, '#pageFit');
      await app.scroll('#set-body', 300);
      const off = await checkbox(app, '#lineNumbers');
      await closeModal(app);
      await openImportOf(app, [`取り込む-${k}.md`]);
      const importCheck = await checkbox(app, '#imp-same');
      const chips = await ownQuads(app, '#imp-act-0');
      await closeModal(app);
      const parent = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id) && e.visible);
      await app.rightClick(`#${parent.id}`);
      await app.waitFor((s) => s.targets['menu:タグの名前を変える…'], { message: 'タグ欄の行の右クリックにメニューが出ない' });
      await app.click('menu:タグの名前を変える…');
      await app.waitFor((s) => s.modal === 'rename', { message: 'タグの名前の変更の画面が出ない' });
      const tagCheck = await checkbox(app, '#tr-children');
      await closeModal(app);
      assert.deepEqual(
        { importCheck, tagCheck, importSelect: chips.some((q) => q.border_widths.some((w) => w > 0)) },
        { importCheck: X(off, on), tagCheck: on, importSelect: true },
        k,
      );
    }
  });

  for (const shapeKey of LOOKS) {
    it(`スライダーにキーボードでフォーカスすると、つまみに印がある（${shapeKey}）`, async () => {
      await setLook(app, shapeKey);
      try {
        await openSettings(app, 'editor');
        // つまみを押してフォーカスする（押してフォーカスしたときは印を付けない。Electron 版の :focus-visible と同じ）
        const core = (await app.painted('#docSize-slider')).quads.find((q) => Math.abs(q.bounds[2] - 16) < 0.5 && q.background);
        await app.clickAt(core.bounds[0] + 8, core.bounds[1] + 8);
        const plain = await thumbLayers(app, 'docSize');
        // キーを使うと、キーボードのフォーカスになる。値は戻す
        await app.key('ArrowLeft');
        await app.key('ArrowRight');
        const focused = await thumbLayers(app, 'docSize');
        assert.ok(focused > X(plain, focused), `フォーカスしても、つまみに印が無い（ふだん: ${plain} 層 / フォーカス: ${focused} 層）`);
      } finally {
        if ((await app.state()).modal) await closeModal(app);
      }
    });
  }
});

// 縦に長いダイアログ（変数の欄がたくさんある）をスクロールしても、ダイアログの地と枠が、見えている範囲を覆っていること
describe('ダイアログをスクロールしても、地と枠がある', () => {
  let app;
  const vars = Array.from({ length: 25 }, (_, i) => `{{v${i}}}`).join(' ');
  before(async () => {
    app = await launch({ files: { 'a.md': '```\n' + vars + '\n```\n' }, prefs: { windowGlass: false } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  for (const shapeKey of LOOKS) {
    it(`変数の入力のダイアログを一番下までスクロールしても、地と左の枠の線が見えている範囲を覆っている（${shapeKey}）`, async () => {
      await setLook(app, shapeKey);
      try {
        const copy = (await app.elements('code-copy')).find((e) => e.visible);
        await app.click(`#${copy.id}`);
        await app.target('#vars-dialog', { timeout: 2000 });
        const top = (await app.bounds('#vars-preview'))?.bounds;
        assert.ok(top, 'ダイアログが開かない');
        await app.send('scroll', { x: top[0] + 40, y: 400, dx: 0, dy: -2000 });
        const after = (await app.bounds('#vars-preview')).bounds;
        const scrollable = top[1] - after[1];
        assert.ok(scrollable > X(200, 100000), `ダイアログがスクロールしない（${scrollable}px）`);
        const box = await app.target('#vars-dialog');
        const { quads } = await app.painted('#vars-dialog');
        const own = quads.filter((q) => Math.abs(q.bounds[0] - box.x) < 1 && Math.abs(q.bounds[1] - box.y) < 1 && Math.abs(q.bounds[3] - box.h) < 1);
        assert.ok(box.y + box.h <= 800, `箱が窓の下にはみ出す（下の端 ${box.y + box.h}px）`);
        const ground = own.find((q) => q.background && rgba(q.background)[3] === 1 && q.visible[3] >= box.h - 1);
        assert.ok(ground, '箱の大きさの地が無い');
        // 左の辺: 箱の縁の枠の線（shape::radius_lg の箱。dialog_box.rs）
        const lines = quads.filter((q) => q.border_widths[3] > 0 && rgba(q.border_color)[3] > 0 && Math.abs(q.bounds[0] - box.x) < 1 && q.bounds[3] >= box.h - 1);
        assert.ok(lines.length > 0, '箱の左の枠の線が無い');
        assert.ok(await app.shown('#vars-ok'), '一番下のボタンが見えない');
      } finally {
        if (await app.shown('#vars-dialog')) await app.key('Escape');
      }
    });
  }
});

// 行の左の線と、行の地
async function rowMarks(app, id) {
  const t = await app.target(id);
  const { quads } = await app.painted(id);
  const own = quads.filter((q) => nearBox(q.bounds, t));
  const bg = own.filter((q) => q.background).pop()?.background ?? '#00000000';
  const left = own.find((q) => q.border_widths[3] > q.border_widths[1] && rgba(q.border_color)[3] > 0);
  const bar = quads.find((q) => q.background && rgba(q.background)[3] > 0 && q.visible[2] <= 4 && q.visible[3] >= t.h / 2 && Math.abs(q.visible[0] - t.x) <= 2);
  const line = left ? `${left.border_widths[3]}px ${left.border_color}` : bar ? `${bar.visible[2]}px ${bar.background}` : 'none';
  return { line, bg };
}

describe('選択中は、どこでも左の線ではなく背景で示す', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '---\nstatus: active\n---\n# 見出し\n\n## 二つ目\n\n本文 #タグ\n' } });
    await app.openMemo('a');
    await makeHistory(app);
  });
  after(() => app?.kill());

  for (const shapeKey of LOOKS)
    it(`5 か所の選択中の行に、左の線が無く、背景が付く（${shapeKey}）`, async () => {
      await setLook(app, shapeKey);
      const got = {};
      await openSettings(app, 'look');
      got.設定のメニュー = await rowMarks(app, '#set-page-0');
      await closeModal(app);
      const tag = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id) && e.visible);
      await app.click(`#${tag.id}`);
      await app.waitFor((s) => /tag:/.test(s.search), { message: 'タグで絞り込まない' });
      got.タグの一覧 = await rowMarks(app, `#${tag.id}`);
      await app.click(`#${tag.id}`);
      await app.waitFor((s) => !/tag:/.test(s.search), { message: 'タグの絞り込みが外れない' });
      await app.click('#status-0');
      await app.waitFor((s) => /status:/.test(s.search), { message: 'ステータスで絞り込まない' });
      got.ステータスの一覧 = await rowMarks(app, '#status-0');
      await app.click('#status-0');
      await app.waitFor((s) => !/status:/.test(s.search), { message: 'ステータスの絞り込みが外れない' });
      got.アウトライン = await rowMarks(app, '#outline-0');
      await openHistory(app);
      got.履歴 = await rowMarks(app, '#hist-0');
      await closeModal(app);
      await openImport(app);
      await pickImportRow(app, 0);
      got.取り込み = await rowMarks(app, '#imp-row-0');
      await closeModal(app);
      const problems = Object.entries(got).flatMap(([name, { line, bg }]) => [
        ...(line !== 'none' ? [`${name}: 左の線がある（${line}）`] : []),
        ...(rgba(bg)[3] === 0 ? [`${name}: 背景が無い`] : []),
      ]);
      assert.deepEqual(problems, X([], ['外した値']));
    });
});

describe('選択中とマウスを乗せた行の見分け', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '# 見出し\n\n## 二つ目\n\n本文\n' }, prefs: { windowGlass: false } });
    await app.openMemo('a');
    await makeHistory(app);
  });
  after(() => app?.kill());

  const measure = async (unselected, selected) => {
    const t = await app.target(unselected);
    await app.mouse('move', t.x + Math.min(12, t.w / 2), t.y + t.h / 2);
    const got = { hover: await ownBg(app, unselected), sel: await ownBg(app, selected) };
    await app.mouse('move', 640, 796);
    return got;
  };
  // 地（下に敷いた色 base）に重ねた色と、地との差（0〜1）
  const over = (c, base) => c.slice(0, 3).map((v, i) => v * c[3] + base[i] * (1 - c[3]));
  const strength = (c, base) => over(c, base).reduce((s, v, i) => s + Math.abs(v - base[i]), 0) / 765;
  // マウスを乗せた行と地の差の下限。これより小さいと、乗せても目に見えない（Stone Dark のダイアログは約 3.5%。2026-12-22 に、
  //   ダイアログの地と同じ色だった）
  const MIN_HOVER = X(0.02, 0.5);

  it('設定のメニュー・履歴・取り込み・アウトラインで、マウスを乗せた行は選択中の色の薄い版。選択中の方がいつも濃い（どの形でも）', async () => {
    const lists = [
      ['設定のメニュー', () => openSettings(app, 'look'), '#set-page-1', '#set-page-0', true, null],
      ['履歴', () => openHistory(app), '#hist-1', '#hist-0', true, null],
      ['取り込み', async () => (await openImport(app), await pickImportRow(app, 0)), '#imp-row-1', '#imp-row-0', true, null],
      ['アウトライン', async () => {}, '#outline-1', '#outline-0', false, '#side-panel'],
    ];
    const problems = [];
    await eachLook(app, async (k) => {
      const panel = (await colors(app)).panel;
      for (const [name, open, u, s, modal, under] of lists) {
        await open();
        // 行の下の地（設定のメニュー・アウトラインは、その欄の地。ほかはダイアログの地）
        const base = rgba(under && opaque(await ownBg(app, under)) ? await ownBg(app, under) : panel);
        const { hover, sel } = await measure(u, s);
        if (modal) await closeModal(app);
        const [h, c] = [rgba(hover), rgba(sel)];
        // 明暗の地の色は、強調色を薄くした色ではなく、灰の濃い・薄い。どちらも地から見え、選択中の方が地との差が大きい
        const [hs, cs] = [strength(h, base), strength(c, base)];
        if (hs < MIN_HOVER) problems.push(`${k}: ${name}: マウスを乗せた行 ${hover} と地の差が ${(hs * 100).toFixed(1)}% しかない`);
        if (!(cs > hs)) problems.push(`${k}: ${name}: マウス ${hover} より選択中 ${sel} の方が濃い形になっていない`);
      }
    });
    assert.deepEqual(problems, X([], ['外した値']), '選択中とマウスを乗せた行が、濃い・薄いになっていない');
  });

  it('アウトラインの今いる見出しの文字は、どのテーマ・形でも（明るいテーマ・ブロックのベタ塗りでも）地との比が 4.5:1 以上', async () => {
    const lum = ([r, g, b]) => {
      const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const problems = [];
    let measured = 0;
    await eachLook(app, async (k) => {
      const row = await app.target('#outline-0');
      const glyph = (await app.painted('#outline-0')).glyphs.find((g) => g.bounds[0] >= row.x && g.bounds[0] < row.x + row.w);
      assert.ok(glyph, `${k}: 今いる見出しの字を描いていない`);
      const base = await ownBg(app, '#side-panel');
      const [bg, b0, text] = [rgba(await ownBg(app, '#outline-0')), rgba(base), rgba(glyph.color)];
      assert.equal(b0[3], 1, `${k}: 右パネルの地が塗られていない（${base}）`);
      const mixed = over(bg, b0);
      const [a, b] = [lum(text), lum(mixed)].sort((x, y) => y - x);
      const ratio = (a + 0.05) / (b + 0.05);
      measured++;
      if (ratio < X(4.5, 100)) problems.push(`${k}: ${ratio.toFixed(2)}:1`);
    });
    assert.equal(measured, LOOKS.length);
    assert.deepEqual(problems, []);
  });
});

describe('本文の部品の形（コードブロック・コールアウト）', () => {
  // コールアウトの題の行は 4・7 行目（#ln-<番号>。0 が「# 部品」）
  const DOC = '# 部品\n\n前の段落\n\n> [!NOTE] 題のある\n> 本文\n\n> [!WARNING]\n> 題の無い\n\n末尾\n';
  const HEADS = [4, 7];
  // 記号を常に表示する設定では [!NOTE] がそのまま見えるので、種類の名前の札は出さない（札が記号に重なる）
  it('記号を常に表示する設定では、窓枠・ブロックとも種類の名前の札を出さない', async () => {
    for (const alwaysShowMarks of [false, true]) {
      const app = await launch({ files: { 'ノート/部品.md': DOC }, prefs: { windowGlass: false, alwaysShowMarks } });
      try {
        await app.openMemo('部品');
        await app.click('title');
        for (const k of LOOKS) {
          await setLook(app, k);
          await app.target(`#ln-${HEADS[0]}`);
          const shown = [];
          for (const ix of HEADS) shown.push(await app.shown(`#ln-${ix}/callout-label`));
          // 記号を隠す設定では札が出る（前提: 札を探す名前が合っている）
          assert.deepEqual(shown, X(alwaysShowMarks ? [false, false] : [true, true], [true, true]), `${k}・記号を常に表示 ${alwaysShowMarks}: 札の出方が違う`);
        }
      } finally {
        app.kill();
      }
    }
  });
});

// 消した accent.test.mjs の「Ctrl+F の Aa をオンにすると…」を、強調色の値ではなく、オンとオフが見分けられるかの検査として戻した
describe('（jade-rs）検索の帯の Aa は、オンとオフが見分けられる', () => {
  for (const k of LOOKS) {
    it(`（jade-rs）${k}: Ctrl+F の Aa をオンにすると、オフのときと描いた地・線が違う`, async () => {
      const app = await App.launch({ files: { 'メモ.md': '# メモ\n本文の文\n' }, prefs: { appearance: k, windowGlass: false } });
      try {
        await app.openMemo('メモ');
        await app.key('Ctrl+F');
        await app.target('#find-case');
        // マウスを乗せた見た目を比べないよう、離してから読む
        const look = async () => {
          await app.mouse('move', 640, 700);
          await app.send('frame');
          const t = await app.target('#find-case');
          const { quads } = await app.painted('#find-case');
          return JSON.stringify(quads.filter((q) => within(q.bounds, t) && (opaque(q.background) || anyLine(q))).map((q) => [q.background, anyLine(q) ? q.border_color : null]).sort());
        };
        const off = await look();
        await app.click('#find-case');
        const on = await look();
        assert.notEqual(on, X(off, on), `オンとオフの見た目が同じ（${on}）`);
      } finally {
        app.kill();
      }
    });
  }
});
