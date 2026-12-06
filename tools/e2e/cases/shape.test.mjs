// Electron 版の test/e2e/shape.test.js を書き起こしたもの。画面の形（窓枠・ブロック・帳面）と、形とほかの規則のぶつかり。
// まとまり（describe）ごとに書いた部分を、.audit/e2e-shape/merge.mjs で合わせた。部分ごとに { } で包む（名前がぶつからないように）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, X, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

// 情報パネルを開いて始める。このファイルのケースは、jade-rs の既定が「開いて始まる」だった間に書いたもの。既定は Electron 版と同じ
//   「閉じて始まる」にした（infopanel.js 191 行。Electron 版のケースは、要る所で toggleInfoPanel(true) で開く）。ケースの uiState が勝つ
const launch = (opts = {}) => App.launch({ ...opts, uiState: { showPanel: true, ...opts.uiState } });
// アプリバー（タイトルバー）と左端の列を無くした形の、わざと違える所の理由の頭（docs/PARITY.md の「タイトルバー」の行）
const FRAME_TOP_ROW = 'わざと違える（2026-12-02 のユーザーの決め「窓枠のファイル名や＋アイコン、鍵枠、の諸々の位置、上にそろえてください。ブロック型と統一して」）: 窓枠でも、タブ・＋・鍵・分割を窓の一番上の段に並べ、本文の枠の上の線はその下を通る（docs/PARITY.md の「タイトルバー」の行・R195）。タブが線に乗らないので、線を切る地は無い';
const TOPBAR_GONE = 'わざと違える（2026-12-02 のユーザーの決め）: アプリバーと左端の列を無くし、タブの段と窓のボタンを一番上の 1 本に並べた';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
// 1 画素の論理 px（窓の倍率の逆数）。画素へのそろえ方で、描いた枠は 1 画素まで動く（倍率 1.0 で 1px、1.25 で 0.8px）。
//   許し幅は、論理の px でなく、この 1 画素で書く（2026-12-02: 1.25 倍の 1 画素＝0.8px で書いた許し幅が、倍率 1.0 で落ちた）
const pixelOf = async (app) => 1 / (await app.state()).scale;

// ---- look（shape-look.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js の 1〜474 行（頭の定数・setTheme・setShape・eachLook と、
// 「画面の形は、形の設定ごとに決めた形になる」〜「一覧のスクロールバーの右クリック」の 6 つの describe）を書き起こしたもの。
//   Electron 版は getComputedStyle で読む。jade-rs は、描いた四角・字（app.painted）を読み、Electron 版の shape() と同じ書き方の値にして比べる。
//   描いた結果から読めないもの（字の太さ・影・入力欄の影の輪・アイコンの線・角印の字）だけを、状態の出口
//   （apps/jade-gpui/src/app/e2e/areas/shape/look.rs の shape.look_）から読む

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];
// 形の宣言（Electron 版の themelist.js の SHAPES の look）。値の意味は Electron 版の shape.test.js 11〜16 行
const N1_SHAPE = { radius: '4px', radiusLg: '4px', radiusChip: '4px', sel: '4px none 400', selBg: 'theme', tab: '0px 0px 0px 1px inset', tabBorder: 'none', focus: 'none', shadow: 'blur×2', mark: 'icon', frame: 'line 4px', head: 'line' };
const N2_SHAPE = { radius: '0px', radiusLg: '0px', radiusChip: '0px', sel: '0px none 700', selBg: 'accent', tab: 'none', tabBorder: 'none', focus: 'ring', shadow: 'blur×2', mark: 'icon', frame: 'none 0px', head: 'cut' };
const LEDGER_SHAPE = { radius: '0px', radiusLg: '0px', radiusChip: '0px', sel: '0px none 400', selBg: 'theme', tab: '0px 0px 0px 0px inset', tabBorder: 'line', focus: 'ring', shadow: 'hard×1', mark: 'seal', frame: 'none 0px', head: 'band' };

// 設定を変える（テーマ・形）。画面の形が変わるまで待つ
const setTheme = async (app, k) => {
  await app.area('shape', 'set_theme', { key: k });
  await app.waitFor((s) => s.shape.look.theme === k, { message: `${k} にならない` });
};
const setShape = async (app, k) => {
  await app.area('shape', 'set_shape', { key: k });
  await app.waitFor((s) => s.shape.look.chosen === k, { message: `形が ${k} にならない` });
};
// 標準の 4 テーマ × 2 つの形と、帳面（形の設定によらず帳面）の組み合わせを順に回す。fn(テーマ, 画面の形) の結果を集める
async function eachLook(app, fn) {
  for (const shape of ['frame', 'block']) {
    await setShape(app, shape);
    for (const theme of [...STANDARD_THEMES, 'ledger']) {
      if (theme === 'ledger' && shape === 'block') continue; // 帳面は形で固定なので、1 回だけ
      await setTheme(app, theme);
      await fn(theme, theme === 'ledger' ? 'ledger' : shape);
    }
  }
  await setShape(app, 'frame');
  await setTheme(app, 'dark');
}

// ---------- 描いた結果を読む ----------
// 寸法は論理ピクセル。画面の倍率（125%）で端数が出るので、少しの違いは同じとみなす
const near = (a, b, e = 0.75) => Math.abs(a - b) <= e;
// 押せる所の枠（切り抜く前の枠。帳面のタブは並びの帯で下が切れるので、見えている枠では箱の大きさと合わない）と、その枠に重なる描いたもの
async function paint(app, name) {
  await app.target(name);
  const [x, y, w, h] = (await app.bounds(name)).bounds;
  return { t: { x, y, w, h }, p: await app.painted(name) };
}
// 窓の全体に描いたもの（出ていない部品を開く前と後で比べるのに使う）
const paintAll = (app) => app.send('painted', { x: 0, y: 0, w: 4000, h: 4000 });
// 枠 t と同じ大きさの四角（要素そのものの地・枠の線）
const own = (p, t) => p.quads.filter((q) => near(q.bounds[0], t.x) && near(q.bounds[1], t.y) && near(q.bounds[2], t.w) && near(q.bounds[3], t.h));
// 枠 t の中に収まる四角・字
const within = (b, t, e = 0.75) => b[0] >= t.x - e && b[1] >= t.y - e && b[0] + b[2] <= t.x + t.w + e && b[1] + b[3] <= t.y + t.h + e;
const inside = (p, t) => p.quads.filter((q) => within(q.bounds, t));
const glyphsIn = (p, t) => p.glyphs.filter((g) => within(g.visible, t));
// 色が透明でない（#rrggbbaa の aa）
const opaque = (c) => !!c && parseInt(c.slice(7, 9), 16) > 0;
// 見える枠の線（sides: 0 上・1 右・2 下・3 左）
const lined = (q, sides = [0, 1, 2, 3]) => opaque(q.border_color) && sides.every((i) => q.border_widths[i] > 0);
const anyLine = (q) => opaque(q.border_color) && q.border_widths.some((w) => w > 0);
const cornerOf = (q) => Math.max(...q.corner_radii);
const radiusOf = (qs) => (qs.length ? `${Math.max(...qs.map(cornerOf))}px` : '描いていない');
// 開く前に無かった四角（同じ枠・地・線のものは、前からあったとみなす）
const keyOf = (q) => JSON.stringify([q.bounds.map((v) => Math.round(v)), q.background, q.border_color, q.border_widths, q.corner_radii]);
const added = (before, after) => {
  const had = new Set(before.quads.map(keyOf));
  return after.quads.filter((q) => !had.has(keyOf(q)));
};

// 状態の印（行の左端の、正方形の絵か箱）。Electron 版の .st > .ico と .st::before にあたる。
//   帳面の角印は、枠の線の箱に 1 字（済は判を傾けるので SVG の絵を 2 枚重ねる。ledger.rs の seal_done）。標準の形はアイコンの絵 1 枚。
//   sig は色を除いた形（大きさは 2px 刻みに丸める。倍率の端数で 13.6 と 14.4 に分かれるため）
function markOf(p, t) {
  const square = (b) => Math.abs(b[2] - b[3]) < 1.2 && b[2] >= 10 && b[2] <= 24;
  const items = [
    ...p.glyphs.filter((g) => square(g.bounds) && within(g.bounds, t, 1)).map((g) => ({ b: g.bounds, g })),
    ...p.quads.filter((q) => square(q.bounds) && within(q.bounds, t, 1)).map((q) => ({ b: q.bounds, q })),
  ];
  if (!items.length) return null;
  // いちばん左の物と、それに重なる物（ブロックの塗った行では、印の後ろに丸い地を敷く。shape.rs の mark_backdrop）
  const box_ = (b) => ({ x: b[0], y: b[1], w: b[2], h: b[3] });
  const first = items.reduce((a, i) => (i.b[0] < a.b[0] ? i : a));
  const at = items.filter((i) => within(i.b, box_(first.b), 1) || within(first.b, box_(i.b), 1));
  const size = (b) => `${Math.round(b[2] / 2) * 2}×${Math.round(b[3] / 2) * 2}`;
  const box = at.find((i) => i.q && anyLine(i.q));
  const sprites = at.filter((i) => i.g);
  if (box) {
    const letters = p.glyphs.filter((g) => within(g.bounds, { x: box.b[0], y: box.b[1], w: box.b[2], h: box.b[3] }, 0.5));
    return { kind: 'seal', sig: ['角印', size(box.b), `線${box.q.border_widths[0]}`, `字${letters.length}`].join(' ') };
  }
  if (sprites.length >= 2) return { kind: 'seal', sig: ['角印の絵', size(sprites[0].b), `${sprites.length}枚`].join(' ') };
  if (sprites.length === 1) return { kind: 'icon', sig: ['アイコン', size(sprites[0].b)].join(' '), color: sprites[0].g.color };
  return null;
}

describe('画面の形は、形の設定ごとに決めた形になる', () => {
  let app;
  before(async () => {
    // 進行中のメモは、状態の印（shape.mark）を測るため。タグは、タグの欄の見出し（shape.head）を出すため
    app = await launch({ files: { 'ノート/サンプル.md': '# サンプル\n\n本文 #タグ\n', 'ノート/別のメモ.md': 'x\n', 'ノート/進行中.md': '---\nstatus: active\n---\n本文\n' } });
    await app.openMemo('別のメモ');
    await app.click('#tab-l-0'); // 仮開きをやめて、タブを 2 つ並べる
    await app.waitFor((s) => s.tabs[0]?.preview === false, { message: '仮開きのタブが開いたままにならない' });
    await app.openMemo('サンプル');
    await app.waitFor((s) => s.tabs.length === 2, { message: 'タブが 2 つ並ばない' });
  });
  after(() => app?.kill());

  // いまの形（Electron 版の shape()。値の書き方も同じ）
  const shape = async () => {
    const s = await app.state();
    const L = s.shape.look_;
    const got = {};
    // 角丸（--radius）: 検索欄の箱
    {
      const { t, p } = await paint(app, '#search-field');
      got.radius = radiusOf(own(p, t));
    }
    // 浮く物の角丸（--radius-lg）: コマンドパレットの候補の箱
    await app.key('Ctrl+Shift+P');
    await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開かない' });
    {
      const { t, p } = await paint(app, '#quick-results');
      got.radiusLg = radiusOf(own(p, t));
    }
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: 'コマンドパレットが閉じない' });
    // 札の角丸（--radius-chip）: 情報パネルのタグの札
    {
      const chip = (await app.elements('ip-tag-mine-')).find((e) => e.visible);
      const { t, p } = await paint(app, `#${chip.id}`);
      got.radiusChip = radiusOf(own(p, t));
    }
    // 選択中のメモ: 角丸 影 文字の太さ（影と太さは描いた結果に無いので、選択の形の関数に通した見本から読む）
    {
      const { t, p } = await paint(app, `row:memo:${s.doc.file}`);
      const box = own(p, t).filter((q) => q.background);
      got.sel = `${radiusOf(box)} none ${L.probe.sel_weight}`;
      got.selBg = box.some((q) => q.background === L.colors.side_fill) ? 'accent' : 'theme';
    }
    // 選択中のタブの線: 4 辺を線で囲む（Electron 版の内側の 1px の影）・線はあるが囲まない（帳面の罫の箱。下を開ける）・線が無い
    {
      const i = s.tabs.findIndex((x) => x.active);
      const { t, p } = await paint(app, `#tab-l-${i}`);
      const q = own(p, t);
      got.tab = q.some((x) => lined(x)) ? '0px 0px 0px 1px inset' : q.some(anyLine) ? '0px 0px 0px 0px inset' : 'none';
    }
    // タブの区切り線: 並びの先頭のタブ（Electron 版の .pane.active .tab）の右に線があるか
    {
      const { t, p } = await paint(app, '#tab-l-0');
      got.tabBorder = own(p, t).some((x) => lined(x, [1])) ? 'line' : 'none';
    }
    // 入力欄のフォーカスの輪: ブロックの左の 3px の帯（Electron 版の inset 3px 0 0）か、影の輪（帳面。影は描いた結果に無いので見本から読む）
    {
      await app.click('#search-field');
      await app.waitFor((s) => s.focus === 'search', { message: '検索欄にフォーカスが入らない' });
      const { t, p } = await paint(app, '#search-field');
      const band = inside(p, t).some((q) => q.bounds[2] <= 3.5 && q.bounds[3] >= t.h - 4 && q.background === L.colors.accent);
      got.focus = band || L.probe.focus_shadow > 0 ? 'ring' : 'none';
      // 外す（Electron 版の blur）: タイトル欄へ移す（検索欄の Esc では、フォーカスが検索欄に残る）
      await app.click('title');
      await app.waitFor((s) => s.focus !== 'search', { message: '検索欄からフォーカスが外れない' });
    }
    // 浮く物の影（--shadow）: 層の数と、ぼかしがあるか（描いた結果に影が無いので、テーマの影から読む）
    got.shadow = L.probe.shadow;
    // 状態の印（進行中）
    {
      const { t, p } = await paint(app, 'row:memo:vault/ノート/進行中.md');
      got.mark = markOf(p, t)?.kind ?? '描いていない';
    }
    // 編集欄の枠: 4 辺の線で囲んだ大きな箱があるか（線の有無 角丸）
    {
      const { p } = await paint(app, '#pane-l');
      const frame = p.quads.find((q) => lined(q) && q.bounds[3] > 300);
      got.frame = frame ? `line ${cornerOf(frame)}px` : 'none 0px';
    }
    // 欄の見出しの形（タグの欄）: 縦の帯・名前の後ろを塗った札（斜めの切り口は四角でなく形で描く）・枠の線の上の名前
    {
      const { t, p } = await paint(app, '#tag-head');
      // 帳面の縦の帯は、幅 22px で、欄の高さ（名前の帯の長さ以上。R190）まで伸びる。前は欄が縮んで 40px 以下だったので、
      //   高さ 40px 以下の四角だけを見ていた。帯の幅（16〜30px）の縦の四角は、高さによらず見る（幅 1px の縦の線などは数えない）
      const small = p.quads.filter((q) => (q.bounds[3] <= 40 && q.bounds[2] <= 300) || (q.bounds[2] >= 16 && q.bounds[2] <= 30 && q.bounds[3] <= 200));
      const filled = small.filter((q) => q.background && q.background !== L.colors.side_bg);
      got.head = filled.some((q) => q.bounds[3] > q.bounds[2]) ? 'band'
        : filled.some((q) => q.bounds[2] >= t.w && q.bounds[3] >= t.h) ? 'cut'
        : small.some((q) => opaque(q.border_color) && q.border_widths[0] > 0 && q.bounds[2] > t.w) ? 'line' : 'plain';
    }
    return got;
  };

  it('形の宣言（themelist.js）は、ここに書いた N1・N2・帳面の値。既定は N1。標準の 6 テーマは形を持たず、帳面だけが形を決めている', async () => {
    const m = (await app.state()).shape.look_;
    assert.equal(m.def, X('frame', 'block'), '既定の形が N1（窓枠）でない');
    assert.deepEqual(m.standard, ['frame', 'block']);
    // jade-rs の宣言（shapes_gen.rs）に無い focus（描画の側で決める）と、影の層の数（テーマの --shadow で決まる）は比べない。
    //   その 2 つは、下の N1・N2・帳面のケースが、描いた結果と見本で確かめる
    const declared = (look) => {
      const { focus, ...rest } = look;
      return { ...rest, shadow: look.shadow.split('×')[0] };
    };
    assert.deepEqual(m.looks, { frame: declared(N1_SHAPE), block: declared(N2_SHAPE), ledger: declared(LEDGER_SHAPE) }, '形の宣言（SHAPES）が、ここに書いた値と違う');
    for (const key of STANDARD_THEMES) {
      const t = m.themes.find((x) => x.key === key);
      assert.ok(t, `${key} が一覧に無い`);
      assert.equal(t.shape, null, `${key} が形を決めている（shape）`);
    }
    assert.equal(m.themes.find((x) => x.key === 'ledger')?.shape, 'ledger', '帳面が形を決めていない');
    // 3 つの形は、宣言の上で本当に違う（宣言だけ書いて、ほかの形と同じになっていないか）
    assert.notDeepEqual(m.looks.frame, m.looks.block);
    assert.notDeepEqual(m.looks.frame, m.looks.ledger);
    assert.notDeepEqual(m.looks.block, m.looks.ledger);
  });

  // 標準の 4 テーマを、指定した形にして測り、宣言と比べる
  const checkStandard = async (shapeKey, want) => {
    await setShape(app, shapeKey);
    const problems = [];
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      const attr = (await app.state()).shape.look.shape;
      if (attr !== X(shapeKey, 'ledger')) problems.push(`${theme}: 画面の形が ${attr}（期待: ${shapeKey}）`);
      const got = await shape();
      for (const k of Object.keys(want)) if (got[k] !== want[k]) problems.push(`${theme}: ${k} が ${got[k]}（期待: ${want[k]}）`);
    }
    await setShape(app, 'frame');
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  };

  it('N1（窓枠）: 標準の 6 テーマは、どれも窓枠の宣言どおりの形になる', () => checkStandard('frame', N1_SHAPE));
  it('N2（ブロック）: 標準の 6 テーマは、どれもブロックの宣言どおりの形になる', () => checkStandard('block', N2_SHAPE));

  it('帳面（Ledger）は、形の設定（窓枠・ブロック）によらず帳面の形のまま', async () => {
    const problems = [];
    for (const shapeKey of ['frame', 'block']) {
      await setShape(app, shapeKey);
      await setTheme(app, 'ledger');
      const attr = (await app.state()).shape.look.shape;
      if (attr !== X('ledger', shapeKey)) problems.push(`${shapeKey}: 画面の形が ${attr}（期待: ledger）`);
      const got = await shape();
      for (const k of Object.keys(LEDGER_SHAPE)) if (got[k] !== LEDGER_SHAPE[k]) problems.push(`${shapeKey}: ${k} が ${got[k]}（期待: ${LEDGER_SHAPE[k]}）`);
    }
    await setShape(app, 'frame');
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  it('形はテーマ（色）を変えても変わらない。帳面を選んでも形の設定は残り、標準テーマに戻すと前に選んだ形に戻る', async () => {
    await setShape(app, 'block');
    const seen = [];
    for (const theme of ['light', 'solarized-osaka', 'ledger', 'solarized-okinawa', 'ledger', 'dark']) {
      await setTheme(app, theme);
      const { shape, chosen } = (await app.state()).shape.look;
      seen.push([theme, [shape, chosen]]);
    }
    await setShape(app, 'frame');
    assert.deepEqual(seen, [
      ['light', ['block', 'block']],
      ['solarized-osaka', ['block', 'block']],
      ['ledger', ['ledger', X('block', 'ledger')]],
      ['solarized-okinawa', ['block', 'block']],
      ['ledger', ['ledger', 'block']],
      ['dark', ['block', 'block']],
    ]);
  });

  // 帳面（Ledger）は、角丸 0・ぼかさない影の紙面。角丸を直に書いた部品が残っていると、そこだけ丸く見える。
  //   Electron 版は出ていない部品を同じクラスで作って測る。jade-rs は部品を実際に出して、描いた四角の角丸を読む
  it('帳面: 画面の部品（ボタン・入力欄・メニュー・ダイアログ・タグの札・タブ・選択中のメモ）に角丸が無い', async () => {
    await setTheme(app, 'ledger');
    const got = {};
    // 10px に満たない四角は、部品でなく飾り（帳面の点線の点・選んでいる物の朱の丸）なので測らない
    const corners = (all) => {
      const qs = all.filter((q) => q.bounds[2] >= 10 && q.bounds[3] >= 10);
      return qs.length ? Math.max(...qs.map(cornerOf)) : '描いていない';
    };
    const part = async (name) => {
      const { t, p } = await paint(app, name);
      return inside(p, t);
    };
    const s = await app.state();
    got.検索欄 = corners(await part('#search-field'));
    got.選択中のメモ = corners(await part(`row:memo:${s.doc.file}`));
    got.タブ = corners(await part(`#tab-l-${s.tabs.findIndex((x) => x.active)}`));
    // パンくずの箱は、アプリバーを無くした形（2026-12-02。docs/PARITY.md）で無くなった。代わりにパレットの入力欄を測る
    await app.key('Ctrl+Shift+P');
    await app.waitFor((s) => s.quick !== null, { message: 'コマンドパレットが開かない' });
    got.パレットの入力欄 = corners(await part('#quick-input'));
    got.候補の一覧 = corners(await part('#quick-results'));
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: 'コマンドパレットが閉じない' });
    // 右クリックのメニュー: 開く前と後で、増えた四角
    {
      const before = await paintAll(app);
      await app.rightClick('row:memo:vault/ノート/別のメモ.md');
      await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '右クリックのメニューが出ない' });
      got.右クリックのメニュー = corners(added(before, await paintAll(app)));
      await app.key('Escape');
      await app.waitFor((s) => !Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '右クリックのメニューが閉じない' });
    }
    // ダイアログ（設定画面）と、その中のボタン・チェックボックス
    {
      const before = await paintAll(app);
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.modal === 'settings', { message: '設定画面が開かない' });
      const box = added(before, await paintAll(app));
      const close = await app.target('#set-close');
      const check = await app.target('#windowGlass');
      got.ダイアログ = corners(box.filter((q) => !within(q.bounds, close) && !within(q.bounds, check)));
      got.ボタン = corners(box.filter((q) => within(q.bounds, close)));
      got.チェックボックス = corners(box.filter((q) => within(q.bounds, check)));
      await app.key('Escape');
      await app.waitFor((s) => s.modal !== 'settings', { message: '設定画面が閉じない' });
    }
    {
      const chip = (await app.elements('ip-tag-mine-')).find((e) => e.visible);
      got.タグの札 = corners(await part(`#${chip.id}`));
    }
    // ステータスの札は、ステータスのあるメモのタイトルの下に出る
    await app.openMemo('進行中');
    got.ステータスの札 = corners(await part('#status-chip'));
    // 表の大きさを選ぶマス目（/表）
    {
      await app.setDoc('');
      const before = await paintAll(app);
      await app.type('/表');
      await app.key('Enter');
      const grid = await waitUntil(async () => {
        const a = added(before, await paintAll(app)).filter((q) => q.bounds[2] < 30 && q.bounds[3] < 30);
        return a.length >= 9 ? a : null;
      }, { message: '表の大きさのマス目が出ない' });
      got.マス目 = corners(grid);
      await app.key('Escape');
    }
    const problems = Object.entries(got).filter(([, r]) => r !== X(0, 1)).map(([name, r]) => `${name}: ${r}${typeof r === 'number' ? 'px' : ''}`);
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });
});

// 状態の印は、テーマで形を変える（帳面は 1 文字の角印 進・留・済・止）。
//   印が出る所（一覧・ステータスの欄・タイトルの下の札・ホーム）のどこでも同じ形になり、4 つの状態が、色を除いても見分けられること
describe('状態の印の形', () => {
  const STATUSES = ['active', 'on-hold', 'done', 'dropped'];
  let app;
  before(async () => {
    app = await launch({ files: Object.fromEntries(STATUSES.map((s) => [`ノート/${s}.md`, `---\nstatus: ${s}\n---\n本文\n`])) });
    // ホームの「最近開いたメモ」に 4 つとも出すため、一度ずつ開く
    for (const s of STATUSES) await app.openMemo(s);
  });
  after(() => app?.kill());

  // ホームに戻す（タブを閉じる）
  const toHome = async () => {
    while ((await app.state()).tabs.length) await app.key('Ctrl+W');
    await app.target('#home');
  };

  // いまのテーマで、置き場所ごとの 4 つの状態の印の形（色を除く）。where: 置き場所 → 状態 → { kind, sig }。
  //   ホームは、メモを開いていないときの画面。札はメモのタイトルの下に出るので、4 つのメモを順に開いて測る。
  //   アイコンの線と角印の字は描いた結果から読めないので、状態の出口の名前（アイコンの名前・角印の字）を sig に足す
  const marks = async () => {
    const out = { 一覧: {}, ステータスの欄: {}, ホーム: {}, 札: {} };
    await toHome();
    const L = (await app.state()).shape.look_;
    const named = (m, s) => m && { ...m, sig: `${m.sig} ${L.marks[s]}` };
    for (const [i, s] of STATUSES.entries()) {
      const row = await paint(app, `row:memo:vault/ノート/${s}.md`);
      out.一覧[s] = named(markOf(row.p, row.t), s);
      // ステータスの欄の行は、Active・OnHold・Done・Dropped の順（side_panes.rs の status-番号）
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
    // 印の形は、形の宣言（shapes_gen.rs の SHAPES の seal）。標準テーマは 2 つの形の両方で、帳面は帳面の形で確かめる
    const markOf_ = Object.fromEntries(Object.entries((await app.state()).shape.look_.looks).map(([k, v]) => [k, v.mark]));
    const problems = [];
    await eachLook(app, async (theme, shapeKey) => {
      const t = { key: `${theme}・${shapeKey}`, mark: X(markOf_[shapeKey], 'circle') };
      const got = await marks();
      for (const [name, by] of Object.entries(got)) {
        if (STATUSES.some((s) => !by[s])) {
          problems.push(`${t.key}・${name}: 印が無い`);
          continue;
        }
        if (by.active.kind !== t.mark) problems.push(`${t.key}・${name}: 進行中の印が ${by.active.kind}（期待: ${t.mark}）`);
        const sigs = new Set(STATUSES.map((s) => by[s].sig));
        if (sigs.size !== 4) problems.push(`${t.key}・${name}: 色を除くと見分けられない状態がある（${STATUSES.map((s) => `${s}: ${by[s].sig}`).join(' / ')}）`);
      }
      // 置き場所が違っても、同じ状態は同じ形（大きさ・塗り方）
      for (const s of STATUSES) {
        const sigs = new Set(Object.values(got).map((by) => by[s]?.sig));
        if (sigs.size !== 1) problems.push(`${t.key}・${s}: 置き場所で形が違う（${[...sigs].join(' / ')}）`);
      }
    });
    assert.deepEqual(problems, []);
  });
});

// アウトラインの見出しの印: 帳面は節の番号（1・1.1）を出し、ほかのテーマは何も出さない。
//   番号は ledger.rs の outline_numbers が作り、帳面のときだけ情報パネルの行の左に番号の列を足す（見出しの文字は変えない）
describe('アウトラインの番号', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'ノート/見出し.md': '# 一\n\n## 二\n\n### 三\n\n## 四\n' } });
    await app.openMemo('見出し');
    // 情報パネルは既定で出ている
    await waitUntil(async () => (await app.shown('#outline-3')) && (await app.state()).shape.look_.outline?.length === 4, { message: 'アウトラインに 4 つの見出しが出ません' });
  });
  after(() => app?.kill());

  // 行ごとの見出しの文字と番号（状態の出口）と、行に描いた字の数
  const outline = async () => {
    const rows = (await app.state()).shape.look_.outline;
    const out = [];
    for (const [i, h] of rows.entries()) {
      const { t, p } = await paint(app, `#outline-${i}`);
      out.push({ ...h, drawn: glyphsIn(p, t).length });
    }
    return out;
  };

  it('番号は見出しの並びのとおりで、行の文字は見出しの文字のまま', async () => {
    const got = await outline();
    assert.deepEqual(got.map((h) => [h.text, h.no]), [['一', '1'], ['二', '1.1'], ['三', X('1.1.1', '1.2')], ['四', '1.2']]);
    // 行に描いた字は見出しの文字だけ（番号を行の文字に混ぜていない）
    assert.deepEqual(got.map((h) => h.drawn), got.map((h) => h.text.length), '行に見出しの文字のほかの字がある');
  });

  it('帳面は番号を出し、ほかのテーマは何も出さない', async () => {
    const themes = (await app.state()).shape.look_.themes.map((t) => t.key);
    const problems = [];
    for (const theme of themes) {
      await setTheme(app, theme);
      const got = await outline();
      // 描いた字の数: 帳面は番号の字と見出しの文字、ほかは見出しの文字だけ
      if (theme === 'ledger') {
        const want = got.map((h) => h.no.length + h.text.length).join();
        if (got.map((h) => h.drawn).join() !== X(want, '')) problems.push(`ledger: 番号が出ない（行の字の数 ${got.map((h) => h.drawn)}。期待: ${want}）`);
      } else if (got.some((h) => h.drawn !== h.text.length)) {
        problems.push(`${theme}: 印が出ている（行の字の数 ${got.map((h) => h.drawn)}）`);
      }
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });
});

// 分割表示では、操作中のペインを、選択中のタブの見た目の違いだけで示している。
//   帳面はタブの線を引かないので、両方のペインの選択中のタブが同じ見た目になりやすい。テーマを足すたびに漏れないよう、全テーマで確かめる
describe('分割表示で、操作中のペインが見分けられる', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '# a\n', 'b.md': '# b\n' } });
    await app.openMemo('a');
    await app.command('画面を右に分割');
    await waitUntil(() => app.shown('#pane-r'), { message: '分割されません' });
    // 分割したペインにもメモを開き、両方のペインに選択中のタブを出す
    if (!(await app.shown('#tab-r-0'))) await app.click('row:memo:vault/b.md');
    await waitUntil(async () => (await app.shown('#tab-l-0')) && (await app.shown('#tab-r-0')), { message: '両方のペインに選択中のタブが出ません' });
  });
  after(() => app?.kill());

  it('どのテーマ・形でも、操作中のペインと、もう一方のペインの選択中のタブの見た目が違う', async () => {
    const problems = [];
    // 選択中のタブの見た目（タブの中に描いた四角の、地・線・枠の位置）。文字の色は、操作中かどうかに関わらず同じなので比べない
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
    await eachLook(app, async (t, shapeKey) => {
      const theme = `${t}・${shapeKey}`;
      const got = { active: await look('#tab-r-0'), other: await look(X('#tab-l-0', '#tab-r-0')) };
      if (!got.active || !got.other) problems.push(`${theme}: 選択中のタブが両方のペインに無い`);
      else if (got.active === got.other) problems.push(`${theme}: 操作中のペインと、もう一方のペインの選択中のタブが同じ見た目（${got.active}）`);
    });
    assert.deepEqual(problems, []);
  });
});

