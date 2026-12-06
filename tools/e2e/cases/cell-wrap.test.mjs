// 表のセルの入力欄は、見えているときと同じ幅で折り返す（行が 1 行に潰れない）。記号の無い値なら、編集に入っても行の高さと
//   字の位置が動かない。キーは折れた行で動く: Home・End は見えている行の頭と尻、Ctrl+Home・Ctrl+End は値の頭と尻、↑・↓ は
//   見えている行の間（1 行目の ↑・最後の行の ↓ は、1 行の入力欄と同じく動かない）。マウスの押し・引き・ダブルクリックも折れた行で。
//   前は 1 行の入力欄で、編集に入ると行が潰れて下の行が上に詰まり、長い値は欄の外へ送られた（2026-12-03 のユーザーの報告）。
//   Electron 版の入力欄は 1 行（renderer/table.js・style.css 767〜770 行）だが、ユーザーの指摘なので、わざと違える（docs/PARITY.md）
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';

// 記号の無い長い値（字の幅は字体によってそろわないので、↑↓ の行き先は字の境目の横の位置から決める。nearest）
const LONG = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん'.repeat(3);
const WORDS = Array.from({ length: 40 }, (_, i) => `word${String(i).padStart(2, '0')}`).join(' ');
const DOC = ['前', '', '| 名前 | 値 |', '|---|---|', `| 長い | ${LONG} |`, `| 語 | ${WORDS} |`, '| 次 | 下の行 |', '', '後', ''].join('\n');
const FILES = { 'メモ.md': DOC };

// 表の k 行目（データの 0 から）の、値の列（1 列目）のセルの枠。編集中のセルには枠の印が無いので、開く前に読む
async function cellRect(app, k) {
  const cells = (await app.state()).editing.cells;
  const lines = [...new Set(Object.keys(cells).map((key) => Number(key.split(':')[0])))].sort((a, b) => a - b);
  return cells[`${lines[1 + k]}:1`];
}

// 枠の中に描いた字（文字を持つ字）を、上から段ごとに分けたもの: [{ y, glyphs: [{ ch, x, y, w, h }] }]
async function rowsIn(app, [x, y, w, h]) {
  const p = await app.painted({ x, y, w, h });
  const gs = p.glyphs
    .filter((g) => g.font?.text && g.font.text.trim() && g.bounds[0] >= x && g.bounds[0] + g.bounds[2] <= x + w)
    .map((g) => ({ ch: g.font.text, x: g.bounds[0], y: g.bounds[1], w: g.bounds[2], h: g.bounds[3] }));
  const rows = [];
  // 字の箱の上は字の形で数 px 違う（「d」は「w」より高い）ので、段の間（行の高さ）の半分ほどで分ける
  for (const g of gs.sort((a, b) => a.y - b.y || a.x - b.x)) {
    const row = rows.find((r) => Math.abs(r.y - g.y) < 10);
    if (row) row.glyphs.push(g);
    else rows.push({ y: g.y, glyphs: [g] });
  }
  for (const r of rows) r.glyphs.sort((a, b) => a.x - b.x);
  return rows;
}

// 本文の表で、名前の列が name の行の、値の列の字（前後の空白を除く）
function valueOf(text, name) {
  // 確定すると列の幅をそろえ直すので、名前の後ろの空白の数は決まらない
  const head = new RegExp(`^\\| ${name} +\\|`);
  const row = text.split('\n').find((l) => head.test(l));
  assert.ok(row, `「${name}」の行が無い: ${JSON.stringify(text)}`);
  return row.replace(head, '').replace(/\|\s*$/, '').trim();
}

const center = (g) => [g.x + 1, g.y + g.h / 2];

// s 段目の i 字目の前の境目の、段の頭からの横の位置（前の字の右の端と、この字の左の端の間）
function boundaryX(rows, s, i) {
  const gs = rows[s].glyphs;
  const left = (j) => (j === 0 ? gs[0].x : j >= gs.length ? gs.at(-1).x + gs.at(-1).w : (gs[j - 1].x + gs[j - 1].w + gs[j].x) / 2);
  return left(i) - gs[0].x;
}

