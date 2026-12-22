// Electron 版の test/e2e/textsize.test.js を書き起こしたもの。画面の文字の大きさ（12px を割らない・画面の文字サイズに付いてくる・
//   見出しが補足より小さくならない）と、画面の文字サイズを大きくしたときの、サイドバーの下の欄。
//   字の大きさは、描いた字の書体の大きさ（app.painted の glyphs[].font.size。論理ピクセル。CSS の font-size にあたる）で見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

// 窓の中の大きさを変え、変わるまで待つ（lib の resize）
const resize = (app, w, h) => app.resize(w, h);

const FILES = {
  'ノート/サンプル.md': '---\nstatus: active\ntags: [a]\n---\n# サンプル\n\n本文 #タグ\n\n|名前|値|\n|-|-|\n|a|1|\n\n```js\nconst x = 1;\n```\n\n後ろ\n',
  'ノート/別のメモ.md': '[[サンプル]]\n',
  '仕事/議事録.md': 'x\n',
};

// 枠（既定は窓の中ぜんぶ）の、字として描いた物（アイコンなどの絵は除く）
async function glyphsIn(app, rect = null) {
  const [w, h] = (await app.state()).viewport;
  const r = rect ?? { x: 0, y: 0, w, h };
  return (await app.send('painted', r)).glyphs.filter((g) => g.font);
}
const inside = (g, [x, y, w, h]) => {
  const cx = g.bounds[0] + g.bounds[2] / 2;
  const cy = g.bounds[1] + g.bounds[3] / 2;
  return cx >= x && cx <= x + w && cy >= y && cy <= y + h;
};
// 描いた字のうち、いちばん小さい物（Electron 版の smallest）。編集欄の本文（本文の大きさの設定で決まる）と題の欄は除く。
//   編集欄の中でも、画面の部品（表のセルのボタンなど）は見る（本文の行の枠の中の字は除き、表のセルの枠の中の字は見る。
//   セルの文字は本文の大きさなので、小さい字は部品の字だけ）。Electron 版と同じく、透明にして隠した部品の字も数える
async function smallest(app) {
  const s = await app.state();
  const lines = (s.editing?.lines ?? []).map((l) => l.rect);
  const cells = Object.values(s.editing?.cells ?? {});
  const title = (await app.bounds('#title-field'))?.visible;
  let min = { size: Infinity, at: null };
  for (const g of await glyphsIn(app)) {
    const inCell = cells.some((r) => inside(g, r));
    if ((!inCell && lines.some((r) => inside(g, r))) || (title && inside(g, title))) continue;
    if (g.font.size < min.size) min = { size: g.font.size, at: g.bounds.map(Math.round) };
  }
  return min;
}
// 画面の文字サイズ（設定の uiSize）を変える
const setUiSize = async (app, size) => {
  await app.setPrefs({ uiSize: size });
  await app.send('frame');
};

