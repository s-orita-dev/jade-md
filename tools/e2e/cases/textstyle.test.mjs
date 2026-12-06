// 字の色・太さ・大きさ・字体を、Electron 版の計算済みのスタイルと突き合わせる（2.0.0 の後の測り。.audit\colors の compare.mjs で
//   見つけた違い）。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   描いた字（app.painted の glyphs。色 #rrggbbaa・font { family, weight, size }）を、押す所の枠の中で読む。
//   期待の値は Electron 版の CSS（style.css・shapes.css・themes.css）から書き写す
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

// 枠（{ x, y, w, h }）の中に真ん中がある、字体の付いた字（絵の記号は font が null）
const inside = (b, g) => {
  const cx = g.bounds[0] + g.bounds[2] / 2;
  const cy = g.bounds[1] + g.bounds[3] / 2;
  return cx >= b.x && cx <= b.x + b.w && cy >= b.y && cy <= b.y + b.h;
};
// 後から不透明な四角を上に塗られた字（設定の画面の下に隠れた、場所の行・本文の字）は、見えないので除く
async function glyphsIn(app, name) {
  const b = await app.target(name);
  const p = await app.painted(name);
  const covers = p.quads.filter((q) => /ff$/.test(q.background ?? ''));
  const hidden = (g) => covers.some((q) => q.order > g.order && inside({ x: q.bounds[0], y: q.bounds[1], w: q.bounds[2], h: q.bounds[3] }, g));
  return p.glyphs.filter((g) => g.font && inside(b, g) && !hidden(g));
}
const uniq = (list) => [...new Set(list)];
const targetOf = (s, prefix) => Object.keys(s.targets).find((k) => k.startsWith(prefix));

const PAGE_LOOK = '#set-page-0';
async function openLook(app) {
  await app.key('Ctrl+,');
  await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
  await app.click(PAGE_LOOK);
  await app.waitFor((s) => s.settings === '外観', { message: '外観のページになりません' });
}
// 設定の本文の欄を送って、名前の付いた所を見える所に出す
async function reveal(app, name) {
  for (let i = 0; i < 40; i++) {
    const body = await app.target('#set-body');
    const v = (await app.state()).targets[name];
    if (!v) throw new Error(`${name} がありません`);
    const [, y, , h] = v;
    if (y >= body.y - 1 && y + h <= body.y + body.h + 1) return;
    const dy = y < body.y ? y - body.y - 8 : y + h - (body.y + body.h) + 8;
    await app.scroll('#set-body', Math.sign(dy) * Math.min(Math.abs(dy), body.h * 0.5));
  }
  throw new Error(`${name} を見える所まで送れません`);
}

describe('字の色と大きさ（ライト・窓枠）', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { 'ノート/a.md': '# a\n\n#会議 の本文\n', 'ノート/b.md': '# b\n\n#会議\n' },
      prefs: { theme: 'light', shape: 'frame', windowGlass: false },
      uiState: { showPanel: true },
    });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  it('（jade-rs）情報パネルの「すべてのタグ」の札の数字は、名前と違い、--sub の色（style.css 314 行の .tag-chip .n）', async () => {
    await waitUntil(async () => (await app.elements('ip-tag-all-')).some((e) => e.visible), { message: 'すべてのタグの札がありません' });
    const chip = (await app.elements('ip-tag-all-')).find((e) => e.visible);
    const glyphs = (await glyphsIn(app, `#${chip.id}`)).sort((a, b) => a.bounds[0] - b.bounds[0]);
    // 「#会議」と数字の「2」。数字は右の端の字
    const n = glyphs.at(-1);
    // Light の --sub は jade-rs で紙・石・墨の色へ半分寄せた #686e76（apps/jade-gpui/themes/overrides.css。Electron 版は #656d76）
    assert.equal(n.color, '#686e76ff', '数字の色が、ライトの --sub（#686e76）でない');
    assert.equal(n.font.size, 12, '数字の大きさが --fs-xs（12px）でない');
    assert.notEqual(glyphs[0].color, n.color, '名前（#会議）まで --sub の色になっている');
  });

  it('（jade-rs）設定のテーマの表の「使用中」は --fs-xs（12px。style.css 1042 行の .th-pick）', async () => {
    await openLook(app);
    const s = await app.state();
    const row = targetOf(s, 'theme:light:');
    assert.ok(row, 'ライトの行がありません');
    await reveal(app, row);
    const b = await app.target(row);
    // 操作の列（右の端の 104px。style.css 1037 行の .c-act）の字
    const act = (await glyphsIn(app, row)).filter((g) => g.bounds[0] >= b.x + b.w - 104);
    assert.ok(act.length >= 3, `「使用中」の字がありません（${act.length}）`);
    assert.deepEqual(uniq(act.map((g) => g.font.size)), [12], '「使用中」の大きさが 12px でない');
    await app.key('Escape');
  });
});

