// 表の行の、セルの外（左右の余白）からドラッグして選び、Ctrl+C で原文をコピーできる（R167。ユーザーの指摘）。
//   描いた形の表は、セルを押すとセルの編集に入る（Electron 版も選ばない）。セルの外の余白で押すと、Electron 版は表の
//   区切り（左なら表の前の行の尻、右なら表の頭）から選び始め、ドラッグで表の原文ごと選べる。jade-rs は、編集できる
//   本文では余白で押しても何もせず、前のカーソルの所から選んでいた（表の左の余白から下の行へ引くと「です\n」だけ）。
//   期待値は、突き合わせの道具（tools/cm-parity）で Electron 版の編集欄に同じマウスの操作を流して得た値（2026-12-01）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// 表 4 行の作り物の本文（R167 のレビュー）
const TALL = '上の行です\n\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n\n下の行です\n';
const TEXT = '前の行です\n\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n\n後の行です\n';

describe('表の外の余白からドラッグして、表の原文をコピーできる', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '表.md': '' } });
    await app.openMemo('表');
  });
  after(() => app?.close());

  // 表の最初の行（2 行目）の枠と、セルの左右の端。右の空きは、行の右の端の近く（表のすぐ右には「Markdown で編集」の札が出る）
  async function tableRow() {
    const s = await app.state();
    const cells = Object.values(s.editing.cells ?? {});
    assert.ok(cells.length, '表を描いている');
    const left = Math.min(...cells.map((c) => c[0]));
    const right = Math.max(...cells.map((c) => c[0] + c[2]));
    const row = (await app.bounds('#ln-2')).visible;
    return { left, right, y: row[1] + row[3] / 2, rowLeft: row[0], rowRight: row[0] + row[2] };
  }

  async function dragCopy(from, to) {
    await app.setClipboard('（前の中身）');
    await app.mouse('down', from[0], from[1]);
    await app.mouse('move', (from[0] + to[0]) / 2, (from[1] + to[1]) / 2);
    await app.mouse('move', to[0], to[1]);
    await app.mouse('up', to[0], to[1]);
    await app.send('frame');
    await app.key('Ctrl+C');
    await app.send('frame');
    const s = await app.state();
    return { sels: s.editing.selections, clip: s.clipboard };
  }

  const cases = [
    // [名前, 押す所, 離す所, 期待の選択, 期待のコピー]
    ['表の左の余白から下の行へ', 'left', 'below', [[6, 43]], '\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n\n後の行'],
    ['表の右の空きから下の行へ', 'right', 'below', [[7, 43]], '| 列A | 列B |\n|---|---|\n| 1 | 2 |\n\n後の行'],
    ['下の行から表の右の空きへ（上へ）', 'below', 'right', [[43, 7]], '| 列A | 列B |\n|---|---|\n| 1 | 2 |\n\n後の行'],
  ];
  for (const [name, fromAt, toAt, sels, clip] of cases) {
    it(name, async () => {
      await app.loadDoc(TEXT);
      await app.select(TEXT.length);
      await app.send('frame');
      const t = await tableRow();
      const below = await app.point(TEXT.indexOf('後の行') + 3);
      const at = { left: [t.rowLeft + 2, t.y], right: [t.rowRight - 20, t.y], below: [below.x + 1, below.y + below.h / 2] };
      const got = await dragCopy(at[fromAt], at[toAt]);
      assert.deepEqual(got.sels, X(sels, [[-1, -1]]), '選択');
      assert.equal(got.clip, clip, 'コピーした中身は、選んだ範囲の原文');
    });
  }

  // R167 のレビュー: 表の上の点は、表の上半分なら表の頭（7）、下半分なら表の尻（58）。押したまま通るときも同じ。
  //   セルの上・区切りの行（見出しの下の線）で押すと選ばない（その後に引いても、前のカーソルの所から選ばない）。
  //   期待値は、突き合わせの道具（tools/cm-parity/table-points.mjs）で Electron 版に同じ点のドラッグを流して得た値
  const TABLE = TALL.slice(7, 58);
  const END = TALL.length;
  const tall = () => tallPoints(app);
  const tallCases = [
    // [名前, 押す所, 離す所, 期待の選択, 期待のコピー]
    ['上の行から、表の最後の行の右の空きで離す', 'above', 'lastRight', [[2, 58]], `行です\n\n${TABLE}`],
    ['上の行から、表の最後の行のセルの上で離す', 'above', 'lastCell', [[2, 58]], `行です\n\n${TABLE}`],
    ['表の最後の行の右の空きから、上の行へ', 'lastRight', 'above', [[58, 2]], `行です\n\n${TABLE}`],
    ['表の 1 行目の右の空きから、最後の行の右の空きへ', 'firstRight', 'lastRight', [[7, 58]], TABLE],
    ['表の 1 行目のセルで押して上の行へ引いても、選ばない', 'firstCell', 'above', [[END, END]], null],
    ['見出しの下の線（区切りの行）で押して上の行へ引いても、選ばない', 'sep', 'above', [[END, END]], null],
    // 細かい 1: 見出しのセルの間（列の境目）で押して引いても、前のカーソルの所から選ばない（Electron 版も選ばない）
    ['見出しの列の境目で押して上の行へ引いても、選ばない', 'firstCol', 'above', [[END, END]], null],
  ];
  for (const [name, fromAt, toAt, sels, clip] of tallCases) {
    it(`（jade-rs）（表 4 行）${name}`, async () => {
      const at = await tall();
      const got = await dragCopy(at[fromAt], at[toAt]);
      assert.deepEqual(got.sels, X(sels, [[-1, -1]]), '選択');
      if (clip !== null) assert.equal(got.clip, clip, 'コピーした中身は、選んだ範囲の原文');
    });
  }

  // 細かい 2: 余白のダブルクリック。Electron 版は、左の余白なら表の前の改行（[6, 7]）を選ぶ。右の空きは、1 回目で表が
  //   記号の表示になり、2 回目は記号の行の尻の「|」を選ぶ（jade-rs も同じ）
  for (const [name, at0, sels] of [
    ['表の左の余白をダブルクリックすると、表の前の改行を選ぶ', 'firstLeft', [[6, 7]]],
    ['表の 1 行目の右の空きをダブルクリックすると、記号の行の尻の「|」を選ぶ', 'firstRight', [[17, 18]]],
  ]) {
    it(`（jade-rs）（表 4 行）${name}`, async () => {
      const at = await tall();
      for (let n = 1; n <= 2; n++) await app.clickAt(...at[at0], { clicks: n });
      await app.send('frame');
      assert.deepEqual((await app.state()).editing.selections, X(sels, [[-1, -1]]), '選択');
    });
  }
});

