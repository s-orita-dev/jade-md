// （jade-rs）コピーのボタンは、字の「コピー」ではなくコピーのアイコンで出す（ユーザーの頼み。2026-12-02）。
//   乗せたときの吹き出しは「コピー」、押すとクリップボードに入る。どこのコピーのボタンも同じ作り（コードブロックの
//   右上と同じ。Electron 版の util.js の makeCopyButton も、コードブロックと表のセルで同じアイコンのボタン）。
//   場所: 本文の表のセル（2 列目より後ろの、空でないセル。乗せると出る）・本文のコードブロック・ヘルプの表のセル
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

const MEMO = ['# コピー', '', '| 名前 | 値 |', '|---|---|', '| ホスト | example.local |', '', '```', 'echo hi', '```', ''].join('\n');

// 枠の中に描いた物: 字（文字を持つ字）と、アイコン（文字を持たない字。GPUI のアイコンは字の絵）
async function drawnIn(app, [x, y, w, h]) {
  const p = await app.painted({ x, y, w, h });
  const text = p.glyphs.filter((g) => g.font?.text).map((g) => g.font.text).join('');
  const icons = p.glyphs.filter((g) => !g.font);
  return { text, icons };
}

// 枠の中のアイコン（文字を持たない字）の色
async function iconColor(app, [x, y, w, h]) {
  const p = await app.painted({ x, y, w, h });
  return p.glyphs.find((g) => !g.font)?.color ?? null;
}

// 押した後の知らせ: 乗せたまま押すと、アイコンの絵が ✓ に変わる。色は乗せたときの字の色のまま（Claude Desktop のコピーと同じ。
//   2026-12-26）なので、色ではなく画素で比べる
async function checkDone(app, rect, where) {
  const [x, y, w, h] = rect;
  const drawn = async () => (await app.pixels({ x, y, w, h })).data;
  assert.ok(await iconColor(app, rect), `${where}: 押す前のアイコンがありません`);
  const before = await drawn();
  await app.send('frame');
  assert.ok(before.equals(await drawn()), `${where}: 押す前から絵が動いています`);
  await app.clickAt(rect[0] + rect[2] / 2, rect[1] + rect[3] / 2);
  await waitUntil(async () => {
    return (await iconColor(app, rect)) !== null && !before.equals(await drawn());
  }, { timeout: 1000, message: `${where}: 押した後も、アイコンの絵が押す前のままで、コピーしたと分かりません` });
}

// 今出ている吹き出しの文字（無ければ null）
async function shownTip(app) {
  const tip = (await app.elements('tooltip:')).find((e) => e.visible);
  return tip ? tip.id.slice('tooltip:'.length) : null;
}

// セルのコピーのボタンを確かめる: セルに乗せると、右の端にアイコンが出て、字の「コピー」は出ない。
//   アイコンに乗せると吹き出しが「コピー」。押すとクリップボードに入る。入った文字を返す
async function checkCellCopy(app, key, where) {
  await app.waitFor((s) => s.editing?.cells?.[key], { timeout: 15000, message: `${where}: 表のセル（${key}）が描かれない` });
  // 開いた直後は、セルの枠が組み終わる前の位置のことがある。描き直しても同じ位置になるまで待つ
  let prev = null;
  const [x, y, w, h] = await waitUntil(async () => {
    await app.send('frame');
    const now = (await app.state()).editing?.cells?.[key];
    const same = prev && now && now.every((v, i) => v === prev[i]);
    prev = now;
    return same ? now : null;
  }, { timeout: 5000, message: `${where}: 表のセル（${key}）の位置が決まりません` });
  await app.mouse('move', x + 8, y + h / 2);
  // 乗せたら出る（opacity 0 → 1）。右の端の 44px にアイコンが描かれるまで待つ
  const right = [x + w - 44, y, 44, h];
  await waitUntil(async () => (await drawnIn(app, right)).icons.length > 0, { timeout: 3000, message: `${where}: セルに乗せても、右の端にコピーのアイコンが出ません（描いた字: ${(await drawnIn(app, [x, y, w, h])).text}）` });
  const all = await drawnIn(app, [x, y, w, h]);
  assert.ok(!all.text.includes('コピー'), `${where}: セルに字の「コピー」が出ています（描いた字: ${all.text}）`);
  // アイコンの真ん中に乗せると、吹き出しが「コピー」
  const icon = (await drawnIn(app, right)).icons[0];
  const [ix, iy, iw, ih] = icon.bounds;
  await app.mouse('move', ix + iw / 2, iy + ih / 2);
  const tip = await waitUntil(async () => await shownTip(app), { timeout: 3000, message: `${where}: コピーのアイコンに吹き出しが出ません` });
  assert.equal(tip, 'コピー', `${where}: 吹き出しが「コピー」ではありません`);
  await checkDone(app, [ix - 4, iy - 4, iw + 8, ih + 8], where);
  return app.waitFor((s) => s.clipboard, { message: `${where}: 押してもクリップボードに入りません` }).then((s) => s.clipboard);
}