// s 段目の i 字目の前から、t 段目へ ↑↓ で動いた先（横の位置がいちばん近い境目。段の尻は次の段の頭と同じ位置）
function nearest(rows, s, i, t) {
  const x = boundaryX(rows, s, i);
  let best = 0;
  for (let j = 0; j <= rows[t].glyphs.length; j++) if (Math.abs(boundaryX(rows, t, j) - x) < Math.abs(boundaryX(rows, t, best) - x)) best = j;
  return indexOf(rows, t, best);
}

async function open(app) {
  await app.resize(900, 800);
  await app.openMemo('メモ');
  await app.select(0);
  await app.send('frame');
}

// 長い値のセルを開く前の段（3 段以上に折れていること）
async function longRows(app) {
  const r = await cellRect(app, 0);
  const rows = await rowsIn(app, r);
  assert.ok(rows.length >= 3, `長い値が 3 段以上に折れていない（${rows.length} 段）`);
  // 段の字をつなぐと値になる（記号の無い値なので、見えている字の並び = 値の字の並び）
  assert.equal(rows.map((row) => row.glyphs.map((g) => g.ch).join('')).join(''), LONG);
  return { r, rows };
}

// 段 rows の、s 段目の i 字目の前（値の中の位置）
const indexOf = (rows, s, i) => rows.slice(0, s).reduce((n, row) => n + row.glyphs.length, 0) + i;
// 値の位置 at に ★ を入れた値
const starAt = (at) => [...LONG].slice(0, at).join('') + '★' + [...LONG].slice(at).join('');

// 押してセルを開き、キーを押してから ★ を打ち、Enter で確定する。確定した長い値を返す
async function pressKeysType(app, [x, y], keys) {
  await app.clickAt(x, y);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
  for (const k of keys) await app.key(k);
  await app.type('★');
  await app.key('Enter');
  await app.send('frame');
  return valueOf((await app.state()).doc.text, '長い');
}