// 表 4 行の本文を入れ、カーソルを尻に置いて、押す点を測る（表は描いた形のまま）
async function tallPoints(app) {
  await app.loadDoc(TALL);
  await app.select(TALL.length);
  await app.send('frame');
  const s = await app.state();
  const cells = Object.entries(s.editing.cells ?? {}).map(([k, c]) => ({ line: Number(k.split(':')[0]), x: c[0] + c[2] / 2, y: c[1] + c[3] / 2, l: c[0], r: c[0] + c[2] }));
  assert.ok(cells.length, '表を描いている');
  const firstLine = Math.min(...cells.map((c) => c.line));
  const lastLine = Math.max(...cells.map((c) => c.line));
  const row = async (n) => (await app.bounds(`#ln-${n}`)).visible;
  const r0 = await row(firstLine);
  const rl = await row(lastLine);
  const sep = await row(firstLine + 1);
  const above = await app.point(2);
  const below = await app.point(TALL.indexOf('下の行') + 3);
  const head = cells.filter((c) => c.line === firstLine).sort((a, b) => a.x - b.x);
  return {
    above: [above.x + 1, above.y + above.h / 2],
    below: [below.x + 1, below.y + below.h / 2],
    firstLeft: [r0[0] + 2, r0[1] + r0[3] / 2],
    lastLeft: [rl[0] + 2, rl[1] + rl[3] / 2],
    firstRight: [r0[0] + r0[2] - 20, r0[1] + r0[3] / 2],
    lastRight: [rl[0] + rl[2] - 20, rl[1] + rl[3] / 2],
    lastCell: cells.filter((c) => c.line === lastLine).map((c) => [c.x, c.y])[0],
    firstCell: [head[0].x, head[0].y],
    firstCol: [(head[0].r + head[1].l) / 2, head[0].y],
    sep: [sep[0] + sep[2] / 3, sep[1] + sep[3] / 2],
  };
}