describe('コピーのボタン', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'コピー.md': MEMO } });
    await app.openMemo('コピー');
  });
  after(() => app?.kill());

  it('（jade-rs）本文の表のセルのコピーは、字ではなくアイコンで出し、吹き出しは「コピー」、押すと値が入る', async () => {
    // データの行（5 行目、行の番号は 0 から 4）の 2 列目
    assert.equal(await checkCellCopy(app, '4:1', '本文の表'), 'example.local');
  });

  it('（jade-rs）本文のコードブロックのコピーも、字ではなくアイコンで出し、吹き出しは「コピー」、押すと中身が入る', async () => {
    const s = await app.waitFor((s) => s.editing?.lines?.length, { message: '本文が描かれない' });
    void s;
    const btn = await waitUntil(async () => (await app.elements('code-copy')).find((e) => e.visible), { timeout: 5000, message: 'コードブロックのコピーのボタンが描かれません' });
    const [x, y, w, h] = btn.bounds;
    const d = await drawnIn(app, [x, y, w, h]);
    assert.ok(!d.text.includes('コピー'), `コードブロックのコピーに字の「コピー」が出ています（${d.text}）`);
    assert.ok(d.icons.length > 0, 'コードブロックのコピーにアイコンがありません');
    await app.mouse('move', x + w / 2, y + h / 2);
    const tip = await waitUntil(async () => await shownTip(app), { timeout: 3000, message: 'コードブロックのコピーに吹き出しが出ません' });
    assert.equal(tip, 'コピー');
    await checkDone(app, [x, y, w, h], 'コードブロック');
    await app.waitFor((s) => s.clipboard === 'echo hi', { message: '押してもコードブロックの中身がクリップボードに入りません' });
  });

  it('（jade-rs）ヘルプの表のセルのコピーも、字ではなくアイコンで出す', async () => {
    await app.key('F1');
    await app.waitFor((s) => s.doc?.title === 'ヘルプ' || s.tabs.some((t) => t.active && /ヘルプ/.test(t.file ?? '')), { message: 'ヘルプが開きません' });
    // 見出しの行でない、2 列目のセル（中身のあるもの）。ヘルプの頭の「データの扱い」の表
    const key = await waitUntil(async () => {
      const cells = (await app.state()).editing?.cells ?? {};
      const keys = Object.keys(cells).filter((k) => k.endsWith(':1')).sort((a, b) => Number(a.split(':')[0]) - Number(b.split(':')[0]));
      // 1 つ目は見出しの行なので、2 つ目
      return keys[1] ?? null;
    }, { timeout: 15000, message: 'ヘルプの表のセルが描かれない' });
    const copied = await checkCellCopy(app, key, 'ヘルプの表');
    assert.ok(copied.length > 0, 'ヘルプの表のセルを押しても、何も入りません');
  });
});

// （jade-rs）コードブロックのコピーのアイコンの四角が、コードの字の四角に重ならない。窓の幅を変えて、長い 1 行が
//   折り返しても同じ（Electron 版は、ボタンを置いた行の右に 76px を空けて折り返す。style.css 733 行の .cm-codeblock-tools）。
//   狭い窓のブロックの形で、折り返した 1 行目の右端の字がアイコンの下に入っていた（親が画像で見つけた。2026-12-02）
const LONG_CODE = 'echo "とても長い一行のコマンドがここに入ります。とても長い一行のコマンドがここに入ります。" && ls -la /var/log/example';
const CODE_MEMO = ['# コード', '', '本文', '', '```', LONG_CODE, 'echo 2', '```', '', '```sh', LONG_CODE, '```', ''].join('\n');