describe('（jade-rs）表のセルの入力欄は、見えているときと同じ幅で折り返す', () => {
  it('（jade-rs）長い値のセルの編集に入っても、行の高さと字の位置が動かない', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { r, rows } = await longRows(app);
      const below = await cellRect(app, 1);
      await app.clickAt(...center(rows[1].glyphs[3]));
      await app.send('frame');
      assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
      const after = await rowsIn(app, [r[0], r[1], r[2], r[3] + 40]);
      const moved = [];
      for (const [s, row] of rows.entries()) {
        for (const g of [row.glyphs[0], row.glyphs.at(-1)]) {
          const h = after.flatMap((a) => a.glyphs).find((a) => a.ch === g.ch && Math.abs(a.y - g.y) < 0.6 && Math.abs(a.x - g.x) < 0.6);
          if (!h) moved.push(`${s} 段目の「${g.ch}」(${Math.round(g.x)}, ${Math.round(g.y)})`);
        }
      }
      assert.deepEqual(moved, X([], ['（動かない）']), `字の位置が動いた（編集の後の段: ${after.map((a) => a.glyphs.map((g) => g.ch).join('')).join(' / ')}）`);
      // 下の行（語のセル）が上に詰まらない
      const p = await app.painted({ x: below[0], y: below[1], w: below[2], h: 40 });
      assert.equal(p.glyphs.some((g) => g.font?.text === 'w'), X(true, false), '下の行が動いた（同じ所に語のセルの字が無い）');
    }));

  it('（jade-rs）End で見えている行の尻へ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      const v = await pressKeysType(app, center(rows[1].glyphs[4]), ['End']);
      assert.equal(v, X(starAt(indexOf(rows, 2, 0)), starAt(LONG.length)), 'End が 2 段目の尻に行かない');
    }));

  it('（jade-rs）Home で見えている行の頭へ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      const v = await pressKeysType(app, center(rows[1].glyphs[4]), ['Home']);
      assert.equal(v, X(starAt(indexOf(rows, 1, 0)), starAt(0)), 'Home が 2 段目の頭に行かない');
    }));

  it('（jade-rs）Ctrl+Home・Ctrl+End は値の頭と尻', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      assert.equal(await pressKeysType(app, center(rows[1].glyphs[4]), ['Ctrl+Home']), X(starAt(0), starAt(indexOf(rows, 1, 4))), 'Ctrl+Home が値の頭に行かない');
    }));

  it('（jade-rs）Ctrl+End は値の尻', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      assert.equal(await pressKeysType(app, center(rows[1].glyphs[4]), ['Ctrl+End']), X(starAt(LONG.length), starAt(indexOf(rows, 1, 4))), 'Ctrl+End が値の尻に行かない');
    }));

  it('（jade-rs）↑・↓ は見えている行の間を、同じ横の位置で動く', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      assert.equal(await pressKeysType(app, center(rows[1].glyphs[4]), ['Up']), X(starAt(nearest(rows, 1, 4, 0)), starAt(indexOf(rows, 1, 4))), '↑ で 1 段目へ行かない');
    }));

  it('（jade-rs）↓ は下の段の同じ横の位置へ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      assert.equal(await pressKeysType(app, center(rows[1].glyphs[4]), ['Down']), X(starAt(nearest(rows, 1, 4, 2)), starAt(indexOf(rows, 1, 4))), '↓ で 3 段目へ行かない');
    }));

  it('（jade-rs）1 段目の ↑ では動かない（1 行の入力欄と同じ）', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      // 前は、押した所でなく末尾に入った（単位 1 の直しの前）。今は押した所のまま動かない
      assert.equal(await pressKeysType(app, center(rows[0].glyphs[2]), ['Up']), X(starAt(indexOf(rows, 0, 2)), starAt(0)), '1 段目の ↑ で動いた');
    }));

  it('（jade-rs）最後の段の ↓ では動かない', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      const last = rows.length - 1;
      assert.equal(await pressKeysType(app, center(rows[last].glyphs[1]), ['Down']), X(starAt(indexOf(rows, last, 1)), starAt(LONG.length)), '最後の段の ↓ で動いた');
    }));

  it('（jade-rs）Shift+↓ は、押した所から下の段の同じ横の位置まで選ぶ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      const a = indexOf(rows, 1, 4);
      const b = nearest(rows, 1, 4, 2);
      const v = await pressKeysType(app, center(rows[1].glyphs[4]), ['Shift+Down']);
      assert.equal(v, X([...LONG].slice(0, a).join('') + '★' + [...LONG].slice(b).join(''), starAt(a)), 'Shift+↓ で下の段まで選ばない');
    }));

  it('（jade-rs）入力欄の中で、折れた 3 段目の字を押すと、その字の前に打てる', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      await app.clickAt(...center(rows[0].glyphs[0]));
      await app.send('frame');
      const v = await pressKeysType(app, center(rows[2].glyphs[5]), []);
      assert.equal(v, X(starAt(indexOf(rows, 2, 5)), starAt(0)), '押した字の前に入らない');
    }));

  it('（jade-rs）入力欄の中で、1 段目から 2 段目へ引くと、その間を選ぶ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const { rows } = await longRows(app);
      await app.clickAt(...center(rows[0].glyphs[0]));
      await app.send('frame');
      const [x0, y0] = center(rows[0].glyphs[3]);
      const [x1, y1] = center(rows[1].glyphs[6]);
      await app.mouse('down', x0, y0);
      await app.mouse('move', (x0 + x1) / 2, (y0 + y1) / 2);
      await app.mouse('move', x1, y1);
      await app.mouse('up', x1, y1);
      await app.send('frame');
      await app.type('★');
      await app.key('Enter');
      await app.send('frame');
      const a = indexOf(rows, 0, 3);
      const b = indexOf(rows, 1, 6);
      assert.equal(valueOf((await app.state()).doc.text, '長い'), X([...LONG].slice(0, a).join('') + '★' + [...LONG].slice(b).join(''), LONG), '引いた間を選ばない');
    }));

  it('（jade-rs）入力欄の中で、2 段目の語をダブルクリックすると、その語を選ぶ', () =>
    withApp({ files: FILES }, async (app) => {
      await open(app);
      const r = await cellRect(app, 1);
      const rows = await rowsIn(app, r);
      assert.ok(rows.length >= 2, `語の値が 2 段以上に折れていない（${rows.length} 段）`);
      // 2 段目の頭の語（「word」の w の上）
      const g = rows[1].glyphs[1];
      await app.clickAt(...center(rows[0].glyphs[0]));
      await app.send('frame');
      const word = rows[1].glyphs.slice(0, 6).map((x) => x.ch).join('');
      assert.match(word, /^word\d\d$/);
      await app.clickAt(...center(g), { clicks: 2 });
      await app.send('frame');
      await app.type('X');
      await app.key('Enter');
      await app.send('frame');
      assert.equal(valueOf((await app.state()).doc.text, '語'), X(WORDS.replace(word, 'X'), WORDS), 'ダブルクリックで語を選ばない');
    }));
});