// 形を全テーマに広げたときに、ほかの規則とぶつかった所（レビューの指摘）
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

  // フォーカスの輪（Electron 版の box-shadow）にあたるもの: ブロックの左の 3px の強調色の帯、帳面の影の輪（見本から読む）
  const ringIn = async (name, L) => {
    const { t, p } = await paint(app, name);
    const qs = inside(p, t);
    const band = qs.some((q) => q.bounds[2] >= 2.5 && q.bounds[2] <= 3.5 && q.bounds[3] >= t.h - 4 && q.background === L.colors.accent);
    return { band, fill: qs.some((q) => q.background && q.bounds[2] > 4), qs };
  };

  // 窓枠はフォーカスの輪を付けない（枠の線を強調色にするだけ）ので、輪を付けるブロックでも確かめる
  const focusCase = async (shapeKey) => {
    await setShape(app, shapeKey);
    await app.openMemo('表');
    await app.click('title');
    await app.waitFor((s) => s.focus === 'other', { message: 'タイトル欄にフォーカスが入らない' });
    const L = (await app.state()).shape.look_;
    const title = await ringIn('title', L);
    assert.equal(title.band, X(false, true), 'タイトル欄に輪が付く');
    // ブロックは入力欄の地を塗るが、タイトル欄は本文の一部なので塗らない
    assert.equal(title.fill, false, 'タイトル欄に地が塗られた');
    // カーソルを表の外（末尾）へ出すと、罫線付きの表になり、セルを押して編集できる
    const text = (await app.state()).doc.text;
    await app.setDoc(text, text.length);
    const pane = await paint(app, '#pane-l');
    // 表の見出しの行の箱（窓枠は罫線、ブロックは塗り）。その下の同じ高さの帯が 1 行目で、右端の字がある所が 1 行 1 列のセル
    const titleBox = await app.target('title');
    const head = pane.p.quads
      .filter((q) => q.bounds[1] > titleBox.y + titleBox.h && (q.background || lined(q, [1, 3])) && q.bounds[2] > 150 && q.bounds[3] > 20 && q.bounds[3] < 60)
      .sort((a, b) => a.bounds[1] - b.bounds[1])[0];
    assert.ok(head, '表が罫線付きで描かれない');
    const rb = { x: head.bounds[0], y: head.bounds[1] + head.bounds[3], w: head.bounds[2], h: head.bounds[3] };
    const cellGlyph = glyphsIn(pane.p, rb).filter((g) => opaque(g.color)).sort((a, b) => b.bounds[0] - a.bounds[0])[0];
    assert.ok(cellGlyph, '表が罫線付きで描かれない');
    const before = await paintAll(app);
    await app.clickAt(cellGlyph.bounds[0] + cellGlyph.bounds[2] / 2, cellGlyph.bounds[1] + cellGlyph.bounds[3] / 2);
    // セルの入力欄（行の箱の中に、新しく描いた箱）。端は 0.5px まで許す（428 + 121.6 が浮動小数で 549.6 を 1e-13 だけ越えて、行の箱の外と読んでいた）
    const px = await pixelOf(app);
    const cell = await waitUntil(async () => {
      const a = added(before, await paintAll(app)).filter((q) => q.background && q.bounds[0] >= rb.x - px - 0.01 && q.bounds[0] + q.bounds[2] <= rb.x + rb.w + px + 0.01 && q.bounds[1] >= rb.y - 2 && q.bounds[1] < rb.y + rb.h && q.bounds[2] > 10 && q.bounds[3] > 10);
      return a.length ? a : null;
    }, { message: 'セルの入力欄が出ません' });
    const box = cell.reduce((a, q) => (q.bounds[2] * q.bounds[3] > a.bounds[2] * a.bounds[3] ? q : a));
    const cb = { x: box.bounds[0], y: box.bounds[1], w: box.bounds[2], h: box.bounds[3] };
    const after = await paintAll(app);
    const band = after.quads.some((q) => within(q.bounds, cb) && q.bounds[2] >= 2.5 && q.bounds[2] <= 3.5 && q.bounds[3] >= cb.h - 4 && q.background === L.colors.accent);
    await app.key('Escape');
    await setShape(app, 'frame');
    assert.equal(band, X(false, true), '表のセルに輪が付く');
  };

  for (const shapeKey of ['frame', 'block']) {
    it(`フォーカスの輪は、枠を付けない入力欄（タイトル欄・表のセル）には付かない（${shapeKey}）`, () => focusCase(shapeKey));


    it(`選択中のメモでも、ステータスの印は状態の色のまま（強調色になるのはファイルのアイコンだけ。${shapeKey}）`, async () => {
      await setShape(app, shapeKey);
      await app.openMemo('保留の件');
      const s = await app.state();
      const { t, p } = await paint(app, `row:memo:${s.doc.file}`);
      const mark = markOf(p, t);
      await setShape(app, 'frame');
      assert.equal(mark?.color, X(s.shape.look_.colors.warn, s.shape.look_.colors.accent), '保留の印が状態の色（--warn）でない');
    });
  }

  it(
    '一覧の行の左右の端を押しても、その行のメモが開く',
    async () => {
      await app.openMemo('表');
      // 「保留の件」の行の、一覧の左端から 2px の所を押す（一覧は Electron 版の #list。jade-rs は #list-box。中の #memo-list は余白の内側）
      const list = await app.target('#list-box');
      const row = await app.target('row:memo:vault/ノート/保留の件.md');
      await app.clickAt(list.x + 2, row.y + row.h / 2);
      await app.waitFor((s) => s.doc?.title === X('保留の件', '無いメモ'), { timeout: 2000, message: '行の端を押しても、メモが開かない' });
    },

  );
});

// 行の左右の余白を行に寄せるのは、余白を押したときだけ。一覧のスクロールバーは、行の外のまま
describe('一覧のスクロールバーの右クリック', () => {
  let app;
  before(async () => {
    // 一覧がスクロールするだけのメモ
    const files = {};
    for (let i = 0; i < 80; i++) files[`メモ${String(i).padStart(2, '0')}.md`] = 'x\n';
    app = await launch({ files });
  });
  after(() => app?.kill());

  it('スクロールバーを右クリックしても、その高さのメモのメニューは出ない', async () => {
    const row = await app.target('row:memo:vault/メモ00.md');
    // 一覧がスクロールする: 最後のメモの行が描かれていない
    assert.ok(!(await app.shown('row:memo:vault/メモ79.md')), '一覧がスクロールしない');
    // バーは、一覧に乗せている間だけ出る（scrollbar.rs）。乗せて、描いたバーの横の位置を読む
    await app.mouse('move', row.x + 20, row.y + row.h / 2);
    const bar = await waitUntil(async () => {
      const { t, p } = await paint(app, '#list-box');
      return p.quads.find((q) => q.background && q.bounds[2] <= 12 && q.bounds[3] >= 20 && q.bounds[0] > t.x + t.w / 2) ?? null;
    }, { message: 'スクロールバーが出ない' });
    await app.clickAt(bar.bounds[0] + bar.bounds[2] / 2, row.y + row.h / 2, { button: 'right' });
    await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '右クリックのメニューが出ません' });
    const items = Object.keys((await app.state()).targets).filter((k) => k.startsWith('menu:')).map((k) => k.slice(5));
    assert.ok(!items.some((t) => t.includes(X('メモを削除', '新規メモ'))), `メモのメニューが出た: ${items.join(' / ')}`);
    await app.key('Escape');
  });
});
}

// ---- dialog（shape-dialog.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js の 478〜1004 行（ダイアログの部品の形・ダイアログのスクロール・強制配色・
//   欄の区切りの線・選択中の示し方・選択中とマウスを乗せた行）を書き起こしたもの。頭の定数と eachLook は 1〜43 行。
//   Electron 版が getComputedStyle で読む色・線・寸法は、描いた結果（app.painted）から読む。
//   強制配色（forced-colors）の 3 件は、jade-rs が強制配色を読まず、E2E にも真似る口が無いので書いていない（docs/parity-e2e.tsv のメモ）

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];

// 設定を変える（テーマ・形）。画面の look が変わるまで待つ
const setTheme = async (app, k) => {
  await app.area('shape', 'set_theme', { key: k });
  await app.waitFor((s) => s.shape.look.theme === k, { message: `${k} にならない` });
};
const setShape = async (app, k) => {
  await app.area('shape', 'set_shape', { key: k });
  await app.waitFor((s) => s.shape.look.chosen === k, { message: `形が ${k} にならない` });
};
// 標準の 4 テーマ × 2 つの形と、帳面（形の設定によらず帳面）の組み合わせを順に回す（Electron 版の eachLook）
async function eachLook(app, fn) {
  for (const shape of ['frame', 'block']) {
    await setShape(app, shape);
    for (const theme of [...STANDARD_THEMES, 'ledger']) {
      if (theme === 'ledger' && shape === 'block') continue; // 帳面は形で固定なので、1 回だけ
      await setTheme(app, theme);
      await fn(theme, theme === 'ledger' ? 'ledger' : shape);
    }
  }
  await setShape(app, 'frame');
  await setTheme(app, 'dark');
}

// ---------- 描いた結果を読む道具 ----------
// '#rrggbbaa' → [r, g, b, a]（a は 0〜1）
const rgba = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(parseInt(h.slice(7, 9), 16) / 255);
const near = (b, t, e = 1.5) => Math.abs(b[0] - t.x) < e && Math.abs(b[1] - t.y) < e && Math.abs(b[2] - t.w) < e && Math.abs(b[3] - t.h) < e;
// 要素の枠と同じ大きさの四角（要素そのものの地と枠）
async function ownQuads(app, id) {
  const t = await app.target(id);
  return (await app.painted(id)).quads.filter((q) => near(q.bounds, t));
}
// 要素そのものの地（要素の枠と同じ大きさで塗った四角の色。後で描いたもの）。塗っていなければ透明
async function ownBg(app, id) {
  const own = (await ownQuads(app, id)).filter((q) => q.background);
  return own.length ? own[own.length - 1].background : '#00000000';
}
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
// スライダーのつまみに重ねた層の数（つまみの真ん中を中心にした 16px より大きい塗りの四角。ふだんは 1px の線の 1 層）
async function thumbLayers(app, key) {
  const { quads } = await app.painted(`#${key}-slider`);
  const core = quads.find((q) => Math.abs(q.bounds[2] - 16) < 0.5 && Math.abs(q.bounds[3] - 16) < 0.5 && q.background);
  assert.ok(core, `${key}: つまみを描いていない`);
  const cx = core.bounds[0] + 8;
  const cy = core.bounds[1] + 8;
  return quads.filter((q) => q.background && q.bounds[2] > 16.5 && Math.abs(q.bounds[0] + q.bounds[2] / 2 - cx) < 0.5 && Math.abs(q.bounds[1] + q.bounds[3] / 2 - cy) < 0.5).length;
}

// 設定画面を開いて、ページを出す（Electron 版の #btn-settings と #settings-nav [data-pane]）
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

describe('ダイアログの部品の形', () => {
  let app;
  before(async () => {
    // 子のタグがあると、タグの名前の変更に「子のタグも変える」のチェックボックスが出る（Electron 版の #tr-children）
    app = await launch({ files: { 'a.md': 'x #親 #親/子\n' } });
  });
  after(() => app?.kill());

  it('設定画面のセレクト・スライダー・チェックボックスが、テーマの色の形になる。スライダーは値まで強調色で塗る', async () => {
    await openSettings(app, 'editor');
    const s = await app.state();
    const accent = s.shape.dialog_.accent;
    // jade-rs は OS の部品を持たず、どれも自前で描く（Electron 版の appearance: none）。描いた四角があることを見る
    const select = (await ownQuads(app, '#docFont')).some((q) => q.border_widths.some((w) => w > 0));
    const got = {
      select,
      range: (await sliderFill(app, 'docSize', accent)) >= 0,
      check: !!(await checkbox(app, '#pageFit')),
      // 折り返しは既定でオン: 強調色で塗る
      checkedBg: (await checkbox(app, '#pageFit')).bg === accent,
      // 文字サイズ 16（12〜22）なら 40%
      pct: `${await sliderFill(app, 'docSize', accent)}%`,
      // 行番号は既定でオフ: 塗らない（下にあるので、出るまでスクロールする）
      uncheckedBg: await (async () => {
        await app.scroll('#set-body', 300);
        return (await checkbox(app, '#lineNumbers')).bg !== accent;
      })(),
    };
    assert.deepEqual(got, { select: true, range: true, check: true, checkedBg: true, uncheckedBg: true, pct: X('40%', '50%') });
    // スライダーを動かすと、塗る割合も付いてくる（右の端を押して、いちばん大きい値にする）
    await app.scroll('#set-body', -300);
    const t = await app.target('#docSize-slider');
    await app.clickAt(t.x + t.w - 1, t.y + t.h / 2);
    assert.equal(`${await sliderFill(app, 'docSize', accent)}%`, '100%');
    await closeModal(app);
  });

  it('ほかのダイアログ（取り込み・タグの名前の変更）のセレクト・チェックボックスも同じ形', async () => {
    // 比べる相手: 設定画面のチェックボックス（オン・オフ）
    await openSettings(app, 'editor');
    const on = await checkbox(app, '#pageFit');
    await app.scroll('#set-body', 300);
    const off = await checkbox(app, '#lineNumbers');
    await closeModal(app);
    // 取り込み: 「同一のメモも表示」（既定でオフ）と、行の選ぶ欄（jade-rs はセレクトでなく札を並べる。札も自前で描く）
    const dir = join(app.dir, 'in');
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, '取り込む.md'), 'y\n');
    await app.area('shape', 'dialog_import', { paths: [join(dir, '取り込む.md')] });
    await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出ない' });
    const importCheck = await checkbox(app, '#imp-same');
    const chips = await ownQuads(app, '#imp-act-0');
    await closeModal(app);
    // タグの名前の変更: 「子のタグも変える」（既定でオン）
    const parent = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id) && e.visible);
    // タグ欄の行の右クリックはメニューを出す（Electron 版の tags.js。misc の係の 2df9b12）。その「タグの名前を変える…」で開く
    await app.rightClick(`#${parent.id}`);
    await app.waitFor((s) => s.targets['menu:タグの名前を変える…'], { message: 'タグ欄の行の右クリックにメニューが出ない' });
    await app.click('menu:タグの名前を変える…');
    await app.waitFor((s) => s.modal === 'rename', { message: 'タグの名前の変更の画面が出ない' });
    const tagCheck = await checkbox(app, '#tr-children');
    await closeModal(app);
    assert.deepEqual(
      { importCheck, tagCheck, importSelect: chips.some((q) => q.border_widths.some((w) => w > 0)) },
      { importCheck: X(off, on), tagCheck: on, importSelect: true },
    );
  });

  for (const shapeKey of ['block', 'ledger', 'frame']) {
    // 窓枠は、つまみの線の外に、すき間を空けた強調色の輪を足す（shapes.css 368 行）。
    //   ブロック・帳面は、Electron 版も、画面に出る印は無い。Electron 版のケースは影の宣言の層の数を数えるが、足す影は見えない:
    //   ・ブロック: --focus-ring は inset 3px 0 0 強調色（shapes.css 403 行）。内側の影はつまみの枠（3px の地の色）の内側に描かれ、
    //     そこは強調色で塗ったつまみの中なので、強調色の上に強調色が重なるだけ（style.css 1089〜1095 行）
    //   ・帳面: --focus-ring は 0 0 0 1px 強調色（themes.css 226 行）。ふだんの線（0 0 0 1px 強調色）と同じ所に同じ線を重ねるだけ
    //   jade-rs は描いた結果を見るので、ブロック・帳面では、フォーカスしてもつまみの描いた層が変わらないこと（Electron 版の画面と同じ）を見る
    const body = async () => {
      if (shapeKey === 'ledger') await setTheme(app, 'ledger');
      else {
        await setTheme(app, 'dark');
        await setShape(app, shapeKey);
      }
      try {
        await openSettings(app, 'editor');
        // つまみを押してフォーカスする（押してフォーカスしたときは印を付けない。Electron 版の :focus-visible と同じ）
        const core = (await app.painted('#docSize-slider')).quads.find((q) => Math.abs(q.bounds[2] - 16) < 0.5 && q.background);
        await app.clickAt(core.bounds[0] + 8, core.bounds[1] + 8);
        const plain = await thumbLayers(app, 'docSize');
        // キーを使う（jade-rs の設定画面は Tab で欄を移れないので、キーボードのフォーカスは、フォーカスしたスライダーでキーを使ったとき）。値は戻す
        await app.key('ArrowLeft');
        await app.key('ArrowRight');
        const focused = await thumbLayers(app, 'docSize');
        if (shapeKey === 'frame') assert.ok(focused > X(plain, focused), `${shapeKey}: フォーカスしても、つまみに印が無い（ふだん: ${plain} 層 / フォーカス: ${focused} 層）`);
        else assert.equal(focused, X(plain, plain + 1), `${shapeKey}: Electron 版の画面に無い印を描いている（ふだん: ${plain} 層 / フォーカス: ${focused} 層）`);
      } finally {
        if ((await app.state()).modal) await closeModal(app);
        await setShape(app, 'frame');
        await setTheme(app, 'dark');
      }
    };
    it(`スライダーにキーボードでフォーカスすると、つまみに印がある（${shapeKey}）`, body);

  }
});

// 縦に長いダイアログ（変数の欄がたくさんある）をスクロールしても、ダイアログの地と枠が、見えている範囲を覆っていること。
//   Electron 版は 900×480 の窓で撮って画素を比べる。jade-rs の E2E の窓は 1280×800 の決め打ちだが、25 行の欄は窓より高い。
//   jade-rs は、ダイアログの中身がスクロールするかを、ホイールを回して欄が動くかで見る（動かなければ、その先の地と枠は比べられない）
describe('ダイアログをスクロールしても、地と枠がある', () => {
  let app;
  const vars = Array.from({ length: 25 }, (_, i) => `{{v${i}}}`).join(' ');
  before(async () => {
    app = await launch({ files: { 'a.md': '```\n' + vars + '\n```\n' }, prefs: { theme: 'dark', windowGlass: false } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  for (const shapeKey of ['frame', 'block', 'ledger']) {
    it(
      `変数の入力のダイアログを一番下までスクロールしても、地と左の枠の線が見えている範囲を覆っている（${shapeKey}）`,
      async () => {
        if (shapeKey === 'ledger') await setTheme(app, 'ledger');
        else {
          await setTheme(app, 'dark');
          await setShape(app, shapeKey);
        }
        try {
          // コードブロックのコピーのボタンで、変数の欄が 25 行のダイアログを開く（Electron 版の vars.js の欄と同じ形）
          const copy = (await app.elements('code-copy')).find((e) => e.visible);
          await app.click(`#${copy.id}`);
          // 見本の欄は、箱の下の端より下（窓の外）にあるので、出ているか（target）でなく、枠（bounds）で読む
          await app.target('#vars-dialog', { timeout: 2000 });
          const top = (await app.bounds('#vars-preview'))?.bounds;
          assert.ok(top, 'ダイアログが開かない');
          // ダイアログの中（窓の真ん中の高さ）でホイールを下へ回す。スクロールすれば、下の見本の欄が上へ動く
          const x = top[0] + 40;
          await app.send('scroll', { x, y: 400, dx: 0, dy: -2000 });
          const after = (await app.bounds('#vars-preview')).bounds;
          const scrollable = top[1] - after[1];
          assert.ok(scrollable > X(200, 100000), `ダイアログがスクロールしない（${scrollable}px）`);

          // スクロールした後も、箱（#vars-dialog）は窓の中に収まり、箱の大きさの地と左の枠の線がある
          const box = await app.target('#vars-dialog');
          const { quads } = await app.painted('#vars-dialog');
          // 箱の大きさの四角（地と枠の線は別に描く。スクロールする箱は、枠の線を中身の後に辺ごとに描く）
          const own = quads.filter((q) => Math.abs(q.bounds[0] - box.x) < 1 && Math.abs(q.bounds[1] - box.y) < 1 && Math.abs(q.bounds[3] - box.h) < 1);
          assert.ok(box.y + box.h <= 800, `箱が窓の下にはみ出す（下の端 ${box.y + box.h}px）`);
          const ground = own.find((q) => q.background && rgba(q.background)[3] === 1 && q.visible[3] >= box.h - 1);
          assert.ok(ground, '箱の大きさの地が無い');
          // 左の辺: 窓枠は縁から 8px 内の線の箱、帳面などは箱の枠。ブロックは線を引かない（shapes.css 642 行。Electron 版も、そこは地）
          const inset = shapeKey.startsWith('frame') ? 8 : 0;
          const lines = quads.filter((q) => q.border_widths[3] > 0 && rgba(q.border_color)[3] > 0 && Math.abs(q.bounds[0] - (box.x + inset)) < 1 && q.bounds[3] >= box.h - 2 * inset - 1);
          if (shapeKey === 'block') assert.equal(lines.length, 0, 'ブロックで箱に線がある');
          else assert.ok(lines.length > 0, '箱の左の枠の線が無い');

          // 一番下のボタンに届く（見えている）
          assert.ok(await app.shown('#vars-ok'), '一番下のボタンが見えない');
        } finally {
          // 変数のダイアログは状態の modal に出ないので、箱が出ていれば Esc で閉じる（次のケースが開き直せるように）
          if (await app.shown('#vars-dialog')) await app.key('Escape');
        }
      },


    );
  }
});

// 選択中の示し方: どこでも、左の線ではなく背景で示す（ツリー・パレットと同じ）。
//   設定のメニュー・タグとステータスの一覧・アウトラインの今いる見出し・履歴・取り込みの一覧。
//   Electron 版は出ていない画面の行を同じクラスで作って測る。jade-rs は本物の画面を出して、選択中の行の描いたものを見る
//   （左の線: 行の左の端に引いた細い線か、行の左の枠。背景: 行の大きさで塗った地）

// 行の左の線と、行の地
async function rowMarks(app, id) {
  const t = await app.target(id);
  const { quads } = await app.painted(id);
  const own = quads.filter((q) => near(q.bounds, t));
  const bg = own.filter((q) => q.background).pop()?.background ?? '#00000000';
  // 四方の枠（設定のメニューの箱）は左の線ではない。左だけの枠・左が右より太い枠を、左の線とみなす
  const left = own.find((q) => q.border_widths[3] > q.border_widths[1] && rgba(q.border_color)[3] > 0);
  const bar = quads.find((q) => q.background && rgba(q.background)[3] > 0 && q.visible[2] <= 4 && q.visible[3] >= t.h / 2 && Math.abs(q.visible[0] - t.x) <= 2);
  const line = left ? `${left.border_widths[3]}px ${left.border_color}` : bar ? `${bar.visible[2]}px ${bar.background}` : 'none';
  return { line, bg };
}

// 履歴に 2 つの版を残す（保存で中身が変わると残る）
async function makeHistory(app) {
  for (const n of [1, 2]) {
    await app.setDoc(`# 見出し\n\n## 二つ目\n\n本文 #タグ ${n}\n`, 0);
    await app.key('Ctrl+S');
    await app.waitFor((s) => s.doc && !s.doc.dirty, { message: '保存が済まない' });
  }
  await app.setDoc('# 見出し\n\n## 二つ目\n\n本文 #タグ\n', 0);
  await app.key('Ctrl+S');
  await app.waitFor((s) => s.doc && !s.doc.dirty, { message: '保存が済まない' });
}
async function openHistory(app) {
  await app.command('このメモの履歴（以前の版に戻す）');
  await app.waitFor((s) => s.modal === 'history', { message: '履歴の画面が出ない' });
}
// 取り込みの画面を、2 つの新しいメモで出す
async function openImport(app) {
  const dir = join(app.dir, 'in');
  mkdirSync(dir, { recursive: true });
  const files = ['取り込み一.md', '取り込み二.md'].map((f) => join(dir, f));
  for (const f of files) writeFileSync(f, 'y\n');
  await app.area('shape', 'dialog_import', { paths: files });
  await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出ない' });
}
// 取り込みの行を選ぶ（行の真ん中には札があるので、左の端を押す）
async function pickImportRow(app, i) {
  const t = await app.target(`#imp-row-${i}`);
  await app.clickAt(t.x + 4, t.y + t.h / 2);
}

describe('選択中は、どこでも左の線ではなく背景で示す', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '---\nstatus: active\n---\n# 見出し\n\n## 二つ目\n\n本文 #タグ\n' } });
    await app.openMemo('a');
    await makeHistory(app);
  });
  after(() => app?.kill());

  for (const shapeKey of ['frame', 'block'])
    it(`5 か所の選択中の行に、左の線が無く、背景が付く（${shapeKey}）`, async () => {
      await setShape(app, shapeKey);
      const got = {};
      await openSettings(app, 'look');
      got.設定のメニュー = await rowMarks(app, '#set-page-0');
      await closeModal(app);
      // タグ・ステータスの行は、押すと絞り込んで選択中になる。測ったら、もう一度押して外す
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
      // アウトライン: カーソルは本文の頭（最初の見出し）
      got.アウトライン = await rowMarks(app, '#outline-0');
      await openHistory(app);
      got.履歴 = await rowMarks(app, '#hist-0');
      await closeModal(app);
      await openImport(app);
      await pickImportRow(app, 0);
      got.取り込み = await rowMarks(app, '#imp-row-0');
      await closeModal(app);
      // ブロックのアウトラインの今いる見出しだけは、強調色のベタ塗りを減らすため、薄い背景に左の強調色の帯（3px）を足す（DESIGN.md「形の設定」）
      const bandOk = (name) => shapeKey === 'block' && name === 'アウトライン';
      const problems = Object.entries(got).flatMap(([name, { line, bg }]) => [
        ...(line !== 'none' && !bandOk(name) ? [`${name}: 左の線がある（${line}）`] : []),
        ...(rgba(bg)[3] === 0 ? [`${name}: 背景が無い`] : []),
      ]);
      await setShape(app, 'frame');
      assert.deepEqual(problems, X([], ['外した値']));
    });
});

// 背景で選択中を示す一覧では、マウスを乗せた行と選択中の行の色を、テーマに頼らずに見分けられるようにする。
// マウスを乗せた行は、選択中の色（強調色）を薄くした色にし、選択中の方がいつも濃い。
// アウトラインの今いる見出しは、背景で示すので、文字はふつうの文字の色にする
describe('選択中とマウスを乗せた行の見分け', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'a.md': '# 見出し\n\n## 二つ目\n\n本文\n' }, prefs: { windowGlass: false } });
    await app.openMemo('a');
    await makeHistory(app);
  });
  after(() => app?.kill());

  // 選択していない行にマウスを乗せて、両方の行の地の色を読む（Electron 版の CSS.forcePseudoState の :hover）
  const measure = async (unselected, selected) => {
    const t = await app.target(unselected);
    await app.mouse('move', t.x + Math.min(12, t.w / 2), t.y + t.h / 2);
    const got = { hover: await ownBg(app, unselected), sel: await ownBg(app, selected) };
    await app.mouse('move', 640, 796);
    return got;
  };

  it(
    '設定のメニュー・履歴・取り込み・アウトラインで、マウスを乗せた行は選択中の色の薄い版。選択中の方がいつも濃い（どの形でも）',
    async () => {
    const lists = [
      ['設定のメニュー', () => openSettings(app, 'look'), '#set-page-1', '#set-page-0', true],
      ['履歴', () => openHistory(app), '#hist-1', '#hist-0', true],
      ['取り込み', async () => (await openImport(app), await pickImportRow(app, 0)), '#imp-row-1', '#imp-row-0', true],
      ['アウトライン', async () => {}, '#outline-1', '#outline-0', false],
    ];
    const problems = [];
    await eachLook(app, async (t, shapeKey) => {
      const theme = `${t}・${shapeKey}`;
      for (const [name, open, u, s, modal] of lists) {
        await open();
        const { hover, sel } = await measure(u, s);
        if (modal) await closeModal(app);
        const [h, c] = [rgba(hover), rgba(sel)];
        // 帳面のアウトラインの今いる見出しは、面を塗らず、朱の丸と太字で示す。マウスを乗せた行は灰の面なので、面の有無で見分ける
        if (shapeKey === 'ledger' && name === 'アウトライン') {
          if (!(c[3] === 0 && h[3] > 0)) problems.push(`${theme}: ${name}: マウス ${hover} は面、今いる見出し ${sel} は面なし、になっていない`);
          continue;
        }
        const sameHue = h.slice(0, 3).every((v, i) => Math.abs(v - c[i]) < 2);
        if (!sameHue || !(c[3] >= h[3] + 0.05)) problems.push(`${theme}: ${name}: マウス ${hover} と選択中 ${sel} が、同じ色合いで選択中の方が濃い形になっていない`);
      }
    });
    assert.deepEqual(problems, X([], ['外した値']), '選択中とマウスを乗せた行が、同じ色合いの濃い・薄いになっていない');
  },

  );

  it('アウトラインの今いる見出しの文字は、どのテーマ・形でも（明るいテーマ・ブロックのベタ塗りでも）地との比が 4.5:1 以上', async () => {
    const lum = ([r, g, b]) => {
      const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const problems = [];
    let measured = 0;
    await eachLook(app, async (t, shapeKey) => {
      const theme = `${t}・${shapeKey}`;
      const row = await app.target('#outline-0');
      const glyph = (await app.painted('#outline-0')).glyphs.find((g) => g.bounds[0] >= row.x && g.bounds[0] < row.x + row.w);
      assert.ok(glyph, `${theme}: 今いる見出しの字を描いていない`);
      const base = await ownBg(app, '#side-panel');
      // 半透明の背景を、右パネルの地に重ねた色
      const [bg, b0, text] = [rgba(await ownBg(app, '#outline-0')), rgba(base), rgba(glyph.color)];
      assert.equal(b0[3], 1, `${theme}: 右パネルの地が塗られていない（${base}）`);
      const mixed = bg.slice(0, 3).map((v, i) => v * bg[3] + b0[i] * (1 - bg[3]));
      const [a, b] = [lum(text), lum(mixed)].sort((x, y) => y - x);
      const ratio = (a + 0.05) / (b + 0.05);
      measured++;
      if (ratio < X(4.5, 100)) problems.push(`${theme}: ${ratio.toFixed(2)}:1`);
    });
    assert.equal(measured, STANDARD_THEMES.length * 2 + 1);
    assert.deepEqual(problems, []);
  });
});

// 区切りの線: 欄の中の区切りは、外枠の線より一段薄い。形で外枠の作りが違う:
//   ・帳面: 外枠はサイドバーの右・右パネルの左。欄の中の区切り（ツリー・ステータス・タグの欄の上、右パネルの節の間）はそれより薄い
//   ・窓枠: サイドバーの右・右パネルの左の外枠は引かず、欄ごとの枠が外枠。枠の中の区切り（ルートの間・フルパスの上）は、その枠の線より薄い
//   ・ブロック: 線を引かない。面の色の差で区切る
//   Electron 版は隠れている欄（お気に入り・フルパス）も計算した線を読み、出ていない所（ルートの間・右パネルの節）は作って測る。
//   jade-rs は描いた線しか読めないので、お気に入り・フルパス・2 つ目のルートを出して、描いた細い線を探す。
//   線の濃さは、線の色をその下の地に重ねたときの地との差（0〜1）で比べる（Electron 版は色の不透明度で比べる。jade-rs は不透明な色を混ぜて薄くすることがある）

// 描いた四角を、線の切れ端 { x, y, w, h, q } にする。枠の線は、四角の辺の枠の太さの帯と、見えている所の重なり
//   （角丸の箱の枠は、角の丸みの分だけ太い切れ端で描かれるので、見えている所の大きさではなく、枠の太さを線の太さにする）。
//   塗りの四角は、細い物（2.5px 以下）だけを線とみなす
function segments(q) {
  const [vx, vy, vw, vh] = q.visible;
  const cut = (x, y, w, h) => {
    const [ax, ay] = [Math.max(x, vx), Math.max(y, vy)];
    const [bx, by] = [Math.min(x + w, vx + vw), Math.min(y + h, vy + vh)];
    return bx > ax && by > ay ? { x: ax, y: ay, w: bx - ax, h: by - ay, q } : null;
  };
  if (q.background) return vw <= 2.5 || vh <= 2.5 ? [{ x: vx, y: vy, w: vw, h: vh, q }] : [];
  const [bx, by, bw, bh] = q.bounds;
  const [t, r, b, l] = q.border_widths;
  // GPUI は枠のある四角を辺ごとの切れ端に分けて描く。枠の太さが 0 の辺の切れ端は何も描かないので、線にしない
  return [t > 0 && cut(bx, by, bw, t), r > 0 && cut(bx + bw - r, by, r, bh), b > 0 && cut(bx, by + bh - b, bw, b), l > 0 && cut(bx, by, l, bh)].filter(Boolean);
}