describe('コードブロックのコピーのアイコンと字の重なり', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));
  for (const look of ['light', 'dark']) {
    it(`（jade-rs）窓の幅を変えても、コピーのアイコンの四角がコードの字に重ならない（${look}）`, async () => {
      const app = await App.launch({ files: { 'コード.md': CODE_MEMO }, prefs: { appearance: look } });
      apps.push(app);
      await app.openMemo('コード');
      const bad = [];
      for (const [w, h] of [[1100, 760], [900, 700], [760, 600]]) {
        await app.resize(w, h);
        await app.send('frame');
        await app.send('frame');
        const btns = await waitUntil(async () => {
          const els = (await app.elements('code-copy')).filter((e) => e.visible);
          return els.length >= 2 ? els : null;
        }, { timeout: 5000, message: `${w}px: コードブロックのコピーのボタンが 2 つ描かれません` });
        for (const b of btns) {
          const [x, y, bw, bh] = b.bounds;
          const p = await app.painted({ x: x - 40, y: y - 10, w: bw + 80, h: bh + 20 });
          const hit = p.glyphs.filter((g) => g.font?.text && g.color && !g.color.endsWith('00')).filter((g) => {
            const [gx, gy, gw, gh] = g.visible;
            return gx < x + bw && gx + gw > x && gy < y + bh && gy + gh > y;
          });
          if (hit.length) bad.push(`${w}px の ${b.id}: ${hit.map((g) => g.font.text).join('')}`);
        }
      }
      assert.deepEqual(bad, [], `コピーのアイコンの四角に、コードの字が重なっています（${bad.join(' / ')}）`);
    });
  }
});

// （jade-rs）コードブロックのコピーのボタンの枠と地は、Electron 版と同じ（Electron 版は style.css 14〜16 行の button の
//   既定のまま: 枠 1px var(--line)・地 var(--btn-bg)。窓枠は地を塗らない（shapes.css 245〜247 行）、ブロックは枠を透明に
//   する（shapes.css 433 行）。2026-12-02 に Electron 版の隠した窓で測った）。色は役で比べる（jade-rs の Light・Dark は
//   Electron 版の既定のテーマと地の色が違うので、値でなく、同じテーマの --line・--btn-bg と比べる）。jade-rs は枠も地も描いていなかった
//   （字の突き合わせ（17-body-blocks の light:frame）で、polish-body の会話が見つけた）
describe('コードブロックのコピーのボタンの枠と地', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));
  // 2026-12-21 から、形は角丸の 1 つ: 枠 1px の --line と、--btn-bg の地（editor/render.rs の code_copy）
  //   --btn-bg は半透明なので、コードの箱の地（block。theme_table.rs の code_bg）に重ねた色で塗る。ボタンは次の行に重なり、
  //   半透明のまま塗ると、乗せたときに下のコードの字が透ける（2026-12-26 のレビュー）
  const WANT = [
    { look: 'light', border: 'line', block: '#f3f3f3' },
    { look: 'dark', border: 'line', block: '#252525' },
  ];
  const channels = (c) => [1, 3, 5, 7].map((i) => parseInt(c.slice(i, i + 2) || 'ff', 16));
  const over = (c, under) => { const [r, g, b, a] = channels(c); const u = channels(under); return [r, g, b].map((v, i) => v * (a / 255) + u[i] * (1 - a / 255)); };
  for (const want of WANT) {
    it(`（jade-rs）コピーのボタンの枠と地（${want.look}）`, async () => {
      const app = await App.launch({ files: { 'コピー.md': MEMO }, prefs: { appearance: want.look } });
      apps.push(app);
      await app.openMemo('コピー');
      // 開いた直後は、ボタンの枠が組み終わる前の位置のことがある。描き直しても同じ位置になるまで待つ
      let prev = null;
      const [x, y, w, h] = await waitUntil(async () => {
        await app.send('frame');
        const now = (await app.elements('code-copy')).find((e) => e.visible)?.bounds;
        const same = prev && now && now.every((v, i) => v === prev[i]);
        prev = now;
        return same ? now : null;
      }, { timeout: 5000, message: 'コードブロックのコピーのボタンの位置が決まりません' });
      const colors = (await app.state()).look.colors;
      const p = await app.painted({ x, y, w, h });
      // ボタンの枠とほぼ同じ四角（四隅が 1.5px の中）
      const same = p.quads.filter((q) => Math.abs(q.bounds[0] - x) <= 1.5 && Math.abs(q.bounds[1] - y) <= 1.5 && Math.abs(q.bounds[2] - w) <= 1.5 && Math.abs(q.bounds[3] - h) <= 1.5);
      const rgb = (c) => c && c.slice(0, 7);
      const seen = (c) => c && !c.endsWith('00');
      const borders = same.filter((q) => seen(q.border_color) && q.border_widths?.some((v) => v > 0)).map((q) => rgb(q.border_color));
      const bgs = same.filter((q) => seen(q.background)).map((q) => q.background);
      if (want.border) assert.ok(borders.includes(rgb(colors[want.border])), `枠の線が --line（${colors[want.border]}）ではありません（描いた線: ${JSON.stringify(borders)}）`);
      else assert.deepEqual(borders, [], `枠の線は描かない（Electron 版は透明）のに、${JSON.stringify(borders)} があります`);
      const wantBg = over(colors.btn_bg, want.block);
      // 乗せていないボタンは全体が 0.55 の濃さ。地そのものが不透明なら、描いた地の濃さも 0.5 を超える
      const ok = bgs.some((c) => { const [r, g, b, a] = channels(c); return a > 127 && [r, g, b].every((v, k) => Math.abs(v - wantBg[k]) <= 1.5); });
      assert.ok(ok, `地が、箱の地に --btn-bg を重ねた不透明の色（${wantBg.map(Math.round)}）ではありません（描いた地: ${JSON.stringify(bgs)}）`);
    });
  }
});