// 細かい 2: 閲覧専用でも、表の余白で押す・押したまま通るときの決まりは、編集できるときと同じ（Electron 版は、閲覧専用でも
//   表の外の点は CodeMirror の posAtCoords で読む）。表の外で押した選択の Ctrl+C は原文（セルのタブ区切りは、セルの上で
//   押して選んだときだけ）。ダブルクリックは、閲覧専用では表が記号の表示にならないので、表の頭・尻の「|」を選ぶ。
//   期待値は tools/cm-parity/table-points.mjs --locked（--dbl）で Electron 版に流して得た値（2026-12-02）
describe('閲覧専用の表の外の余白からドラッグして、表の原文をコピーできる', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '表.md': '' } });
    await app.openMemo('表');
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc.locked, { message: '閲覧専用にならない' });
  });
  after(() => app?.close());

  async function drag(from, to) {
    await app.setClipboard('（前の中身）');
    await app.mouse('down', from[0], from[1]);
    await app.mouse('move', (from[0] + to[0]) / 2, (from[1] + to[1]) / 2);
    await app.mouse('move', to[0], to[1]);
    await app.mouse('up', to[0], to[1]);
    await app.send('frame');
    await app.key('Ctrl+C');
    await app.send('frame');
    const s = await app.state();
    return { sels: s.editing.selections, clip: s.clipboard };
  }

  const cases = [
    // [名前, 押す所, 離す所, 期待の選択]（コピーは選んだ範囲の原文）
    ['表の 1 行目の右の空きから、下の行へ', 'firstRight', 'below', [[7, 63]]],
    ['上の行から、表の最後の行の右の空きで離す', 'above', 'lastRight', [[2, 58]]],
    ['表の 1 行目の右の空きから、最後の行の右の空きへ', 'firstRight', 'lastRight', [[7, 58]]],
    ['表の最後の行の左の余白から、下の行へ', 'lastLeft', 'below', [[6, 63]]],
    ['下の行から、表の 1 行目のセルの上で離す', 'below', 'firstCell', [[63, 7]]],
    // 見出しの下の線（区切りの行）で離すと、表の頭（Electron 版の top:line。R167 の追いレビューの細かい 1 つ。前は表の前の行の尻 6 で止まった）
    ['上の行から、見出しの下の線（区切りの行）で離す', 'above', 'sep', [[2, 7]]],
  ];
  for (const [name, fromAt, toAt, sels] of cases) {
    it(`（jade-rs）（閲覧専用）${name}`, async () => {
      const at = await tallPoints(app);
      const got = await drag(at[fromAt], at[toAt]);
      assert.deepEqual(got.sels, X(sels, [[-1, -1]]), '選択');
      const [a, h] = sels[0];
      assert.equal(got.clip, TALL.slice(Math.min(a, h), Math.max(a, h)), 'コピーした中身は、選んだ範囲の原文');
    });
  }

  for (const [name, at0, sels] of [
    ['表の 1 行目の右の空きをダブルクリックすると、表の頭の「|」を選ぶ', 'firstRight', [[7, 8]]],
    ['表の最後の行の右の空きをダブルクリックすると、表の尻の「|」を選ぶ', 'lastRight', [[57, 58]]],
    ['表の左の余白をダブルクリックすると、表の前の改行を選ぶ', 'firstLeft', [[6, 7]]],
  ]) {
    it(`（jade-rs）（閲覧専用）${name}`, async () => {
      const at = await tallPoints(app);
      for (let n = 1; n <= 2; n++) await app.clickAt(...at[at0], { clicks: n });
      await app.send('frame');
      assert.deepEqual((await app.state()).editing.selections, X(sels, [[-1, -1]]), '選択');
    });
  }
  // R167 の追いレビュー: セルの上だけで引いた選択は、表の形（端の「|」の有り無し・片方だけ・前後の空白）によらず、セルのタブ区切り。
  //   前は、選択の端が行の頭か尻なら原文にしていたので、端の「|」の無い表では、セルの頭が行の頭と重なり、原文（1 | 2）になった
  for (const [name, table] of [
    ['端の「|」がある表', '| a | b |\n|---|---|\n| 1 | 2 |'],
    ['端の「|」が無い表', 'a | b\n---|---\n1 | 2'],
    ['左の端だけ「|」がある表', '| a | b\n|---|---\n| 1 | 2'],
    ['右の端だけ「|」がある・前後に空白がある表', ' a | b |\n---|---|\n  1 | 2  |'],
  ]) {
    it(`（jade-rs）（閲覧専用）${name}の最後の行を、セルの上だけで端から端へ引くと、セルのタブ区切りをコピーする`, async () => {
      const doc = `上の行\n\n${table}\n\n下の行\n`;
      await app.loadDoc(doc);
      await app.select(doc.length);
      await app.send('frame');
      const cells = (await app.state()).editing.cells;
      const last = Math.max(...Object.keys(cells).map((k) => Number(k.split(':')[0])));
      const [c0, c1] = [cells[`${last}:0`], cells[`${last}:1`]];
      assert.ok(c0 && c1, `表を描いている（${JSON.stringify(Object.keys(cells))}）`);
      const y = c0[1] + c0[3] / 2;
      const got = await drag([c0[0] + 2, y], [c1[0] + c1[2] - 2, y]);
      assert.equal(got.clip, X('1\t2', '1 | 2'), 'セルの上だけで引いたのに、セルのタブ区切りにならない');
    });
  }
});