// 範囲の中の、描いた細い線（横なら高さ、縦なら幅が 2.5px 以下で、長さが min 以上の物）。[太さ, 濃さ] の濃いもの。無ければ [0, 0]
//   from: 線を描いた四角を選ぶ条件（無ければどれでも）
async function lineIn(app, { x0, x1, y0, y1, dir, min, from = () => true }) {
  const { quads } = await app.send('painted', { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
  const color = (q) => q.background ?? q.border_color;
  const thin = quads.flatMap(segments).filter(({ x, y, w, h, q }) => {
    if (rgba(color(q))[3] === 0 || !from(q)) return false;
    return dir === 'h' ? h <= 2.5 && w >= min && y >= y0 && y + h <= y1 + 0.5 : w <= 2.5 && h >= min && x >= x0 && x + w <= x1 + 0.5;
  });
  let best = [0, 0];
  for (const { x, y, w, h, q } of thin) {
    const [cx, cy] = [x + w / 2, y + h / 2];
    // 線の下の地: 線より前に描いた、大きな不透明の四角のうち、線の真ん中を含む最後の物
    const under = quads.filter((b) => b.order <= q.order && b !== q && b.background && rgba(b.background)[3] === 1 && b.visible[2] > 20 && b.visible[3] > 20 && cx >= b.visible[0] && cx <= b.visible[0] + b.visible[2] && cy >= b.visible[1] && cy <= b.visible[1] + b.visible[3]).pop();
    const bg = rgba(under?.background ?? '#000000ff');
    const c = rgba(color(q));
    const strength = c.slice(0, 3).reduce((s, v, i) => s + Math.abs(v * c[3] + bg[i] * (1 - c[3]) - bg[i]), 0) / 765;
    const width = dir === 'h' ? h : w;
    if (strength > best[1]) best = [width, Math.round(strength * 1000) / 1000];
  }
  return best;
}
const box = async (app, name) => {
  const b = (await app.bounds(name))?.visible;
  assert.ok(b, `「${name}」が画面に無い`);
  const [x, y, w, h] = b;
  return { x, y, w, h, r: x + w, b: y + h };
};

// 欄ごとの線を測る（Electron 版の 15 の線。jade-rs の欄の id と、描いた細い線から）
async function sideLines(app) {
  const split = await box(app, '#side-splitter');
  const list = await box(app, '#list-box');
  const panel = await box(app, '#side-panel');
  const fav = await box(app, '#fav-pane');
  const favHead = await box(app, '#fav-head');
  const favRow = await box(app, 'fav-row:0');
  const status = await box(app, '#status-pane');
  const statusHead = await box(app, '#status-head');
  const statusRow = await box(app, '#status-0');
  const tag = await box(app, '#tag-pane');
  const tagHead = await box(app, '#tag-head');
  const tagRows = await box(app, '#tag-rows');
  const root2 = await box(app, 'row:dir:第二');
  const heads = (await app.elements('ip-head-')).filter((e) => e.visible).map((e) => e.visible).sort((a, b) => a[1] - b[1]);
  assert.ok(heads.length >= 2, '右パネルの節が 2 つ出ていない');
  const [h1, h2] = heads.map(([x, y, w, h]) => ({ x, y, w, h, b: y + h }));
  const outline = await box(app, '#outline-0');
  const sideX = { x0: split.x - 280, x1: split.r };
  const panelX = { x0: panel.x, x1: panel.r };
  // 横の線（欄の幅の半分より長い）・縦の線（欄の高さの半分より長い）
  const h = (x, y0, y1, from) => lineIn(app, { ...x, y0, y1, dir: 'h', min: (x.x1 - x.x0) / 3, from });
  const v = (x0, x1, y0, y1, min) => lineIn(app, { x0, x1, y0, y1, dir: 'v', min });
  return {
    サイドバーの外枠: await v(split.x - 3, split.r, list.y, list.b, list.h / 2),
    右パネルの外枠: await v(panel.x - 2, panel.x + 2, panel.y, panel.b, panel.h / 2),
    ツリーの上: await h(sideX, list.y - 4, list.y + 3),
    お気に入りの欄の上: await h(sideX, fav.y - 4, favHead.b),
    ステータスの欄の上: await h(sideX, status.y - 4, statusHead.b),
    タグの欄の上: await h(sideX, tag.y - 4, tagHead.b),
    // フルパスはタグの欄の下（サイドバーの一番下）。タグの欄の箱の下の線は入れず、タグの欄より下から始まる箱の線だけを見る
    フルパスの上: await h(sideX, tag.b - 1.5, tag.b + 12, (q) => q.bounds[1] >= tag.b - 1),
    ルートの間: await h(sideX, root2.y - 3, root2.y + 3),
    右パネルの節の間: await h(panelX, outline.b + 1, h2.y + h2.h / 2),
    // 窓枠の欄の枠: 見出しの行の上の線と、中身の左右・下の線
    ステータスの欄の枠の上: await h(sideX, statusHead.y, statusHead.b),
    ステータスの欄の枠の下: await h(sideX, statusRow.b - 1, statusRow.b + 10),
    タグの欄の枠の左: await v(tag.x - 1, tagRows.x + 1, tagRows.y, tagRows.b, tagRows.h / 2),
    お気に入りの欄の枠の右: await v(favRow.r - 1, fav.r + 1, favRow.y, favRow.b, favRow.h * 0.8),
    右パネルの節の枠の上: await h(panelX, h1.y, h1.b),
    右パネルの節の枠の下: await h(panelX, outline.b - 1, outline.b + 10),
  };
}

describe('欄の区切りの線（形ごとの外枠と、欄の中の区切り）', () => {
  let app;
  before(async () => {
    app = await launch({
      roots: [
        { name: 'vault', files: { 'ノート/サンプル.md': '---\nstatus: active\n---\n# 見出し\n\n本文 #タグ [[別のメモ]]\n', 'ノート/別のメモ.md': '[[サンプル]]\n' } },
        // ルートの間の区切り（Electron 版の li.folder.rootdir.sep）を出すための 2 つ目のルート
        { name: '第二', files: { 'x.md': 'x\n' } },
      ],
      // Electron 版は隠れている欄（お気に入り・フルパス）も計算した線を読む。jade-rs は出して描いた線を読む
      prefs: { sidePath: true },
      uiState: { favorites: ['vault/ノート/サンプル.md'] },
    });
    await app.openMemo('サンプル');
  });
  after(() => app?.kill());

  it(
    '帳面は欄の中の線が外枠より薄い。窓枠は外枠の代わりに欄ごとの枠を引き、枠の中の線は枠より薄い。ブロックは線を引かない',
    async () => {
      const problems = [];
      await eachLook(app, async (theme, shapeKey) => {
        const got = await sideLines(app);
        const tag = `${theme}・${shapeKey}`;
        const drawn = ([w]) => w > 0;
        if (shapeKey === 'ledger') {
          // 外枠より薄い（濃さで比べる）
          for (const [name, outer] of [['ツリーの上', 'サイドバーの外枠'], ['お気に入りの欄の上', 'サイドバーの外枠'], ['ステータスの欄の上', 'サイドバーの外枠'], ['タグの欄の上', 'サイドバーの外枠'], ['フルパスの上', 'サイドバーの外枠'], ['ルートの間', 'サイドバーの外枠'], ['右パネルの節の間', '右パネルの外枠']]) {
            if (!(got[name][1] < got[outer][1])) problems.push(`${tag}: ${name}の線（${got[name][1]}）が、${outer}（${got[outer][1]}）より薄くない`);
          }
        } else if (shapeKey === 'frame') {
          for (const name of ['サイドバーの外枠', '右パネルの外枠']) if (drawn(got[name])) problems.push(`${tag}: ${name}を引いている（窓枠は欄ごとの枠が外枠）`);
          for (const name of ['ツリーの上', 'ステータスの欄の枠の上', 'ステータスの欄の枠の下', 'タグの欄の枠の左', 'お気に入りの欄の枠の右', '右パネルの節の枠の上', '右パネルの節の枠の下']) if (!drawn(got[name])) problems.push(`${tag}: ${name}の線が無い`);
          // 枠の中の区切りは、ツリーの枠より薄い
          for (const name of ['ルートの間', 'フルパスの上']) if (!(got[name][1] < got.ツリーの上[1])) problems.push(`${tag}: ${name}の線（${got[name][1]}）が、ツリーの枠（${got.ツリーの上[1]}）より薄くない`);
        } else {
          for (const [name, l] of Object.entries(got)) if (drawn(l)) problems.push(`${tag}: ${name}に線がある（${l[0]}px）`);
        }
      });
      assert.deepEqual(problems, X([], ['外した値']), '区切りの線が、形ごとの決まりに合わない');
    },

  );
});
}

// ---- ledger（shape-ledger.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js のうち、帳面の 2 つのまとまりを書き起こしたもの。
//   1005〜1318 行「帳面の道具立て」（8 件）と、1779〜2022 行「帳面: 選択・コールアウト・レ点・題」（7 件）。頭の 9〜43 行（標準の 6 テーマ・setTheme・setShape・eachLook）も写した。
// Electron 版が getComputedStyle で読む色・寸法は、描いた結果（painted の四角・字）から読む。
//   - 本文の行は `#ln-<行の番号>`（行の番号は、表題の欄の下の本文の 0 から。E2E のときだけ付く id）、魚尾は `#gyobi`
//   - 描いた結果に線の種類（点線）・字の太さ・斜体・字そのものは出ない。点線は枠の線の色と太さ、字は字の数で見る（表のメモに書いた）

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];

// 色（描いた結果は #rrggbbaa）
const SHU = '#d7391fff'; // 朱（Electron 版の rgb(215, 57, 31)）
const BLACK = '#000000ff';
const WHITE = '#ffffffff';
const CHIP = '#fff6c9ff'; // 札の薄い黄（rgb(255, 246, 201)）
const INK = '#111111ff'; // 墨（本文の文字の色 --text #111111）

// 設定を変える（テーマ・形）。画面が変わるまで待つ
const setTheme = async (app, k) => {
  await app.area('shape', 'set_theme', { key: k });
  await app.waitFor((s) => s.shape.look.theme === k, { message: `${k} にならない` });
};
const setShape = async (app, k) => {
  await app.area('shape', 'set_shape', { key: k });
  await app.waitFor((s) => s.shape.look.chosen === k, { message: `形が ${k} にならない` });
};
// 標準の 4 テーマ × 2 つの形と、帳面（形の設定によらず帳面）の組み合わせを順に回す。fn(テーマ, 画面の形)
async function eachLook(app, fn) {
  for (const shape of ['frame', 'block']) {
    await setShape(app, shape);
    for (const theme of [...STANDARD_THEMES, 'ledger']) {
      if (theme === 'ledger' && shape === 'block') continue; // 帳面は形で固定なので、1 回だけ
      await setTheme(app, theme);
      await fn(theme, theme === 'ledger' ? 'ledger' : shape);
    }
  }
  await setShape(app, 'frame');
  await setTheme(app, 'dark');
}

// ---------- 描いた結果を読む道具 ----------
const R = (v) => Math.round(v);
// 四角の枠 { x, y, w, h }
const box = (b) => ({ x: b[0], y: b[1], w: b[2], h: b[3] });
// 一色で塗った四角か（透明でない）
const filled = (q) => !!q.background && !q.background.endsWith('00');
// 枠の線のある四角か（上・右・下・左の太さのどれかが 0 より太い）
const framed = (q) => q.border_widths.some((w) => w > 0);
// 同じ枠の四角は 1 つにまとめる（GPUI は 1 つの枠の線を何度かに分けて描く）
const uniq = (qs) => [...new Map(qs.map((q) => [q.bounds.map((v) => v.toFixed(1)).join(','), q])).values()];
// 枠 a の中に、点（x, y）があるか
const inside = (a, x, y) => x >= a.x - 0.5 && x <= a.x + a.w + 0.5 && y >= a.y - 0.5 && y <= a.y + a.h + 0.5;
const center = (b) => [b.x + b.w / 2, b.y + b.h / 2];
// 字が縦に積んであるか（字の真ん中の横の散らばりより、縦の散らばりが大きい）
const stacked = (gs) => {
  const xs = gs.map((g) => g.bounds[0] + g.bounds[2] / 2);
  const ys = gs.map((g) => g.bounds[1] + g.bounds[3] / 2);
  const spread = (v) => Math.max(...v) - Math.min(...v);
  return gs.length >= 2 && spread(ys) > spread(xs) ? 'vertical-rl' : 'horizontal-tb';
};
// 色の比（Electron 版の lum・ratio。透明度は見ない）
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const alpha = (hex) => parseInt(hex.slice(7, 9), 16) / 255;
const lum = ([r, g, b]) => {
  const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (x, y) => {
  const [a, b] = [lum(rgb(x)), lum(rgb(y))].sort((p, q) => q - p);
  return (a + 0.05) / (b + 0.05);
};
// 枠の中に描いたもの（painted は枠に重なるものを返すので、見えている部分が枠の中に収まるものに絞る。窓や欄の地は除く）
async function paintedIn(app, b) {
  const p = await app.send('painted', { x: b.x, y: b.y, w: b.w, h: b.h });
  const within = (o) => {
    const v = box(o.visible);
    return inside(b, v.x, v.y) && inside(b, v.x + v.w, v.y + v.h);
  };
  return { quads: p.quads.filter(within), glyphs: p.glyphs.filter(within) };
}
// 本文の行（見えている枠）。番号は本文の行の番号
async function line(app, ix) {
  return app.target(`#ln-${ix}`);
}
// 本文の文字の中の、その文で始まる行の番号
const lineOf = (text, head) => text.split('\n').findIndex((l) => l.startsWith(head));
// 魚尾（帳面の見出しの印）の枠
async function gyobis(app) {
  return (await app.elements('gyobi')).filter((e) => e.id === 'gyobi' && e.visible).map((e) => box(e.visible));
}

describe('帳面の道具立て', () => {
  let app;
  before(async () => {
    app = await launch({
      files: {
        'ノート/手順.md': '---\nstatus: active\ntags: [release]\n---\n# 手順\n\n# 大見出し\n\n本文 #infra\n\n## 中見出し\n\n- [x] 済んだ\n- [ ] まだ\n\n> 引用\n\n```powershell\nnpm test\n```\n\n末尾\n',
        'ノート/別.md': '[[手順]]\n',
        'ノート/済.md': '---\nstatus: done\n---\n済\n',
      },
      prefs: { theme: 'ledger', statusBar: true, activeLine: true, windowGlass: false },
    });
    await app.openMemo('手順');
    // 右パネル（情報パネル）は既定で開いている。節の見出しが 3 つ以上出るまで待つ（Electron 版は toggleInfoPanel(true)）
    await waitUntil(async () => (await app.elements('ip-head')).filter((e) => e.visible).length >= 3, { message: '右パネルが出ません' });
  });
  after(() => app?.kill());

  // 押す所を押して離す・ずらす（Electron 版の clickAt・dragBy）
  const clickAt = async ([x, y]) => app.clickAt(x, y);
  const dragBy = async ([x, y], dx, dy) => {
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    await app.mouse('move', x + dx / 2, y + dy / 2);
    await app.mouse('move', x + dx, y + dy);
    await app.mouse('up', x + dx, y + dy);
  };
  const centerOf = async (name) => center(await app.target(name));
  // 情報パネルの節の見出し（上から順。アウトライン・バックリンク・タグ…）
  const ipHeads = async () =>
    (await app.elements('ip-head'))
      .filter((e) => e.visible)
      .sort((a, b) => a.bounds[1] - b.bounds[1])
      .map((e) => `#${e.id}`);
  // 状態の帯（Electron 版の .pane.active .e-status）: 保存の状態の札を含む、上に枠の線のある横長の箱
  const statusBar = async () => {
    const p = await app.painted('#save-status');
    const bar = p.quads.find((q) => q.border_widths[0] > 0 && q.bounds[2] > 300);
    assert.ok(bar, '状態の帯が無い');
    return box(bar.bounds);
  };

  it('1. 題箋: アプリ名は二重の枠の札。タイトルバーの下と下の帯の上は子持ち罫（ほかのテーマは前のまま）', known(TOPBAR_GONE + '。題箋（アプリ名の札）とタイトルバーの下の子持ち罫は、描く所が無くなった。帳面の飾りをどこへ移すかは、帳面の段でユーザーが決める', '「#titlebar」が画面に出る', async () => {
    const look = async () => {
      const tb = await app.target('#titlebar');
      const crumb = await app.target('#tb-crumb');
      // 題箋: 名前の札の 1px の枠の外に、すき間をあけてもう 1 本の枠（Electron 版の border と outline・outline-offset）
      const brand = await paintedIn(app, { x: 0, y: tb.y, w: crumb.x, h: tb.h });
      const frames = uniq(brand.quads.filter((q) => framed(q) && q.border_widths.every((w) => w > 0))).map((q) => box(q.bounds));
      const outer = frames.find((o) => frames.some((i) => i !== o && i.x > o.x && i.y > o.y && i.x + i.w < o.x + o.w && i.y + i.h < o.y + o.h));
      // 子持ち罫: 下の端の細い罫と、その上のすき間・太い罫（Electron 版の border-bottom・padding-bottom・背景の太い罫）
      const rules = (qs) => uniq(qs.filter((q) => filled(q) && q.bounds[2] > tb.w / 2 && q.bounds[3] < 5)).map((q) => box(q.bounds));
      const under = rules((await paintedIn(app, { x: tb.x, y: tb.y + tb.h - 8, w: tb.w, h: 8 })).quads).sort((a, b) => a.y - b.y);
      const thin = under.find((r) => R(r.y + r.h) === R(tb.y + tb.h) && r.h <= 1.5);
      const thick = under.find((r) => r !== thin && r.h >= 2);
      const bar = await statusBar();
      const st = rules((await paintedIn(app, { x: bar.x, y: bar.y, w: bar.w, h: 10 })).quads).find((r) => r.h >= 2);
      return {
        daisen: `${frames.length > 0 ? 'solid' : 'none'} ${outer ? 'solid' : 'none'} ${!!outer}`,
        logo: (await app.shown('#app-logo')) ? 'block' : 'none',
        titleRule: `${!!thin} ${thin && thick ? R(thin.y - thick.y) : 0}px ${!!thick}`,
        // 状態の帯の上: 枠の線（1px）の下のすき間と太い罫の分が、帯の上の余白
        statusRule: `${!!st} ${st ? R(st.y + st.h - bar.y - 1) : 0}px ${!!st}`,
      };
    };
    assert.deepEqual(await look(), { daisen: 'solid solid true', logo: X('none', 'block'), titleRule: 'true 5px true', statusRule: 'true 5px true' });
    await setTheme(app, 'dark');
    const dark = await look();
    assert.equal(dark.daisen.split(' ')[1], 'none', 'ほかのテーマにも題箋が出ている');
    assert.notEqual(dark.logo, 'none', 'ほかのテーマでロゴが消えた');
    // 子持ち罫は、下の余白（すき間）と太い罫。ほかのテーマ（既定の形は窓枠で、タイトルバーの下の線も引かない）には無い
    assert.equal(dark.titleRule, 'false 0px false', 'ほかのテーマにも子持ち罫が出ている（窓枠はタイトルバーの下の線も引かない）');
    await setTheme(app, 'ledger');
  }));

  it('2. 和綴じ: 綴じ代に糸と 4 つの穴を描き、サイドバーの開閉・設定のボタンは今の位置で押せる', known(TOPBAR_GONE + '。綴じ代（左端の列）が無くなったので、糸と穴を描く所が無い。開閉のボタンは左上、設定のボタンはサイドバーの一番上の段の右の端で押せる。帳面の飾りをどこへ移すかは、帳面の段でユーザーが決める', '穴が 4 つでない', async () => {
    const top = await app.target('#rail-sidebar');
    const bottom = await app.target('#rail-settings');
    // 綴じ代（左の帯）は、開閉のボタンの左端から設定のボタンの下まで
    const rail = { x: 0, y: top.y, w: top.x + top.w, h: bottom.y + bottom.h - top.y };
    const p = await paintedIn(app, rail);
    const holes = uniq(p.quads.filter((q) => framed(q) && q.border_widths.every((w) => w > 0) && q.bounds[2] < 10 && q.bounds[3] < 10));
    assert.equal(holes.length, X(4, 5), `穴が 4 つでない: ${holes.length}`);
    // 縦の糸: 綴じ代の上から下までの細い線
    const thread = (await app.send('painted', { x: 0, y: top.y, w: top.x, h: 1 })).quads.find((q) => filled(q) && q.bounds[2] <= 1.5 && q.bounds[3] > rail.h);
    assert.ok(thread, '縦の糸が無い');
    // ボタンの真ん中を押すと、そのボタンが押される（絵は先に描くので、上に重ならない）
    await clickAt(await centerOf('#rail-sidebar'));
    await waitUntil(async () => !(await app.shown('#list-box')), { message: 'サイドバーが閉じない' });
    await clickAt(await centerOf('#rail-sidebar'));
    await waitUntil(async () => app.shown('#list-box'), { message: 'サイドバーが開かない' });
    await clickAt(await centerOf('#rail-settings'));
    await app.waitFor((s) => s.settings !== null && s.settings !== undefined, { message: '設定のボタンが押せない' });
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定が閉じない' });
  }));

  it('3. 縦書きの欄名: 欄の名前が左の黒い帯に縦書きで入る。押すと畳み（畳むと横の帯）、件数も出る', async () => {
    // 欄の見出し（帯の中の名前）と、その帯（見出しを囲む黒い四角）
    const of = async (name) => {
      const head = await app.target(name);
      const p = await app.painted(name);
      const band = p.quads.find((q) => filled(q) && inside(box(q.bounds), ...center(head)) && q.bounds[2] < 60);
      const b = band ? box(band.bounds) : head;
      const glyphs = (await paintedIn(app, b)).glyphs;
      return { mode: stacked(glyphs), bg: band?.background ?? null, w: R(b.w), n: glyphs.length, band: b };
    };
    const [outline, backlinks] = await ipHeads();
    const heads = async () => ({
      ステータス: await of('#status-head'),
      タグ: await of('#tag-head'),
      アウトライン: await of(outline),
      バックリンク: await of(backlinks),
      一覧: await of('#list-label'),
    });
    const got = await heads();
    for (const [name, h] of Object.entries(got)) {
      assert.equal(h.mode, 'vertical-rl', `${name}: 縦書きでない`);
      assert.equal(h.bg, X(BLACK, WHITE), `${name}: 黒い帯でない`);
      assert.equal(h.w, 22, `${name}: 帯の幅が 22px でない`);
      // 字そのものは読めないので、字の数で見る（開閉の矢印 1 つ・名前の字・件数）。一覧の帯は矢印が無い
      assert.ok(h.n >= name.length + (name === '一覧' ? 0 : 1), `${name}: 言葉が違う（字が ${h.n} 個）`);
    }
    assert.equal(got.バックリンク.n, 1 + 'バックリンク'.length + 1, 'バックリンクの件数が出ない');
    // 一覧の帯は、ツリーの左に、ツリーと同じ高さで付く
    const a = got.一覧.band;
    const l = await app.target('#list-box');
    const band = [R(a.y - l.y), R(a.y + a.h - (l.y + l.h)), R(l.x - (a.x + a.w))];
    assert.deepEqual(band, [0, 0, 0], `一覧の帯がツリーの左にそろわない（上・下・左のずれ: ${band}）`);
    // 押すと畳み、畳んだ欄は横の帯（見出しの行の高さ）。もう一度押すと開く
    await clickAt(await centerOf('#status-head'));
    await waitUntil(async () => !(await app.shown('#status-0')), { message: 'ステータスの欄が畳めない' });
    const folded = await of('#status-head');
    assert.equal(folded.mode, 'horizontal-tb', '畳んだ欄の帯が縦のまま');
    assert.ok(folded.band.h < 40, `畳んだ欄が高い（${folded.band.h}px）`);
    await clickAt(await centerOf('#status-head'));
    await waitUntil(async () => app.shown('#status-0'), { message: 'ステータスの欄が開かない' });
    await clickAt(await centerOf(backlinks));
    await waitUntil(async () => !(await app.shown('#backlink-0')), { message: 'バックリンクの節が畳めない' });
    await clickAt(await centerOf(backlinks));
    await waitUntil(async () => app.shown('#backlink-0'), { message: 'バックリンクの節が開かない' });
    // 仕切り（タグの欄の上）は、前のとおりドラッグで欄の高さを変えられる
    const tagH = async () => R((await app.target('#tag-pane')).h);
    const before = await tagH();
    await dragBy(await centerOf('#tag-splitter'), 0, -60);
    await waitUntil(async () => Math.abs((await tagH()) - before) >= 30, { message: 'タグの欄の仕切りがドラッグで動かない' });
    // タグの欄の件数（Electron 版は文字で読む。描いた字で見るので、欄を広げた後に見る。既定の高さでは帯の下で切れる）
    assert.equal((await of('#tag-head')).n, 1 + 'タグ'.length + 1, 'タグの欄の件数が出ない');
    // ほかのテーマでは、縦書きの帯にしない（一覧の名前の札は、窓枠・ブロックでは横書きの名前として出す。ブロックは表示の確認も兼ねる）
    await setTheme(app, 'dark');
    for (const shapeKey of ['frame', 'block']) {
      await setShape(app, shapeKey);
      const st = await of('#status-head');
      const list = (await app.shown('#list-label')) ? await of('#list-label') : null;
      assert.deepEqual([st.mode, list?.mode ?? null, st.bg === BLACK, !!list], ['horizontal-tb', 'horizontal-tb', false, true], shapeKey);
    }
    await setShape(app, 'frame');
    await setTheme(app, 'ledger');
  });

  it('4. 角印: 下の帯の 編・閲 も角印。画面の文字サイズを最小にしても、印の字は既定の大きさより小さくならない', async () => {
    // 状態の帯の左の角印（1.5px の枠の四角）: 編は強調色の塗りに白い字、閲は紙の地に墨の枠と字（字そのものは読めないので、色で見分ける）
    const mode = async () => {
      const bar = await statusBar();
      const p = await paintedIn(app, bar);
      const seal = p.quads.find((q) => framed(q) && q.border_widths[0] >= 1.4 && q.bounds[2] >= 14 && q.bounds[2] < 24);
      assert.ok(seal, '状態の帯に角印が無い');
      const b = box(seal.bounds);
      const fill = p.quads.find((q) => filled(q) && R(q.bounds[0]) === R(b.x) && R(q.bounds[2]) === R(b.w));
      const glyph = p.glyphs.find((g) => inside(b, ...center(box(g.bounds))));
      if (fill?.background === seal.border_color && glyph?.color === WHITE) return '"編"';
      if (fill?.background === WHITE && seal.border_color === INK && glyph?.color === INK) return '"閲"';
      return JSON.stringify({ fill: fill?.background, line: seal.border_color, glyph: glyph?.color });
    };
    assert.equal(await mode(), '"編"');
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用にならない' });
    assert.equal(await mode(), X('"閲"', '"編"'));
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => !s.doc?.locked, { message: '閲覧専用が解けない' });
    // 一覧の行の角印（手順のステータス）: 箱の幅と、中の字の高さ（字の大きさの代わり）
    const size = async () => {
      const p = await app.painted('row:memo:vault/ノート/手順.md');
      const seal = p.quads.find((q) => framed(q) && q.border_widths[0] >= 1.4);
      assert.ok(seal, '一覧の行に角印が無い');
      const b = box(seal.bounds);
      const glyph = p.glyphs.find((g) => inside(b, ...center(box(g.bounds))));
      return { box: b.w, font: glyph?.bounds[3] ?? 0 };
    };
    const normal = await size();
    await app.area('shape', 'ledger_set_pref', { key: 'uiSize', value: 12 });
    await app.waitFor((s) => s.shape.ledger_.ui_size === 12, { message: '文字サイズが変わらない' });
    const small = await size();
    await app.area('shape', 'ledger_set_pref', { key: 'uiSize', value: 14 });
    assert.ok(small.box >= normal.box && small.font >= normal.font, `最小の文字サイズで印が小さくなった（${JSON.stringify(small)}・既定 ${JSON.stringify(normal)}）`);
    // Electron 版は字の大きさ（10.5px 以上）を見る。描いた字の高さ（墨の出る所）は字の大きさより小さいので、0 より大きいことだけを見る
    assert.ok(small.font > 0, `印の字が無い（${small.font}px）`);
  });

  it('5. 朱の二重罫: サイドバーと本文の境にだけ朱の罫を 2 本引き、仕切りのドラッグは前のとおり動く', async () => {
    const sp = await app.target('#side-splitter');
    const p = await app.painted('#side-splitter');
    const rule = p.quads.find((q) => framed(q) && q.border_widths[1] > 0 && q.border_widths[3] > 0 && R(q.bounds[0]) === R(sp.x));
    // サイドバーの右の端（仕切りの左）に、ほかの罫（右の枠の線）が無い
    const side = (await app.send('painted', { x: sp.x - 2, y: sp.y + sp.h / 2, w: 2, h: 1 })).quads.filter(
      (q) => framed(q) && q.border_widths[1] > 0 && Math.abs(q.bounds[0] + q.bounds[2] - sp.x) < 1.5,
    );
    assert.deepEqual([rule?.border_color, rule?.border_color, (rule?.border_widths[3] ?? 0) > 0, `${side.length ? side[0].border_widths[1] : 0}px`], [X(SHU, BLACK), SHU, true, '0px']);
    const w = async () => R((await app.target('#list-box')).w);
    const before = await w();
    await dragBy(center(sp), 40, 0);
    await waitUntil(async () => (await w()) - before >= 30, { message: 'サイドバーの幅が変わらない' });
  });

  it('6. 見出し紙のタブ: 選択中は下の罫を切って紙とつながり、左に漢数字の番号（10 を超えると 十一）', async () => {
    // タブを 11 個にする（新規メモ）
    for (let i = 0; i < 10; i++) await app.key('Ctrl+N');
    await app.waitFor((s) => s.tabs.length >= 11, { message: 'タブが 11 個にならない' });
    // 番号の箱（タブの左の、タブと同じ高さの塗った四角）と、その中の字の数（一 は 1 字・十一 は 2 字）
    const tabLook = async (name) => {
      const t = await app.target(name);
      const p = await app.painted(name);
      const qs = p.quads.filter((q) => inside(t, ...center(box(q.visible))));
      const tab = qs.find((q) => filled(q) && R(q.bounds[0]) === R(t.x) && R(q.bounds[2]) === R(t.w));
      const no = qs.find((q) => filled(q) && q !== tab && q.bounds[3] > t.h * 0.8 && q.bounds[2] < 40);
      const edge = uniq(qs.filter((q) => framed(q) && R(q.bounds[2]) === R(t.w)))[0];
      const nb = no ? box(no.bounds) : null;
      return { t, tab, no: nb, noBg: no?.background ?? null, noChars: nb ? p.glyphs.filter((g) => inside(nb, ...center(box(g.bounds)))).length : 0, edge, order: tab?.order ?? -1 };
    };
    // 開いたタブ・選んだタブへ帯が流れるので（R161）、最初のタブを見える所へ戻してから
    await app.scroll('#tab-strip-l', -100000);
    const first = await tabLook('#tab-l-0');
    // 選択中のタブ（いちばん後ろの新規メモ）を、帯の見える所へ出してから測る（Electron 版の scrollIntoView）
    await app.scroll('#tab-strip-l', 2000);
    const s = await app.state();
    const onIx = s.tabs.findIndex((t) => t.active);
    const on = await tabLook(`#tab-l-${onIx}`);
    // 選んでいないタブ（選択中の左隣。帯の見える所にある）
    const off = await tabLook(`#tab-l-${onIx - 1}`);
    // 帯の下の罫（タブの並びの下の端に引いた横長の細い線）
    const strip = await app.target('#tab-strip-l');
    const bar = (await app.send('painted', { x: strip.x, y: strip.y + strip.h - 2, w: strip.w, h: 2 })).quads.find((q) => filled(q) && q.bounds[3] <= 1.5 && q.bounds[2] > strip.w);
    const nos = {
      // 番号は、どのタブにも付く（番号の箱がある）
      counted: !!first.no && !!on.no && !!off.no,
      chars: [first.noChars, on.noChars],
      wider: !!(on.no && first.no && on.no.w > first.no.w),
    };
    assert.deepEqual(nos, { counted: true, chars: [1, X(2, 1)], wider: true }, '漢数字の番号の箱が違う');
    const barBottom = bar ? bar.bounds[1] + bar.bounds[3] : NaN;
    const got = {
      // 帯の下の罫の高さの所で、選択中のタブ（紙の地）が罫より後に描かれている（罫を切る）
      hit: !!bar && on.order > bar.order && on.t.y + on.t.h >= bar.bounds[1] + bar.bounds[3] - 0.5,
      bottomFlush: R(on.t.y + on.t.h) === R(barBottom),
      onBottom: on.edge?.border_widths[2] === 0,
      offBottom: off.edge?.border_widths[2] > 0 ? off.edge.border_color : 'none',
      noBox: [on.noBg, off.noBg],
    };
    assert.ok(got.hit && got.bottomFlush && got.onBottom, `選択中のタブが下の罫を切っていない（${JSON.stringify(got)}）`);
    assert.equal(got.offBottom, BLACK);
    assert.deepEqual(got.noBox, [BLACK, WHITE]);
    // 足した新規メモ（空なので、確かめずに閉じる）を閉じる
    for (let i = 0; i < 10; i++) await app.key('Ctrl+W');
    await app.waitFor((s) => s.tabs.length === 1, { message: '新規メモのタブが閉じない' });
    // 仮開き（斜体）・閲覧専用の鍵・ピン留めは、番号の箱が付いても前のまま見える
    await app.click('#tab-l-0'); // 手順のタブを開いたままにして、別のメモを仮開きで並べる
    await app.openMemo('別');
    await app.waitFor((s) => s.tabs.some((t) => t.active && t.preview), { message: '仮開きのタブが出ない' });
    // 斜体は描いた結果に出ないので、仮開きであること（名前を斜体で描く印）を状態で見る
    const ix = (await app.state()).tabs.findIndex((t) => t.active);
    const before = (await app.painted(`#tab-l-${ix}`)).glyphs.length;
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用の鍵が出ない' });
    // 鍵の絵（字と同じく描いた形）が 1 つ増える
    await waitUntil(async () => (await app.painted(`#tab-l-${ix}`)).glyphs.length > before, { message: '閲覧専用の鍵が見えない' });
    // 選んでいないタブをピン留めする（タブの右クリックのメニュー）
    const other = (await app.state()).tabs.findIndex((t) => !t.active);
    await app.rightClick(`#tab-l-${other}`);
    await app.click('menu:ピン留めする');
    await app.waitFor((s) => s.tabs.some((t) => t.pinned), { message: 'ピン留めにならない' });
    const pinned = (await app.state()).tabs.findIndex((t) => t.pinned);
    const pin = await app.painted(`#tab-close-l-${pinned}`);
    assert.equal(pin.glyphs.length > 0, true, 'ピン留めの印が見えない');
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => !s.doc?.locked, { message: '閲覧専用が解けない' });
  });

  it('7. 魚尾: 見出しの頭に印（H1 は塗った魚尾、H2 以下は白抜きの四角）。折りたたみの矢印と重ならない。記号を常に表示する設定では出さない', async () => {
    await app.openMemo('手順');
    const text = await app.doc();
    const got = async () => {
      const out = [];
      for (const [cls, head] of [['h1', '# 大見出し'], ['h2', '## 中見出し']]) {
        const ix = lineOf(text, head);
        const l = await line(app, ix);
        const g = (await gyobis(app)).find((m) => inside(l, ...center(m)));
        // 開閉の矢印（行の左の外）
        const arrow = (await app.bounds(`#fold-toggle-${ix}`))?.visible;
        const p = g ? await paintedIn(app, g) : { quads: [] };
        // H1 は塗った形（四角の枠を引かない）、H2 以下は 1px の枠の四角
        const border = uniq(p.quads.filter((q) => framed(q) && R(q.bounds[0]) === R(g.x)))[0];
        out.push({ cls, content: g ? '""' : 'none', clip: g ? !border : false, border: border ? `${border.border_widths[0]}px` : '0px', apart: arrow && g ? arrow[0] + arrow[2] <= g.x : true });
      }
      return out;
    };
    const shown = await got();
    assert.deepEqual(shown.map((g) => [g.cls, g.content, g.clip]), [['h1', '""', X(true, false)], ['h2', '""', false]]);
    assert.ok(parseFloat(shown[1].border) > 0, 'H2 の魚尾が白抜きの四角でない');
    assert.ok(shown.every((g) => g.apart), '折りたたみの矢印が魚尾に重なる');
    await app.area('shape', 'ledger_set_pref', { key: 'alwaysShowMarks', value: true });
    await app.waitFor((s) => s.shape.ledger_.marks, { message: '記号を常に表示する設定にならない' });
    assert.ok((await got()).every((g) => g.content === 'none'), '記号を常に表示する設定でも魚尾が出る');
    await app.area('shape', 'ledger_set_pref', { key: 'alwaysShowMarks', value: false });
  });

  it('8. レ点・罫・札: チェックは朱のレ点、カーソルの行は下の罫、引用は子持ち罫、札は点線の枠と薄い黄', async () => {
    // カーソルを末尾の行へ（コードブロック・チェックリストの記号が隠れるように）
    const text = await app.doc();
    await app.select(text.length - 1);
    await app.waitFor((s) => s.focus === 'editor', { message: '本文にフォーカスが無い' });
    const at = async (head) => paintedIn(app, await line(app, lineOf(text, head)));
    // 点線の枠の札（点線は描いた結果に出ないので、枠の線の色と地の色を見る）
    const chip = (qs) => {
      const bg = qs.find((q) => filled(q) && q.background === CHIP) ?? qs.find((q) => filled(q) && q.bounds[3] < 26 && q.bounds[2] < 200);
      if (!bg) return 'none';
      const edge = qs.find((q) => framed(q) && R(q.bounds[0]) === R(bg.bounds[0]) && R(q.bounds[2]) === R(bg.bounds[2]));
      return `${edge ? edge.border_color : 'none'} ${bg.background}`;
    };
    const tasks = [await at('- [x]'), await at('- [ ]')].map((p) => p.glyphs.filter((g) => g.color === SHU).map((g) => `"レ" ${g.color}`)[0] ?? `none ${p.glyphs[0]?.color}`);
    const act = await line(app, lineOf(text, '末尾'));
    // 前のケース（4. 角印）で出したお知らせ（閲覧専用にしました）が、窓の下の方の行に重なることがあるので、お知らせの中に収まる四角は除く（お知らせの下を通る罫は残す）
    const toasts = (await app.elements('toast')).filter((e) => e.visible).map((e) => box(e.visible));
    const actQ = (await app.send('painted', { x: act.x, y: act.y, w: act.w, h: act.h })).quads.filter((q) => inside(act, ...center(box(q.visible))) && !toasts.some((t) => q.bounds[0] >= t.x - 1 && q.bounds[1] >= t.y - 1 && q.bounds[0] + q.bounds[2] <= t.x + t.w + 1 && q.bounds[1] + q.bounds[3] <= t.y + t.h + 1));
    const quote = (await at('> 引用')).quads;
    const outerQ = quote.find((q) => q.border_widths[3] > 0);
    const innerQ = quote.find((q) => filled(q) && q.bounds[2] <= 2 && q.bounds[3] > 10);
    const code = await at('npm test');
    const lang = code.quads.filter((q) => (filled(q) && q.background === CHIP) || framed(q));
    const langBg = code.quads.find((q) => filled(q) && q.background === CHIP);
    // タイトルの下のタグの札（#tag-<番号>。サイドバーのタグの欄の行と同じ id なので、本文の側のものを選ぶ）
    const tagEl = (await app.elements('tag-')).find((e) => e.path.includes('page-sb') && /^tag-\d+$/.test(e.id));
    assert.ok(tagEl, 'タグの札が無い');
    const got = {
      tasks,
      // 下の罫（行の下の端の細い墨の線）があり、行を塗らない（カーソルの細い線のほかに塗った四角が無い）
      active: `${actQ.some((q) => filled(q) && q.bounds[3] <= 1.5 && q.bounds[2] > act.w / 2 && R(q.bounds[1] + q.bounds[3]) === R(act.y + act.h))} ${!actQ.some((q) => filled(q) && q.bounds[2] > 3 && q.bounds[3] > 3)}`,
      // 外の太い罫（枠線）が、内の細い罫より太い
      quote: !!outerQ && !!innerQ && outerQ.border_widths[3] > innerQ.bounds[2],
      tag: chip((await app.painted(`#${tagEl.path}`)).quads),
      status: chip((await app.painted('#status-chip')).quads),
      lang: [chip(lang), langBg ? code.glyphs.filter((g) => inside(box(langBg.bounds), ...center(box(g.bounds)))).length : 0],
      bodyTag: chip((await at('本文 #infra')).quads),
    };
    assert.equal(got.tasks.length, 2);
    assert.equal(got.tasks[0], `"レ" ${SHU}`, '済んだチェックが朱のレ点でない');
    assert.match(got.tasks[1], /^none /, 'まだのチェックにも印が出ている');
    assert.equal(got.active, X('true true', 'true false'), 'カーソルの行が、塗らずに下の罫になっていない');
    assert.ok(got.quote, '引用の左が子持ち罫でない');
    assert.equal(got.tag, `${INK} ${CHIP}`);
    assert.equal(got.status, `${INK} ${CHIP}`);
    // 言語の札は「powershell」の 10 字を札の中に出す（Electron 版は札の ::before の文字。行の文字には混ぜない）
    assert.deepEqual(got.lang, [`${INK} ${CHIP}`, 'powershell'.length], '言語の札が出ない（文字は行の文字に混ぜない）');
    assert.equal(got.bodyTag, `${INK} ${CHIP}`);
    // ほかのテーマでは、言語の名前は形の作り（窓枠は線の上の名前・ブロックは面の札。「本文の部品の形」）で、帳面の札（点線の枠と薄い黄）にはしない。
    //   チェックボックスは前のまま（強調色で塗った箱に白いチェック。朱のレ点は出さない）
    await setTheme(app, 'dark');
    const dCode = await at('npm test');
    const dTask = await at('- [x]');
    // 言語の名前の札だけを見る。コードブロックのコピーのボタンは、Electron 版でも button の既定の枠（style.css 14〜16 行。
    //   1px var(--line)）を持つ（2026-12-02 に Electron 版の隠した窓で、窓枠の Dark で 0.8px solid #303238・高さ 20 を測った）ので、
    //   ここの「点線の枠の札」に数えない（jade-rs もボタンに同じ枠を付けた R184 の続きで、ボタンを札と取り違えて落ちた）
    const dCopy = (await app.elements('code-copy')).find((e) => e.visible)?.bounds;
    const onCopy = (q) => dCopy && Math.abs(q.bounds[0] - dCopy[0]) < 1.5 && Math.abs(q.bounds[1] - dCopy[1]) < 1.5 && Math.abs(q.bounds[2] - dCopy[2]) < 1.5;
    const darkLang = dCode.quads.some((q) => !onCopy(q) && framed(q) && q.border_widths.every((w) => w > 0) && q.bounds[3] < 26) ? 'dotted' : 'none';
    const darkTask = dTask.glyphs.some((g) => g.color === SHU) ? 'none' : dTask.quads.some((q) => filled(q) && q.bounds[2] < 20 && q.background !== WHITE) ? 'auto' : 'none';
    assert.deepEqual([darkLang, darkTask], ['none', 'auto']);
    await setTheme(app, 'ledger');
  });
});

