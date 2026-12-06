// （jade-rs）コードブロックのコピーのボタンは、出ている間は全部見え、見えている所のどこを押してもコピーになる。
//   ボタンは箱の最初の行に絶対位置で置き、行より高い（24〜34px）ので、次の行へはみ出す。行は上から順に描くので、
//   次の行の地がボタンの下の方を塗りつぶしていた（カーソルを中に入れて ``` の行が出たとき。ユーザーの報告
//   「コピーボタンのアイコンが見切れたりする」。2026-12-04）。折り返さない設定では、行を切る箱がボタンの下を切っていた。
//   Electron 版は、ボタンが 2 行目に重なって全部見える（style.css 737〜740 行の .cm-copy、util.js 67 行の makeCopyButton）。
//   隠れるのは切り抜きではなく後から描いた物の重なりなので、要素の四角では見えない。描いた物の順（order）と、切った後の
//   見える四角（visible）と、画素で見る
import assert from 'node:assert/strict';
import { describe, it, after, App, waitUntil } from '../lib.mjs';

// 1 行だけの言語なし（{{変数}} 付き。「…」が付いて高い）・1 行だけの言語付き・2 行の言語付き
const VARS = 'echo {{name}}';
const ONE = 'ls -la';
const TWO = ['echo 1', 'echo 2'];
const MEMO = ['# 見切れ', '', '前の行', '', '```', VARS, '```', '', '間の行', '', '```sh', ONE, '```', '', '間の行の 2', '', '```sh', ...TWO, '```', '', '後の行', ''].join('\n');
const BLOCKS = [
  { name: '1 行だけの変数付き', first: VARS, copied: null },
  { name: '1 行だけの言語付き', first: ONE, copied: ONE },
  { name: '2 行の言語付き', first: TWO[0], copied: TWO.join('\n') },
];

const near = (a, b, d = 1.5) => Math.abs(a - b) <= d;
const overlap = (a, b) => a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
const seen = (c) => c && !c.endsWith('00');

// 描き直しても同じ位置になるまで待って、見えているコピーのボタンを返す
async function settledButtons(app) {
  let prev = null;
  return waitUntil(async () => {
    await app.send('frame');
    const now = (await app.elements('code-copy')).filter((e) => e.visible);
    const key = JSON.stringify(now.map((e) => [e.id, e.bounds]));
    const same = prev === key && now.length > 0;
    prev = key;
    return same ? now : null;
  }, { timeout: 5000, message: 'コピーのボタンの位置が決まりません' });
}

// ボタンが全部見えているかを、描いた物で確かめる。見えなければ、理由の文を返す
//   - ボタンの枠・地の四角が、切られずに全部見える（visible が bounds と同じ）
//   - ボタンの中のアイコン・「…」も切られない
//   - ボタンの四角に重なる、ボタンの外の物（後ろの行の地・字など）が、ボタンより後に描かれていない
async function hiddenPart(app, b) {
  const [x, y, w, h] = b.bounds;
  const p = await app.painted({ x, y, w, h });
  const box = p.quads.filter((q) => near(q.bounds[0], x) && near(q.bounds[1], y) && near(q.bounds[2], w) && near(q.bounds[3], h) && (seen(q.background) || (seen(q.border_color) && q.border_widths?.some((v) => v > 0))));
  if (!box.length) return 'ボタンの枠・地の四角が描かれていません';
  // 枠線のある四角は、GPUI が辺ごとの 4 つに分けて描く（それぞれの見える所は辺だけ）。見える所を合わせて、ボタンの四角の全部になるか
  const union = box.reduce((u, q) => {
    const [vx, vy, vw, vh] = q.visible;
    return u ? [Math.min(u[0], vx), Math.min(u[1], vy), Math.max(u[2], vx + vw), Math.max(u[3], vy + vh)] : [vx, vy, vx + vw, vy + vh];
  }, null);
  const seenBox = [union[0], union[1], union[2] - union[0], union[3] - union[1]];
  if (!near(seenBox[0], x, 0.6) || !near(seenBox[1], y, 0.6) || !near(seenBox[2], w, 0.6) || !near(seenBox[3], h, 0.6)) {
    return `ボタンの四角が切られています（見える所 ${JSON.stringify(seenBox.map((v) => +v.toFixed(1)))}・ボタン ${JSON.stringify([x, y, w, h].map((v) => +v.toFixed(1)))}）`;
  }
  const inside = (r) => r[0] >= x - 0.5 && r[1] >= y - 0.5 && r[0] + r[2] <= x + w + 0.5 && r[1] + r[3] <= y + h + 0.5;
  const own = p.glyphs.filter((g) => (!g.font || g.font.text === '…') && inside(g.bounds));
  if (!own.some((g) => !g.font)) return 'ボタンのアイコンが描かれていません';
  const cutGlyph = own.find((g) => !near(g.visible[3], g.bounds[3], 0.6));
  if (cutGlyph) return `ボタンの中の${cutGlyph.font ? '「…」' : 'アイコン'}が切られています（見える高さ ${cutGlyph.visible[3].toFixed(1)}／${cutGlyph.bounds[3].toFixed(1)}）`;
  const base = Math.min(...box.map((q) => q.order));
  // ボタンの四角の内側（縁の 1px は、隣の物と画素を分け合うので見ない）に重なる、ボタンの外の物で、ボタンより後に描いた物
  const core = [x + 1, y + 1, w - 2, h - 2];
  const over = [
    ...p.quads.filter((q) => !box.includes(q) && (seen(q.background) || (seen(q.border_color) && q.border_widths?.some((v) => v > 0)))).map((q) => ({ kind: `四角 ${q.background}`, r: q.visible, order: q.order })),
    ...p.glyphs.filter((g) => !own.includes(g) && seen(g.color)).map((g) => ({ kind: `字「${g.font?.text ?? '絵'}」`, r: g.visible, order: g.order })),
  ].filter((o) => o.order > base && o.r[2] > 0 && o.r[3] > 0 && overlap(o.r, core));
  if (over.length) return `ボタンの上に、後から描いた物が重なっています（${over.map((o) => `${o.kind} ${JSON.stringify(o.r.map((v) => +v.toFixed(1)))}`).join('、')}）`;
  return null;
}