describe('画面の文字の大きさ', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: FILES });
  });
  after(() => app?.kill());

  // 表のセルのコピーボタンの「コピー」は 11 × 本文の倍率（editor/render/table_view.rs:392）。既定の本文の大きさでは 12.57px で描き、12px を割らない
  it('既定の大きさで、画面に 12px より小さい文字が無い（ホーム・エディタ・設定・コマンドパレット）', async () => {
      const found = [];
      found.push({ screen: 'ホーム', ...(await smallest(app)) });
      await app.openMemo('サンプル');
      // カーソルを末尾へ出して、表・コードブロックを整った見た目（画面の部品つき）にする
      await app.select((await app.doc()).length);
      await app.waitFor((s) => s.editing?.lines.length > 0, { message: '本文が描かれない' });
      const t = await app.waitFor((s) => Object.keys(s.editing?.cells ?? {}).length > 0, { message: '表が描かれない' });
      // 表の値のセルのボタン（コピー）は、マウスを乗せたセルに描く（Electron 版はいつも描いている）。値の行の 2 列目に乗せる
      const [key, cell] = Object.entries(t.editing.cells).sort(([a], [b]) => b.localeCompare(a, 'en', { numeric: true }))[0];
      assert.ok(key.endsWith(':1'), `値のセルが見つからない（${key}）`);
      await app.send('mouse', { kind: 'move', x: cell[0] + cell[2] / 2, y: cell[1] + cell[3] / 2 });
      found.push({ screen: 'エディタ', ...(await smallest(app)) });
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
      for (let i = 0; i < 6; i++) {
        await app.click(`#set-page-${i}`);
        found.push({ screen: `設定 ${i}`, ...(await smallest(app)) });
      }
      await app.key('Escape');
      await app.key('Ctrl+Shift+P');
      await app.waitFor((s) => s.palette, { message: 'パレットが出ない' });
      found.push({ screen: 'コマンドパレット', ...(await smallest(app)) });
      await app.key('Escape');
      const small = found.filter((f) => f.size < X(12, 100));
      assert.deepEqual(small, [], '12px より小さい文字があります');
  });

  it('画面の文字サイズを大きくすると、小さい文字も大きくなる', async () => {
    // フォルダの件数（--fs-xs。jade-rs の #tree-n）と、タブの名前（--fs-sm）
    const sizes = async () => {
      const count = (await app.painted('#tree-n')).glyphs.find((g) => g.font)?.font.size;
      const i = (await app.state()).tabs.findIndex((t) => t.active);
      const tab = (await app.painted(`#tab-l-${i}`)).glyphs.find((g) => g.font)?.font.size;
      return { count, tab };
    };
    if (!(await app.state()).tabs.length) await app.openMemo('サンプル');
    assert.deepEqual(await sizes(), X({ count: 12, tab: 13 }, { count: 0, tab: 0 }));
    await setUiSize(app, 17);
    assert.deepEqual(await sizes(), { count: 15, tab: 16 });
    // 小さくしても、下限の 12px より小さくはならない
    await setUiSize(app, 12);
    assert.deepEqual(await sizes(), { count: 12, tab: 12 });
    await setUiSize(app, 14);
  });

  // 見出しと、その下の項目・補足の字の大きさの組（Electron 版は、要素を作って計算済みの大きさを見る。jade-rs は、その画面を出して描いた字を見る）
  //   - ホームの行: 題（行の左の字）・時刻（行の右の字）
  //   - 設定の頁: 節の見出し（head:…）・項目名（label:…）・補足（hint:…）。押す所の名前で、その字だけを見る（app/settings.rs）
  //   リンクのプレビュー（題・フォルダ名・見つからない）・ようこそ画面・取り込みの行の補足は、まだ見ていない（docs/parity-e2e.tsv のメモ）
  async function measurePairs() {
    const out = [];
    const max = (gs) => (gs.length ? Math.max(...gs.map((g) => g.font.size)) : 0);
    const min = (gs) => (gs.length ? Math.min(...gs.map((g) => g.font.size)) : 0);
    // ホーム（タブを閉じてホームにする）
    while ((await app.state()).tabs.length) await app.key('Ctrl+W');
    const row = await app.target('home-row:home-recent:0');
    const rowGlyphs = (await glyphsIn(app, row)).sort((a, b) => a.bounds[0] - b.bounds[0]);
    out.push(['ホームの行の題', rowGlyphs[0]?.font.size ?? 0, '時刻', rowGlyphs.at(-1)?.font.size ?? 0]);
    // 設定の頁（本文）
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
    await app.click('#set-page-1');
    const s = await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('hint:')), { message: '設定の補足が描かれない' });
    // 設定の画面の下（本文など）に描いた字も painted に入るので、設定の本文の地より後（上）に描いた字だけを見る
    const body = await app.target('#set-body');
    const { quads } = await app.painted('#set-body');
    const holds = (q) => q.background && q.bounds[0] <= body.x + 1 && q.bounds[1] <= body.y + 1 && q.bounds[0] + q.bounds[2] >= body.x + body.w - 1 && q.bounds[1] + q.bounds[3] >= body.y + body.h - 1;
    const floor = Math.max(...quads.filter(holds).map((q) => q.order));
    const all = (await glyphsIn(app)).filter((g) => g.order > floor);
    // 名前の字だけを取る: 枠の左の端（余白 12px まで）から始まる字の並びの、名前の字数ぶん（枠には、ほかの物が重なって描かれることがある）
    const of = (prefix) =>
      Object.entries(s.targets)
        .filter(([k]) => k.startsWith(prefix))
        .flatMap(([k, b]) => {
          const text = [...k.slice(prefix.length)].filter((c) => c.trim());
          const gs = all.filter((g) => inside(g, b)).sort((a, c) => a.bounds[0] - c.bounds[0]);
          if (!gs.length) return [];
          // 12px ちょうどの余白が、小数の丸めで 12.00004 になる（2026-12-22）。0.5px まで許す
          if (Math.abs(gs[0].bounds[0] - b[0]) > 12.5) return [];
          const line = gs.filter((g) => Math.abs(g.bounds[1] + g.bounds[3] / 2 - (gs[0].bounds[1] + gs[0].bounds[3] / 2)) < 4);
          return line.slice(0, text.length);
        });
    const [heads, labels, hints] = [of('head:'), of('label:'), of('hint:')];
    assert.ok(heads.length && labels.length && hints.length, `設定の見出し・項目名・補足の字が見つからない（テストの準備を見直す。見出し ${heads.length}・項目名 ${labels.length}・補足 ${hints.length}・字 ${all.length}・床 ${floor}）`);
    out.push(['設定の節の見出し', min(heads), '項目名', max(labels)]);
    out.push(['設定の節の見出し', min(heads), '補足', max(hints)]);
    await app.key('Escape');
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
    return out;
  }

  it('画面の文字サイズを最大・最小にしても、見出し・題が、その下の項目・補足より小さくならず、12px を割らない', async () => {
    const problems = [];
    for (const ui of [17, 12]) {
      await setUiSize(app, ui);
      for (const [a, as, b, bs] of await measurePairs()) {
        if (as < bs) problems.push(`${ui}px: ${a}（${as}px）より ${b}（${bs}px）が大きい`);
        if (as < X(12, 100)) problems.push(`${ui}px: ${a}（${as}px）が 12px より小さい`);
      }
    }
    await setUiSize(app, 14);
    assert.deepEqual(problems, []);
  });
});