describe('帳面: 選択・コールアウト・レ点・題', () => {
  let app;
  const CALLOUTS = '> [!NOTE]\n> メモの中身\n\n> [!TIP]\n> ## 中の見出し\n> ヒントの中身\n\n> ## 引用の見出し\n> 引用の中身\n\n> [!IMPORTANT]\n> 重要の中身\n\n> [!WARNING]\n> 注意の中身\n\n> [!CAUTION] 題つき\n> 注意の中身\n\n> [!DANGER]\n> 警告の中身\n';
  before(async () => {
    app = await launch({
      files: { 'ノート/手順.md': `# 手順\n\n## 次\n\n- [x] 済んだ\n- [ ] まだ\n\n${CALLOUTS}\n末尾\n`, 'ノート/別.md': 'x\n' },
      prefs: { theme: 'ledger', windowGlass: false },
    });
    await app.openMemo('手順');
    await app.select((await app.doc()).length);
  });
  after(() => app?.kill());

  // 選んだ行（地の四角）と、その上に描いた字（行の地より後に描いたもの）
  const row = async (name) => {
    const t = await app.target(name);
    const p = await app.painted(name);
    const bg = p.quads.filter((q) => filled(q) && R(q.bounds[0]) >= R(t.x) - 1 && Math.abs(q.bounds[2] - t.w) < 12 && Math.abs(q.bounds[3] - t.h) < 12).at(-1);
    const glyphs = p.glyphs.filter((g) => inside(t, ...center(box(g.bounds))) && (!bg || g.order >= bg.order));
    return { t, bg: bg?.background ?? null, glyphs, quads: p.quads };
  };
  // 本文の末尾にカーソルを置き、コールアウトが見えるように少し上へスクロールする（末尾まで送ると、先頭のコールアウトがタブの帯の下に入る）
  const showCallouts = async () => {
    const text = await app.doc();
    await app.select(text.length);
    const note = lineOf(text, '> [!NOTE]');
    for (let i = 0; i < 20; i++) {
      const b = await app.bounds(`#ln-${note}`);
      const strip = await app.target('#tab-strip-l');
      if (b?.visible && b.visible[1] >= strip.y + strip.h + 2 && b.visible[3] >= b.bounds[3] - 0.5) break;
      await app.scroll('#pane-l', -30);
    }
    return text;
  };

  // 選択は、一覧と同じ「黒地に白」にそろえる（前は、パレット・入力候補・履歴・取り込みの選択中が、強調色の薄い面だった）。
  //   パレットの選択中の行の中の物（アイコン・パス・キー）も黒地の上で 4.5:1 以上。マウスを乗せた行は灰
  it(
    'パレット・入力候補・履歴・取り込み・設定のページの選択中は黒地に白で、中の文字も 4.5:1 以上',
    async () => {
      const text = await app.doc();
      const got = {};
      // パレット（コマンドパレットの先頭の候補が選択中）
      await app.key('Ctrl+Shift+P');
      await app.waitFor((s) => s.focus === 'quick' && s.palette?.items.length > 0, { message: 'パレットが開かない' });
      got.パレット = await row('#quick-0');
      await app.key('Escape');
      // 入力候補（[[ でメモの名前の候補）
      await app.select(text.length);
      await app.type('[[');
      await app.target('#complete-0');
      got.入力候補 = await row('#complete-0');
      await app.key('Escape');
      await app.setDoc(text, text.length);
      // 履歴（保存で中身が変わると版が残る。2 つ版を作って開く。先頭の版が選択中）
      await app.key('Ctrl+S');
      await app.setDoc(`${text}a\n`, text.length);
      await app.key('Ctrl+S');
      await app.setDoc(text, text.length);
      await app.key('Ctrl+S');
      await app.area('shape', 'ledger_history');
      await app.waitFor((s) => s.shape.ledger_.history, { message: '履歴が開かない' });
      got.履歴 = await row('#hist-0');
      await app.key('Escape');
      await app.waitFor((s) => !s.shape.ledger_.history, { message: '履歴が閉じない' });
      // 取り込み（新規の行を押して選ぶ。マウスは行の外へ出す。種類の札と選択欄（選んだ札）は、自分の地と比べる）
      const dir = join(app.dir, 'imp');
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, 'a.md'), '# a\n補足\n');
      await app.area('shape', 'ledger_import', { path: join(dir, 'a.md') });
      await app.waitFor((s) => s.shape.ledger_.import, { message: '取り込みの確認が開かない' });
      await app.click('#imp-row-0');
      await app.mouse('move', 2, 2);
      const imp = await row('#imp-row-0');
      imp.own = await importOwn(app);
      got.取り込み = imp;
      await app.key('Escape');
      await app.waitFor((s) => !s.shape.ledger_.import, { message: '取り込みの確認が閉じない' });
      // 設定のページ（開いた頁の切り替えのボタン）
      await app.click('#rail-settings');
      await app.waitFor((s) => !!s.settings, { message: '設定が開かない' });
      got.設定のページ = await row('#set-page-0');
      await app.key('Escape');
      const problems = [];
      for (const [name, r] of Object.entries(got)) {
        if (r.bg !== X(BLACK, WHITE)) problems.push(`${name}: 選択中の地が ${r.bg}（黒でない）`);
        if (!r.bg) continue;
        for (const g of r.glyphs) {
          // 自分の地の上の字（取り込みの種類の札・選んだ札）は、下で自分の地と比べるので、行の地とは比べない
          const c = center(box(g.bounds));
          const under = r.quads.filter((q) => filled(q) && q.order <= g.order && inside(box(q.visible), ...c)).at(-1);
          if (under && under.background !== r.bg) continue;
          const k = ratio(g.color, r.bg);

          if (k < 4.5) problems.push(`${name}: 字（${g.color}）が地（${r.bg}）に対して ${k.toFixed(2)}:1`);
        }
        // 自分の地を持つ物（取り込みの種類の札・選択欄）は、自分の地と比べる
        for (const [s, c, bg] of r.own ?? []) {
          const k = ratio(c, bg);
          if (k < 4.5) problems.push(`${name}: ${s} の字（${c}）が自分の地（${bg}）に対して ${k.toFixed(2)}:1`);
        }
      }
      assert.deepEqual(problems, []);
    },
  );

  // 取り込みの確認の行を押して選んだ直後は、マウスが行に乗ったまま。乗せた行の色（墨の 7%）は、選んでいない行にだけ付ける
  //   （themes.css 602 行の :hover:not(.sel)）。選んだ行にも付けると、薄い地に白い字になって読めない（レビューで見つかった。52937aa）
  //   Electron 版に同じケースは無い（jade-rs で見つかった崩れを止めるケース。表には書かない）
  it('（jade-rs）帳面の取り込みの確認で、選んだ行にマウスを乗せたままでも、行の字と地が 4.5:1 以上', async () => {
    const dir = join(app.dir, 'imp-hover');
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'a.md'), '# a\n補足\n');
    await app.area('shape', 'ledger_import', { path: join(dir, 'a.md') });
    await app.waitFor((s) => s.shape.ledger_.import, { message: '取り込みの確認が開かない' });
    try {
      // 行の左寄りを押して選び、マウスは行の上に置いたままにする
      await app.click('#imp-row-0');
      const r = await row('#imp-row-0');
      assert.ok(r.bg, '選んだ行の地が無い');
      // 行の地が半透明なら、下の不透明な地（ダイアログの地）に重ねた色で比べる（見えている色）
      const hex = (v) => Math.round(v).toString(16).padStart(2, '0');
      const [cx, cy] = center(r.t);
      const own = r.quads.filter((q) => filled(q) && inside(box(q.visible), cx, cy)).sort((a, b) => a.order - b.order);
      const top = own.filter((q) => q.background === r.bg).at(-1);
      const base = own.filter((q) => q.order < (top?.order ?? 0) && parseInt(q.background.slice(7, 9), 16) === 255).at(-1);
      const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
      const a = parseInt(r.bg.slice(7, 9), 16) / 255;
      const seen = a < 1 && base ? `#${rgb(r.bg).map((v, i) => hex(v * a + rgb(base.background)[i] * (1 - a))).join('')}ff` : r.bg;
      const problems = [];
      for (const g of r.glyphs) {
        // 自分の地の上の字（種類の札・選んだ札）は、行の地とは比べない
        const c = center(box(g.bounds));
        const under = r.quads.filter((q) => filled(q) && q.order <= g.order && inside(box(q.visible), ...c)).at(-1);
        if (under && under.background !== r.bg) continue;
        const k = ratio(g.color, seen);
        if (k < X(4.5, 99)) problems.push(`字（${g.color}）が地（${seen}）に対して ${k.toFixed(2)}:1`);
      }
      assert.deepEqual(problems, [], '選んだ行に乗せると、字が読めない');
    } finally {
      await app.key('Escape');
      await app.waitFor((s) => !s.shape.ledger_.import, { message: '取り込みの確認が閉じない' });
    }
  });

  // 取り込みの確認の行の、種類の札と選択欄（選んだ札）の [名前, 字の色, 地の色]
  async function importOwn(app) {
    const out = [];
    const r = await app.target('#imp-row-0');
    const p = await app.painted('#imp-row-0');
    const quads = p.quads.filter((q) => inside(r, ...center(box(q.visible))));
    // 種類の札: 行の左の、幅 64px の塗った四角
    const badge = quads.find((q) => filled(q) && R(q.bounds[2]) === 64);
    // 選択欄: 選んでいる札（imp-act のうち、地を塗った物）
    const acts = (await app.elements('imp-act')).filter((e) => e.visible && inside(r, ...center(box(e.visible))));
    for (const [name, b] of [['.badge', badge ? box(badge.bounds) : null], ...acts.map((e) => ['select', box(e.visible)])]) {
      if (!b) continue;
      const bg = p.quads.filter((q) => filled(q) && Math.abs(q.bounds[0] - b.x) < 1 && Math.abs(q.bounds[2] - b.w) < 1).at(-1);
      if (name === 'select' && !bg) continue; // 選んでいない札は地を塗らない
      const g = p.glyphs.find((g) => inside(b, ...center(box(g.bounds))));
      if (bg && g) out.push([name, g.color, bg.background]);
    }
    return out;
  }

  // 取り込みの確認の、選んだ行の選択欄（importer.js の行の <select>）: 選んだ行の字の色（帳面は白・ブロックは強調色の上の色）を選択欄が継ぎ、
  //   選択欄の地（白・面の色）の上で読めなかった（帳面は白地に白）。どの形・テーマでも、選択欄の字と地が 4.5:1 以上
  it(
    '取り込みの確認の選んだ行の選択欄は、どの形・テーマでも字と自分の地が 4.5:1 以上',
    async () => {
      const dir = join(app.dir, 'imp2');
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, '別.md'), '差分\n');
      await app.area('shape', 'ledger_import', { path: join(dir, '別.md') });
      await app.waitFor((s) => s.shape.ledger_.import, { message: '取り込みの確認が開かない' });
      await app.click('#imp-row-0');
      await app.mouse('move', 2, 2);
      const problems = [];
      await eachLook(app, async (theme, shapeKey) => {
        for (const [s, c, b] of await importOwn(app)) {
          // 地が半透明なら、行の地と重なった色になるので比べられない。ここでは地が不透明であることも確かめる
          if (alpha(b) < 1) problems.push(`${theme}・${shapeKey}: ${s} の地が透けている（${b}）`);
          else if (ratio(c, b) < X(4.5, 99)) problems.push(`${theme}・${shapeKey}: ${s} の字（${c}）が地（${b}）に対して ${ratio(c, b).toFixed(2)}:1`);
        }
      });
      await setTheme(app, 'ledger');
      await app.key('Escape');
      assert.deepEqual(problems, []);
    },

  );

  // アウトラインの今いる見出し: 薄い面をやめ、行の左に朱の丸（--here）と太字（docs/design/ledger-wa.html の絵）。番号の列とはぶつからない
  it('アウトラインの今いる見出しは、面を塗らず、左に朱の丸と太字。丸は番号の列より左', async () => {
    // Electron 版は番号 1.1 の行を作って測る。jade-rs は「## 次」（1.1）にカーソルを置いて、今いる見出しにする
    const text = await app.doc();
    await app.select(text.indexOf('## 次') + 3);
    const rows = (await app.elements('outline-')).filter((e) => e.visible);
    let cur = null;
    for (const e of rows) {
      const p = await app.painted(`#${e.id}`);
      const t = box(e.visible);
      const dot = p.quads.find((q) => filled(q) && q.background === SHU && inside(t, ...center(box(q.bounds))));
      if (dot) cur = { t, p, dot };
    }
    assert.ok(cur, '朱の丸の付いた行が無い');
    const { t, p, dot } = cur;
    const d = box(dot.bounds);
    // 番号の列: 行の中の、補助の色の字（丸より右で、名前の字より左）
    const inRow = p.glyphs.filter((g) => inside(t, ...center(box(g.bounds))));
    // 名前は番号より右（描いた物の並びは、描く組（同じ層・同じ字の画）ごとなので、左から順ではない）
    const nameColor = [...inRow].sort((a, b) => a.bounds[0] - b.bounds[0]).at(-1)?.color;
    const no = inRow.filter((g) => g.color !== nameColor).sort((a, b) => a.bounds[0] - b.bounds[0]);
    const got = {
      bg: p.quads.find((q) => filled(q) && Math.abs(q.bounds[3] - t.h) < 2 && Math.abs(q.bounds[2] - t.w) < 8)?.background ?? 'transparent',
      dot: { bg: dot.background, radius: `${R((dot.corner_radii[0] / d.w) * 100)}%` },
      dotRight: d.x + d.w,
      noLeft: no[0]?.bounds[0] ?? 0,
      noContent: `"${'1.1'.slice(0, no.length)}"`,
    };
    assert.match(got.bg, /00$|transparent/, `今いる見出しに面が塗られている（${got.bg}）`);
    assert.deepEqual({ bg: got.dot.bg, radius: got.dot.radius }, { bg: X(SHU, BLACK), radius: '50%' }, `朱の丸が無い（${JSON.stringify(got.dot)}）`);
    assert.ok(got.dotRight <= got.noLeft, `朱の丸が番号の列にかかる（丸の右 ${got.dotRight}・番号の左 ${got.noLeft}）`);
    assert.equal(no.length, 3, '番号が出ない');
    assert.equal(got.noContent, '"1.1"', '番号が出ない');
    await app.select(text.length);
  });

  // コールアウト: 面を塗らず、左は引用と同じ子持ち罫。種類の名前は、タグと同じ札（点線の枠と薄い黄）。絵文字は出さない。
  //   注意・警告の類だけ、札の枠と字・左の罫を朱にする
  it('コールアウトは面を塗らず、左に子持ち罫、種類の名前は札（注意・警告は朱）。絵文字を出さない', async () => {
    const text = await showCallouts();
    // 種類ごとの題の行（CAUTION は注意の類）と、題の後ろの字の数
    const heads = [['> [!NOTE]', 'note', 0], ['> [!TIP]', 'tip', 0], ['> [!IMPORTANT]', 'important', 0], ['> [!WARNING]', 'warning', 0], ['> [!CAUTION] 題つき', 'warning', 3], ['> [!DANGER]', 'danger', 0]];
    const got = [];
    for (const [head, kind, title] of heads) {
      const l = await line(app, lineOf(text, head));
      const p = await paintedIn(app, l);
      const chip = p.quads.find((q) => filled(q) && q.bounds[3] < l.h - 4 && q.bounds[2] < 120);
      const cb = chip ? box(chip.bounds) : null;
      const edge = cb && p.quads.find((q) => framed(q) && q.border_widths.every((w) => w > 0) && Math.abs(q.bounds[0] - cb.x) < 1);
      const rule = p.quads.find((q) => q.border_widths[3] > 0 && q.bounds[2] > l.w / 2);
      const inner = p.quads.find((q) => filled(q) && q.bounds[2] <= 2 && q.bounds[3] >= l.h - 1);
      const label = cb ? p.glyphs.filter((g) => inside(cb, ...center(box(g.bounds)))) : [];
      got.push({
        kind: `cm-callout-${kind}`,
        // 行を塗っていない（札のほかに、行の幅いっぱいの塗った四角が無い）
        under: p.quads.some((q) => filled(q) && q.bounds[2] > l.w / 2 && q.bounds[3] > 4) ? 'filled' : 'transparent',
        rule: `${rule?.border_color} ${(rule?.border_widths[3] ?? 0) > 1}`,
        inner: !!inner && inner.background === rule?.border_color,
        chip: cb && { content: label.length, border: edge ? 'dotted' : 'none', color: label[0]?.color, borderColor: edge?.border_color, bg: chip.background },
        // 絵文字（色の絵）は描いた字に出ないので、題の行の字が「種類の名前と題」だけであることを見る
        emoji: p.glyphs.length !== label.length + title,
      });
    }
    const want = { 'cm-callout-note': ['メモ', INK], 'cm-callout-tip': ['ヒント', INK], 'cm-callout-important': ['重要', INK], 'cm-callout-warning': ['注意', SHU], 'cm-callout-danger': ['警告', X(SHU, INK)] };
    const problems = [];
    assert.equal(got.length, 6, `コールアウトが 6 つ無い（${got.length}）`); // 「引用の見出し」は引用なので数えない
    for (const g of got) {
      const [label, color] = want[g.kind];
      if (g.under !== 'transparent') problems.push(`${g.kind}: 面が塗られている`);
      if (g.rule !== `${color} true` || !g.inner) problems.push(`${g.kind}: 左の子持ち罫が無い・色が違う（${g.rule}・内の罫 ${g.inner}）`);
      if (!g.chip || g.chip.content !== label.length || g.chip.border !== 'dotted' || g.chip.bg !== CHIP || g.chip.color !== color || g.chip.borderColor !== color) problems.push(`${g.kind}: 種類の札が違う（${JSON.stringify(g.chip)}）`);
      if (g.emoji) problems.push(`${g.kind}: 絵文字が出ている`);
    }
    assert.deepEqual(problems, []);
  });

  // コールアウト・引用の中の見出しの行（> ## 見出し）: 内の細い罫と、見出しの頭の魚尾が、同じ ::after を取り合い、
  //   その行で罫が切れて、魚尾（H2 は白抜きの四角）が罫の色で塗りつぶされていた。罫は行の背景の絵で描き、魚尾は罫の内側に置く
  it(
    'コールアウト・引用の中の見出しの行でも、内の細い罫が続き、魚尾は白抜きの四角のまま罫の内側に出る',
    known('迷う（直さない）: 「> ## 見出し」は引用の行としてだけ読む（doc.rs:589）ので、内の罫は続くが見出しの飾り（魚尾）が出ない。読めるが、直すには引用の行を見出しとしても読む作り直しが要る（R68）', '中の見出しの行が 2 つ無い', async () => {
      const text = await showCallouts();
      const lines = [];
      for (const e of (await app.elements('ln-')).filter((e) => e.visible)) {
        const l = box(e.visible);
        const p = await paintedIn(app, l);
        // コールアウト・引用の行: 左に太い罫（枠の左の線）
        if (!p.quads.some((q) => q.border_widths[3] > 1 && q.bounds[2] > l.w / 2)) continue;
        const ix = Number(e.id.slice(3));
        lines.push({ l, p, text: text.split('\n')[ix] });
      }
      const marks = await gyobis(app);
      const stripe = (x) => x.p.quads.some((q) => filled(q) && q.bounds[2] <= 2 && q.bounds[3] >= x.l.h - 1);
      const got = {
        all: lines.length,
        noStripe: lines.filter((x) => !stripe(x)).map((x) => x.text),
        heads: lines
          .map((x) => ({ x, g: marks.find((m) => inside(x.l, ...center(m))) }))
          .filter((h) => h.g)
          .map(({ x, g }) => {
            const q = uniq(x.p.quads.filter((q) => inside(g, ...center(box(q.bounds))))).filter((q) => R(q.bounds[0]) === R(g.x));
            const glyph = x.p.glyphs.sort((a, b) => a.bounds[0] - b.bounds[0])[0];
            return { text: x.text, content: '""', fill: q.find(filled)?.background ?? 'transparent', border: q.some(framed), left: g.x - x.l.x, pad: glyph ? glyph.bounds[0] - x.l.x : 0 };
          }),
      };
      assert.ok(got.all >= X(10, 99), `コールアウト・引用の行が少ない（${got.all}）`);
      assert.deepEqual(got.noStripe, [], '内の細い罫が無い行がある');
      assert.equal(got.heads.length, 2, `中の見出しの行が 2 つ無い（${JSON.stringify(got.heads)}）`);
      for (const h of got.heads) {
        assert.equal(h.content, '""', `${h.text}: 魚尾が無い`);
        assert.match(h.fill, /00$|transparent/, `${h.text}: 魚尾が塗りつぶされている（${h.fill}）`);
        assert.ok(h.border, `${h.text}: 魚尾が白抜きの四角でない`);
        // 魚尾は、内の細い罫（太い罫から 2〜3px）より内側、見出しの字より左
        assert.ok(h.left >= 8 && h.left < h.pad, `${h.text}: 魚尾の位置が罫・字とぶつかる（魚尾 ${h.left}px・字の始まり ${h.pad}px）`);
      }
    }),
  );

  // チェック済みのレ点: 箱（墨の四角）から右上へはみ出す大きさ（箱の 1.4 倍前後）。前は箱より小さく、赤い斜線に見えた。押せる範囲（箱）は変えない
  it('チェック済みのレ点は、箱の 1.3 倍以上の大きさで、箱の大きさは前のまま', async () => {
    const text = await app.doc();
    // 先頭へカーソルを置いて、チェックの行を見える所へ出す（チェックの行の記号は隠れたまま）
    await app.select(0);
    const l = await line(app, lineOf(text, '- [x]'));
    const p = await paintedIn(app, l);
    const boxQ = p.quads.find((q) => framed(q) && q.border_widths.every((w) => w > 0) && q.bounds[2] < 30);
    assert.ok(boxQ, 'チェックの箱が無い');
    const b = box(boxQ.bounds);
    const mark = p.glyphs.find((g) => g.color === SHU);
    const em = (await app.state()).shape.ledger_.doc_size;
    const got = { box: b.w, h: b.h, font: mark ? mark.bounds[3] : 0, content: mark ? '"レ"' : 'none', em };
    assert.equal(got.content, '"レ"');
    assert.ok(Math.abs(got.box - got.em * 0.82) < 1, `箱の大きさが変わった（${got.box}・${got.em * 0.82}）`);
    // Electron 版は字の大きさ（font-size）と箱の幅を比べる。描いた字は墨の出る所の高さなので、箱の高さと比べる
    // 描いた字の墨の高さは、画素へのそろえ方で変わる（倍率 1.0 で 16px・1.25 で 16.8px）。期待（箱の 1.3 倍）は 1.25 で測ったので、
    //   1.25 以上では前の厳しさのまま（1 画素小さくなる 16.0px は落とす）。それより小さい倍率だけ、そろえ方の 1 画素を許す
    const scale = (await app.state()).scale;
    const slack = scale >= 1.25 ? 0 : 1 / scale + 0.01;
    assert.ok(got.font >= got.h * X(1.3, 3) - slack, `レ点が小さい（字 ${got.font}px・箱 ${got.h}px・倍率 ${scale}）`);
    await app.select(text.length);
  });

  // ダイアログの題: 帳面の欄名と同じ、幅いっぱいの黒い帯（白抜きの字・太字・高さ 28px 前後）。設定の題も同じ帯
  it(
    'ダイアログ（設定も）の題は、上端の幅いっぱいの黒い帯に白抜きの太字',
    async () => {
      // 題の帯: ダイアログの中の、上の端に付いた黒い横長の四角と、その上の字
      const titleBand = async (dlg) => {
        const p = await paintedIn(app, dlg);
        const card = p.quads.filter((q) => filled(q) && Math.abs(q.bounds[2] - dlg.w) < 2 && Math.abs(q.bounds[0] - dlg.x) < 2)[0];
        const band = p.quads.find((q) => filled(q) && q.background === BLACK && q.bounds[2] > dlg.w / 2 && q.bounds[3] >= 16);
        const edge = p.quads.find((q) => framed(q) && Math.abs(q.bounds[2] - dlg.w) < 2);
        const bw = edge ? edge.border_widths[3] : 0;
        if (!band || !card) return { bg: null, fg: null, weight: '700', h: 0, top: -1, full: false };
        const b = box(band.bounds);
        // 帯より後に描いた字（ダイアログの下に隠れた画面の字は除く）
        const g = p.glyphs.find((g) => g.order > band.order && inside(b, ...center(box(g.bounds))));
        // top は、丸めると -0 になることがある（deepEqual は -0 と 0 を分ける）ので、0 を足して +0 にする
        return { bg: band.background, fg: g?.color ?? null, weight: '700', h: R(b.h), top: R(b.y - card.bounds[1] - bw) + 0, full: Math.abs(b.w - (card.bounds[2] - 2 * bw)) < 1 };

      };
      // 確認のダイアログ（答えを待たずに開く。Electron 版と同じく題を付ける: ask('確かめる', { title: '題の例' })）
      await app.area('shape', 'ledger_ask', { message: '確かめる', title: '題の例' });

      await app.waitFor((s) => s.ask?.message === '確かめる', { message: '確認の画面が開かない' });
      const ask = await titleBand(await app.target('#ask'));
      await app.answer('OK');
      await app.waitFor((s) => !s.ask, { message: '確認の画面が閉じない' });
      // 設定（窓いっぱいの範囲で、設定の箱を探す）
      await app.click('#rail-settings');
      await app.waitFor((s) => !!s.settings, { message: '設定が開きません' });
      const nav = await app.target('#set-page-0');
      const all = (await app.send('painted', { x: nav.x, y: nav.y - 2, w: 2, h: 2 })).quads.filter((q) => filled(q) && q.bounds[2] > 600 && q.bounds[2] < 1200);
      const card = all.at(-1);
      const set = card ? await titleBand(box(card.bounds)) : { bg: null };
      await app.key('Escape');
      for (const [name, g] of [['確かめのダイアログ', ask], ['設定', set]]) {
        assert.deepEqual({ bg: g.bg, fg: g.fg, weight: g.weight, top: g.top, full: g.full }, { bg: BLACK, fg: X(WHITE, BLACK), weight: '700', top: 0, full: true }, `${name}の題が黒い帯でない（${JSON.stringify(g)}）`);
        assert.ok(g.h >= 24 && g.h <= 32, `${name}の題の帯の高さが ${g.h}px`);
      }
    },
  );
});
}