describe('字の色と字体（帳面）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'ノート/a.md': '# a\n' }, prefs: { theme: 'ledger', shape: 'frame', windowGlass: false }, uiState: { showPanel: false } });
    await openLook(app);
  });
  after(() => app?.kill());

  it('（jade-rs）帳面の設定の題「設定」は BIZ UDGothic（themes.css 637 行の font: 700 … "BIZ UDGothic"）', async (t) => {
    // BIZ UDGothic は Windows 10 以降に元から入っているが、無い PC では、題はほかの字体で描かれる。PC に入っている字体の一覧
    //   （settings.info の installed_fonts）に無ければ飛ばす（飛ばしたことは、回しの結果の「飛ばし」の数と、この理由に出る）
    //   名前は、日本語の Windows では日本語の名前（BIZ UDゴシック）で返るので、両方の名前で見る
    const hasBiz = (await app.area('settings', 'info')).installed_fonts.some((n) => n === 'BIZ UDGothic' || n === 'BIZ UDゴシック');
    if (!hasBiz) {
      t.skip('この PC に BIZ UDGothic（BIZ UDゴシック）が入っていない');
      return;
    }
    const g = await glyphsIn(app, 'set-title');
    assert.equal(g.length, 2, `題の字の数が 2 でない（${g.length}）`);
    assert.deepEqual(uniq(g.map((x) => x.font.family)), ['BIZ UDGothic']);
    assert.deepEqual(uniq(g.map((x) => x.font.weight)), [700]);
  });

  it('（jade-rs）帳面のテーマの表の見出しは --text-strong（#000000。themes.css 580 行）', async () => {
    const s = await app.state();
    const head = targetOf(s, 'theme-head:');
    await reveal(app, head);
    const g = await glyphsIn(app, head);
    assert.ok(g.length >= 8, `見出しの字がありません（${g.length}）`);
    assert.deepEqual(uniq(g.map((x) => x.color)), ['#000000ff'], '見出しの色が #000000 でない');
  });

  it('（jade-rs）書式の色の「記号」の見本は 14px で、記号（## と **）だけが記号の色、ほかは本文の色（mdcolors.js 10 行の sample・style.css 1117 行）', async () => {
    const s = await app.state();
    const row = targetOf(s, 'md-row:mark:');
    assert.ok(row, '記号の行がありません');
    await reveal(app, row);
    const reset = await app.target('#md-color-reset-0');
    const g = (await glyphsIn(app, row)).filter((x) => !inside(reset, x)).sort((a, b) => a.bounds[0] - b.bounds[0]);
    assert.ok(g.length >= 8, `見本の字がありません（${g.length}）`);
    assert.deepEqual(uniq(g.map((x) => x.font.size)), [14], '見本の大きさが 14px でない');
    // 「## 見出し・**太字**」: 帳面の --md-mark は --sub（#4d4d4d）、本文は --text（#111111）。並びは記号 2・字 4・記号 2・字 2・記号 2
    const marks = '#4d4d4dff';
    const text = '#111111ff';
    assert.deepEqual(g.map((x) => (x.color === marks ? 'm' : x.color === text ? 't' : x.color)).join(''), 'mmttttmmttmm', '記号と字の色の並び');
  });
});