// 画素でも見る: ボタンの上の端と下の端の近く（中は余白だけで、アイコンは無い）の画素の並びは、上下で同じ
//   （ボタンの地・枠が上下とも描かれていれば同じ色。下が次の行の地に塗られると、下だけ違う色になる）
async function pixelsDiffer(app, b) {
  const [x, y, w, h] = b.bounds;
  // 写す枠は、ボタンの物理の画素にそろえる（454.3999 × 1.25 が 567 に丸められ、1 画素上から写していた）
  const k = (await app.pixels({ x, y, w: 1, h: 1 })).scale;
  const snap = (v) => (Math.round(v * k) + 0.01) / k;
  const px = await app.pixels({ x: snap(x), y: snap(y), w, h });
  // 写した画は、枠の端の丸めで、ボタンより 1 画素高いことがある。下の端は、ボタンの高さ（物理の画素）から数える
  const tall = Math.min(px.h, Math.round(h * px.scale));
  const rows = Math.floor(tall / 2);
  let bad = 0;
  let total = 0;
  let first = null;
  for (const dy of [1, 2]) {
    if (dy >= rows) continue;
    for (let i = 2; i < px.w - 2; i++) {
      const a = px.data.subarray(((dy) * px.w + i) * 4, ((dy) * px.w + i) * 4 + 3);
      const c = px.data.subarray(((tall - 1 - dy) * px.w + i) * 4, ((tall - 1 - dy) * px.w + i) * 4 + 3);
      total++;
      if (Math.max(...[0, 1, 2].map((k) => Math.abs(a[k] - c[k]))) > 12) {
        bad++;
        first ??= `列 ${i}・上から ${dy} の ${px.rawAt(i, dy)} と、下から ${dy} の ${px.rawAt(i, tall - 1 - dy)}`;
      }
    }
  }
  return bad > total * 0.1 ? `ボタンの上の端と下の端の画素が違います（${bad}／${total} 画素。${first}・写した画 ${px.w}×${px.h}）` : null;
}

async function caretIn(app, text) {
  const pos = MEMO.indexOf(text) + 1;
  await app.select(pos);
  // カーソルの行の点（その行のボタンを、縦の位置で選ぶ）
  const pt = await waitUntil(async () => {
    await app.send('frame');
    return app.point(pos);
  }, { timeout: 3000, message: `カーソルの所（${text}）が描かれません` });
  const btns = await settledButtons(app);
  // カーソルを入れた行に付いたボタン（ボタンの縦の真ん中が、その行の上の端から 1 行の中にある）
  const mine = btns.find((e) => e.bounds[1] < pt.y + pt.h && e.bounds[1] + e.bounds[3] > pt.y);
  assert.ok(mine, `カーソルを入れたブロック（${text}）のコピーのボタンが、その行に描かれていません（ボタン: ${JSON.stringify(btns.map((e) => e.bounds))}・行 ${JSON.stringify(pt)}）`);
  return mine;
}

// 帳面は、言語付きのブロックのボタンを見出しの帯の上の端にそろえる（themes.css 565 行）ので、別に見る
const LOOKS = [['dark', 'block'], ['light', 'frame'], ['ledger', 'frame']];