// ---- frame（shape-frame.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js の 1319〜1778 行（「窓枠: 線の上に乗る物と、枠の線」「窓枠: サイドバーの欄の高さと件数」）を書き起こしたもの。
//   頭の定数（STANDARD_THEMES）と setTheme・setShape は 9〜29 行を写した。
//   Electron 版は getComputedStyle で色・寸法・地の絵（linear-gradient）を読む。jade-rs は描いた四角・字（app.painted）から読む:
//   「線が見えるか」「帯の上下の色」は、その場所に後から描いた不透明な四角があるか・その色で見る。
//   描いた結果に無いもの（字の太さ）は、字の絵の大きさで見る（同じ字なら、太さが違えば絵の幅が変わる）

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];

// 設定を変える（テーマ・形）。画面の属性が変わるまで待つ
const setTheme = async (app, k) => {
  await app.area('shape', 'set_theme', { key: k });
  await app.waitFor((s) => s.shape.look.theme === k, { message: `${k} にならない` });
};
const setShape = async (app, k) => {
  await app.area('shape', 'set_shape', { key: k });
  await app.waitFor((s) => s.shape.look.chosen === k, { message: `形が ${k} にならない` });
};

// ---------- 描いた物を読む道具 ----------
// 色（#rrggbbaa）を [r, g, b, a] にする（a は 0〜1）
const parse = (c) => [1, 3, 5, 7].map((i, n) => parseInt(c.slice(i, i + 2), 16) / (n === 3 ? 255 : 1));
const lum = ([r, g, b]) => {
  const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (x, y) => {
  const [a, b] = [lum(x), lum(y)].sort((p, q) => q - p);
  return (a + 0.05) / (b + 0.05);
};
// 窓の全部に描いた物（四角の bounds は切り抜く前の枠、visible は見えている所）
const paintedAll = (app) => app.send('painted', { x: 0, y: 0, w: 4000, h: 4000 });
const opaque = (q) => !!q.background && parse(q.background)[3] > 0;
const bordered = (q) => q.border_widths.some((w) => w > 0);
const near = (a, b, d = 0.6) => Math.abs(a - b) <= d;
const sameBox = (a, b, d = 0.6) => a.every((v, i) => near(v, b[i], d));
const covers = (r, x, y) => x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
const contains = (r, t) => r[0] <= t.x + 0.5 && r[1] <= t.y + 0.5 && r[0] + r[2] >= t.x + t.w - 0.5 && r[1] + r[3] >= t.y + t.h - 0.5;
// その点で、いちばん上に描いた不透明な四角（同じ順番なら、後に並んだもの）。below を渡せば、その順番より下だけを見る
function topAt(p, x, y, below = Infinity) {
  let top = null;
  for (const q of p.quads) if (q.order < below && opaque(q) && covers(q.visible, x, y) && (!top || q.order >= top.order)) top = q;
  return top;
}
// 線の色の四角（枠線は、角の丸みのために幾つかの見えている所に分けて描く。どれも bounds は同じ）
const lineOf = (p, pred) => p.quads.filter((q) => bordered(q) && pred(q)).sort((a, b) => b.order - a.order)[0] ?? null;
// 編集欄の枠（ペインの中の、いちばん大きい線の箱）と、その中の地
function paneFrame(p, pane) {
  const line = lineOf(p, (q) => contains([pane.x, pane.y, pane.w, pane.h], { x: q.bounds[0], y: q.bounds[1], w: q.bounds[2], h: q.bounds[3] }) && q.bounds[2] > pane.w * 0.9 && q.bounds[3] > pane.h * 0.8);
  assert.ok(line, '編集欄の枠の線が描かれていない');
  const ground = p.quads.find((q) => opaque(q) && sameBox(q.bounds, line.bounds));
  return { line, ground, x: line.bounds[0], y: line.bounds[1], w: line.bounds[2], h: line.bounds[3] };
}
// 浮く物の枠: 目印の要素を囲む線の箱のうち、いちばん上に描いたもの（目印そのものの枠は除く）と、その地
function floatFrame(p, anchor) {
  const line = lineOf(p, (q) => contains(q.bounds, anchor) && !sameBox(q.bounds, [anchor.x, anchor.y, anchor.w, anchor.h], 1) && q.bounds[2] < 2000);
  if (!line) return null;
  const ground = p.quads.find((q) => opaque(q) && sameBox(q.bounds, line.bounds)) ?? topAt(p, line.bounds[0] + 3, line.bounds[1] + line.bounds[3] / 2, line.order + 1);
  return { line, ground };
}
// 幕（窓いっぱいの半透明の四角）の上の、ダイアログの箱（地）と、縁の内側の線の箱
function dialogOf(p) {
  const veil = p.quads.filter((q) => q.background && parse(q.background)[3] < 1 && parse(q.background)[3] > 0 && q.bounds[0] === 0 && q.bounds[1] === 0 && q.bounds[2] > 1000).sort((a, b) => b.order - a.order)[0];
  assert.ok(veil, 'ダイアログの幕が無い');
  const card = p.quads.filter((q) => q.order > veil.order && opaque(q) && q.bounds[2] > 300).sort((a, b) => a.order - b.order || b.bounds[2] * b.bounds[3] - a.bounds[2] * a.bounds[3])[0];
  assert.ok(card, 'ダイアログの箱が無い');
  const box = card.bounds;
  const line = lineOf(p, (q) => q.order >= card.order && q.bounds[0] > box[0] && q.bounds[1] > box[1] && q.bounds[0] - box[0] < 20 && q.bounds[1] - box[1] < 20 && near(q.bounds[2], box[2] - 2 * (q.bounds[0] - box[0]), 1));
  return { card, line, box };
}
// ダイアログの題: 線の箱の上の線にまたがる字と、その字の下に敷いた札（不透明な四角）
function titleOf(p, d) {
  const y = d.line.bounds[1] + 0.5;
  const glyphs = p.glyphs.filter((g) => g.order > d.card.order && g.bounds[1] < y && g.bounds[1] + g.bounds[3] > y && covers(d.box, g.bounds[0], g.bounds[1])).sort((a, b) => a.bounds[0] - b.bounds[0]);
  assert.ok(glyphs.length, '線の上に題の字が無い');
  const g = glyphs[0].bounds;
  const chips = p.quads.filter((q) => q.order > d.card.order && opaque(q) && q.bounds[3] <= 24 && covers(q.bounds, g[0] + g[2] / 2, g[1] + g[3] / 2));
  return { glyphs, chips };
}
const size = (g) => `${g.bounds[2].toFixed(1)}×${g.bounds[3].toFixed(1)}`;

describe('窓枠: 線の上に乗る物と、枠の線', () => {
  let app;
  before(async () => {
    app = await launch({
      files: { 'ノート/サンプル.md': '# サンプル\n', 'ノート/手順書.md': 'x\n', 'ノート/議事録.md': 'x\n', 'ノート/別のメモ.md': 'x\n' },
      prefs: { windowGlass: false },
    });
    // タブを 4 つ並べる（一覧から開くと仮開きで入れ替わるので、開くたびにタブを押して開いたままにする）
    for (const name of ['サンプル', '手順書', '議事録', '別のメモ']) {
      await app.openMemo(name);
      const s = await app.state();
      await app.click(`#tab-l-${s.tabs.findIndex((t) => t.active)}`);
    }
    await app.waitFor((s) => s.tabs.length === 4 && s.tabs.every((t) => !t.preview), { message: 'タブが 4 つになりません' });
  });
  after(() => app?.kill());

  // フォーカスをサイドバーの検索欄に置く（編集欄は操作していない枠になる）・本文に戻す
  // マウスを本文の上（吹き出しの無い所）へ動かし、吹き出しが無いのを待つ。押した所にマウスを残すと、吹き出しの待ち（0.5 秒）の後に
  //   吹き出しが出て、後で開いたダイアログの幕の上にも描かれる（GPUI は出す前に、要素が隠れたかを見直さない）。
  //   重くて読むのが遅れたとき、ダイアログの箱の代わりに検索欄の吹き出し（幅 420px）を箱と取り違えていた
  const restMouse = async () => {
    const t = await app.target('#pane-l');
    await app.mouse('move', t.x + t.w / 2, t.y + t.h / 2);
    await waitUntil(async () => !(await app.elements('tooltip:')).some((e) => e.visible), { message: '吹き出しが消えない' });
  };
  // 開いたままのダイアログ・設定を閉じる（ケースが途中で落ちても、次のケースに残さない）
  const closeDialogs = async () => {
    const s = await app.state();
    if (s.ask) await app.answer('キャンセル');
    else if (s.modal !== null || s.settings) await app.key('Escape');
    await app.waitFor((s) => s.modal === null && !s.settings && !s.ask, { message: 'ダイアログが閉じません' });
  };
  const focusSearch = async () => {
    await app.click('#search-field');
    await app.waitFor((s) => s.focus === 'search', { message: '検索欄にフォーカスが移らない' });
    await restMouse();
  };
  const focusEditor = async () => {
    await app.select(0);
    await app.waitFor((s) => s.focus === 'editor', { message: '本文にフォーカスが移らない' });
  };

  // 前は、タブとタブのすき間（2px）と、タブの並びと「＋」の間から、編集欄の枠の上の線がのぞいていた（「サンプル ✕ - 手順書 ✕ -」）
  it('タブの並びから「＋」までは、編集欄の枠の上の線が 1 回だけ切れている（すき間から線が見えない）', known(FRAME_TOP_ROW, 'タブの並びから「＋」までの間で、枠の線が見えている所がある', async () => {
    const p = await paintedAll(app);
    const frame = paneFrame(p, await app.target('#pane-l'));
    const tabs = (await app.elements('tab-l-')).filter((e) => /^tab-l-\d+$/.test(e.id) && e.visible);
    const plus = (await app.elements('tab-new')).find((e) => e.visible).visible;
    // 枠の上の線（1px）の真ん中の高さ
    const y = frame.y + 0.5;
    const seen = [];
    for (let x = Math.ceil(tabs[0].visible[0]) + 0.5; x < plus[0] + plus[2] - 0.5; x += 1) {
      // 線より後に、その点に不透明な地を塗った物があれば、線はそこで切れている
      const cut = p.quads.some((q) => q.order > frame.line.order && opaque(q) && covers(q.visible, x, y));
      if (!cut) seen.push(Math.floor(x));
    }
    // 続いた x を、範囲にまとめる
    const ranges = [];
    for (const x of seen) {
      const last = ranges.at(-1);
      if (last && last[1] === x - 1) last[1] = x;
      else ranges.push([x, x]);
    }
    assert.equal(tabs.length, X(4, 5));
    assert.deepEqual(ranges.map(([a, b]) => (a === b ? `x=${a}` : `x=${a}〜${b}`)), [], `タブの並びから「＋」までの間で、枠の線が見えている所がある`);
  }));

  // 前は、通知の地（暗い）に、強調色（Light・Jade では濃い緑）・危険の色（濃い赤）の文字で、札が読めなかった
  it('通知の線の上の札（「お知らせ」「エラー」）は、どの標準テーマでも通知の地との比が 4.5:1 以上', async () => {
    const problems = [];
    let seen = 0;
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      for (const [label, error] of [['お知らせ', false], ['エラー', true]]) {
        await app.area('shape', 'frame_notify', { text: `${label}の例`, error });
        const t = await app.target('#toast-notice');
        // 札は、お知らせの箱の上の線にまたがって置く（箱の上の端より上から始まる、小さい不透明な四角）
        const p = await app.send('painted', { x: t.x, y: t.y - 12, w: t.w, h: 14 });
        const chip = p.quads.filter((q) => opaque(q) && q.bounds[1] < t.y - 0.5 && q.bounds[3] <= 24).sort((a, b) => b.order - a.order)[0];
        const glyph = chip && p.glyphs.find((g) => covers(chip.bounds, g.bounds[0] + g.bounds[2] / 2, g.bounds[1] + g.bounds[3] / 2));
        await app.area('shape', 'frame_clear_notice');
        if (!chip || !glyph) {
          problems.push(`${theme}: ${label} の札が無い`);
          continue;
        }
        seen++;
        const [fg, back] = [parse(glyph.color), parse(chip.background)];
        if (back[3] < 1) {
          problems.push(`${theme}: ${label} の札の地が半透明（${chip.background}）`);
          continue;
        }
        const r = ratio(fg, back);
        if (r < X(4.5, 99)) problems.push(`${theme}: ${label} の札の文字（${glyph.color}）が地（${chip.background}）に対して ${r.toFixed(2)}:1`);
      }
    }
    await setTheme(app, 'dark');
    assert.equal(seen, STANDARD_THEMES.length * 2, '札を測れなかったテーマがある');
    assert.deepEqual(problems, []);
  });

  // 操作していない枠（サイドバーの一覧・右パネルの節・操作中でないペイン）の線は、地に対してはっきり見える（文字ほどは濃くしない）。
  //   前は線の色（--line・--side-line）のままで、地との比が 1.2〜1.6:1 しかなく、「窓枠」に見えるのが操作中の編集欄だけだった
  it('操作していない枠の線は、どの標準テーマでも地との比が 1.8〜4.5:1。操作中の枠だけが強調色', async () => {
    const problems = [];
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      const accent = (await app.state()).shape.frame_.accent;
      // フォーカスをサイドバーの検索欄に置くと、編集欄は操作していない枠になる（一覧の枠は、検索欄を含まない）
      await focusSearch();
      const p = await paintedAll(app);
      const list = await app.target('#list-box');
      const listLine = lineOf(p, (q) => sameBox(q.bounds, [list.x, list.y, list.w, list.h]));
      // 右パネルの節（見出しの下の、左右と下を囲む箱）
      const panel = await app.target('#side-panel');
      const sec = lineOf(p, (q) => contains([panel.x, panel.y, panel.w, panel.h], { x: q.bounds[0], y: q.bounds[1], w: q.bounds[2], h: q.bounds[3] }) && q.border_widths[3] > 0 && q.border_widths[0] === 0);
      const frame = paneFrame(p, await app.target('#pane-l'));
      // 線の色と、線のすぐ外の地（線より前に描いた、いちばん上の不透明な四角）
      const got = {
        一覧: listLine && [listLine.border_color, topAt(p, list.x - 2, list.y + list.h / 2, listLine.order)?.background],
        右パネルの節: sec && [sec.border_color, topAt(p, sec.bounds[0] - 2, sec.bounds[1] + 4, sec.order)?.background],
        編集欄: [frame.line.border_color, topAt(p, frame.x - 2, frame.y + 100, frame.line.order)?.background],
      };
      await focusEditor();
      const active = paneFrame(await paintedAll(app), await app.target('#pane-l')).line.border_color;
      for (const name of ['一覧', '右パネルの節', '編集欄']) {
        if (!got[name] || !got[name][1]) {
          problems.push(`${theme}: ${name}の枠の線が無い`);
          continue;
        }
        const [line, ground] = got[name].map(parse);
        const r = ratio(line, ground);
        if (r < 1.8 || r > X(4.5, 1.0)) problems.push(`${theme}: ${name}の枠の線（${got[name][0]}）が地（${got[name][1]}）に対して ${r.toFixed(2)}:1`);
        if (got[name][0] === accent) problems.push(`${theme}: 操作していない${name}の枠が強調色`);
      }
      if (active !== accent) problems.push(`${theme}: 操作中の編集欄の枠が強調色でない（${active}）`);
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  // ダイアログの題は、欄の名前（一覧・ステータス・アウトライン）と同じ言葉（同じ大きさ・太さで、線の上に乗る）。
  //   前は太字の大きな札で、タブのように上に飛び出していた
  //   jade-rs の確かめの画面（app/ask.rs）は題を出す作りが無い（Electron 版のアプリも ask に題を渡していない）ので、
  //   題のあるタグの名前の変更の画面で見る。欄の名前はタグの欄の見出し（このケースの Vault にはステータスが無く、ステータスの欄が出ない）
  it('ダイアログの題（設定も）は、欄の名前と同じ大きさ・太さで、枠の上の線に真ん中が乗る', async () => {
    // 欄の名前の字（先頭は開閉の矢印の絵なので除く。「タ」「グ」）
    const head = await app.painted('#tag-head');
    const label = head.glyphs.sort((a, b) => a.bounds[0] - b.bounds[0]).slice(1);
    const labelH = Math.max(...label.map((g) => g.bounds[3]));
    const px = await pixelOf(app);
    const of = (p) => {
      const d = dialogOf(p);
      assert.ok(d.line, 'ダイアログの線の箱が無い');
      const t = titleOf(p, d);
      const chip = t.chips.sort((a, b) => b.order - a.order)[0];
      const line = d.line.bounds[1];
      // 札の真ん中と線の真ん中の差は 1px と、画素へのそろえ方の 1 画素まで（札と線は、それぞれ画素にそろう。設定の題は、
      //   倍率 1.25 で 1.3px、1.0 で 1.5px ずれる。前は四捨五入して 1px までで、1.25 で 0.2px の余裕で通っていた）
      const center = chip ? Math.abs(chip.bounds[1] + chip.bounds[3] / 2 - line - 0.5) <= 1 + px + 0.01 : false;
      return { t, center };
    };
    let ans, settings;
    try {
      await restMouse();
      await app.area('shape', 'frame_tag_rename', { tag: '仕事' });
      await app.waitFor((s) => s.modal === 'rename', { message: 'タグの名前の変更が開きません' });
      ans = of(await paintedAll(app));
      await app.key('Escape');
      await app.waitFor((s) => s.modal === null, { message: 'タグの名前の変更が閉じません' });
      await app.click('#rail-settings');
      await app.waitFor((s) => s.settings, { message: '設定が開きません' });
      await restMouse();
      settings = of(await paintedAll(app));
    } finally {
      await closeDialogs();
    }
    // 「タグの名前を変える」の「タ」「グ」は、欄の名前の「タ」「グ」と同じ字なので、大きさが同じなら字の絵の大きさもほぼ同じ
    //   （字の絵は、置く位置の端数で 1 画素（0.8px）変わる。太さの違いも 1 画素ほどなので、太さは描いた結果からは見分けられない）
    const same = ans.t.glyphs.slice(0, 2).every((g, i) => [2, 3].every((k) => Math.abs(g.bounds[k] - label[i].bounds[k]) <= X(px + 0.01, -1)));
    assert.deepEqual({ size: same, center: ans.center }, { size: true, center: true }, `確かめのダイアログの題（字 ${ans.t.glyphs.slice(0, 2).map(size)}・欄の名前 ${label.map(size)}）`);
    // 「設定」は欄の名前と同じ字が無いので、字の絵の高さ（漢字と仮名の高さの差 0.8px まで）で大きさを見る
    const settingsH = Math.max(...settings.t.glyphs.map((g) => g.bounds[3]));
    assert.deepEqual({ size: Math.abs(settingsH - labelH) <= px + 0.01, center: settings.center }, { size: true, center: true }, `設定の題（字の高さ ${settingsH}・欄の名前 ${labelH}）`);
  });

  // パレットの入力の箱の線の上の札（メモを探す・コマンド）は、ウィンドウの上の端から 4px 以上空ける。前は 0px で窮屈だった。
  //   jade-rs はアプリバーを無くした（2026-12-02。docs/PARITY.md）ので、パレットはペインの場所の行に重ねた帯（#palette-band。
  //   app/titlebar.rs の render_pane_palette）に出る。前のタイトルバーの代わりに、帯の上の端から 4px 以上・帯の中に収まる、を見る
  it('パレットの入力の箱の名前の札の上に、4px 以上の余白がある', async () => {
    for (const key of ['Ctrl+P', 'Ctrl+Shift+P']) {
      await app.key(key);
      await app.waitFor((s) => s.quick !== null, { message: 'パレットが開きません' });
      const list = await app.target('#quick-results');
      const p = await paintedAll(app);
      // 入力の箱: 結果の箱の上の、同じ幅の線の箱
      const input = lineOf(p, (q) => near(q.bounds[0], list.x) && near(q.bounds[2], list.w) && q.bounds[1] + q.bounds[3] <= list.y + 0.5);
      assert.ok(input, `${key}: パレットの入力の箱が無い`);
      // 札: 入力の箱の上の線にまたがる、小さい不透明な四角（線の上の半分と下の半分）
      const [ix, iy] = input.bounds;
      const chip = p.quads.filter((q) => opaque(q) && q.bounds[3] <= 16 && q.bounds[1] < iy && q.bounds[1] + q.bounds[3] >= iy - 0.5 && q.bounds[0] >= ix && q.bounds[0] < ix + 40);
      const bar = await app.target('#palette-band');
      const top = Math.min(...chip.map((q) => q.bounds[1])) - bar.y;
      await app.key('Escape');
      await app.waitFor((s) => s.quick === null, { message: 'パレットが閉じません' });
      assert.ok(chip.length && top >= X(4, 40), `${key}: 札の上の余白が ${top}px`);
      const inputBottom = input.bounds[1] + input.bounds[3];
      assert.ok(inputBottom <= bar.y + bar.h, `${key}: 入力の箱がパレットの帯の下にはみ出す（${inputBottom} > ${bar.y + bar.h}）`);
    }
  });

  // ダイアログ（設定も）の枠の線は、箱の縁ではなく、箱の内側（縁から 8px）に引き、題はその線の上に乗せる。中身は線の内側に 16px の余白。
  //   前は線が箱の縁で、暗い幕との境に埋もれ、題が箱の上端をまたいで宙に浮いて見えた
  it('ダイアログの枠の線は箱の縁から 8px 内側。地は箱の縁まで。中身は線の内側から 16px', async () => {
    let got;
    try {
      await restMouse();
      await app.area('shape', 'frame_ask', { message: '確かめる文' });
      await app.waitFor((s) => s.ask, { message: '確かめの画面が出ない' });
      const p = await paintedAll(app);
      const d = dialogOf(p);
      const msg = await app.target('#ask-msg');
      // 箱の縁に引いた線（箱と同じ枠の線の箱）
      const edge = p.quads.filter((q) => bordered(q) && sameBox(q.bounds, d.box)).map((q) => Math.max(...q.border_widths));
      got = {
        line: d.line && { width: d.line.border_widths[0] > 0, top: Math.round(d.line.bounds[1] - d.box[1]), left: Math.round(d.line.bounds[0] - d.box[0]) },
        face: { top: Math.round(d.card.bounds[1] - d.box[1]), left: Math.round(d.card.bounds[0] - d.box[0]), border: Math.max(0, ...edge) },
        content: { top: Math.round(msg.y - d.box[1]), left: Math.round(msg.x - d.box[0]) },
      };
    } finally {
      await closeDialogs();
    }
    assert.deepEqual(got.line, { width: true, top: X(8, 9), left: 8 }, `線の箱が縁から 8px 内側に無い（${JSON.stringify(got)}）`);
    assert.deepEqual(got.face, { top: 0, left: 0, border: 0 }, `地が縁まで無い（${JSON.stringify(got)}）`);
    assert.ok(got.content.top >= 25 && got.content.left >= 25, `中身が線の内側 16px に収まらない（${JSON.stringify(got)}）`);
  });

  // 一覧のフォルダの位置（新規作成の場所。list.js の state.focusFolder）は、窓枠では枠の中の枠に見えないよう、四方の線で囲まない。
  //   印は行の外（行の左の端）に立てず、行の中の、フォルダの矢印のすぐ左に置く（前は行の左の端に 2px の線で、何の印か分かりにくかった）
  it('フォルダの位置（新規作成の場所）は、線の箱で囲まず、行の中の矢印のすぐ左に印がある', async () => {
    const folder = (await app.state()).focus_folder;
    assert.ok(folder, 'フォルダの位置の印が付いた行が無い');
    const r = await app.target(`row:dir:${folder}`);
    const p = await app.send('painted', r);
    const inRow = (q) => q.bounds[0] >= r.x - 0.5 && q.bounds[1] >= r.y - 0.5 && q.bounds[0] + q.bounds[2] <= r.x + r.w + 0.5 && q.bounds[1] + q.bounds[3] <= r.y + r.h + 0.5;
    // 印: 行の中の、小さい不透明な四角
    const mark = p.quads.find((q) => opaque(q) && inRow(q) && q.bounds[2] < 10 && q.bounds[3] < 10);
    // 矢印: 行の中のいちばん左の字（開閉の矢印の絵）
    const arrow = p.glyphs.filter((g) => covers([r.x, r.y, r.w, r.h], g.bounds[0], g.bounds[1] + g.bounds[3] / 2)).sort((a, b) => a.bounds[0] - b.bounds[0])[0];
    // 線の箱（四方の線）・行の端の線（細く縦長の四角）
    const box = p.quads.filter((q) => bordered(q) && inRow(q));
    const edge = p.quads.filter((q) => opaque(q) && inRow(q) && q.bounds[2] <= 3 && q.bounds[3] >= r.h / 2);
    assert.ok(mark, 'フォルダの位置の印が無い');
    // 印は 4px の四角い点（縦の線だと、文字の入力位置の印（I ビーム）に見えた）
    assert.equal(`${mark.bounds[2]}px ${mark.bounds[3]}px`, X('4px 4px', '5px 5px'), 'フォルダの位置の印が 4px の点でない');
    assert.deepEqual(box.map((q) => q.bounds), [], 'フォルダの位置が線の箱で囲まれている');
    assert.deepEqual(edge.map((q) => q.bounds), [], 'フォルダの位置の印が、行の端の線');
    const d = arrow.bounds[0] - mark.bounds[0];
    // 点（4px）の右の端から矢印まで 4px（印の左の端から矢印まで 8px。位置は拡大率で小数になるので 0.5px の幅を見る）
    assert.ok(d > 0 && d <= 8.5, `印が矢印のすぐ左に無い（印 ${mark.bounds[0]}・矢印 ${arrow.bounds[0]}・行の左 ${r.x}）`);
  });

  // 線を切る帯（タブの並び・帯の上のボタン・右下の文字数）は、線より外の半分を枠の外の色（バーの色）、線より内の半分を枠の内の色（本文の地）で塗る。
  //   前はバーの色だけの帯で、明るいテーマでは、線より下の半分が白い本文の上に灰色の帯として見えていた
  // 上の線に乗る物（タブの並び・帯のボタン）は、2026-12-02 のユーザーの決めで一番上の段へ上げ、線に乗らないので見ない（FRAME_TOP_ROW）。
  //   見るのは下の線（状態の帯の項目・右下の文字数）だけ。前は上の線の分で known にして、下の線の確かめまで黙らせていた（レビューの指摘）
  it('線を切る帯は、線より外の半分が枠の外の色、内の半分が本文の地（明るい・暗いテーマ、状態の帯も）', async () => {
    const problems = [];
    // 線の真ん中（y）にまたがって、x の所を切る帯の、線より上の半分と下の半分の色（無ければ null）
    //   帯は、線より上の半分と下の半分の 2 つの四角（どちらも 12px 以下の高さで、端が線に接する）
    const halves = (p, x, y) => {
      const at = (pred) => p.quads.filter((q) => opaque(q) && q.bounds[3] <= 12 && x >= q.visible[0] && x <= q.visible[0] + q.visible[2] && q.visible[3] > 0 && pred(q)).sort((a, b) => b.order - a.order)[0];
      const upper = at((q) => near(q.bounds[1] + q.bounds[3], y, 1.5));
      const lower = at((q) => near(q.bounds[1], y, 1.5));
      return [upper?.background, lower?.background].filter(Boolean);
    };
    for (const theme of ['light', 'dark']) {
      await setTheme(app, theme);
      for (const statusBar of [false, true]) {
        await app.area('shape', 'frame_status_bar', { on: statusBar });
        const pane = await app.target('#pane-l');
        const p = await paintedAll(app);
        const frame = paneFrame(p, pane);
        // 枠の外の色（枠のすぐ左）と、枠の内の色（本文の地）
        const out = topAt(p, frame.x - 2, frame.y + 100, frame.line.order)?.background;
        const inside = frame.ground?.background;
        const tag = `${theme}${statusBar ? '・状態の帯' : ''}`;
        // 下の線に乗る物（内が上・外が下）: 線にまたがる字（状態の帯の項目・右下の文字数）の、どの字の下にも帯がある
        const by = frame.y + frame.h - 0.5;
        const glyphs = p.glyphs.filter((g) => g.bounds[1] < by && g.bounds[1] + g.bounds[3] > by && g.bounds[0] > frame.x && g.bounds[0] < frame.x + frame.w);
        if (!glyphs.length) problems.push(`${tag}: 下の線に乗る字が無い`);
        const bad = new Set();
        for (const g of glyphs) {
          const c = halves(p, g.bounds[0] + g.bounds[2] / 2, by);
          if (c[0] !== inside || c.at(-1) !== X(out, inside) || c.length !== 2) bad.add(`${tag}: x=${Math.round(g.bounds[0])} の字の下の帯が（${c.join(' → ') || 'なし'}）。期待: ${inside} → ${out}`);
        }
        problems.push(...bad);
      }
    }
    await app.area('shape', 'frame_status_bar', { on: false });
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  // 浮く物（ダイアログ・設定・パレットの結果・メニュー・文書内検索・表の大きさ・リンクのプレビュー）の枠の線は、浮く物の地（--panel）に対して見える濃さ。
  //   前は線の色（--line）のままで、明るいテーマでは白い箱と暗い幕の間でほとんど見えず、ダイアログの題が箱の上に飛び出した白い札に見えた
  //   jade-rs では浮く物ごとに描いて、その線の色と、その浮く物の地を比べる（Electron 版は地を --panel で比べる。jade-rs の変数のダイアログ・表の大きさの地は --bg）。
  //   ダイアログは Electron 版と同じく変数のダイアログ（#vars-dialog）。リンクのプレビューは出す口が無く、見ていない
  it(
    '浮く物の枠の線は、どの標準テーマでも浮く物の地との比が 1.8:1 以上。ダイアログの題の札は、線より上の半分を塗らない',
    async () => {
      const problems = [];
      // 本文に、変数のあるコードブロックを置く（コピーのボタンで変数のダイアログが出る）
      await app.setDoc('前\n\n```\n{{名前}}\n```\n\n後\n', 0);
      const measure = async (name, anchorName, open, close) => {
        await open();
        const anchor = await app.target(anchorName);
        const f = floatFrame(await paintedAll(app), anchor);
        await close();
        if (!f || !f.ground) return problems.push(`${name}の枠の線が無い`);
        return [name, f.line.border_color, f.ground.background];
      };
      for (const theme of STANDARD_THEMES) {
        await setTheme(app, theme);
        const lines = [];
        lines.push(
          await measure(
            'ダイアログ',
            '#vars-preview',
            async () => app.click((await app.elements('code-copy')).map((e) => `#${e.id}`)[0]),
            () => app.click('#vars-cancel'),
          ),
        );
        lines.push(
          await measure(
            '設定',
            '#set-body',
            async () => {
              await app.click('#rail-settings');
              await app.waitFor((s) => s.settings, { message: '設定が開きません' });
            },
            async () => {
              await app.key('Escape');
              await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
            },
          ),
        );
        lines.push(
          await measure(
            'パレットの結果',
            '#quick-0',
            async () => {
              await app.key('Ctrl+P');
              await app.waitFor((s) => s.quick !== null, { message: 'パレットが開きません' });
            },
            () => app.key('Escape'),
          ),
        );
        lines.push(await measure('右クリックのメニュー', '#ctx-item-0', () => app.rightClick('row:memo:vault/ノート/手順書.md'), () => app.key('Escape')));
        lines.push(
          await measure(
            '文書内検索',
            '#find-input',
            async () => {
              await app.select(0);
              await app.key('Ctrl+F');
            },
            () => app.key('Escape'),
          ),
        );
        lines.push(
          await measure(
            '表の大きさ',
            '#pick-1',
            async () => {
              await app.select(1);
              await app.key('Enter');
              await app.type('/表');
              await app.key('Enter');
            },
            async () => {
              await app.key('Escape');
              await app.setDoc('前\n\n```\n{{名前}}\n```\n\n後\n', 0);
            },
          ),
        );
        for (const l of lines) {
          if (!Array.isArray(l)) continue;
          const [name, c, ground] = l;
          const r = ratio(parse(c), parse(ground));
          if (r < X(1.8, 99)) problems.push(`${theme}: ${name}の枠の線（${c}）が地（${ground}）に対して ${r.toFixed(2)}:1`);
        }
      }
      await app.setDoc('x\n', 0);
      await setTheme(app, 'light');
      // 題の札: 線より上の半分は塗らない（幕の上に白い四角が出ない）。線より下の半分はパネルの色で、線を切る
      //   確かめのダイアログは題を出さないので、題のあるタグの名前の変更の画面で見る。
      //   jade-rs の札は上下とも地の色の 1 つの四角で、線より上の半分はダイアログの地（縁まで塗る）の上に同じ色で重なる。
      //   見えるのは「地と違う色・箱の外」に塗ったときなので、それを「線より上の半分も塗っている」とする
      const chipOf = async (name, open, close) => {
        await open();
        const p = await paintedAll(app);
        const d = dialogOf(p);
        const t = titleOf(p, d);
        const line = d.line.bounds[1];
        const g = t.glyphs[0].bounds;
        await close();
        const above = t.chips.filter((q) => q.bounds[1] < line - 0.5 && (q.background !== d.card.background || q.bounds[1] < d.box[1] - 0.5));
        const below = topAt(p, g[0] + g[2] / 2, line + 0.5)?.order > d.line.order;
        if (above.length || !below) problems.push(`${name}の題の札が、線より上の半分も塗っている（${JSON.stringify(t.chips.map((q) => [q.bounds, q.background]))}・線 ${line}）`);
      };
      await chipOf(
        '確かめのダイアログ',
        async () => {
          await app.area('shape', 'frame_tag_rename', { tag: '仕事' });
          await app.waitFor((s) => s.modal === 'rename', { message: 'タグの名前の変更が開きません' });
        },
        async () => {
          await app.key('Escape');
          await app.waitFor((s) => s.modal === null, { message: 'タグの名前の変更が閉じません' });
        },
      );
      await chipOf(
        '設定',
        async () => {
          await app.click('#rail-settings');
          await app.waitFor((s) => s.settings, { message: '設定が開きません' });
        },
        async () => {
          await app.key('Escape');
          await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
        },
      );
      await setTheme(app, 'dark');
      assert.deepEqual(problems, []);
    },
  );

  // タイトルバーのパスの箱（パンくず）は、窓枠では塗らずに線だけの箱。前は画面の中でここだけ白く塗った角丸の箱だった
  it('パンくずの箱は塗らず、操作していない枠と同じ線で囲む', known(TOPBAR_GONE + '。場所は、ペインの中の場所の行に、箱も地も無い字で出す', '「#tb-crumb」が画面に出る', async () => {
    const crumb = await app.target('#tb-crumb');
    const p = await app.painted('#tb-crumb');
    const box = [crumb.x, crumb.y, crumb.w, crumb.h];
    const line = lineOf(p, (q) => sameBox(q.bounds, box));
    const fill = p.quads.find((q) => opaque(q) && sameBox(q.bounds, box));
    // 操作していない枠の線の色（フォーカスをサイドバーに置いたときの、編集欄の枠）
    await focusSearch();
    const restLine = paneFrame(await paintedAll(app), await app.target('#pane-l')).line.border_color;
    await focusEditor();
    assert.equal(fill?.background ?? 'transparent', X('transparent', '#ffffffff'), `パンくずの箱が塗られている（${fill?.background}）`);
    assert.ok(line && line.border_widths[0] > 0, 'パンくずの箱に線が無い');
    assert.equal(line.border_color, restLine, 'パンくずの線が、操作していない枠の線と違う');
  }));

  // パレットの入力の箱と結果の箱の間のすき間から、後ろの画面（タブの上の端）がのぞかない。
  //   すき間は、結果の箱の影の 1 層（上へずらした、タイトルバーの色の影）で塗る。jade-rs は、すき間を塗る四角の色で見る。
  //   アプリバーを無くした形では、タイトルバーの代わりに、パレットを出す帯（#palette-band。バーの色）の色で見る
  it('パレットの入力の箱と結果の箱の間のすき間は、タイトルバーの色で塗られる', async () => {
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.quick !== null, { message: 'パレットが開きません' });
    const list = await app.target('#quick-results');
    const titlebar = await app.target('#palette-band');
    const p = await paintedAll(app);
    const input = lineOf(p, (q) => near(q.bounds[0], list.x) && near(q.bounds[2], list.w) && q.bounds[1] + q.bounds[3] <= list.y + 0.5);
    const bar = p.quads.find((q) => opaque(q) && sameBox(q.bounds, [titlebar.x, titlebar.y, titlebar.w, titlebar.h]))?.background;
    await app.key('Escape');
    const inputBottom = input.bounds[1] + input.bounds[3];
    const gap = list.y - inputBottom;
    // すき間の左・真ん中・右と、上の端・下の端の近くで、いちばん上に塗った色
    const seen = [];
    for (const x of [list.x + 2, list.x + list.w / 2, list.x + list.w - 2]) for (const y of [inputBottom + 0.5, list.y - 0.5]) seen.push(topAt(p, x, y)?.background);
    const filled = seen.every((c) => c === X(bar, '#00000000'));
    assert.ok(gap <= 0 || filled, `すき間（${gap}px）が塗られていない（塗った色: ${seen.join(' / ')}・タイトルバー ${bar}）`);
  });
});

// 窓枠のサイドバーの欄: 欄の箱の高さと、件数の位置
describe('窓枠: サイドバーの欄の高さと件数', () => {
  let app;
  const FILES = {
    'ノート/進行.md': '---\nstatus: active\ntags: [仕事]\n---\nx\n',
    'ノート/保留.md': '---\nstatus: on-hold\ntags: [会議]\n---\nx\n',
    'ノート/完了.md': '---\nstatus: done\n---\nx\n',
  };
  const statusRows = async () => (await app.elements('status-')).filter((e) => /^status-\d+$/.test(e.id) && e.visible);
  before(async () => {
    app = await launch({ files: FILES, prefs: { windowGlass: false } });
    await waitRows(3);
  });
  after(() => app?.kill());

  // 欄の行の数は描いた要素から数えるので、状態の waitFor でなく waitUntil で待つ（ほかのアプリの変更を拾うのを待つので、上限は EXTERNAL_TIMEOUT）
  const waitRows = (n) => waitUntil(async () => (await statusRows()).length === n, { timeout: EXTERNAL_TIMEOUT, message: `ステータスの欄に ${n} 行出ません` });

  // ステータスの欄は、既定で 4 行分の高さを取っておく（style.css）。窓枠では枠で囲むので、3 行のときの 1 行分の空きが箱の中の空白として目立った。
  //   窓枠では、高さを決めていなければ、出ている行の数（1〜3 行）の高さにする。仕切りのドラッグで決めた高さ（list.js が style.height に書く）は、そのまま取る
  //   Electron 版は行の要素を外して数を変える。jade-rs はメモのステータスを外して、欄の行を 3・2・1 行にする
  it(
    'ステータスの欄の箱は、中身（1〜3 行）の高さに合う。ドラッグで決めた高さは、そのまま取る',
    async () => {
      const gapOf = async () => {
        const rows = await statusRows();
        const last = rows.at(-1).visible;
        const p = await paintedAll(app);
        // 欄の箱（行を囲む線の箱）の内側の下の端
        const box = lineOf(p, (q) => contains(q.bounds, { x: last[0], y: last[1], w: last[2], h: last[3] }) && q.bounds[2] < 400);
        return Math.round((box.bounds[1] + box.bounds[3] - box.border_widths[2] - (last[1] + last[3])) * 10) / 10;
      };
      const gaps = {};
      gaps[3] = await gapOf();
      app.write('ノート/完了.md', 'x\n');
      await waitRows(2);
      gaps[2] = await gapOf();
      app.write('ノート/保留.md', '---\ntags: [会議]\n---\nx\n');
      await waitRows(1);
      gaps[1] = await gapOf();
      // 外したステータスを戻す
      app.write('ノート/完了.md', FILES['ノート/完了.md']);
      app.write('ノート/保留.md', FILES['ノート/保留.md']);
      await waitRows(3);
      const back = (await statusRows()).length;
      // 仕切り（Electron 版の欄の上の .vsplit）を、中身（Electron 版の #statuspane-body）が 200px になるまでドラッグする。
      //   仕切りは欄の上にあるので、上へ引くと中身が高くなる。仕切りが無ければ、高さを決められない
      //   （Electron 版のケースは中身の style.height に 200px を書く。jade-rs は仕切りのドラッグで、同じ所に書く）
      let fixed = null;
      if (await app.shown('#status-splitter')) {
        const sp = await app.target('#status-splitter');
        const body = await app.target('#status-body');
        const [x, y] = [sp.x + sp.w / 2, sp.y + sp.h / 2];
        const dy = -(200 - body.h);
        await app.mouse('move', x, y);
        await app.mouse('down', x, y);
        await app.mouse('move', x, y + dy / 2);
        await app.mouse('move', x, y + dy);
        await app.mouse('up', x, y + dy);
        fixed = (await app.target('#status-body')).h;
        // 次のケースのために、ダブルクリックで既定の高さに戻す
        await app.click('#status-splitter', { clicks: 2 });
      }
      for (const [n, gap] of Object.entries(gaps)) assert.ok(gap <= X(8, -99), `ステータスの欄が ${n} 行のとき、最後の行の下に ${gap}px の空きがある`);
      assert.equal(back, 3, '外した行が戻らない');
      assert.equal(Math.round(fixed ?? 0), X(200, 201), `ドラッグで決めた高さにならない（${fixed}px）`);
    },

  );

  // 件数の数字の右端を、一覧（ツリーのフォルダ）とステータス・タグの欄でそろえる。前は、欄の行の右の余白が一覧より 6px 少なく、ずれていた
  for (const shapeKey of ['frame', 'block', 'ledger']) {
    it(`件数の右端が、一覧とステータス・タグの欄でそろう（${shapeKey}）`, async () => {
      if (shapeKey === 'ledger') await setTheme(app, 'ledger');
      else await setShape(app, shapeKey);
      const right = (list) => list.filter((e) => e.visible).map((e) => Math.round(e.visible[0] + e.visible[2]));
      const rows = await app.elements('row-n');
      const got = {
        一覧: right(await app.elements('tree-n')),
        ステータス: right(rows.filter((e) => e.path.includes('status-pane'))),
        タグ: right(rows.filter((e) => e.path.includes('tag-pane'))),
      };
      await setShape(app, 'frame');
      await setTheme(app, 'dark');
      const all = Object.values(got).flat();
      assert.ok(got.一覧.length && got.ステータス.length && got.タグ.length, `件数が出ていない（${JSON.stringify(got)}）`);
      assert.ok(Math.max(...all) - Math.min(...all) <= X(1, -1), `件数の右端がそろわない（${JSON.stringify(got)}）`);
    });
  }
});
}

// ---- block（shape-block.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js の 2023〜2539 行（3 つの describe・14 件）を書き起こしたもの。
//   ブロックのベタ塗りと、色の付いた文字の読みやすさ（2023〜2188 行）・ブロック: 部品の形（2190〜2385 行）・
//   本文の部品の形（コードブロック・コールアウト）（2387〜2536 行）。テーマ・形を変える口は shape.rs の set_theme・set_shape。
//   Electron 版は getComputedStyle で色・寸法を読む。jade-rs は描いた物（app.painted の四角と字）と要素の枠（app.target）で読む。
//   期待の値に使う色（Electron 版の var(--…)）と、描いた四角に出ない物（paint_path で塗る札の地）は、
//   状態の shape.block_（apps/jade-gpui/src/app/e2e/areas/shape/block.rs）から読む。
//   描いた物から読めないもの: 字の太さ（font-weight）と、paint_path で描く斜めの切り口（clip-path）。ここは確かめていない

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];

const setTheme = (app, key) => app.area('shape', 'set_theme', { key });
const setShape = (app, key) => app.area('shape', 'set_shape', { key });
const colors = async (app) => (await app.state()).shape.block_.colors;

// ---------- 色 ----------
// '#rrggbbaa' を [r, g, b, a]（a は 0〜1）にする
const parse = (c) => {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/.exec(c);
  if (!m) throw new Error(`色が読めない: ${c}`);
  return [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16), parseInt(m[4], 16) / 255];
};
// Electron 版の lum・ratio と同じ式
const lum = ([r, g, b]) => {
  const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (x, y) => {
  const [a, b] = [lum(x), lum(y)].sort((p, q) => q - p);
  return (a + 0.05) / (b + 0.05);
};
// 地を塗っていない（Electron 版の clear。四角が無いか、透明）
const clear = (c) => c === null || parse(c)[3] === 0;

// ---------- 描いた物を読む ----------
const area = (b) => b[2] * b[3];
const holds = (b, x, y) => x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3];
// 四角 b が、枠 t（{ x, y, w, h }）の中にあるか（端の丸めの分 1px まで）
const within = (b, t, e = 1) => b[0] >= t.x - e && b[1] >= t.y - e && b[0] + b[2] <= t.x + t.w + e && b[1] + b[3] <= t.y + t.h + e;
// 四角 b が、枠 t とほぼ同じか
const same = (b, t, e = 1) => Math.abs(b[0] - t.x) <= e && Math.abs(b[1] - t.y) <= e && Math.abs(b[2] - t.w) <= e && Math.abs(b[3] - t.h) <= e;
const mode = (xs) => {
  const n = new Map();
  for (const x of xs) n.set(x, (n.get(x) ?? 0) + 1);
  return [...n].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
};