describe('字の太さと字体（ライト・ブロック）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'ノート/a.md': '# a\n' }, prefs: { theme: 'light', shape: 'block', windowGlass: false }, uiState: { showPanel: false } });
  });
  after(() => app?.kill());

  it('（jade-rs）ブロックのサイドバーの「一覧」の札は BIZ UDGothic・700・12px（shapes.css 485 行の #list-label）', async () => {
    const g = await glyphsIn(app, '#list-label');
    assert.equal(g.length, 2, `札の字の数が 2 でない（${g.length}）`);
    assert.deepEqual(uniq(g.map((x) => `${x.font.family} ${x.font.weight} ${x.font.size}`)), ['BIZ UDGothic 700 12']);
  });

  it('（jade-rs）ブロックの設定の題と節の見出しは太さ 600（style.css 890 行の --weight-title・1003 行の .set-pane h3）', async () => {
    await openLook(app);
    const title = await glyphsIn(app, 'set-title');
    assert.equal(title.length, 2, `題の字の数が 2 でない（${title.length}）`);
    assert.deepEqual(uniq(title.map((x) => `${x.font.weight} ${x.font.size}`)), ['600 17'], '題「設定」の太さ・大きさ');
    for (const name of ['head:テーマ', 'head:書式の色']) {
      await reveal(app, name);
      // 見出しの枠は行の幅いっぱい。札（左の端から 4 字ほど）の字だけを見る（枠の上の端に、ページの切り替えの字が掛かる）
      const left = (await app.target(name)).x;
      const g = (await glyphsIn(app, name)).filter((x) => x.bounds[0] < left + 100);
      assert.ok(g.length >= 3, `${name} の字がありません`);
      assert.deepEqual(uniq(g.map((x) => `${x.font.weight} ${x.font.size}`)), ['600 13.5'], `${name} の太さ・大きさ`);
    }
  });

  it('（jade-rs）書式の色の「記号」の見本は 14px（style.css 1117 行の .md-color-sample）', async () => {
    const s = await app.state();
    const row = targetOf(s, 'md-row:mark:');
    assert.ok(row, '記号の行がありません');
    await reveal(app, row);
    const reset = await app.target('#md-color-reset-0');
    const g = (await glyphsIn(app, row)).filter((x) => !inside(reset, x));
    assert.ok(g.length >= 8, `見本の字がありません（${g.length}）`);
    assert.deepEqual(uniq(g.map((x) => x.font.size)), [14], '見本の大きさが 14px でない');
  });
});

describe('設定の無い初回の起動', () => {
  let app;
  before(async () => {
    // ui-state.json には、ルートだけを書く（情報パネルの開閉を覚えていない）
    app = await App.launch({ files: { 'ノート/a.md': '# a\n' } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  it('（jade-rs）情報パネルは閉じて始まる（infopanel.js 191 行。ui.infoOpen が無ければ閉じる）', async () => {
    assert.equal(await app.shown('#side-panel'), false, '情報パネルが開いて始まった');
  });
});

// （jade-rs）OS が選んだ代わりの字体で描いた字（等幅の字体に無い日本語など）も、描いた字の記録に字と字体が付く。前は、TextSystem の
//   「字体 → 番号」の表に載らない字体なので、字体も字も付かず、アイコンの絵と同じ扱いになり、字の突き合わせで比べられなかった
//   （2026-12-02。17-body-blocks・19-split のコードブロックの「コメント」「文字」）
describe('（jade-rs）代わりの字体で描いた字の記録', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '# メモ\n\n```js\nconst x = 1; // コメント\n```\n' } });
    await app.openMemo('メモ');
    await app.select(0);
    await app.send('frame');
  });
  after(() => app?.kill());

  it('（jade-rs）コードブロックの中の日本語は、字と、代わりの字体の名前を持つ', async () => {
    const all = (await app.painted('#main')).glyphs;
    // コードの行（「//」の字の行）の上の、「コメント」の 4 字（字体の付いた字で探す。題・見出しの「メ」は数えない）
    const slash = all.find((g) => g.font?.text === '/');
    assert.ok(slash, 'コードの行の「/」がありません');
    const rowY = slash.bounds[1] + slash.bounds[3] / 2;
    const onRow = (g) => Math.abs(g.bounds[1] + g.bounds[3] / 2 - rowY) < 10;
    const ja = all.filter((g) => g.font?.text && 'コメント'.includes(g.font.text) && onRow(g));
    // 前は、コードの行の日本語は字体の無い字（アイコンの絵と同じ扱い）として 4 つ記録されていた
    const bare = all.filter((g) => !g.font && onRow(g) && g.bounds[0] > slash.bounds[0]);
    assert.equal(bare.length, 0, `コードの行に、字体の無い字が ${bare.length} つある`);
    assert.equal(ja.length, 4, `コードブロックの「コメント」の字が、字を持って記録されていない（${ja.length} 字）`);
    // 代わりの字体の名前が付いている（等幅の字体の名前のままではない）
    assert.ok(ja.every((g) => g.font.family && !/Cascadia|Consolas/.test(g.font.family)), `字体: ${[...new Set(ja.map((g) => g.font.family))].join('・')}`);
  });
});