// （jade-rs）長い文の列（16 字以上のセルがある列）のセルのコピーは、右上（上から 4px）に、浮く物の地・線を付けて出す
//   （Electron 版の style.css 802 行: td.cm-col-long .cm-cellcopy { top: 4px; background: var(--panel); border: 1px solid var(--line);
//   box-shadow: var(--shadow) }。長い文の列は右に場所を取らないので、字の上に重ねて出す）。jade-rs は、どの列もセルの縦の真ん中に、
//   地も線も無く出していた（polish-table のレビュー。2026-12-02）
const LONG_MEMO = ['# 長い列', '', '| 名前 | 説明 |', '|---|---|', '| ホスト | とても長い説明の文がここに入ります。とても長い説明の文がここに入ります。 |', ''].join('\n');

describe('長い文の列のセルのコピー', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));
  for (const look of ['light', 'dark']) {
    it(`（jade-rs）長い文の列のセルのコピーは、右上（上から 4px）に、浮く物の地と線を付けて出す（${look}）`, async () => {
      const app = await App.launch({ files: { '長い列.md': LONG_MEMO }, prefs: { appearance: look } });
      apps.push(app);
      await app.resize(900, 700);
      await app.openMemo('長い列');
      let prev = null;
      const [x, y, w, h] = await waitUntil(async () => {
        await app.send('frame');
        const now = (await app.state()).editing?.cells?.['4:1'];
        const same = prev && now && now.every((v, i) => v === prev[i]);
        prev = now;
        return same ? now : null;
      }, { timeout: 15000, message: '長い文の列のセルが描かれない' });
      assert.ok(h > 40, `テストの前提: 長い文のセルが折り返していません（高さ ${h}）`);
      await app.mouse('move', x + 8, y + h - 6);
      const btn = await waitUntil(async () => (await app.elements('cell-copy-4-1')).find((e) => e.visible), { timeout: 3000, message: 'セルのコピーのボタンが描かれません' });
      const [bx, by, bw, bh] = btn.bounds;
      assert.ok(Math.abs(by - (y + 4)) <= 1.5, `ボタンの上の端（${by}）が、セルの上の端（${y}）から 4px の所にありません`);
      const colors = (await app.state()).look.colors;
      const p = await app.painted({ x: bx, y: by, w: bw, h: bh });
      const same = p.quads.filter((q) => Math.abs(q.bounds[0] - bx) <= 1.5 && Math.abs(q.bounds[1] - by) <= 1.5 && Math.abs(q.bounds[2] - bw) <= 1.5 && Math.abs(q.bounds[3] - bh) <= 1.5);
      const rgb = (c) => c && c.slice(0, 7);
      const bgs = same.filter((q) => q.background && !q.background.endsWith('00')).map((q) => rgb(q.background));
      const borders = same.filter((q) => q.border_color && !q.border_color.endsWith('00') && q.border_widths?.some((v) => v > 0)).map((q) => rgb(q.border_color));
      assert.ok(bgs.includes(rgb(colors.panel)), `ボタンの地が --panel（${colors.panel}）ではありません（描いた地: ${JSON.stringify(bgs)}）`);
      assert.ok(borders.includes(rgb(colors.line)), `ボタンの線が --line（${colors.line}）ではありません（描いた線: ${JSON.stringify(borders)}）`);
      // 角は形の角丸（2026-12-21 から 8px。shape.rs の radius）
      const radius = (await app.state()).look.radius;
      const bgQ = same.find((q) => q.background && !q.background.endsWith('00'));
      assert.equal(bgQ?.corner_radii?.[0], radius, `ボタンの角が ${radius}px ではありません（${JSON.stringify(bgQ?.corner_radii)}）`);
    });
  }
});