// R167 の追いレビューの細かい 1: 見出しだけの表（見出し＋区切りの行）でも、見出しの上半分の点は表の頭、下半分の点は表の尻。
//   前は、行の枠を一覧（list_state.bounds_for_item）から取っていて、一覧の上の余白の分ずれ、見出しの真ん中が下半分になった。
//   期待値は tools/cm-parity で Electron 版に同じ点のドラッグを流して得た値（2026-12-02）
describe('（jade-rs）見出しだけの表の上で押す・離す', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '表.md': '' } });
    await app.openMemo('表');
  });
  after(() => app?.close());
  const HEAD = '上の行です\n\n| 列A | 列B |\n|---|---|\n\n下の行です\n';
  for (const [name, fromAt, toAt, sels] of [
    ['上の行から、見出しの右の空きで離す', 'above', 'right', [[2, 7]]],
    ['見出しの右の空きから、下の行へ', 'right', 'below', [[7, 33]]],
    ['下の行から、見出しのセルの上で離す', 'below', 'cell', [[33, 7]]],
  ]) {
    it(`（jade-rs）${name}`, async () => {
      await app.loadDoc(HEAD);
      await app.select(HEAD.length);
      await app.send('frame');
      const c = (await app.state()).editing.cells['2:0'];
      assert.ok(c, '表を描いている');
      const r = (await app.bounds('#ln-2')).visible;
      const above = await app.point(2);
      const below = await app.point(HEAD.indexOf('下の行') + 3);
      const y = c[1] + c[3] / 2;
      const at = { above: [above.x + 1, above.y + above.h / 2], below: [below.x + 1, below.y + below.h / 2], right: [r[0] + r[2] - 20, y], cell: [c[0] + c[2] / 2, y] };
      const [a, b] = [at[fromAt], at[toAt]];
      await app.mouse('down', ...a);
      await app.mouse('move', (a[0] + b[0]) / 2, (a[1] + b[1]) / 2);
      await app.mouse('move', ...b);
      await app.mouse('up', ...b);
      await app.send('frame');
      assert.deepEqual((await app.state()).editing.selections, X(sels, [[-1, -1]]), '選択');
    });
  }
});