// 伏せ字のセルは折り返さない（1 行の欄のまま。main と同じ）。伏せ字の欄は値のバイトの数だけ「*」を描くので、折り返すと段の頭が
//   全角の字の途中のバイトになり、Home の後に打つとアプリが落ちた（2026-12-03 のレビュー。text_input.rs の char boundary の panic）。
//   短い全角の値でも「*」が長く並んで折り返し、編集に入ると行が 2 段に伸びた
const SECRET_LONG = 'かきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんあいうえお'.repeat(2).slice(0, 88);
const SECRET_SHORT = 'ひみつのことばです';
// 短い値は別の表に置く（列の幅は表の中の一番長いセルで決まるので、長い値と同じ表では「*」が並んでも収まる）
const SECRET_DOC = ['前', '', '| 項目 | 値 |', '|---|---|', `| パスワード | ${SECRET_LONG} |`, '', '| 項目 | 値 |', '|---|---|', `| password | ${SECRET_SHORT} |`, '| 次 | 下の行 |', '', '後', ''].join('\n');
// SECRET_DOC の、枠の印のある行の i 番目（0: 1 つ目の表の見出し、1: パスワード、2: 2 つ目の表の見出し、3: password、4: 次）の値の列
async function secretRect(app, i) {
  const cells = (await app.state()).editing.cells;
  const lines = [...new Set(Object.keys(cells).map((key) => Number(key.split(':')[0])))].sort((a, b) => a - b);
  return cells[`${lines[i]}:1`];
}

// 伏せ字のセル（k 行目）を押して編集に入り、keys を押してから text を打って Enter で確定する。アプリが生きていて、確定した値を返す
async function secretEdit(app, k, keys, text) {
  await app.resize(900, 800);
  await app.openMemo('メモ');
  await app.select(0);
  await app.send('frame');
  const r = await secretRect(app, k);
  await app.clickAt(r[0] + r[2] / 2, r[1] + r[3] / 2);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
  for (const key of keys) await app.key(key);
  if (text) await app.type(text);
  await app.key('Enter');
  await app.send('frame');
  assert.equal(app.exited, null, `アプリが終わった（終了コード ${app.exited}）\n${app.logTail()}`);
  return (await app.state()).doc.text;
}

describe('（jade-rs）伏せ字のセルは、折り返さない 1 行の欄で編集する', () => {
  const files = { 'メモ.md': SECRET_DOC };

  it('（jade-rs）全角の長い伏せ字の値で、Home の後に打っても落ちず、値の頭に入る', () =>
    withApp({ files }, async (app) => {
      const text = await secretEdit(app, 1, ['Home'], 'Q');
      assert.equal(valueOf(text, 'パスワード'), X(`Q${SECRET_LONG}`, SECRET_LONG));
    }));

  it('（jade-rs）全角の長い伏せ字の値で、Shift+Home の後に打っても落ちず、値ごと置き換わる', () =>
    withApp({ files }, async (app) => {
      const text = await secretEdit(app, 1, ['Shift+Home'], 'Q');
      assert.equal(valueOf(text, 'パスワード'), X('Q', SECRET_LONG));
    }));

  it('（jade-rs）全角の長い伏せ字の値で、Home の後に Backspace を押しても落ちず、値は変わらない', () =>
    withApp({ files }, async (app) => {
      const text = await secretEdit(app, 1, ['Home', 'Backspace'], '');
      assert.equal(valueOf(text, 'パスワード'), X(SECRET_LONG, ''));
    }));

  it('（jade-rs）短い全角の伏せ字の値で編集に入っても、行の高さが変わらない（下の行が動かない）', () =>
    withApp({ files }, async (app) => {
      await app.resize(900, 800);
      await app.openMemo('メモ');
      await app.select(0);
      await app.send('frame');
      const below = await secretRect(app, 4);
      const r = await secretRect(app, 3);
      await app.clickAt(r[0] + r[2] / 2, r[1] + r[3] / 2);
      await app.send('frame');
      assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
      const after = await secretRect(app, 4);
      assert.equal(Math.round(after[1]), X(Math.round(below[1]), Math.round(below[1]) + 1), `下の行が動いた（${Math.round(below[1])} → ${Math.round(after[1])}）`);
    }));
});