describe('（jade-rs）コードブロックのコピーのボタンが、次の行に隠れない', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));
  for (const [theme, shape] of LOOKS) {
    for (const [label, prefs] of [['折り返す', {}], ['折り返さない', { lineWrap: false }]]) {
      it(`（jade-rs）カーソルをブロックの中に入れても、ボタンは全部見える（${theme}・${shape}・${label}）`, async () => {
        const app = await App.launch({ files: { '見切れ.md': MEMO }, prefs: { theme, shape, ...prefs } });
        apps.push(app);
        await app.resize(1200, 760);
        await app.openMemo('見切れ');
        const bad = [];
        for (const blk of BLOCKS) {
          const b = await caretIn(app, blk.first);
          const why = (await hiddenPart(app, b)) ?? (await pixelsDiffer(app, b));
          if (why) bad.push(`${blk.name}: ${why}`);
        }
        assert.deepEqual(bad, [], bad.join(' / '));
      });
    }
  }

  it('（jade-rs）記号を常に表示する設定でも、ボタンは全部見える（dark・block）', async () => {
    const app = await App.launch({ files: { '見切れ.md': MEMO }, prefs: { theme: 'dark', shape: 'block', alwaysShowMarks: true } });
    apps.push(app);
    await app.resize(1200, 760);
    await app.openMemo('見切れ');
    await app.select(0);
    const bad = [];
    for (const b of await settledButtons(app)) {
      const why = (await hiddenPart(app, b)) ?? (await pixelsDiffer(app, b));
      if (why) bad.push(`${b.id}: ${why}`);
    }
    assert.deepEqual(bad, [], bad.join(' / '));
  });

  it('（jade-rs）ボタンの、次の行にはみ出した所を押してもコピーになり、乗せると吹き出しが出る（dark・block）', async () => {
    const app = await App.launch({ files: { '見切れ.md': MEMO }, prefs: { theme: 'dark', shape: 'block' } });
    apps.push(app);
    await app.resize(1200, 760);
    await app.openMemo('見切れ');
    for (const blk of BLOCKS.filter((b) => b.copied)) {
      const b = await caretIn(app, blk.first);
      const pos = MEMO.indexOf(blk.first) + 1;
      const row = await app.point(pos);
      const [x, y, w, h] = b.bounds;
      // 前提: ボタンは行の下の端より下へはみ出している
      assert.ok(y + h > row.y + row.h + 2, `前提: ${blk.name} のボタン（${y}〜${y + h}）が、行（${row.y}〜${row.y + row.h}）からはみ出していません`);
      // はみ出した所（行の下の端と、ボタンの下の端の間）の、左の余白の所
      const at = { x: x + 3, y: (Math.max(row.y + row.h, y) + y + h) / 2 };
      await app.hover(at.x, at.y);
      const tip = await waitUntil(async () => (await app.elements('tooltip:')).find((e) => e.visible)?.id ?? null, { timeout: 3000, message: `${blk.name}: はみ出した所に乗せても、吹き出しが出ません` });
      assert.equal(tip, 'tooltip:コピー', `${blk.name}: はみ出した所の吹き出しが「コピー」ではありません`);
      await app.setClipboard('');
      await app.clickAt(at.x, at.y);
      await app.waitFor((s) => s.clipboard === blk.copied, { message: `${blk.name}: はみ出した所を押しても、コピーになりません` });
      // 次の行のクリック（カーソルを置く）にはならない: カーソルは入れた所のまま
      assert.deepEqual((await app.state()).editing.selections, [[pos, pos]], `${blk.name}: はみ出した所を押したら、カーソルが動きました`);
      await app.hover(5, 5);
    }
  });
});

// リンクのプレビューの小窓の中（読むだけの編集欄。字は 0.9 倍で行がさらに低い）。最初の行が短く、2 行以上あるブロック
const TARGET = ['# 先', '', '```sh', 'a', 'echo {{name}}', '```', '', '```', 'b', 'c', '```', '', '終わり', ''].join('\n');
const SRC = ['元', '', '[[先]] へのリンク', '', ...Array.from({ length: 12 }, (_, i) => `行 ${i}`), ''].join('\n');

//   「dark・block」の組は見張り: 直す前の版（707978b5）でも通る（2026-12-04 のレビューが前後の版で回した）。不具合を見ているのは
//   「light・frame」「ledger・frame」の組（直す前は落ちる）。ブロックの形で通る理由は調べていない。
//   見た目の形を変えたときに、ブロックの形でも隠れ始めたら止めるため、残す
describe('（jade-rs）リンクのプレビューの中のコピーのボタンが、次の行に隠れない', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));
  for (const [theme, shape] of LOOKS) {
    it(`（jade-rs）小窓の中のコードブロックのボタンは、全部見える（${theme}・${shape}）`, async () => {
      const app = await App.launch({ files: { '元.md': SRC, '先.md': TARGET }, prefs: { theme, shape } });
      apps.push(app);
      await app.resize(1200, 760);
      await app.openMemo('元');
      await app.select(0);
      const p = await app.charCenter(SRC.indexOf('[[先]]') + 2);
      await app.hover(p.x, p.y);
      const card = (await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { message: '小窓が出ません' })).linkpreview.preview.card;
      const btns = (await settledButtons(app)).filter((e) => overlap(e.bounds, card));
      assert.equal(btns.length, 2, `小窓の中のコピーのボタンが 2 つ描かれていません（${JSON.stringify(btns.map((e) => e.bounds))}）`);
      const bad = [];
      for (const b of btns) {
        const why = (await hiddenPart(app, b)) ?? (await pixelsDiffer(app, b));
        if (why) bad.push(`${b.id}: ${why}`);
      }
      assert.deepEqual(bad, [], bad.join(' / '));
    });
  }
});