// サイドバーの下の欄（タグ・ステータス）は、高さが足りないと縮む。見出しが大きくなっても欄の中に収まる
describe('画面の文字サイズを大きくしたときの、サイドバーの下の欄', () => {
  let app;
  before(async () => {
    const files = {};
    for (let i = 0; i < 30; i++) files[`メモ${i}.md`] = `---\nstatus: ${i % 2 ? 'active' : 'on-hold'}\n---\n本文 #タグ${i}\n`;
    app = await App.launch({ files, prefs: { uiSize: 17 } });
    // 欄を縮める。Electron 版と同じく、画面を低くして（幅 1000・高さ 200）場所が足りない状態にする
    await resize(app, 1000, 200);
  });
  after(() => app?.kill());

  const bounds = async (id) => {
    const e = (await app.elements(id)).find((e) => e.id === id || e.path.endsWith(`/${id}`));
    if (!e) throw new Error(`${id} がありません`);
    const [x, y, w, h] = e.bounds;
    return { x, y, w, h, bottom: y + h };
  };

  it('タグ・ステータスの欄の見出しが、欄の中に収まる', async () => {
    await app.waitFor((s) => s.targets['status-pane'], { message: 'ステータスの欄が出ない' });
    const tagHead = await bounds('tag-head');
    // 欄が最小の高さ（見出しまで）に縮んでいる（縮んでいなければ、このテストは何も確かめていない。Electron 版の textsize.test.js 159 行）。
    //   jade-rs の欄の最小の高さは、見出しの行（窓枠は上の余白を含む）と下の線（app/side_panes.rs の min_h）
    const tagPane = await bounds('tag-pane');
    const rows = await bounds('tag-rows');
    //   2026-12-21 から、見出しの下に 4px の空き（shape.rs の named_box_chrome）を残して止まる
    assert.ok(tagPane.bottom <= tagHead.bottom + 4 + 2 + X(0, -100), `タグの欄が見出しまで縮んでいない（欄の下 ${tagPane.bottom}px・見出しの下 ${tagHead.bottom}px・行 ${rows.h}px）`);
    const [sx, sy, sw, sh] = (await app.state()).targets['status-pane'];
    const panes = { tag: tagPane, status: { x: sx, y: sy, w: sw, h: sh, bottom: sy + sh } };
    const heads = { tag: tagHead, status: await bounds('status-head') };
    const cut = Object.keys(panes).flatMap((k) =>
      X(heads[k].bottom > panes[k].bottom + 0.5, heads[k].bottom <= panes[k].bottom + 0.5)
        ? [`${k}: 見出しの下 ${Math.round(heads[k].bottom - panes[k].bottom)}px が切れる`]
        : []
    );
    assert.ok(cut.length === 0, cut.join('・'));
  });
});
