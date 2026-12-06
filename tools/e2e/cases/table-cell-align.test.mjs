// （jade-rs）本文の表のセルの中身は、行の中で 1 行目の高さがそろう。セルの頭がタグの札でも、札だけ 1 行下に落ちない。
//   タグの札の前に足す空白（札の左の余白）の後ろで折り返せたので、セルの幅を最小に測ると、空白だけの 1 行目と、札の 2 行目に
//   分かれ、行の高さが 2 行分になり、札の左の余白が見出しの字の左の端より左に出た（親が実機で見つけた。2026-12-02）。
//   リンク・コード・太字で始まるセルと、字の後ろのタグも一緒に見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

const LONG = 'とても長い文がここに入ります。'.repeat(4);
const MEMO = [
  '# 表',
  '',
  '| 列A | 列B |',
  '|---|---|',
  `| ${LONG} | #表タグ |`,
  '| [表のリンク](https://example.com) | #表タグ |',
  '| `コード` | **太字** |',
  '| #頭タグ と字 | 字と #後ろタグ |',
  '',
].join('\n');
// 行の番号（0 から）: 見出しの行 2、データの行 4〜7
const ROWS = [4, 5, 6, 7];

// セルの中に見えるように描いた字（透明の字＝マウスを乗せる前のコピーボタンを除く）のうち、いちばん上の段の上の端（無ければ null）
async function firstLineTop(app, [x, y, w, h]) {
  const p = await app.painted({ x, y, w, h });
  const tops = p.glyphs.filter((g) => g.font?.text && !g.color?.endsWith('00')).map((g) => g.visible[1]);
  return tops.length ? Math.min(...tops) : null;
}

// セルの中の、札（タグ・コードの地の四角）の左の端
async function chipLefts(app, [x, y, w, h]) {
  const p = await app.painted({ x, y, w, h });
  return p.quads.filter((q) => q.background && !q.background.endsWith('00') && q.bounds[2] < w - 2).map((q) => q.bounds[0]);
}

describe('表のセルの中身のそろい', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '表.md': MEMO } });
    // 列B が札の幅より広いまま、列A が長い文で折り返す、狭い窓
    await app.resize(760, 600);
    await app.openMemo('表');
  });
  after(() => app?.kill());

  // 描き直しても同じ位置になったセルの枠
  async function stableCells() {
    let prev = null;
    return waitUntil(async () => {
      await app.send('frame');
      const c = (await app.state()).editing?.cells;
      const k = JSON.stringify(c);
      const ok = c && ROWS.every((r) => c[`${r}:0`] && c[`${r}:1`]) && k === prev;
      prev = k;
      return ok ? c : null;
    }, { timeout: 15000, message: '表のセルが描かれない' });
  }

  it('（jade-rs）セルの頭がタグ・リンク・コード・太字でも、行の中のセルの 1 行目の高さがそろう', async () => {
    const cells = await stableCells();
    const off = [];
    for (const r of ROWS) {
      const a = await firstLineTop(app, cells[`${r}:0`]);
      const b = await firstLineTop(app, cells[`${r}:1`]);
      if (a === null || b === null || Math.abs(a - b) > 4) off.push(`${r} 行目: 列A ${a}・列B ${b}`);
    }
    assert.deepEqual(off, [], `セルの 1 行目の高さがそろいません（${off.join(' / ')}）`);
  });

  it('（jade-rs）タグだけのセルの行は、1 行分の高さで、札の左の端が見出しの字の左の端より左に出ない', async () => {
    const cells = await stableCells();
    // リンクとタグの行（5 行目）は 1 行分の高さ（見出しの行と同じ）
    const head = cells['2:1'];
    const row = cells['5:1'];
    assert.ok(row[3] <= head[3] + 2, `リンクとタグの行の高さが ${row[3]}（見出しの行は ${head[3]}）で、2 行分になっています`);
    const headLeft = (await app.painted({ x: head[0], y: head[1], w: head[2], h: head[3] })).glyphs.filter((g) => g.font?.text).map((g) => g.visible[0]);
    const textLeft = Math.min(...headLeft);
    for (const r of [4, 5]) {
      const lefts = await chipLefts(app, cells[`${r}:1`]);
      assert.ok(lefts.length > 0, `${r} 行目の列B に札がありません`);
      assert.ok(Math.min(...lefts) >= textLeft - 1, `${r} 行目の札の左の端（${Math.min(...lefts)}）が、見出しの字の左の端（${textLeft}）より左に出ています`);
    }
  });
});