// （jade-rs）セルのコピーを押した直後の ✓ は、本文が変わったら消す。✓ は（行の番号, 列）で覚えているので、押してから 1.2 秒の
//   間に上へ行を足すと、行がずれて、押していない別のセルに ✓ が出た（polish-table のレビュー。2026-12-02。覚えた位置が古くなる形）
const TWO_ROWS = ['# 二行', '', '| 名前 | 値 |', '|---|---|', '| ホスト | example.local |', '| ポート | 8080 |', ''].join('\n');

describe('押した後の ✓ と本文の変化', () => {
  let app;
  after(() => app?.kill());
  it('（jade-rs）セルのコピーを押した直後に上へ行を足しても、押していないセルに ✓ が出ない', async () => {
    app = await App.launch({ files: { '二行.md': TWO_ROWS } });
    await app.openMemo('二行');
    let prev = null;
    const cells = await waitUntil(async () => {
      await app.send('frame');
      const c = (await app.state()).editing?.cells;
      const ok = c?.['5:1'] && prev && JSON.stringify(c) === prev;
      prev = JSON.stringify(c);
      return ok ? c : null;
    }, { timeout: 15000, message: '表が描かれない' });
    // 2 つ目のデータの行（5 行目）のコピーを押す
    const [x, y, w, h] = cells['5:1'];
    await app.mouse('move', x + 8, y + h / 2);
    const icon = await waitUntil(async () => (await drawnIn(app, [x + w - 44, y, 44, h])).icons[0] ?? null, { timeout: 3000, message: 'コピーのアイコンが出ません' });
    const [ix, iy, iw, ih] = icon.bounds;
    await app.clickAt(ix + iw / 2, iy + ih / 2);
    // すぐに、マウスを表の外へ出して、本文の頭に行を足す（表が 1 行下がる）
    await app.mouse('move', 5, 5);
    await app.select(0);
    await app.key('Enter');
    // 1 つ目のデータの行は、足した後は 5 行目。押していないので、✓（見えるアイコン）は出ない
    const c2 = await waitUntil(async () => {
      await app.send('frame');
      const c = (await app.state()).editing?.cells;
      return c?.['6:1'] ? c : null;
    }, { timeout: 3000, message: '行を足した後の表が描かれない' });
    const [x2, y2, w2, h2] = c2['5:1'];
    const p = await app.painted({ x: x2 + w2 - 44, y: y2, w: 44, h: h2 });
    const shown = p.glyphs.filter((g) => !g.font && g.color && !g.color.endsWith('00'));
    assert.deepEqual(shown.map((g) => g.color), [], '押していないセル（足した後の 5 行目）に ✓ が出ています');
  });
});