// 編集中のセルの緑の枠（2px）は、セルの箱いっぱいに描き、帳面の格子の線（1px）を覆う（main の .border_2() と同じ位置）。
//   入力欄を枠で狭めないように、枠を中身の上に重ねて描くようにしたとき、帳面では枠がセル自身の右・下の線の内側に入り、
//   格子の黒い線が緑の枠の外に残って二重に見えた（2026-12-03 のレビュー）
const hex = (s) => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16));
const dist = (a, b) => hex(a).reduce((n, v, i) => n + Math.abs(v - hex(b)[i]), 0);

// 形を変えた後、セルの枠の印が新しい並びに追いつくまで読む（前の描画の枠が残る）
async function stableRect(app, k) {
  let prev = null;
  for (let i = 0; i < 10; i++) {
    await app.send('frame');
    const r = await cellRect(app, k);
    if (prev && r.every((v, j) => v === prev[j])) return r;
    prev = r;
  }
  throw new Error(`セルの枠が定まらない: ${prev}`);
}

describe('（jade-rs）編集中のセルの枠は、窓枠・ブロック・帳面のどれでも、セルの箱の端にある', () => {
  // grow: セルの枠の印（線の内側の箱）から、セルの箱の右・下へ足す幅。帳面のセルは、右と下に自分の格子の線（1px）を
  //   持つ（table_view.rs の border_r_1・border_b_1）。窓枠・ブロックのセルは線を持たない
  for (const [name, grow, set] of [
    ['窓枠', 0, async () => {}],
    ['ブロック', 0, async (app) => {
      await app.area('shape', 'set_shape', { key: 'block' });
      await app.waitFor((s) => s.shape.look.chosen === 'block', { message: '形が block にならない' });
    }],
    ['帳面', 1, async (app) => {
      await app.area('shape', 'set_theme', { key: 'ledger' });
      await app.waitFor((s) => s.shape.look.theme === 'ledger', { message: '帳面にならない' });
    }],
  ]) {
    it(`（jade-rs）${name}: 緑の枠が、セルの箱（${grow ? '格子の線を含む' : '線の無い箱'}）と同じ所にある`, () =>
      withApp({ files: FILES }, async (app) => {
        await open(app);
        await set(app);
        const [x, y, w, h] = await stableRect(app, 1);
        await app.clickAt(x + w / 2, y + h / 2);
        await app.send('frame');
        assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
        // セルの周りを広く撮り、枠の色（左の線の中ほど）の画素が入る箱を求める
        const m = 20;
        const p = await app.pixels({ x: x - m, y: y - m, w: w + 2 * m, h: h + 2 * m });
        const ring = p.at(m + 1, m + h / 2);
        let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
        for (let py = 0; py < p.h; py++) {
          for (let px = 0; px < p.w; px++) {
            if (dist(p.rawAt(px, py), ring) > 24) continue;
            [x0, y0, x1, y1] = [Math.min(x0, px), Math.min(y0, py), Math.max(x1, px + 1), Math.max(y1, py + 1)];
          }
        }
        const got = [x0, y0, x1, y1].map((v) => Math.round((v / p.scale - m) * 10) / 10);
        const want = [0, 0, w + grow, h + grow].map((v) => Math.round(v * 10) / 10);
        const off = got.some((v, i) => Math.abs(v - want[i]) > 0.8);
        assert.equal(off, X(false, true), `緑の枠の箱 [左, 上, 右, 下] が ${got}（期待: ${want}。枠の色 ${ring}）`);
      }));
  }
});