// （jade-rs）長いタグのある表も、狭い欄に収まる（札の幅を、実際より広く見積もって、列の最小の幅を上げすぎない）。
//   札を折り返さない一続きとして数えた直し（R192）で、札の幅を字数から見積もった（全角 1em）ので、実際の札（187px）より広く
//   （219px ほど）見て、列A の最小の幅が上がり、760px の窓で表が欄から 16px ほどはみ出した（polish-table のレビュー。2026-12-02）。
//   Electron 版は同じ表を欄の中（384px）に収める。値の列は、札を実際の幅で見れば収まり、見積もりで広く見るとはみ出す長さの英数字（9 字）にする（長い英数字の続きは R189 で別に見る）
const LONG_TAG = ['# 長いタグ', '', '| 名前 | 値 |', '|---|---|', '| #とても長いタグの名前ですよ | abcdefghi |', '| ホスト | 8080 |', ''].join('\n');

describe('長いタグのある表の幅', () => {
  let app;
  after(() => app?.kill());
  it('（jade-rs）長いタグのある表が、狭い窓でも欄に収まり、札は 1 つのまま', async () => {
    app = await App.launch({ files: { '長いタグ.md': LONG_TAG } });
    await app.resize(760, 600);
    await app.openMemo('長いタグ');
    let prev = null;
    const cells = await waitUntil(async () => {
      await app.send('frame');
      const c = (await app.state()).editing?.cells;
      const ok = c?.['4:1'] && prev === JSON.stringify(c);
      prev = JSON.stringify(c);
      return ok ? c : null;
    }, { timeout: 15000, message: '表が描かれない' });
    const row = (await app.elements('jade-table-row-4')).find((e) => e.visible);
    assert.ok(row, '表の行の枠が読めません');
    const right = Math.max(...Object.values(cells).map(([x, , w]) => x + w));
    const rowRight = row.bounds[0] + row.bounds[2];
    assert.ok(right <= rowRight + 1, `表の右の端（${right.toFixed(1)}）が、欄の右の端（${rowRight.toFixed(1)}）からはみ出しています`);
    // 札は割れない（札の字が 1 段に並ぶ）
    const [x, y, w, h] = cells['4:0'];
    const p = await app.painted({ x, y, w, h });
    const tops = new Set(p.glyphs.filter((g) => g.font?.text && !g.color?.endsWith('00')).map((g) => Math.round(g.visible[1] / 4)));
    assert.ok(tops.size <= 2, `札の字が何段にも割れています（段 ${[...tops].join(',')}）`);
  });
});

// （jade-rs）表のセルの英数字の続き（example.local・URL など）も途中で折り返し、表は狭い欄に収まる（R189）。
//   Electron 版のセルは CodeMirror から overflow-wrap: anywhere・word-break: break-word を受け継ぐ（2026-12-02 に隠した窓で、
//   計算した値で確かめた）。760×600 で、値の列は 106px、「example.local」を 4 行に折り、表は本文の幅（341〜733）に収まる。
//   jade-rs は、折り返せない英数字の続きを列の最小の幅に入れたので、値の列が 195px になって表が欄からはみ出し、右の端のセルと
//   コピーのアイコンが欄で切れた（親が画像で見つけた）。URL は 16 字より短くする（16 字以上は長い文の列になり、最小の幅 12em が別に効く）
const LONG_WORD = ['# 英数字', '', '| 名前 | 値 |', '|---|---|', `| ${'とても長い説明の文がここに入ります。'.repeat(3)} | example.local |`, '| ホスト | https://ex.jp/a |', ''].join('\n');

describe('英数字の続きのある表の幅（R189）', () => {
  let app;
  after(() => app?.kill());
  it('（jade-rs）英数字の続き（example.local・URL）のある表も、狭い窓で欄に収まり、続きをセルの中で折り返す', async () => {
    app = await App.launch({ files: { '英数字.md': LONG_WORD } });
    await app.resize(760, 600);
    await app.openMemo('英数字');
    let prev = null;
    const cells = await waitUntil(async () => {
      await app.send('frame');
      const c = (await app.state()).editing?.cells;
      const ok = c?.['5:1'] && prev === JSON.stringify(c);
      prev = JSON.stringify(c);
      return ok ? c : null;
    }, { timeout: 15000, message: '表が描かれない' });
    const row = (await app.elements('jade-table-row-4')).find((e) => e.visible);
    const right = Math.max(...Object.values(cells).map(([x, , w]) => x + w));
    const rowRight = row.bounds[0] + row.bounds[2];
    assert.ok(right <= rowRight + 1, `表の右の端（${right.toFixed(1)}）が、欄の右の端（${rowRight.toFixed(1)}）からはみ出しています`);
    // URL の字が、セルの中に収まる（はみ出して隣や欄の外に描かない）
    const [x, y, w, h] = cells['5:1'];
    const p = await app.painted({ x: x - 50, y, w: w + 100, h });
    const out = p.glyphs.filter((g) => g.font?.text && !g.color?.endsWith('00') && g.visible[0] + g.visible[2] > x + w + 0.5);
    assert.deepEqual(out.map((g) => g.font.text).join(''), '', 'URL の字がセルの右の端からはみ出しています');
  });
});