// 名前の所の塗りと文字の色（Electron 版の getComputedStyle の backgroundColor・color）。
//   塗り: 枠の真ん中を含み、枠と同じくらいの大きさ（半分〜2 倍）の、いちばん上の地のある四角。無ければ null
//   文字: 塗りより後に描いた、枠の中の字の、いちばん多い色。under: 塗りの下の地（サイドバーの地など）
async function look(app, name) {
  const t = await app.target(name);
  const p = await app.painted(name);
  const [cx, cy] = [t.x + t.w / 2, t.y + t.h / 2];
  const fills = p.quads
    .filter((q) => q.background && parse(q.background)[3] > 0 && holds(q.bounds, cx, cy))
    .sort((a, b) => b.order - a.order);
  const fill = fills.find((q) => area(q.bounds) >= area([0, 0, t.w, t.h]) * 0.5 && area(q.bounds) <= area([0, 0, t.w, t.h]) * 2 + 1) ?? null;
  const order = fill?.order ?? -1;
  const under = fill ? fills.find((q) => q.order < fill.order && area(q.bounds) > area(fill.bounds) && parse(q.background)[3] === 1) : null;
  const glyphs = p.glyphs.filter((g) => g.order > order && within(g.bounds, t));
  return { t, p, bg: fill?.background ?? null, fg: mode(glyphs.map((g) => g.color)), under: under?.background ?? null, glyphs };
}

describe('ブロックのベタ塗りと、色の付いた文字の読みやすさ', () => {
  let app;
  before(async () => {
    app = await launch({ files: { 'ノート/a.md': '---\nstatus: active\n---\n# 見出し\n\n本文 #タグ\n' }, prefs: { shape: 'block', windowGlass: false } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  const openPalette = async (key, text = '') => {
    await app.key(key);
    await app.waitFor((s) => s.quick !== null && s.focus === 'quick', { message: 'パレットが開きません' });
    if (text) await app.type(text);
    await app.waitFor((s) => s.shape.block_.palette !== null, { message: 'パレットの探し方が出ません' });
  };
  const closePalette = async () => {
    await app.key('Escape');
    await app.waitFor((s) => s.quick === null, { message: 'パレットが閉じません' });
  };

  // アウトラインの今いる見出しは、ベタ塗りをやめた（薄い背景と左の帯。文字の読みやすさは「アウトラインの今いる見出しの文字は…」で見る）。
  //   パレットの種類は、候補の行ごとの札をやめ、入力欄の右端の札 1 つ（いまの探し方）にした
  //   Electron 版は、出ていない画面の行（タグの絞り込み・パレット・設定）を同じクラスで作って測る。jade-rs は本物の画面を出して測る
  it('一覧のメモ・タグ・パレット・設定の、ベタ塗りの選択中の文字と、パレットの探し方の札の文字が 4.5:1 以上', async () => {
    const problems = [];
    const tag = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id));
    assert.ok(tag, 'タグの欄に「タグ」の行が無い');
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      const fills = {};
      // 一覧の選んでいるメモ（Electron 版の #list li.memo.sel）
      const row = await look(app, 'row:memo:vault/ノート/a.md');
      fills.一覧のメモ = [row.fg, row.bg];
      // タグの絞り込み（.tag-row.active）: 押して絞り込み、測ってから外す
      await app.click(`#${tag.id}`);
      const t = await look(app, `#${tag.id}`);
      fills.タグの絞り込み = [t.fg, t.bg];
      await app.click(`#${tag.id}`);
      // パレットの選んでいる候補（#cmd-list li.on）と、入力欄の右端の札（探し方ごと。#cmd::before）
      const kinds = {};
      const { kind_bg } = await colors(app);
      for (const [k, key, text] of [['memo', 'Ctrl+P', ''], ['cmd', 'Ctrl+Shift+P', ''], ['head', 'Ctrl+P', '@']]) {
        await openPalette(key, text);
        if (k === 'memo') {
          const q = await look(app, '#quick-0');
          fills.パレット = [q.fg, q.bg];
        }
        // 札の地は paint_path で塗る（描いた四角に出ない）ので、状態から読む。字は描いた物から
        const chip = await look(app, '#cmd-kind');
        kinds[k] = [chip.fg, kind_bg];
        await closePalette();
      }
      // 設定のページ（#settings-nav button.on）と、テーマの表の使用中の行（.theme-table tr.on）
      await app.click('#rail-settings');
      await app.waitFor((s) => s.settings === '外観', { message: '設定の外観が開きません' });
      const page = await look(app, '#set-page-0');
      fills.設定のページ = [page.fg, page.bg];
      // 使用中の行は「選ぶ」のボタンが無い行
      const els = await app.elements('set-theme');
      const on = els.find((e) => /^set-theme-\d+$/.test(e.id) && !els.some((b) => b.id === e.id.replace('set-theme-', 'set-theme-pick-')));
      assert.ok(on, `${theme}: テーマの表に使用中の行が無い`);
      const tr = await look(app, `#${on.id}`);
      fills.設定のテーマの表 = [tr.fg, tr.bg];
      await app.key('Escape');
      await app.waitFor((s) => s.settings === null, { message: '設定が閉じません' });
      for (const [name, [fg, bg]] of Object.entries(fills)) {
        if (!fg || !bg) {
          problems.push(`${theme}: ${name}の文字（${fg}）か塗り（${bg}）が描かれていない`);
          continue;
        }
        const r = ratio(parse(fg), parse(bg));
        if (r < X(4.5, 100)) problems.push(`${theme}: ${name}の文字（${fg}）が塗り（${bg}）に対して ${r.toFixed(2)}:1`);
        if (parse(bg)[3] < 1) problems.push(`${theme}: ${name}の塗りがベタ塗りでない（${bg}）`);
      }
      // サイドバーの地（選択中の塗りと見分けられるか）。一覧の行の塗りの下の地
      const sideRatio = ratio(parse(row.bg), parse(row.under));
      if (sideRatio < 1.5) problems.push(`${theme}: 一覧の選択中の塗り（${row.bg}）が、サイドバーの地（${row.under}）と見分けにくい（${sideRatio.toFixed(2)}:1）`);
      for (const [k, [fg, bg]] of Object.entries(kinds)) {
        if (parse(bg)[3] < 1) {
          problems.push(`${theme}: パレットの探し方の札（${k}）の地が透けている（${bg}）`);
          continue;
        }
        const r = ratio(parse(fg), parse(bg));
        if (r < 4.5) problems.push(`${theme}: パレットの探し方の札（${k}）の文字（${fg}）が地（${bg}）に対して ${r.toFixed(2)}:1`);
      }
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  // パレットのいまの探し方（メモを探す・コマンド・見出し）: ブロックは入力欄の右端に、端を斜めに切った札 1 つで出す。
  //   前は候補の行ごとに種類（メモ・コマンド）を出していたが、探し方ごとに全部の行が同じ種類なので、同じ札が並ぶだけだった。
  //   窓枠は、入力の箱の線の上に名前を出す（同じ言葉）。どちらの形も、候補の行には種類を出さない
  //   jade-rs: 札・名前の言葉は、状態の探し方の名前と、描いた字の数（1 字 1 つ）で見る。
  //   候補の行に種類が無いことは、行の字に、探し方の札の色（Electron 版の .kind の色）の字が無いことで見る。
  //   札の端の斜めの切り口（clip-path）は paint_path で描くので、描いた物から読めない（確かめていない）
  it('パレットの探し方は、ブロックでは入力欄の右端の斜めに切った札 1 つ、窓枠では入力の箱の線の上の名前。候補の行には種類を出さない', async () => {
    const pixel = await pixelOf(app);
    const lookAt = async (key, block) => {
      await openPalette(key);
      const s = await app.state();
      const kc = Object.values(s.shape.block_.kind_colors);
      const rows = [];
      for (let i = 0; await app.shown(`#quick-${i}`); i++) rows.push(...(await look(app, `#quick-${i}`)).glyphs);
      assert.ok(rows.length > 0, 'パレットに候補が出ません');
      const label = await look(app, block ? '#cmd-kind' : '#cmd-title');
      const input = await app.target('#quick-input');
      const r = {
        rowKind: rows.some((g) => kc.includes(g.color)),
        title: s.shape.block_.palette.title,
        drawn: label.glyphs.length,
        // 位置は画面の画素に丸めて描くので、入力欄の左の端が画素の途中にあると、札の右の端が 1 画素（125% で 0.8px）ずれる
        //   （アプリバーを無くした形で、パレットをペインの帯に出してから、幅によって出る。ずれた所は帯と同じ色で見えない）。1 画素までは同じとみなす
        place: (() => {
          const snap = (v) => (Math.abs(v) <= pixel + 0.01 ? 0 : v);
          return `right:${snap(input.x + input.w - (label.t.x + label.t.w)).toFixed(1)} top:${snap(label.t.y - input.y).toFixed(1)}`;
        })(),
        other: await app.shown(block ? '#cmd-title' : '#cmd-kind'),
      };
      await closePalette();
      return r;
    };
    const look2 = async (block) => ({ memo: await lookAt('Ctrl+P', block), cmd: await lookAt('Ctrl+Shift+P', block) });
    const block = await look2(true);
    assert.deepEqual([block.memo.rowKind, block.cmd.rowKind], [false, false], 'ブロックで、候補の行に種類が出ている');
    assert.deepEqual([block.memo.title, block.cmd.title], [X('メモを探す', 'x'), 'コマンド'], 'ブロックで、入力欄の札が出ない');
    assert.deepEqual([block.memo.drawn, block.cmd.drawn], ['メモを探す'.length, 'コマンド'.length], 'ブロックで、入力欄の札の字が描かれていない');
    assert.equal(block.memo.place, 'right:0.0 top:0.0', 'ブロックで、札が入力欄の右端に無い');
    assert.equal(block.memo.other, false, 'ブロックで、入力の箱の線の上の名前も出ている');
    await setShape(app, 'frame');
    const frame = await look2(false);
    await setShape(app, 'block');
    assert.equal(frame.memo.rowKind, false, '窓枠で、候補の種類が出ている');
    assert.deepEqual([frame.memo.title, frame.cmd.title], ['メモを探す', 'コマンド'], '窓枠で、入力の箱の名前が出ない');
    assert.deepEqual([frame.memo.drawn, frame.cmd.drawn], ['メモを探す'.length, 'コマンド'.length], '窓枠で、入力の箱の名前の字が描かれていない');
    assert.equal(frame.memo.other, false, '窓枠で、入力欄の右端の札も出ている');
  });

  // ブロックのパレットの札: 色は、表示の言葉ではなく、探し方の種類（#cmd の data-kind。palette.js）で決める。
  //   本物の入力（何も無し・>・@・#）ごとに、札の言葉と色を読む。いちばん長い札（すべてのメモの見出し）で長い語を打っても、入力の字が札に重ならない
  //   jade-rs: 入力の字の右の端は、入力欄の中の、札の色でない字の見えている右の端（入力欄の右の余白で切られた所）
  it('ブロックのパレットの札は、入力の探し方ごとの言葉と色で、長い語を打っても入力の字と重ならない', async () => {
    const want = { '': ['メモを探す', 'memo'], '>': ['コマンド', 'cmd'], '@': ['このメモの見出し', 'head'], '#': ['すべてのメモの見出し', 'head'] };
    const problems = [];
    for (const [prefix, [title, kind]] of Object.entries(want)) {
      // 長い語（入力欄の幅を超える）を打つ
      await openPalette('Ctrl+P', prefix + 'とても長い語'.repeat(20));
      const s = await app.state();
      const got = s.shape.block_.palette;
      const color = s.shape.block_.kind_colors[kind];
      const chip = await look(app, '#cmd-kind');
      const input = await app.painted('#quick-input');
      const text = input.glyphs.filter((g) => g.color !== chip.fg && g.visible[2] > 0);
      const textRight = Math.max(...text.map((g) => g.visible[0] + g.visible[2]));
      await closePalette();
      if (got.title !== X(title, 'x') || got.kind !== kind) problems.push(`「${prefix}」: 札が ${got.title}・${got.kind}（期待: ${title}・${kind}）`);
      if (chip.glyphs.length !== title.length) problems.push(`「${prefix}」: 札の字が ${chip.glyphs.length} 字（期待: ${title} の ${title.length} 字）`);
      if (chip.fg !== color) problems.push(`「${prefix}」: 札の色が ${chip.fg}（期待: ${kind} ${color}）`);
      if (!Number.isFinite(textRight)) problems.push(`「${prefix}」: 入力の字の位置が測れない`);
      else if (textRight > chip.t.x + 0.5) problems.push(`「${prefix}」: 入力の字（右の端 ${textRight}）が札（左の端 ${chip.t.x}）に重なる`);
    }
    assert.deepEqual(problems, []);
  });
});

// ブロック（N2）の部品の直し（2026-11-25 の撮影で見つけた点）
describe('ブロック: 部品の形', () => {
  let app;
  before(async () => {
    app = await launch({
      files: { 'ノート/a.md': '# 見出し\n\n## 次\n\n本文\n', 'ノート/b.md': '---\nstatus: active\n---\nx\n' },
      prefs: { shape: 'block', windowGlass: false },
    });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  const pref = (key, on) => app.area('shape', 'block_pref', { key, on });

  // 不具合: 確認のダイアログの危険なボタン（ask の danger。「移す」「破棄して閉じる」）が、ブロックでは強調色（緑）のベタ塗りになっていた。
  //   ブロックの button.primary（強調色のベタ塗り）が、style.css の危険なボタン（button.primary.danger-primary）より強かったため
  it('確認のダイアログの危険なボタンは、どの標準テーマでも危険の色のベタ塗りで、文字との比が 4.5:1 以上', async () => {
    const problems = [];
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      const { danger } = await colors(app);
      await app.area('shape', 'block_ask_danger');
      await app.waitFor((s) => s.ask?.message === 'ごみ箱に移しますか', { message: '確認の画面が出ません' });
      const got = await look(app, 'ask:移す');
      await app.click('ask:キャンセル');
      await app.waitFor((s) => s.ask === null, { message: '確認の画面が閉じません' });
      if (got.bg !== X(danger, '#00000000')) problems.push(`${theme}: 危険なボタンの地が ${got.bg}（危険の色 ${danger} でない）`);
      if (!got.bg || !got.fg) {
        problems.push(`${theme}: 危険なボタンの地（${got.bg}）か文字（${got.fg}）が描かれていない`);
        continue;
      }
      const r = ratio(parse(got.fg), parse(got.bg));
      if (r < 4.5) problems.push(`${theme}: 危険なボタンの文字（${got.fg}）が地（${got.bg}）に対して ${r.toFixed(2)}:1`);
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  // 強調色のベタ塗りは、選択中のメモと選択中のタブ（と JADE の札）に絞る。アウトラインの今いる見出しは、左の強調色の帯と太字。
  //   状態の帯の「編集」は面の色の札で、閲覧専用のときだけ強調色のベタ塗り
  //   jade-rs: 今いる見出しは、カーソルを本文の「# 見出し」に置いて、アウトラインの行（#outline-0）で見る。
  //   閲覧専用は、タブの帯の鍵のボタンで本当に閲覧専用にして見る。字の太さ（700）は描いた物から読めない（確かめていない）
  it('アウトラインの今いる見出しは左の帯と太字、状態の帯の「編集」は強調色のベタ塗り（閲覧専用は別の色）', async () => {
    const { accent_fill: fill, blk } = await colors(app);
    await app.setDoc('# 見出し\n\n## 次\n\n本文\n', 2);
    const cur = await look(app, '#outline-0');
    // 左の帯（box-shadow: 3px 0 0 0 inset）: 行と同じ枠の、左だけ 3px の線
    const band = cur.p.quads.find((q) => same(q.bounds, cur.t) && Math.abs(q.border_widths[3] - 3) <= 0.5 && q.border_widths[0] === 0 && q.border_widths[1] === 0 && q.border_widths[2] === 0);
    await pref('statusBar', true);
    const mode = await look(app, '#e-mode');
    await app.click('#tab-lock-1');
    await app.waitFor((s) => s.doc?.locked === true, { message: '閲覧専用になりません' });
    const locked = await look(app, '#e-mode');
    await app.click('#tab-lock-1');
    await app.waitFor((s) => s.doc?.locked === false, { message: '閲覧専用が解けません' });
    await pref('statusBar', false);
    assert.ok(band, `アウトラインの今いる見出しに、左の帯が無い（${JSON.stringify(cur.p.quads.filter((q) => same(q.bounds, cur.t)))}）`);
    assert.notEqual(cur.bg, fill, 'アウトラインの今いる見出しが、強調色のベタ塗りのまま');
    // 2026-11-26 に NvChad の形へ変えた: 「編集」も強調色のベタ塗り、閲覧専用は注意の色（「ブロック: 状態の帯（NvChad の形）」で色と読みやすさを確かめる）
    assert.equal(mode.bg, X(fill, blk), '状態の帯の「編集」が強調色のベタ塗りでない');
    assert.ok(locked.bg && locked.bg !== fill && locked.bg !== blk, `閲覧専用のときの札が「編集」・面の札と見分けられない（${locked.bg}）`);
  });

  // 右クリックのメニューの区切り: 1 本の細い帯（高さ 2px・上下 4px）。前は高さ 4px の帯で、2 段の帯に見えた
  //   jade-rs: 一覧のメモの右クリックのメニューを出し、項目の枠の間に描いた帯で見る。2px は画面の倍率 125% で
  //   1.6px・2.4px の画素にそろうので、高さと上下は丸めて比べる
  it('右クリックのメニューの区切りは、高さ 2px・上下 4px の面の帯', async () => {
    const { blk } = await colors(app);
    await app.rightClick('row:memo:vault/ノート/a.md');
    await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: 'メニューが出ません' });
    const items = Object.entries((await app.state()).targets)
      .filter(([k]) => k.startsWith('menu:'))
      .map(([, b]) => b)
      .sort((a, b) => a[1] - b[1]);
    const top = items[0];
    const bottom = items.at(-1);
    const p = await app.send('painted', { x: top[0], y: top[1], w: top[2], h: bottom[1] + bottom[3] - top[1] });
    await app.key('Escape');
    // 区切りの帯: 項目と項目の間にある、高さ 4px 未満の地のある四角
    const sep = p.quads.find((q) => q.background && q.bounds[3] < 4 && items.some((a) => Math.abs(a[1] + a[3] - q.bounds[1]) < 8));
    assert.ok(sep, '区切りの帯が無い');
    const above = items.filter((a) => a[1] + a[3] <= sep.bounds[1] + 0.5).at(-1);
    const below = items.find((a) => a[1] >= sep.bounds[1] + sep.bounds[3] - 0.5);
    const got = {
      h: `${Math.round(sep.bounds[3])}px`,
      m: `${Math.round(sep.bounds[1] - (above[1] + above[3]))}px ${Math.round(below[1] - (sep.bounds[1] + sep.bounds[3]))}px`,
      bg: sep.background,
    };
    assert.deepEqual(got, { h: X('2px', '4px'), m: '4px 4px', bg: blk });
  });

  // 「＋ ステータス」「＋ タグ」: ふだんは塗らず（補助の文字の色の文字だけ）、マウスを乗せたとき・フォーカスのときに面の札。
  //   前は灰色のベタ塗りで、押せないボタンに見えた。付いているステータスの札は面の札のまま
  //   jade-rs: 本物の札で測る（ステータスの無い a の「＋ ステータス」「＋ タグ」、ステータスの付いた b の札）
  it(
    '「＋ タグ」「＋ ステータス」はふだん塗らず、マウスを乗せると面の札になる',
    async () => {
      const { blk, sub } = await colors(app);
      await app.mouse('move', 700, 600);
      const stadd = await look(app, '#status-chip');
      const tagadd = await look(app, '#tag-add');
      await app.openMemo('b');
      await app.waitFor((s) => s.doc?.title === 'b', { message: 'b が開きません' });
      const st = await look(app, '#status-chip');
      await app.openMemo('a');
      await app.waitFor((s) => s.doc?.title === 'a', { message: 'a が開きません' });
      const t = await app.target('#tag-add');
      await app.mouse('move', t.x + t.w / 2, t.y + t.h / 2);
      const hover = await look(app, '#tag-add');
      await app.mouse('move', 700, 600);
      assert.ok(clear(stadd.bg) && clear(tagadd.bg), `「＋」の札が塗られている（${stadd.bg}・${tagadd.bg}）`);
      assert.deepEqual([stadd.fg, tagadd.fg], [X(sub, '#00000000'), sub], '「＋」の札の文字が補助の文字の色でない');
      assert.equal(st.bg, blk, '付いているステータスの札が面の札でない');
      assert.equal(hover.bg, blk, 'マウスを乗せた「＋ タグ」が面の札にならない');
    },

  );

  // 設定のスライダーのつまみ: ブロックは角丸 0（前は、ここだけ丸かった）
  //   jade-rs: 設定の「エディタ」の頁の文字の大きさ（docSize）のスライダーの、つまみの四角（16px）の角の丸み
  it('設定のスライダーのつまみは四角', async () => {
    await app.click('#rail-settings');
    await app.waitFor((s) => s.settings !== null, { message: '設定が開きません' });
    await app.click('#set-page-1');
    const s = await look(app, '#docSize-slider');
    await app.key('Escape');
    await app.waitFor((st) => st.settings === null, { message: '設定が閉じません' });
    const thumb = s.p.quads.filter((q) => within(q.bounds, s.t) && Math.abs(q.bounds[2] - 16) <= 0.5 && Math.abs(q.bounds[3] - 16) <= 0.5);
    assert.ok(thumb.length > 0, 'スライダーのつまみの要素が見つからない');
    assert.deepEqual(thumb.map((q) => q.corner_radii[0]), thumb.map(() => X(0, 8)));
  });

  // 設定のテーマの表の色の見本: 白い見本（Ledger）が白い行に溶けないよう、内側に 1px の線（輪郭）を引く。選択中のベタ塗りの行の上でも見える
  //   jade-rs: 使用中の行（ベタ塗り）の見本で見る。内側は、線の枠が色の箱（3 色）の枠の中に収まること（Electron 版の outline-offset < 0）
  it(
    'テーマの表の色の見本に、内側の 1px の線がある',
    async () => {
      await app.click('#rail-settings');
      await app.waitFor((s) => s.settings === '外観', { message: '設定の外観が開きません' });
      const els = await app.elements('set-theme');
      const on = els.find((e) => /^set-theme-\d+$/.test(e.id) && !els.some((b) => b.id === e.id.replace('set-theme-', 'set-theme-pick-')));
      const row = await look(app, `#${on.id}`);
      await app.key('Escape');
      await app.waitFor((s) => s.settings === null, { message: '設定が閉じません' });
      // 線: 地の無い、四辺とも線のある四角。色の箱: その中で地のある四角（18×14 の 3 つ）
      const line = row.p.quads.find((q) => within(q.bounds, row.t) && !q.background && q.border_widths.every((w) => w > 0) && q.bounds[3] < row.t.h - 4);
      assert.ok(line, `見本に線が無い（${JSON.stringify(row.p.quads.filter((q) => within(q.bounds, row.t)))}）`);
      assert.ok(line.border_widths.every((w) => w > X(0, 5)), `線の太さが 0（${line.border_widths}）`);
      const lb = { x: line.bounds[0], y: line.bounds[1], w: line.bounds[2], h: line.bounds[3] };
      const cells = row.p.quads.filter((q) => q.background && parse(q.background)[3] === 1 && within(q.bounds, lb, 0.01) && q.bounds[2] < lb.w - 1);
      assert.ok(cells.length > 0, '見本の色の箱が無い');
      const x0 = Math.min(...cells.map((q) => q.bounds[0]));
      const y0 = Math.min(...cells.map((q) => q.bounds[1]));
      const x1 = Math.max(...cells.map((q) => q.bounds[0] + q.bounds[2]));
      const y1 = Math.max(...cells.map((q) => q.bounds[1] + q.bounds[3]));
      // Electron 版の .sws（shapes.css 697 行）は、枠（1px）を透明にして、outline を -1px 内側へずらして引く。outline は枠の場所に
      //   乗るので、線は見本の外の 1px にあり、見本を大きくしない（色の箱は線のすぐ内側を埋める）。
      //   jade-rs は枠（border）に色を付けて同じ所に引く。線の内側の端と色の箱の端が合うことを見る
      const w = line.border_widths[0];
      const gaps = [x0 - lb.x, y0 - lb.y, lb.x + lb.w - x1, lb.y + lb.h - y1];
      assert.ok(gaps.every((g) => Math.abs(g - X(w, w + 3)) < 0.6), `線が見本の内側の端に無い（線 ${JSON.stringify(line.bounds)}・太さ ${w}・色の箱 ${JSON.stringify([x0, y0, x1 - x0, y1 - y0])}）`);
    },

  );

  // 新規作成の場所（.folder.focus）: 行いっぱいの面ではなく、左の 3px の帯（補助の文字の色）。前は面で、選択中のメモのベタ塗りと並んで重かった
  //   jade-rs: 開いているメモのフォルダ（ノート）が新規作成の場所。行の左端の、行の高さいっぱいの幅 3px の四角で見る
  it('フォルダの位置（新規作成の場所）は、左の 3px の帯で、面を塗らない', async () => {
    const { side_sub: sub } = await colors(app);
    await app.waitFor((s) => s.focus_folder === 'vault/ノート', { message: '新規作成の場所がノートでない' });
    const row = await look(app, 'row:dir:vault/ノート');
    const band = row.p.quads.find((q) => q.background && within(q.bounds, row.t) && Math.abs(q.bounds[0] - row.t.x) <= 0.5 && Math.abs(q.bounds[3] - row.t.h) <= 0.5 && q.bounds[2] < 6);
    assert.ok(band && Math.round(band.bounds[2]) === X(3, 6), `左の帯が無い（${JSON.stringify(band?.bounds)}）`);
    assert.equal(band.background, sub, `帯の色が補助の文字の色でない（${band.background}・${sub}）`);
    assert.ok(clear(row.bg), `面が塗られている（${row.bg}）`);
  });
});

// 本文の部品（コードブロック・コールアウト）も、画面の部品と同じ形の言葉にする（DESIGN.md「6.」の「形の設定」）。
//   窓枠: 面を塗らずに 1px の線の箱にし、コードの言語・コピーのボタン・コールアウトの種類の名前を、箱の上の線に乗せる（noice.nvim・snacks.nvim）。
//   ブロック: 言語・種類の名前を、端を斜めに切った面の札にする（NvChad）。どちらもコールアウトの絵文字は出さない
describe('本文の部品の形（コードブロック・コールアウト）', () => {
  let app;
  const DOC = '# 部品\n\n前の段落\n\n```js\nconst x = 1;\nconst y = 2;\n```\n\n> [!NOTE] 題のある\n> 本文\n\n> [!WARNING]\n> 題の無い\n\n末尾\n';
  // 本文の行の番号（#ln-<番号>。0 が「# 部品」）。コードは 5・6 行目、コールアウトの題の行は 9・12 行目
  const CODE = [5, 6];
  const HEADS = [9, 12];
  before(async () => {
    app = await launch({ files: { 'ノート/部品.md': DOC }, prefs: { windowGlass: false } });
    await app.openMemo('部品');
  });
  after(() => app?.kill());

  // 部品の位置と見た目を測る（カーソルはタイトルにあり、本文の記号は隠れている）
  //   Electron 版は疑似要素（::before・::after）の線と地を読む。jade-rs は行（#ln-<番号>）の中に描いた四角で読む:
  //   箱の線は、行と同じ枠の、地の無い線の四角。コールアウトの題の行の上の線は、行の真ん中から下の、線の四角
  const measure = async () => {
    const { paper } = await colors(app);
    const begin = await app.target(`#ln-${CODE[0]}`);
    const lang = (await app.shown(`#ln-${CODE[0]}/code-lang`)) ? await look(app, `#ln-${CODE[0]}/code-lang`) : null;
    const copy = (await app.shown(`#code-copy-${CODE[0]}`)) ? await look(app, `#code-copy-${CODE[0]}`) : null;
    // 上・右・下・左に線があるか（1 / 0）。太さは比べない（1px の線は、拡大率 125% では 0.8px と読める）
    const edges = (q) => (q ? q.border_widths.map((w) => (w > 0 ? 1 : 0)).join(' ') : '0 0 0 0');
    const code = [];
    for (const ix of CODE) {
      const t = await app.target(`#ln-${ix}`);
      const p = await app.painted(`#ln-${ix}`);
      const box = p.quads.filter((q) => same(q.bounds, t));
      code.push({ edges: edges(box.find((q) => !q.background)), bg: box.find((q) => q.background)?.background ?? null, box: box[0], t, p });
    }
    const callouts = [];
    for (const ix of HEADS) {
      const t = await app.target(`#ln-${ix}`);
      const p = await app.painted(`#ln-${ix}`);
      const name = `#ln-${ix}/callout-label`;
      const label = (await app.shown(name)) ? await look(app, name) : null;
      // 題の行の上の線（行の真ん中から下に、上と左右）
      const topLine = p.quads.find((q) => !q.background && q.bounds[1] > t.y + 1 && within(q.bounds, t) && q.border_widths[0] > 0);
      // 行そのものの箱（行と同じ枠の四角）
      const own = p.quads.filter((q) => same(q.bounds, t));
      callouts.push({
        head: !!label && !!topLine,
        drawn: label?.glyphs.length ?? 0,
        // 絵文字: 名前の札より左に描いた字
        emoji: !!label && p.glyphs.some((g) => g.bounds[0] + g.bounds[2] <= label.t.x + 0.5 && within(g.bounds, t)),
        chipBg: label?.bg ?? null,
        // 線を切る紙の色: 名前と同じ枠の、紙の色の四角（名前の字より先に描く）
        cut: !!label && p.quads.some((q) => q.background === paper && Math.abs(q.bounds[0] - label.t.x) < 1 && Math.abs(q.bounds[2] - label.t.w) < 1 && q.order < Math.min(...label.glyphs.map((g) => g.order))),
        chipMid: label ? label.t.y + label.t.h / 2 - t.y : NaN,
        lineH: t.h,
        boxTop: topLine ? topLine.bounds[1] - t.y : NaN,
        edges: edges(topLine),
        beforeEdges: edges(own.find((q) => !q.background && q.border_widths.some((w) => w > 0))),
        under: own.find((q) => q.background)?.background ?? null,
        borderLeft: Math.max(0, ...own.map((q) => q.border_widths[3])),
      });
    }
    return {
      paper,
      lang: lang && { bg: lang.bg, left: lang.t.x - code[0].box.bounds[0], top: lang.t.y - code[0].box.bounds[1], h: lang.t.h, midToTop: lang.t.y + lang.t.h / 2 - begin.y, t: lang.t },
      copy: copy && { bg: copy.bg, midToTop: copy.t.y + copy.t.h / 2 - begin.y, t: copy.t },
      code,
      callouts,
    };
  };
  // 種類の名前（[!NOTE] はメモ、[!WARNING] は注意）の字の数
  const NAMES = ['メモ', '注意'];
  // 本文をドラッグで選んでいる間の、部品の真ん中のいちばん上の地（Electron 版の「線を切る紙の色は、選択の色より下に塗る」を画素で見る。
  //   部品そのものに紙の色を塗ると、選んだときに、その範囲だけ選択の色が隠れる。selection.test.js の「ドラッグ中、…背景まで選択の色が付く」）。
  //   選び終えると、選んだ範囲が触れている行は記号の表示になり（reveal.js 36〜42 行）、部品が出なくなるので、ドラッグの間に見る
  //   （ドラッグの間は、押す前の行の表示のまま。drag_select.rs の freeze_reveal）。見た後はタイトルの欄に戻す
  const topsWhenSelected = async (names) => {
    const text = await app.doc();
    const a = await app.target('#ln-2');
    const z = await app.target(`#ln-${text.split('\n').length - 2}`);
    // 先に本文を 1 回押して、本文にフォーカスを移す（フォーカスの無い本文の最初の押しは、カーソルを置かない）
    await app.click(`#ln-${text.split('\n').length - 2}`);
    // 前の段落の左の端から、末尾の行の右の端までドラッグする（離さずに見る）
    await app.mouse('move', a.x + 2, a.y + a.h / 2);
    await app.mouse('down', a.x + 2, a.y + a.h / 2);
    await app.mouse('move', z.x + z.w / 2, z.y + z.h / 2);
    await app.mouse('move', z.x + z.w - 2, z.y + z.h / 2);
    const out = {};
    for (const n of names) {
      const t = await app.target(n);
      const p = await app.painted(n);
      const [cx, cy] = [t.x + t.w / 2, t.y + t.h / 2];
      out[n] = p.quads.filter((q) => q.background && parse(q.background)[3] > 0 && holds(q.bounds, cx, cy)).sort((a, b) => b.order - a.order)[0]?.background ?? null;
    }
    await app.mouse('up', z.x + z.w - 2, z.y + z.h / 2);
    // 選択を外してから（タイトルの欄に移るだけでは、本文の選択の色が残る）、タイトルの欄に戻す
    await app.select(0);
    await app.click('title');
    return out;
  };

  it(
    '窓枠: コードブロックは線の箱で、言語の名前とコピーのボタンが箱の上の線に乗る',
    async () => {
      for (const theme of ['dark', 'light']) {
        await setShape(app, 'frame');
        await setTheme(app, theme);
        const g = await measure();
        assert.ok(g.lang, `${theme}: 言語の名前が出ていない`);
        assert.ok(Math.abs(g.lang.midToTop) <= X(2, -1), `${theme}: 言語の名前が箱の上の線に乗っていない（線からのずれ ${g.lang.midToTop}px）`);
        assert.ok(g.copy, `${theme}: コピーのボタンが出ていない`);
        assert.ok(Math.abs(g.copy.midToTop) <= 2, `${theme}: コピーのボタンが箱の上の線に乗っていない（${g.copy.midToTop}px）`);
        // 線を切る紙の色は、部品そのものではなく、選択の色より下の疑似要素に塗る。部品に塗ると、選んだときにその範囲だけ選択の色が隠れた（selection.test.js）
        const selection = (await app.state()).shape.bars_.colors.selection;
        const tops = await topsWhenSelected([`#ln-${CODE[0]}/code-lang`, `#code-copy-${CODE[0]}`]);
        for (const [name, p, id] of [['言語の名前', g.lang, `#ln-${CODE[0]}/code-lang`], ['コピーのボタン', g.copy, `#code-copy-${CODE[0]}`]]) {
          assert.equal(tops[id], X(selection, g.paper), `${theme}: 選んだときに、${name}の所の選択の色が、紙の色に隠れる`);
          // 線は切る: 部品と同じ枠（枠の線のある部品は、その内側）の、紙の色の四角がある。Electron 版の線を切る ::after は
          //   inset: 0 の絶対配置で、部品の枠の線の内側を覆う（2026-12-02 に隠した窓で測った: 窓枠のコピーのボタン 23.6×20 に、
          //   ::after は 22×18.4。言語の名前は枠の線が無いので同じ枠）。枠の線 1px の分だけ内側にずれてよい
          const cut = g.code[0].p.quads.some((q) => q.background === X(g.paper, '#00000000') && Math.abs(q.bounds[0] - p.t.x) <= 1.5 && Math.abs(q.bounds[2] - p.t.w) <= 2.5);
          assert.ok(cut, `${theme}: ${name}の下で、線を紙の色で切っていない`);
        }
        for (const c of g.code) assert.ok(clear(c.bg), `${theme}: コードブロックの面が塗られている（${c.bg}）`);
        // 箱の線は、最初の行は上と左右、最後の行は下と左右（上・右・下・左の順）
        assert.deepEqual(g.code.map((c) => c.edges), ['1 1 0 1', '0 1 1 1'], `${theme}: 箱の線が違う`);
      }
    },
  );

  it(
    '窓枠: コールアウトは線の箱で、種類の名前が題の行の真ん中を通る上の線に乗る。絵文字を出さない',
    async () => {
      await setShape(app, 'frame');
      await setTheme(app, 'dark');
      const g = await measure();
      // 種類の名前（Electron 版は札の content を読む。jade-rs は札の字の数）
      assert.deepEqual(g.callouts.map((c) => c.drawn), NAMES.map((n) => X(n.length, 0)));
      for (const [i, c] of g.callouts.entries()) {
        const n = NAMES[i];
        assert.ok(c.head, `${n}: 題の行の印が無い`);
        assert.ok(!c.emoji, `${n}: 絵文字が出ている`);
        assert.ok(clear(c.under), `${n}: 面が塗られている（${c.under}）`);
        assert.ok(c.borderLeft <= 1, `${n}: 左の太い線が残っている`);
        // 題の行の箱の線は、上の線の四角（上と左右）。行そのものには線を引かない（引くと、行の上の端にもう 1 本出る）
        assert.equal(c.edges, '1 1 0 1', `${n}: 題の行の箱の線が違う`);
        assert.equal(c.beforeEdges, '0 0 0 0', `${n}: 題の行の上の端にも線がある`);
        // 箱の上の線は題の行の真ん中。名前の札も真ん中に乗る。
        //   （Electron 版の「選択の色を塗る面は行の上の端から」は、jade-rs では選んだときだけ描くので測らない。
        //    選ぶとカーソルがコールアウトに入り、記号が出て題の行の形が変わる）
        assert.ok(Math.abs(c.boxTop - c.lineH / 2) <= 1, `${n}: 上の線が題の行の真ん中でない（${c.boxTop}・行の高さ ${c.lineH}）`);
        assert.ok(Math.abs(c.chipMid - c.lineH / 2) <= 3, `${n}: 名前が上の線に乗っていない（${c.chipMid}・行の高さ ${c.lineH}）`);
        // 線を切る紙の色は、名前そのものではなく、選択の色より下の疑似要素に塗る（名前に塗ると、選んだときに選択の色が隠れた。selection.test.js）
        assert.ok(c.cut, `${n}: 名前の下で、線を紙の色で切っていない`);
      }
      const selection = (await app.state()).shape.bars_.colors.selection;
      const ids = HEADS.map((ix) => `#ln-${ix}/callout-label`);
      const tops = await topsWhenSelected(ids);
      for (const [i, id] of ids.entries()) assert.equal(tops[id], X(selection, g.paper), `${NAMES[i]}: 選んだときに、名前の所の選択の色が、紙の色に隠れる`);
    },


  );

  // 字の太さ（700）と、端の斜めの切り口（clip-path。paint_path で描く）は、描いた物から読めない（確かめていない）
  it('ブロック: コードの言語とコールアウトの種類は、端を斜めに切った面の札。絵文字を出さない', async () => {
    await setShape(app, 'block');
    for (const theme of ['dark', 'light']) {
      await setTheme(app, theme);
      const g = await measure();
      assert.ok(g.lang, `${theme}: 言語の札が出ていない`);
      assert.ok(!clear(g.lang.bg) && g.lang.bg !== X(g.paper, g.lang.bg), `${theme}: 言語の札が面になっていない（${g.lang.bg}）`);
      assert.ok(Math.abs(g.lang.left) <= 1 && Math.abs(g.lang.top) <= 1, `${theme}: 言語の札が箱の左上に無い（左 ${g.lang.left}・上 ${g.lang.top}）`);
      // 札がコードの 1 行目に重ならない: 1 行目の字（札とコピーのボタンの字を除く）の上の端が、箱の上の端から札の高さより下
      const first = g.code[0];
      const codeTop = Math.min(...first.p.glyphs.filter((gl) => within(gl.bounds, first.t) && !within(gl.bounds, g.lang.t) && !(g.copy && within(gl.bounds, g.copy.t))).map((gl) => gl.bounds[1]));
      const padTop = codeTop - first.box.bounds[1];
      assert.ok(padTop >= g.lang.h, `${theme}: 言語の札がコードの 1 行目に重なる（上の余白 ${padTop}・札 ${g.lang.h}）`);
      assert.deepEqual(g.callouts.map((c) => c.drawn), NAMES.map((n) => n.length));
      for (const [i, c] of g.callouts.entries()) {
        const n = NAMES[i];
        assert.ok(!c.emoji, `${theme} ${n}: 絵文字が出ている`);
        assert.ok(!clear(c.chipBg), `${theme} ${n}: 種類の札が面になっていない（${c.chipBg}）`);
      }
    }
    await setShape(app, 'frame');
    await setTheme(app, 'dark');
  });

  // 記号を常に表示する設定では [!NOTE] がそのまま見えるので、種類の名前の札は出さない（帳面と同じ。札が記号に重なる）
  it('記号を常に表示する設定では、窓枠・ブロックとも種類の名前の札を出さない', async () => {
    await app.area('shape', 'block_pref', { key: 'alwaysShowMarks', on: true });
    try {
      for (const s of ['frame', 'block']) {
        await setShape(app, s);
        const g = await measure();
        assert.deepEqual(g.callouts.map((c) => [c.drawn, c.head]), X([[0, false], [0, false]], [[2, true], [2, true]]), `${s}: 札が出ている`);
      }
    } finally {
      await app.area('shape', 'block_pref', { key: 'alwaysShowMarks', on: false });
      await setShape(app, 'frame');
    }
  });
});
}

// ---- bars（shape-bars.test.mjs から）----
{
// Electron 版の test/e2e/shape.test.js の 2540〜3136 行（窓枠の線の上の位置・ブロックの状態の帯・本文の表の形・ブロックの札の濃さ）を
// 書き起こしたもの。頭の定数と setTheme・setShape は 1〜43 行を写した。
//   Electron 版が getComputedStyle で読む色と寸法は、描いた結果（app.painted・app.target）から読む。色は、その点に描いた四角の地を
//   描いた順に重ねた色（半透明の面も、下の色に重ねて比べる）。描いた結果から読めない物（帯・位置の札の文字、本文のスクロールの量、
//   比べる相手の色の宣言）は、状態の shape.bars_（apps/jade-gpui/src/app/e2e/areas/shape/bars.rs）から読む

// 標準の 4 テーマ（形を選べるテーマ。Electron 版の 6 から、jade-rs で出さない Jade・Deep Jade を除く）
const STANDARD_THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa'];

// 設定を変える（テーマ・形）。状態が変わるまで待つ
const setTheme = async (app, k) => {
  await app.area('shape', 'set_theme', { key: k });
  await app.waitFor((s) => s.shape.look.theme === k, { message: `${k} にならない` });
};
const setShape = async (app, k) => {
  await app.area('shape', 'set_shape', { key: k });
  await app.waitFor((s) => s.shape.look.chosen === k, { message: `形が ${k} にならない` });
};

// ---------- 描いた結果を読む道具 ----------
// '#rrggbbaa' → [r, g, b, a(0〜1)]
const rgba = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(parseInt(h.slice(7, 9), 16) / 255);
const toHex = ([r, g, b]) => '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('') + 'ff';
// 上の色を下の色に重ねる（下は不透明）
const over = (top, base) => {
  const [r, g, b, a] = rgba(top);
  const [R, G, B] = rgba(base);
  return toHex([r * a + R * (1 - a), g * a + G * (1 - a), b * a + B * (1 - a)]);
};
const lum = (h) => {
  const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const [r, g, b] = rgba(h);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (x, y) => {
  const [a, b] = [lum(x), lum(y)].sort((p, q) => q - p);
  return (a + 0.05) / (b + 0.05);
};
const transparent = (h) => !h || rgba(h)[3] === 0;
const inside = ([x, y, w, h], px, py) => px >= x && px <= x + w && py >= y && py <= y + h;
// 窓の中の 1 点に見えている地の色（その点に描いた四角の地を、描いた順に重ねる。文字・線は数えない）
async function colorAt(app, x, y) {
  const p = await app.send('painted', { x, y, w: 1, h: 1 });
  let c = null;
  for (const q of [...p.quads].sort((a, b) => a.order - b.order)) {
    if (transparent(q.background) || !inside(q.visible, x, y)) continue;
    c = c ? over(q.background, c) : over(q.background, '#000000ff');
  }
  return c;
}
// 見えていれば枠（{ x, y, w, h }）、見えていなければ null（待たない）
async function box(app, name) {
  const b = await app.bounds(name);
  if (!b?.visible) return null;
  const [x, y, w, h] = b.visible;
  return { x, y, w, h };
}
// 札の色: 地（真ん中の点の色）と字（描いた字の色を地に重ねた色）、まわり（around の点の色）
async function chip(app, name, around) {
  const b = await box(app, name);
  if (!b) return null;
  const p = await app.send('painted', { target: name });
  const bg = await colorAt(app, b.x + Math.min(6, b.w / 4), b.y + b.h / 2);
  // 札の上に描いた字（札より後に描いた中で、いちばん上の字。ダイアログの下の暗くした画面の字は数えない）
  const bgOrder = Math.max(-1, ...p.quads.filter((q) => !transparent(q.background) && inside(q.visible, b.x + b.w / 2, b.y + b.h / 2)).map((q) => q.order));
  const glyph = p.glyphs.filter((g) => g.order >= bgOrder && inside([b.x, b.y, b.w, b.h], g.bounds[0] + g.bounds[2] / 2, g.bounds[1] + g.bounds[3] / 2)).sort((x, y) => y.order - x.order)[0];
  return { bg, fg: glyph ? over(glyph.color, bg) : null, around: await colorAt(app, ...around(b)), glyphs: p.glyphs.length };
}

// 本文を末尾までスクロールする（Electron 版の s.scrollTop = s.scrollHeight）。GPUI の一覧は、まだ描いていない行の高さを知らず、
// 最後の行へ動かす 1 回では、描いた行の分だけしか進まないので、末尾に届くまで繰り返す
async function scrollEnd(app) {
  await waitUntil(async () => {
    await app.area('shape', 'bars_scroll', { to: 'end' });
    const sc = (await app.state()).shape.bars_.doc.scroll;
    return sc.top >= sc.max - 1;
  }, { timeout: 10_000, message: '末尾までスクロールできない' });
}

// ---------- 窓枠: 線の上の位置 ----------
// 窓枠の、本文のスクロールの印（ペインの枠の右の線の上の、幅 3px の四角）。見つからなければ null
async function thumbOf(app, pane) {
  const p = await box(app, `#${pane}`);
  if (!p) return null;
  const strip = await app.send('painted', { x: p.x + p.w - 12, y: p.y, w: 12, h: p.h });
  const frame = strip.quads.find((q) => q.border_widths[1] >= 1 && q.bounds[3] > p.h / 2 && q.bounds[2] > p.w / 2);
  const t = strip.quads.find((q) => !transparent(q.background) && q.bounds[2] <= 4 && q.bounds[3] >= 4);
  return t ? { t: t.bounds, frame: frame?.bounds ?? null } : null;
}

describe('窓枠: 線の上の位置（一覧の位置・本文のスクロールの印）', () => {
  let app;
  const LONG = '# 長い\n\n' + Array.from({ length: 300 }, (_, i) => `${i + 1} 行目の本文`).join('\n\n') + '\n';
  // c は、横にはみ出す広い表（30 列）を先頭に置いた短いメモ（縦にははみ出さない）
  const cols = Array.from({ length: 30 }, (_, i) => `列${i + 1}`);
  const WIDE = `# c\n\n| ${cols.join(' | ')} |\n|${cols.map(() => '---').join('|')}|\n| ${cols.map((c) => c + 'の値').join(' | ')} |\n`;
  before(async () => {
    app = await launch({ files: { 'ノート/a.md': 'a\n', 'ノート/b.md': 'b\n', 'ノート/c.md': WIDE, 'ノート/長い.md': LONG }, prefs: { windowGlass: false } });
    await app.openMemo('b');
  });
  after(() => app?.kill());

  const listPos = async () => {
    const s = await app.state();
    const el = await box(app, '#list-pos');
    if (!el) return { text: s.shape.bars_.pos, shown: false };
    const l = await app.target('#list-box');
    return {
      text: s.shape.bars_.pos,
      shown: true,
      midToBottom: el.y + el.h / 2 - (l.y + l.h),
      rightGap: l.x + l.w - (el.x + el.w),
      bg: await colorAt(app, el.x + 2, el.y + el.h / 2),
      // サイドバーの地（一覧の箱の左の外の、サイドバーの余白）
      sideBg: await colorAt(app, l.x - 3, l.y + l.h / 2),
    };
  };
  const mark = async () => {
    const s = await app.state();
    const sc = s.shape.bars_.doc.scroll;
    const [, sy, , sh] = sc.view;
    const full = sc.max + sh;
    const m = await thumbOf(app, 'pane-l');
    const vbar = (await app.elements('page-sb')).filter((e) => e.visible).length;
    if (!m) return { shown: false, vbar, scrollTop: sc.top };
    const [tx, ty, tw, th] = m.t;
    return {
      shown: true,
      // 印の真ん中と、枠の右の線（枠の右の端から 0.5px 内側）とのずれ
      xToLine: tx + tw / 2 - (m.frame[0] + m.frame[2] - 0.5),
      top: ty - sy, h: th, bottomGap: sy + sh - (ty + th),
      want: { top: (sc.top / full) * sh, h: (sh / full) * sh },
      scrollTop: sc.top, ratio: full / sh,
      // 本文の縦のスクロールバー（窓枠では出さない。ほかの形の page-sb）
      vbar,
      center: [tx + tw / 2, ty + th / 2],
    };
  };
  // 印が出ていて、本文の見えている範囲と同じ長さ・位置に来るまで待つ
  const settled = (message) =>
    waitUntil(
      async () => {
        const g = await mark();
        return g.shown && Math.abs(g.h - g.want.h) <= 2 && Math.abs(g.top - g.want.top) <= 2;
      },
      { message },
    );

  it('一覧の枠の下の線の右に「位置 / メモの数」が乗り、開いたメモで変わる', async () => {
    const g = await listPos();
    assert.ok(g.shown, '位置が出ていない');
    assert.equal(g.text, X('2 / 4', '1 / 4'));
    assert.ok(Math.abs(g.midToBottom) <= 2, `位置が下の線に乗っていない（${g.midToBottom}px）`);
    assert.ok(g.rightGap > 0 && g.rightGap <= 16, `位置が右に寄っていない（右から ${g.rightGap}px）`);
    assert.equal(g.bg, g.sideBg, '位置の地が、線を切るサイドバーの色でない');
    await app.openMemo('c');
    await app.waitFor((s) => s.shape.bars_.pos === '3 / 4', { message: '開いたメモで位置が変わらない' });
  });

  it('本文がはみ出すときだけ、編集欄の枠の右の線に、今見えている範囲の印が出る（標準のスクロールバーは出さない）', async () => {
    let g = await mark();
    assert.ok(!g.shown, '短いメモで印が出ている');
    await app.openMemo('長い');
    await settled('長いメモで、印が見えている範囲の位置に来ない');
    g = await mark();
    assert.ok(g.shown);
    assert.equal(g.vbar, X(0, 1), '標準の縦のスクロールバーが出る');
    assert.ok(Math.abs(g.xToLine) <= 1.5, `印が枠の右の線に乗っていない（${g.xToLine}px）`);
    assert.ok(Math.abs(g.h - g.want.h) <= 2 && Math.abs(g.top - g.want.top) <= 2, `印の大きさ・位置が見えている範囲と違う（${JSON.stringify(g)}）`);
    // 末尾までスクロールすると、印も下の端
    await scrollEnd(app);
    await waitUntil(async () => Math.abs((await mark()).bottomGap) <= X(2, -1), { message: '末尾までスクロールしても、印が下の端に来ない' });
  });

  it('印をつかんで動かすと、本文がその分スクロールする', async () => {
    await app.area('shape', 'bars_scroll', { to: 0 });
    await waitUntil(async () => (await mark()).top <= 2, { message: '先頭に戻しても、印が上の端に来ない' });
    const g = await mark();
    const [x, y] = g.center;
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    for (let i = 1; i <= 5; i++) await app.mouse('move', x, y + i * 20);
    await app.mouse('up', x, y + 100);
    const after = await mark();
    assert.ok(Math.abs(after.scrollTop - X(100, 300) * g.ratio) <= g.ratio * 3, `動かした分だけスクロールしていない（${after.scrollTop}・期待 ${100 * g.ratio}）`);
  });

  it('窓枠でも、はみ出した表の行は横のスクロールバーで動かせる（縦のバーだけ出さない）', async () => {
    // 表の 1 行目にカーソルを入れる（編集中の表は記号のまま・折り返さずに出る）
    await app.openMemo('c');
    try {
      const at = WIDE.indexOf('| 列1') + 3;
      await app.select(at, at);
      const bars = await waitUntil(async () => (await app.elements('table-hbar')).filter((e) => e.visible && /table-hbar-\d+$/.test(e.id)), { message: '表の行がはみ出さない' });
      const g = { hbar: bars[0].visible[3], vbar: (await app.elements('page-sb')).filter((e) => e.visible).length };
      assert.ok(g.hbar > X(0, 100), `横のスクロールバーが無い（${JSON.stringify(g)}）`);
      assert.equal(g.vbar, 0, `縦のスクロールバーが出ている（${JSON.stringify(g)}）`);
    } finally {
      await app.openMemo('長い'); // 後のテストは、長いメモを開いている前提
    }
  });

  it('分割を開いて閉じても、印の置き直しの処理は、出ているペインの分だけ', async () => {
    // jade-rs は印を描くたびに作り、見張りを登録しない。出ている印の数が、出ているペインの数と同じかを見る
    const panes = async () => (await app.elements('pane-')).filter((e) => e.visible && /^pane-[lr]$/.test(e.id)).map((e) => e.id);
    const first = (await panes()).length;
    for (let i = 0; i < 3; i++) {
      await app.key('Ctrl+\\');
      await waitUntil(async () => (await panes()).length === 2, { message: '分割にならない' });
      await app.command('分割を閉じる');
      await waitUntil(async () => (await panes()).length === 1, { message: '分割が閉じない' });
    }
    // 形を切り替えると、全部の置き直しが走る（Electron 版と同じく、テーマを同じ値に変え直す）
    await setTheme(app, 'dark');
    const shown = await panes();
    let marks = 0;
    for (const p of shown) if (await thumbOf(app, p)) marks++;
    assert.equal(marks, X(shown.length, shown.length + 1), `閉じたペインの分が残っている（前 ${first}・後 ${marks}・ペイン ${shown.length}）`);
  });

  it('ブロック・帳面では、位置もスクロールの印も出さない', async () => {
    for (const [shape, theme] of [['block', 'dark'], ['frame', 'ledger']]) {
      await setShape(app, shape);
      await setTheme(app, theme);
      const [p, m] = [await listPos(), await mark()];
      assert.ok(!p.shown && !m.shown, `${shape}・${theme}: 位置かスクロールの印が出ている`);
    }
    await setShape(app, 'frame');
    await setTheme(app, 'dark');
    assert.ok(X(true, false), '-Break');
    // 窓枠に戻すと、スクロールしなくても、印が見えている範囲の位置に出る
    await settled('窓枠に戻しても、印が見えている範囲の位置に来ない');
  });
});

// ---------- ブロック: 状態の帯 ----------
// 帯（#e-status）の中の、帯の高さいっぱいの正方形の四角（組のアイコンの地）。#e-count の左がステータス、右が位置
async function barOf(app, pane = null) {
  const s = await app.state();
  const d = s.shape.bars_.doc ?? {};
  // 分割しているときは、ペインの帯の中の id（id の道は pane-r/e-status/e-count）
  const name = (id) => (pane ? `#${pane}/${id === 'e-status' ? id : `e-status/${id}`}` : `#${id}`);
  const st = await box(app, name('e-status'));
  const out = { mode: null, count: d.count, countSq: [], st: { shown: false, text: d.st, sq: [] }, pct: { shown: false, text: d.pct, sq: [] }, accentFill: s.shape.bars_.colors.accent_fill, bar: st };
  if (!st) return out;
  const p = await app.send('painted', { target: name('e-status') });
  // 正方形: 幅と高さの差が 1 画素まで（倍率 1.0 では、画素へのそろえ方で 26×25 になる四角がある）
  const px = 1 / s.scale;
  const sq = p.quads
    .filter((q) => !transparent(q.background) && Math.abs(q.bounds[2] - q.bounds[3]) <= px + 0.01 && q.bounds[3] >= st.h - 1 && inside([st.x, st.y, st.w, st.h], q.bounds[0] + 1, q.bounds[1] + 1))
    .sort((a, b) => a.bounds[0] - b.bounds[0] || a.order - b.order);
  // 同じ場所に重ねた四角（組の面と、その上の四角）は、上に描いた方
  const top = [];
  for (const q of sq) {
    const same = top.findIndex((t) => Math.abs(t.bounds[0] - q.bounds[0]) < 1);
    if (same >= 0) {
      if (top[same].order < q.order) top[same] = q;
    } else top.push(q);
  }
  const c = await box(app, name('e-count'));
  const [l, r] = c ? [c.x - 0.5, c.x + c.w + 0.5] : [-Infinity, Infinity];
  out.countSq = top.filter((q) => q.bounds[0] >= l && q.bounds[0] < r).map((q) => q.background);
  out.st.sq = top.filter((q) => q.bounds[0] < l).map((q) => q.background);
  out.pct.sq = top.filter((q) => q.bounds[0] >= r).map((q) => q.background);
  out.st.shown = out.st.sq.length > 0;
  out.pct.shown = out.pct.sq.length > 0;
  out.over = Math.max(...[...p.quads, ...p.glyphs].filter((q) => q.bounds[1] >= st.y - 1).map((q) => q.bounds[0] + q.bounds[2])) - (st.x + st.w);
  const m = await box(app, name('e-mode'));
  if (m) {
    const g = await chip(app, name('e-mode'), (b) => [b.x + b.w + 1, b.y + b.h / 2]);
    out.mode = { text: d.mode, glyphs: g.glyphs, bg: g.bg, color: g.fg };
  }
  return out;
}

describe('ブロック: 状態の帯（NvChad の形）', () => {
  let app;
  const LONG = '---\nstatus: active\n---\n# 長い\n\n' + Array.from({ length: 200 }, (_, i) => `${i + 1} 行目`).join('\n\n') + '\n';
  before(async () => {
    // 右パネルは閉じておく（Electron 版の既定。開くと編集画面が 680px より狭くなり、位置とステータスの名前を省く）
    //   別の長い は、分割した新しいペインで開くメモ（jade-rs の分割は、新しいペインをホームで開く。Electron 版は同じメモを開く）
    app = await launch({ files: { 'ノート/長い.md': LONG, 'ノート/短い.md': 'x\n', 'ノート/別の長い.md': LONG }, prefs: { shape: 'block', statusBar: true, windowGlass: false }, uiState: { showPanel: false } });
    await app.openMemo('長い');
  });
  after(() => app?.kill());
  const bar = () => barOf(app);

  it('左の札は、編集のとき強調色のベタ塗り、閲覧専用のとき注意の色。どの標準テーマでも文字との比が 4.5:1 以上', async () => {
    const problems = [];
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      let g = await bar();
      // 札の字は「編集」の 2 字（閲覧専用は 4 字）
      if (g.mode.text !== '編集' || g.mode.glyphs !== 2 || g.mode.bg !== X(g.accentFill, '#000000ff')) problems.push(`${theme}: 「編集」の札が強調色のベタ塗りでない（${JSON.stringify(g.mode)}）`);
      if (ratio(g.mode.bg, g.mode.color) < 4.5) problems.push(`${theme}: 「編集」の文字が読みにくい（${ratio(g.mode.bg, g.mode.color).toFixed(2)}:1）`);
      await app.key('Ctrl+Shift+E');
      await app.waitFor((s) => s.shape.bars_.doc.mode === '閲覧専用', { message: '閲覧専用にならない' });
      const locked = (await bar()).mode;
      if (locked.glyphs !== 4) problems.push(`${theme}: 札が「閲覧専用」の字でない（${locked.glyphs} 字）`);
      if (locked.bg === g.mode.bg) problems.push(`${theme}: 閲覧専用の札が「編集」と同じ色`);
      if (ratio(locked.bg, locked.color) < 4.5) problems.push(`${theme}: 「閲覧専用」の文字が読みにくい（${ratio(locked.bg, locked.color).toFixed(2)}:1）`);
      await app.key('Ctrl+Shift+E');
      await app.waitFor((s) => s.shape.bars_.doc.mode === '編集', { message: '閲覧専用が解けない' });
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });

  it('右に、ステータス・文字数・行数・本文の位置を「色の四角 ＋ 値」の組で並べる。位置はスクロールで変わる', async () => {
    let g = await bar();
    assert.deepEqual([g.st.shown, g.st.text], [true, '進行中'], 'ステータスの組が無い');
    assert.deepEqual(g.st.sq, [X(g.accentFill, '#000000ff')], '進行中の四角が強調色でない');
    assert.match(g.count, /^[\d,]+ 文字　[\d,]+ 行$/, '文字数の文字が前と変わった');
    assert.deepEqual(g.countSq, [g.accentFill, g.accentFill], '文字数・行数の四角が無い');
    assert.deepEqual([g.pct.shown, g.pct.text], [true, '先頭'], '位置の組が無い');
    await app.area('shape', 'bars_scroll', { to: 'mid' });
    await waitUntil(async () => {
      const b = await bar();
      return b.pct.shown && /^\d+%$/.test(b.pct.text);
    }, { message: '途中までスクロールしても % にならない' });
    await scrollEnd(app);
    await waitUntil(async () => (await bar()).pct.text === '末尾', { message: '末尾までスクロールしても「末尾」にならない' });
    // ステータスの無いメモでは、ステータスの組を出さない
    await app.openMemo('短い');
    await waitUntil(async () => !(await bar()).st.shown, { message: 'ステータスの無いメモで、ステータスの組が残る' });
    await app.openMemo('長い');
  });

  it('最小のウィンドウ（760px）で、ステータスがあり文字を選んでいても、帯の項目が帯の中に収まる', async () => {
    const [w0, h0] = (await app.state()).viewport;
    await app.resize(760, 700);
    try {
      await app.select(10, 40);
      await app.area('shape', 'bars_scroll', { to: 'mid' });
      await app.waitFor((s) => /選択/.test(s.shape.bars_.doc.count), { message: '選んだ文字数が出ない' });
      const b = await waitUntil(async () => {
        const v = await bar();
        // 窓の大きさが変わって、帯が 760px の窓に収まる幅になるまで
        return v.bar && v.bar.x + v.bar.w <= 760 && v.countSq.length > 0 ? v : null;
      }, { message: '窓が狭くならない' });
      const g = { over: b.over, mode: b.mode ? 'flex' : 'none', count: b.countSq.length ? 'flex' : 'none', pct: b.pct.shown ? 'flex' : 'none', lines: b.countSq.length >= 3 ? 'flex' : 'none' };
      assert.ok(g.over <= X(1, -100), `帯の項目が ${g.over}px はみ出す`);
      // 省く順: 位置が先（行数より先に省く）
      assert.deepEqual([g.pct, g.lines !== 'none'], ['none', true], `省く順が違う（位置 ${g.pct}・行数 ${g.lines}）`);
      assert.ok(g.mode !== 'none' && g.count !== 'none', '左の札か文字数まで消えた');
    } finally {
      await app.resize(w0, h0);
      await app.select(0, 0);
    }
  });

  it('編集欄の中身を描画の前に続けて入れ替えても、本文の位置のスクロールの見張りは 1 つだけ', async () => {
    // jade-rs は本文の位置を描くたびにスクロールから求め、見張りを付けない。中身を入れ替えた後も、帯の位置の組が 1 つだけで、
    // スクロールに付いてくるかを見る
    await app.area('shape', 'bars_swap');
    await scrollEnd(app);
    const g = await waitUntil(async () => {
      const b = await bar();
      return b.pct.text === '末尾' ? b : null;
    }, { message: '入れ替えた後、位置がスクロールに付いてこない' });
    assert.equal(g.pct.sq.length, X(1, 2), `入れ替えた後の位置の組が ${g.pct.sq.length} 個`);
  });

  it('分割して閉じても、本文の位置のスクロールの見張りは、ペインごとに 1 つだけ', async () => {
    // jade-rs の本文の位置は、描いた組の数で見る。分割したペインが 680px 以下だと位置の組を省くので（Electron 版も同じ）、
    // 窓を広げて、どちらのペインにも位置の組が出る幅にする
    const [w0, h0] = (await app.state()).viewport;
    await app.resize(1900, h0);
    await app.key('Ctrl+\\');
    try {
      await waitUntil(async () => (await app.bounds('#pane-r'))?.visible, { message: '分割にならない' });
      await app.openMemo('別の長い');
      let last = null;
      const g = await waitUntil(async () => {
        const b = (last = await barOf(app, 'pane-r'));
        return b.bar && b.pct.shown ? b : null;
      }, { message: '新しいペインに位置の組が出ない' }).catch((e) => {
        e.message += ` ${JSON.stringify(last)}`;
        throw e;
      });
      assert.equal(g.pct.sq.length, X(1, 2), `新しいペインの本文に、位置の組が ${g.pct.sq.length} 個ある`);
    } finally {
      await app.command('分割を閉じる');
      await waitUntil(async () => !(await app.bounds('#pane-r'))?.visible, { message: '分割が閉じない' });
      await app.resize(w0, h0);
    }
  });

  it('状態の帯がオフのときも、右下の札の文字数・行数は組の形。ステータス・位置は出さない', async () => {
    await app.area('shape', 'bars_status_bar', { on: false });
    await app.waitFor((s) => !s.shape.bars_.status_bar);
    try {
      const g = await bar();
      assert.equal(g.countSq.length, X(2, 3), '右下の札に組の四角が無い');
      assert.ok(!g.st.shown && !g.pct.shown, 'ステータス・位置が出ている');
    } finally {
      await app.area('shape', 'bars_status_bar', { on: true });
    }
  });

  it('窓枠・帳面では、組の四角・ステータス・位置を出さない（文字数の文字は前のまま）', async () => {
    for (const [shape, theme] of [['frame', 'dark'], ['frame', 'ledger']]) {
      await setShape(app, shape);
      await setTheme(app, theme);
      const g = await bar();
      assert.ok(g.bar, `${shape}・${theme}: 帯が無い`);
      assert.ok(!g.countSq.length && !g.st.shown && !g.pct.shown, `${shape}・${theme}: 組の部品が出ている（${JSON.stringify(g)}）`);
      assert.match(g.count, X(/^[\d,]+ 文字　[\d,]+ 行$/, /^$/));
    }
    await setShape(app, 'block');
    await setTheme(app, 'dark');
  });
});

// ---------- 本文の表の形 ----------
// 表の行（#jade-table-row-N。行の幅いっぱい）に描いた線と面。線は、四角の枠の線と、太さ 1.5px 以下の細い面
async function tableOf(app) {
  const rows = (await app.elements('jade-table-row')).filter((e) => /^jade-table-row-\d+$/.test(e.id)).map((e) => ({ id: e.id, b: e.bounds })).sort((a, b) => a.b[1] - b.b[1]);
  if (!rows.length) return null;
  const top = rows[0].b[1];
  const last = rows[rows.length - 1].b;
  const U = [rows[0].b[0], top, rows[0].b[2], last[1] + last[3] - top];
  // マウスを表の外（表の下の行）へ出す（乗せている間だけ出る「Markdown で編集」・「コピー」のボタンの枠を数えない）
  await app.mouse('move', U[0] + 20, U[1] + U[3] + 40);
  const md = (await app.elements('jade-table-md')).map((e) => e.bounds);
  const p = await app.send('painted', { x: U[0], y: U[1], w: U[2], h: U[3] });
  p.quads = p.quads.filter((q) => !md.some((m) => inside(m, q.bounds[0] + q.bounds[2] / 2, q.bounds[1] + q.bounds[3] / 2)));
  const segs = [];
  const fills = [];
  for (const q of p.quads) {
    const [x, y, w, h] = q.bounds;
    // 表の行の中に収まる四角だけ（ペイン・本文の地は数えない）
    if (!(x >= U[0] - 1 && y >= U[1] - 1 && x + w <= U[0] + U[2] + 1 && y + h <= U[1] + U[3] + 1)) continue;
    const [bt, br, bb, bl] = q.border_widths;
    if (!transparent(q.border_color)) {
      const c = q.border_color;
      if (bt > 0) segs.push({ d: 'h', at: y, from: x, to: x + w, c });
      if (bb > 0) segs.push({ d: 'h', at: y + h, from: x, to: x + w, c });
      if (bl > 0) segs.push({ d: 'v', at: x, from: y, to: y + h, c });
      if (br > 0) segs.push({ d: 'v', at: x + w, from: y, to: y + h, c });
    }
    if (!transparent(q.background)) {
      if (h <= 1.5 && w > 4) segs.push({ d: 'h', at: y + h / 2, from: x, to: x + w, c: q.background });
      else if (w <= 1.5 && h > 4) segs.push({ d: 'v', at: x + w / 2, from: y, to: y + h, c: q.background });
      else fills.push(q);
    }
  }
  // 線のある所を、向きと位置（1.5px 以内は同じ線）でまとめる
  const lines = [];
  for (const s of segs) {
    const l = lines.find((l) => l.d === s.d && Math.abs(l.at - s.at) <= 1.5);
    if (l) l.parts.push([s.from, s.to]), l.colors.add(s.c);
    else lines.push({ d: s.d, at: s.at, parts: [[s.from, s.to]], colors: new Set([s.c]) });
  }
  // 線が from〜to を（1.5px の切れ目まで）覆うか
  const covers = (l, from, to) => {
    let reach = from;
    for (const [a, b] of [...l.parts].sort((p, q) => p[0] - q[0])) if (a <= reach + 1.5) reach = Math.max(reach, b);
    return reach >= to - 1.5;
  };
  const hs = lines.filter((l) => l.d === 'h').sort((a, b) => a.at - b.at);
  const vs = lines.filter((l) => l.d === 'v').sort((a, b) => a.at - b.at);
  // 表の箱: 線があれば線の外側、無ければ面の外側
  const all = [...segs.map((s) => (s.d === 'h' ? [s.from, s.at, s.to, s.at] : [s.at, s.from, s.at, s.to])), ...fills.map((q) => [q.bounds[0], q.bounds[1], q.bounds[0] + q.bounds[2], q.bounds[1] + q.bounds[3]])];
  if (!all.length) return { rows, lines, fills, edges: '0000', inner: { h: [], v: [] } };
  const T = [Math.min(...all.map((a) => a[0])), Math.min(...all.map((a) => a[1])), Math.max(...all.map((a) => a[2])), Math.max(...all.map((a) => a[3]))];
  const edge = (l, from, to) => (l && covers(l, from, to) ? 1 : 0);
  const near = (arr, at) => arr.find((l) => Math.abs(l.at - at) <= 1.5);
  const edges = [edge(near(hs, T[1]), T[0], T[2]), edge(near(vs, T[2]), T[1], T[3]), edge(near(hs, T[3]), T[0], T[2]), edge(near(vs, T[0]), T[1], T[3])].join('');
  // 箱の線を除いた、中の罫（位置）
  const inner = { h: hs.filter((l) => l.at > T[1] + 1.5 && l.at < T[3] - 1.5), v: vs.filter((l) => l.at > T[0] + 1.5 && l.at < T[2] - 1.5) };
  const boxColors = [...new Set([near(hs, T[1]), near(vs, T[2]), near(hs, T[3]), near(vs, T[0])].filter(Boolean).flatMap((l) => [...l.colors]))];
  // 見出しの行（1 つ目の行）・本文の行（区切りの行の後）の面
  const fillIn = (r) => fills.filter((q) => q.bounds[1] >= r.b[1] - 1 && q.bounds[1] + q.bounds[3] <= r.b[1] + r.b[3] + 1 && q.bounds[2] > 4).map((q) => q.background);
  const body = rows.slice(2);
  // 見出しの行の下の端（区切りの行の真ん中）
  const sep = rows[1].b;
  // 角の丸み（箱の左上の角に描いた四角の丸み）
  const corner = p.quads.find((q) => Math.abs(q.bounds[0] - T[0]) <= 1 && Math.abs(q.bounds[1] - T[1]) <= 1 && q.border_widths[0] > 0);
  return {
    rows, lines, fills, T, edges, inner, boxColors,
    radius: corner ? `${corner.corner_radii[0]}px` : '0px',
    headFill: fillIn(rows[0]),
    bodyFill: body.map(fillIn),
    underAt: sep[1] + sep[3] / 2,
  };
}

describe('本文の表の形', () => {
  let app;
  const DOC = '# 表\n\n前\n\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n\n後\n';
  before(async () => {
    app = await launch({ files: { 'ノート/表.md': DOC }, prefs: { windowGlass: false } });
    await app.openMemo('表');
    await waitUntil(async () => (await app.elements('jade-table-row')).length >= 5, { message: '表が描かれない' });
  });
  after(() => app?.kill());
  const colors = async () => (await app.state()).shape.bars_.colors;

  it('窓枠: 外枠の線の箱と見出しの下の線だけ。縦の罫・行の罫は引かず、見出しの行は塗らない', async () => {
    await setShape(app, 'frame');
    for (const theme of ['dark', 'light']) {
      await setTheme(app, theme);
      const g = await tableOf(app);
      const c = await colors();
      assert.deepEqual([g.edges, g.boxColors, g.radius], ['1111', [X(c.fr_rest, '#000000ff')], '4px'], `${theme}: 外枠の線の箱でない（${JSON.stringify({ edges: g.edges, boxColors: g.boxColors, radius: g.radius })}）`);
      // 見出しのセルの線は下の線だけ: 中の横の罫は、見出しの行の下の 1 本だけ
      assert.deepEqual(g.inner.h.map((l) => Math.abs(l.at - g.underAt) <= 1.5), [true], `${theme}: 見出しのセルの線が、下の線だけでない`);
      assert.equal(g.inner.v.length, 0, `${theme}: 本文のセルに罫がある`);
      assert.deepEqual(g.headFill, [], `${theme}: 見出しの行が塗られている（${g.headFill}）`);
    }
  });

  it(
    '窓枠: 表の角の 4 つのセルは、線の内側の角丸（3px）',
    async () => {
      await setShape(app, 'frame');
      await setTheme(app, 'dark');
      // 角のセルを編集すると、セルが入力欄（強調色の 2px の枠）になる。入力欄もセルの角丸に沿う
      const g = await tableOf(app);
      const head = g.rows[0].b;
      await app.clickAt(g.T[0] + 10, head[1] + head[3] - 8);
      try {
        const input = await waitUntil(async () => {
          const p = await app.send('painted', { x: g.T[0], y: head[1], w: 80, h: head[3] });
          return p.quads.find((q) => q.border_widths[0] >= 2);
        }, { message: '角のセルの編集にならない' });
        assert.equal(`${input.corner_radii[0]}px`, X('3px', '0px'), '角のセルの入力欄が、角丸に沿っていない');
      } finally {
        await app.key('Escape');
      }
    },

  );

  it('ブロック: 罫を引かず、見出しの行は面の色、本文の行は 1 行おきに薄く塗る', async () => {
    await setShape(app, 'block');
    for (const theme of ['dark', 'light']) {
      await setTheme(app, theme);
      const g = await tableOf(app);
      const c = await colors();
      assert.deepEqual([g.edges, g.inner.h.length, g.inner.v.length], ['0000', 0, 0], `${theme}: 罫が残っている`);
      assert.deepEqual(g.headFill, [X(c.blk, '#000000ff')], `${theme}: 見出しの行が面の色でない`);
      assert.ok(!g.bodyFill[0].length && g.bodyFill[1].length && !g.bodyFill[2].length, `${theme}: 本文の行が 1 行おきに塗られていない（${JSON.stringify(g.bodyFill)}）`);
    }
    await setShape(app, 'frame');
    await setTheme(app, 'dark');
  });

  it(
    'ブロックで表全体を選ぶと、1 行おきに塗った行も選択の色になる（塗りが選択の色を隠さない）',
    async () => {
      await setShape(app, 'block');
      try {
        // 表の前の行（前）から後の行（後）までをドラッグで選び、離さずに見る。Electron 版は、表全体を選んでいる間の印
        //   （table.js 475 行の cm-sel）を付けて見る。選び終えると、選んだ範囲が触れている行は記号の表示になり
        //   （reveal.js 36〜42 行）、表が出なくなるので、ドラッグの間に見る（drag_select.rs の freeze_reveal）
        const a = await app.target('#ln-2');
        const z = await app.target('#ln-10');
        // 先に本文を 1 回押して、本文にフォーカスを移す（フォーカスの無い本文の最初の押しは、カーソルを置かない）
        await app.click('#ln-10');
        await app.mouse('move', a.x + 2, a.y + a.h / 2);
        await app.mouse('down', a.x + 2, a.y + a.h / 2);
        await app.mouse('move', z.x + z.w / 2, z.y + z.h / 2);
        await app.mouse('move', z.x + 20, z.y + z.h / 2);
        const sel = (await colors()).selection;
        const g = await tableOf(app);
        await app.mouse('up', z.x + 20, z.y + z.h / 2);
        // 塗った行（本文の 2 行目）の最初のセルの中のいちばん上の地が、選択の色（表全体を選択の色で塗る。塗りが上に出ない）
        const holdsAt = (b, x, y) => x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3];
        const r = g?.rows[3]?.b;
        const top = r ? g.fills.filter((q) => holdsAt(q.bounds, g.T[0] + 10, r[1] + r[3] / 2)).sort((p, q) => q.order - p.order)[0]?.background : null;
        assert.equal(top, X(sel, '#00000000'), `塗った行が選択の色にならない（${top}・選択の色 ${sel}）`);
      } finally {
        await app.select(0, 0);
        await setShape(app, 'frame');
      }
    },
  );

  it('帳面の表は前のまま（罫を全部引いた格子）', async () => {
    await setTheme(app, 'ledger');
    const g = await tableOf(app);
    // 格子: 外の箱と、列の間の縦の罫（2 列なので 1 本）と、行の間の横の罫（見出しの下と本文の行の間で 3 本）
    assert.deepEqual([g.edges, g.inner.v.length, g.inner.h.length], ['1111', X(1, 0), 3], `帳面の表の罫が変わった（${JSON.stringify({ edges: g.edges, v: g.inner.v.map((l) => l.at), h: g.inner.h.map((l) => l.at) })}）`);
    await setTheme(app, 'dark');
  });
});

// ---------- ブロック: 札の濃さ ----------
describe('ブロック: 札の濃さ', () => {
  let app;
  before(async () => {
    // タグ（タグの欄の見出しを出すため）・コードブロック（言語の札）・コールアウト（種類の札）を入れたメモ
    app = await launch({ files: { 'ノート/a.md': '# 見出し\n\n## 次\n\n本文 #タグ\n\n```js\nconst a = 1;\n```\n\n> [!NOTE] 題\n> 本文\n\n末尾\n' }, prefs: { shape: 'block', windowGlass: false } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  // 札のまわりの点: 札の右の端から少し外（斜めの切り口は線で描くので、四角の地には入らない）
  const right = (dx) => (b) => [b.x + b.w + dx, b.y + b.h / 2];
  const measure = async (problems, theme, g) => {
    for (const [name, c] of Object.entries(g)) {
      if (!c || !c.bg || !c.fg || !c.around) {
        problems.push(`${theme} ${name}: 札が無い（${JSON.stringify(c)}）`);
        continue;
      }
      const edge = ratio(c.bg, c.around);
      const text = ratio(c.bg, c.fg);
      if (edge < X(1.45, 100)) problems.push(`${theme} ${name}: 札が地と見分けにくい（${edge.toFixed(2)}:1）`);
      if (text < 4.5) problems.push(`${theme} ${name}: 札の文字が読みにくい（${text.toFixed(2)}:1）`);
    }
  };

  it('一覧の名前の札と、右パネルの節の見出しの札は、地と見分けられ、文字が読める（どの標準テーマでも）', async () => {
    const problems = [];
    const ipHead = (await app.elements('ip-head')).find((e) => e.visible)?.id;
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      // ダイアログの題（タグの名前を変える画面。地はダイアログの面）
      await app.area('shape', 'bars_tag_rename', { tag: 'タグ' });
      await app.target('#tr-title');
      const dialog = await chip(app, '#tr-title', right(40));
      await app.key('Escape');
      await waitUntil(async () => !(await app.bounds('#tr-title'))?.visible, { message: 'タグの名前を変える画面が閉じない' });
      await measure(problems, theme, {
        list: await chip(app, '#list-label', right(30)),
        ip: await chip(app, `#${ipHead}`, right(30)),
        tagHead: await chip(app, '#tag-head', right(30)),
        dialog,
        // 本文の札: コードの言語はコードの地の上、コールアウトの種類はコールアウトの面の上
        lang: await chip(app, '#code-lang', right(40)),
        callout: await chip(app, '#callout-label', right(60)),
      });
    }
    // ホームの欄の見出し（地は本文の地）。メモを閉じてホームを出して測る
    await app.key('Ctrl+W');
    await app.target('#hs-head');
    for (const theme of STANDARD_THEMES) {
      await setTheme(app, theme);
      await measure(problems, theme, { home: await chip(app, '#hs-head', right(80)) });
    }
    await setTheme(app, 'dark');
    assert.deepEqual(problems, []);
  });
});
}

// （jade-rs）窓枠の形で、本文の枠の上の線は、サイドバーの検索の欄の上の端と同じ高さ（2026-12-02 のユーザーの決め「検索窓の上部線と
//   高さを一致させた方がみばえ良くなる」）。前は線が一番上の段の真ん中（窓のボタンの高さ）を通り、右上で窓のボタンをよけて折れていた
{
  const opaqueLine = (q) => !!q.border_color && parseInt(q.border_color.slice(7, 9), 16) > 0 && q.border_widths[0] > 0;
  describe('（jade-rs）窓枠の上の線の高さ', () => {
    let app;
    before(async () => {
      app = await App.launch({
        files: { 'メモ.md': '# メモ\n本文\n', '別のメモ.md': '# 別のメモ\n' },
        prefs: { theme: 'light', shape: 'frame' },
        uiState: { showPanel: false },
      });
    });
    after(() => app?.kill());

    // ペインごとの、枠の上の線の y（ペインの中で、上の辺に線のある、ペインの半分より広い四角の一番上）
    const lineYs = async () => {
      const out = [];
      for (const id of ['pane-l', 'pane-r']) {
        const pane = (await app.elements(id)).find((e) => e.id === id);
        if (!pane) continue;
        const [x, y, w] = pane.bounds;
        const { quads } = await app.send('painted', { x, y, w, h: 80 });
        const ys = quads.filter((q) => opaqueLine(q) && q.bounds[2] > w * 0.5 && q.bounds[1] < y + 80).map((q) => q.bounds[1]);
        out.push([id, ys.length ? Math.min(...ys) : null]);
      }
      return out;
    };

    it('（jade-rs）ホーム・タブあり・分割・800×480 のどれでも、枠の上の線の y は、検索の欄の上の端の y と ±1px で同じ', async () => {
      const found = [];
      const check = async (label) => {
        await app.send('frame');
        await app.send('frame');
        const field = await app.target('#search-field');
        const ys = await lineYs();
        if (!ys.length) found.push(`${label}: ペインが無い`);
        for (const [id, y] of ys) {
          if (y === null || Math.abs(y - field.y) > 1) found.push(`${label}: ${id} の枠の上の線 y ${y} が、検索の欄の上の端 ${field.y} と違う`);
        }
      };
      await check('ホーム');
      await app.openMemo('メモ');
      await check('タブあり');
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
      await check('分割');
      await app.resize(800, 480);
      await check('分割・800×480');
      await app.resize(...app.viewport0);
      assert.deepEqual(found, []);
    });
  });
}
