// jade-rs だけのケース: 画像のタブ・拡大表示で開いた大きい SVG のメモリが、図の大きさでなく、見えている大きさで決まること。
//   元は、図の 2 倍（1 辺 16384・6400 万画素まで）の画素を 1 枚作り、CPU と GPU に持って伸ばして描いた。受け取った PlantUML の
//   図 5 つを画像のタブで開くと Private が +1,343 MB、タブを全部閉じても +227 MB 残り、拡大表示では +1,921 MB で、閉じても
//   1 MB も戻らなかった（メモのタブを閉じるまで持った）。拡大するとぼやけた（R85）。2026-12-01、ユーザーの指摘。
//   Electron 版（Chromium）は、見えている所を、その倍率で描く。
//   見本は作り物の PlantUML ふうの図（tools/bench-svg/samples。19280×940 と 9680×1820）。
//   確かめること: (a) 開いている間の Private の増えが上限（下の PER_SVG_MB × 図の数）に収まる、(b) 閉じると開く前の近くに戻る、
//   (c) 拡大・移動の後も上限に収まり、拡大した所が細かく描き直される（縁がくっきりする）
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, App, X, REPO, processMemory } from '../lib.mjs';
import { png } from '../../bench-image-lib.mjs';

const SAMPLES = join(REPO, 'tools', 'bench-svg', 'samples');
const FILES = ['puml-19280x940.svg', 'puml-9680x1820.svg'];
// 1 つの SVG に許す Private の増え。見えている大きさ（窓 1280×800）から決める。絵の上限は画素の数で決めるので、画面の倍率が
//   1 でなくても同じ:
//   粗い絵（図の全体。400 万画素まで = BGRA で 16 MB）と、細かい絵（見えている範囲に余白を付けた所。800 万画素まで = 32 MB）を、
//   CPU と GPU に 1 枚ずつ持つので、多くて (16 + 32) × 2 = 96 MB。図形の木と、画素にしている途中の作業の分に 64 MB を足す。
//   図の大きさには比例しない（元は 9680×1820 の図 1 つで +400 MB を超えた）
const PER_SVG_MB = 160;
// 閉じた後に残ってよい Private（開く前から）。アロケータが返さずに持つ分と、測りの揺れ
const AFTER_CLOSE_MB = 64;
const APPEAR_TIMEOUT = 20_000;
const SETTLE_MS = 3_000;

const memOf = (app) => processMemory(app.proc.pid).priv;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 2 つの枠の重なり（無ければ null）
function clip(a, b) {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const r = Math.min(a.x + a.w, b.x + b.w);
  const btm = Math.min(a.y + a.h, b.y + b.h);
  return r - x >= 2 && btm - y >= 2 ? { x, y, w: r - x, h: btm - y } : null;
}

// 枠 target に、拡大表示・画像のタブの図（状態の viewer.view と同じ大きさの絵）が、地の白だけでなく描かれるまで待つ
async function appear(app, target) {
  const t0 = performance.now();
  for (;;) {
    const stage = await app.target(target);
    const v = (await app.state()).viewer.view;
    const near = (a, b) => Math.abs(a - b) <= Math.max(2, b * 0.02);
    for (const img of (await app.painted(target)).images) {
      const [x, y, w, h] = img.bounds;
      if (!(v && near(w, v.w) && near(h, v.h))) continue;
      const box = clip({ x, y, w, h }, stage);
      if (box && (await colors(app, box)) >= 3) return;
    }
    assert.ok(performance.now() - t0 < APPEAR_TIMEOUT, `図が出ません（${APPEAR_TIMEOUT}ms）`);
    await sleep(100);
  }
}

// 枠の画素の色の数（7 つおきに見る。3 で打ち切る）
async function colors(app, box) {
  const p = await app.pixels(box);
  const seen = new Set();
  for (let i = 0; i + 3 < p.data.length && seen.size < 3; i += 4 * 7) seen.add((p.data[i] << 16) | (p.data[i + 1] << 8) | p.data[i + 2]);
  return seen.size;
}

// 輝度
const lum = (d, i) => 0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2];

// 枠の画素の、隣どうしの輝度の差の最大（tools/bench-svg/bench-jade.mjs の edges と同じ見方）。くっきりした縁は 1 画素で大きく
//   変わる。小さい画素を伸ばした縁は、何画素もかけて少しずつ変わる
//   ただし、輝度の差の最大は、縁が画素の境に乗るかで変わり、倍率で変わった（同じくっきりさで、倍率 1.25 では 241、1.0 では 145。
//   2026-12-02）。そこで、縁の幅で見る: 横の行ごとに、明るい画素（輝度 200 より上）から暗い画素（55 以下）へ移る所で、間に挟まる
//   中ほどの画素の数を数え、その中央の値を返す（画素の数）。くっきり描き直した縁は 0〜2 画素、小さい画素を 4 倍に伸ばした縁は 3 画素以上
async function sharpness(app, box) {
  const { w, h, data } = await app.pixels(box);
  const at = (x, y) => lum(data, (y * w + x) * 4);
  const widths = [];
  for (let y = 0; y < h; y++) {
    let x = 0;
    while (x < w - 1) {
      if (at(x, y) > 200 && at(x + 1, y) <= 200) {
        let k = x + 1;
        let mid = 0;
        while (k < w && at(k, y) > 55 && at(k, y) <= 200) {
          mid++;
          k++;
        }
        if (k < w && at(k, y) <= 55) widths.push(mid);
        x = k;
      } else x++;
    }
  }
  assert.ok(widths.length >= 10, `測る所に縁が無い（${widths.length} か所）`);
  widths.sort((a, b) => a - b);
  return widths[widths.length >> 1];
}

// ms の間、250ms ごとに Private を見て、いちばん大きい値
async function peak(app, ms) {
  let top = 0;
  const end = performance.now() + ms;
  while (performance.now() < end) {
    top = Math.max(top, memOf(app));
    await sleep(250);
  }
  return top;
}

async function launch() {
  const files = { '文字.md': '文字\n\n段落\n', '本文.md': `図\n\n${FILES.map((f) => `![図](図/${f})\n\n段落\n`).join('\n')}` };
  for (const f of FILES) files[`図/${f}`] = readFileSync(join(SAMPLES, f));
  const app = await App.launch({ files, prefs: { treeExts: 'svg png' } });
  await app.openMemo('文字');
  await sleep(1500);
  return app;
}

// 本文の i 番目の図を、画面に出してからダブルクリックし、拡大表示を開く
async function openLightbox(app, i) {
  const doc = await app.doc();
  const at = Buffer.byteLength(doc.slice(0, doc.indexOf(`![図](図/${FILES[i]})`)));
  const id = `#image-${at}`;
  for (let n = 0; n < 40 && !(await app.shown(id)); n++) {
    await app.scroll('#pane-l', 300);
    await sleep(100);
  }
  await app.click(id, { clicks: 2 });
  await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
  await appear(app, '#lightbox-stage');
}

// 拡大・移動して、そのたびに Private が上限に収まり、拡大した所が細かく描き直されること。
//   等倍（キー 1）で縁のくっきりさを測り、枠の真ん中を中心に Ctrl+ホイールで 4 倍を超えるまで拡大し、落ち着いてからもう一度測る。
//   小さい画素を伸ばしただけなら、くっきりさは等倍の半分より下がる（R85 の測り: 等倍 158 → 4 倍 59）
async function zoomAndPan(app, stageId, base, limit) {
  const box = await app.target(stageId);
  const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
  const patch = { x: c.x - 150, y: c.y - 100, w: 300, h: 200 };
  const check = (what) => {
    const m = memOf(app);
    assert.ok(m - base <= X(limit, 0), `${what}、Private が開く前から +${m - base} MB（上限 ${limit} MB）`);
  };
  await app.clickAt(c.x, c.y);
  await app.key('1');
  await sleep(SETTLE_MS);
  const at1 = await sharpness(app, patch);
  check('等倍にした後');
  for (let i = 0; i < 30 && (await app.state()).viewer.view.scale < 4; i++) {
    await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' });
  }
  const scale = (await app.state()).viewer.view.scale;
  assert.ok(scale >= 4, `4 倍まで拡大できない（${scale}）`);
  await sleep(SETTLE_MS);
  const at4 = await sharpness(app, patch);
  check(`${scale.toFixed(1)} 倍にした後`);
  assert.ok(at4 <= X(Math.max(2, at1), -1), `拡大した所が細かく描き直されない（縁の幅の中央: 等倍 ${at1} 画素 → ${scale.toFixed(1)} 倍 ${at4} 画素）`);
  // 押したまま動かす（左へ 600px）
  await app.mouse('down', c.x, c.y);
  for (let i = 1; i <= 20; i++) await app.mouse('move', c.x - i * 30, c.y);
  await app.mouse('up', c.x - 600, c.y);
  await sleep(SETTLE_MS);
  check('動かした後');
  const moved = await sharpness(app, patch);
  assert.ok(moved <= X(Math.max(2, at1), -1), `動かした先が細かく描き直されない（縁の幅の中央: 等倍 ${at1} 画素 → 動かした後 ${moved} 画素）`);
  // 全体表示に戻す
  await app.key('0');
  await sleep(SETTLE_MS);
  check('全体表示に戻した後');
}

test('（jade-rs）大きい SVG を画像のタブで開いても、メモリは見えている大きさで決まり、タブを閉じると戻る', async () => {
  const app = await launch();
  try {
    const base = memOf(app);
    const limit = PER_SVG_MB * FILES.length;
    let top = base;
    for (const f of FILES) {
      // ダブルクリックで、タブを残して開く（仮開きの入れ替えで閉じないように）
      await app.click(`row:file:vault/図/${f}`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
      await appear(app, '#image-tab-stage');
      top = Math.max(top, await peak(app, SETTLE_MS));
    }
    assert.ok(top - base <= X(limit, 0), `画像のタブで ${FILES.length} つ開いて、Private が +${top - base} MB（上限 ${limit} MB）`);
    for (let i = 0; i < FILES.length; i++) await app.key('Ctrl+W');
    await app.waitFor((s) => !s.viewer.view, { message: 'タブが閉じません' });
    await sleep(SETTLE_MS);
    const after = memOf(app);
    assert.ok(after - base <= X(AFTER_CLOSE_MB, 0), `タブを閉じても、Private が開く前から +${after - base} MB 残る（上限 ${AFTER_CLOSE_MB} MB）`);
  } finally {
    await app.close();
  }
});

test('（jade-rs）大きい SVG を拡大表示しても、メモリは見えている大きさで決まり、閉じると戻る', async () => {
  const app = await launch();
  try {
    await app.openMemo('本文');
    await sleep(SETTLE_MS);
    const base = memOf(app);
    for (let i = 0; i < FILES.length; i++) {
      await openLightbox(app, i);
      const top = await peak(app, SETTLE_MS);
      assert.ok(top - base <= X(PER_SVG_MB, 0), `${FILES[i]} を拡大表示して、Private が +${top - base} MB（上限 ${PER_SVG_MB} MB）`);
      await app.key('Escape');
      await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
      await sleep(SETTLE_MS);
      const after = memOf(app);
      assert.ok(after - base <= X(AFTER_CLOSE_MB, 0), `${FILES[i]} の拡大表示を閉じても、Private が開く前から +${after - base} MB 残る（上限 ${AFTER_CLOSE_MB} MB）`);
    }
  } finally {
    await app.close();
  }
});

test('（jade-rs）画像のタブで大きい SVG を拡大・移動しても、メモリが上限に収まり、見えている所が細かく描き直される', async () => {
  const app = await launch();
  try {
    const base = memOf(app);
    await app.click(`row:file:vault/図/${FILES[1]}`, { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await appear(app, '#image-tab-stage');
    await zoomAndPan(app, '#image-tab-stage', base, PER_SVG_MB);
  } finally {
    await app.close();
  }
});

test('（jade-rs）拡大表示で大きい SVG を拡大・移動しても、メモリが上限に収まり、見えている所が細かく描き直される', async () => {
  const app = await launch();
  try {
    await app.openMemo('本文');
    await sleep(SETTLE_MS);
    const base = memOf(app);
    await openLightbox(app, 1);
    await zoomAndPan(app, '#lightbox-stage', base, PER_SVG_MB);
  } finally {
    await app.close();
  }
});

// 2026-12-01（2.4.0 でのユーザーの指摘「スクロール・拡大・ドラッグでメモリが増える」）: 拡大・縮小・等倍/全体・ドラッグを
//   長くくり返しても、増え続けない。前半の 100 回と後半の 100 回の終わりの Private を比べる（漏れなら、後半も同じだけ増える）。
//   1 回ごとに 150ms 置き、細かい絵を毎回作り直させる（人の操作の合間と同じ）
const SOAK = 100;
const SOAK_GROWTH_MB = 32;
test('（jade-rs）画像のタブで大きい SVG の拡大・ドラッグを 200 回くり返しても、メモリが増え続けない', async () => {
  const app = await launch();
  try {
    const base = memOf(app);
    await app.click(`row:file:vault/図/${FILES[1]}`, { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await appear(app, '#image-tab-stage');
    const box = await app.target('#image-tab-stage');
    const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
    const op = async (i) => {
      switch (i % 4) {
        case 0: await app.key(i % 8 ? '1' : '0'); break;
        case 1: await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' }); break;
        case 2: await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: -100, mods: 'ctrl' }); break;
        default: {
          const dir = i % 8 < 4 ? 1 : -1;
          await app.mouse('down', c.x, c.y);
          for (let k = 1; k <= 4; k++) await app.mouse('move', c.x + dir * k * 120, c.y);
          await app.mouse('up', c.x + dir * 480, c.y);
        }
      }
      await sleep(150);
    };
    const half = async (from) => {
      for (let i = from; i < from + SOAK; i++) await op(i);
      await sleep(SETTLE_MS);
      return memOf(app);
    };
    const start = memOf(app);
    const first = await half(0);
    const second = await half(SOAK);
    assert.ok(second - first <= X(SOAK_GROWTH_MB, -1e9), `後半の ${SOAK} 回で Private が +${second - first} MB（前半は +${first - start} MB。上限 ${SOAK_GROWTH_MB} MB）`);
    assert.ok(second - base <= X(PER_SVG_MB, 0), `${SOAK * 2} 回の後、Private が開く前から +${second - base} MB（上限 ${PER_SVG_MB} MB）`);
  } finally {
    await app.close();
  }
});

// 押したまま動かしている間は、細かい絵を作り直さない（離してから 1 回作る）。元は、動かす手が 0.1 秒止まるたびに作り直し、
//   新しい絵と古い絵を一時に両方持った（ドラッグの間、Private が +80 MB ほど上がった。tools/bench-svg/soak-jade.mjs）
test('（jade-rs）画像のタブで大きい SVG をドラッグしている間は、細かい絵を作り直さず、離してから作る', async () => {
  const app = await launch();
  try {
    await app.click(`row:file:vault/図/${FILES[1]}`, { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await appear(app, '#image-tab-stage');
    await app.key('1');
    await sleep(SETTLE_MS);
    const box = await app.target('#image-tab-stage');
    const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
    const before = (await app.state()).svg_renders;
    await app.mouse('down', c.x, c.y);
    for (let k = 1; k <= 10; k++) {
      await app.mouse('move', c.x - k * 80, c.y);
      await sleep(200);
    }
    const held = (await app.state()).svg_renders - before;
    await app.mouse('up', c.x - 800, c.y);
    await sleep(SETTLE_MS);
    const after = (await app.state()).svg_renders - before;
    assert.equal(held, X(0, -1), `押したまま動かしている間に、細かい絵を ${held} 回作り直した`);
    assert.ok(after >= X(1, 1e9), `離した後に、細かい絵を作っていない（${after} 回）`);
  } finally {
    await app.close();
  }
});

// 2026-12-01（2.4.0、ユーザーのタスク マネージャーで 531 MB）: 画像のタブを 10 開いて使うと、見えていないタブも粗い絵
//   （400 万画素 = CPU と GPU に 16 MB ずつ）をタブを閉じるまで持ち、+426 MB になった（tools/bench-svg/peak-jade.mjs）。
//   見えていないタブの絵は、窓に収めた大きさの小さい絵に持ち替える。上限は、見えているタブ 1 つ分（PER_SVG_MB）と、
//   見えていないタブ 1 つにつき 8 MB（小さい絵は 50 万画素 = 2 MB まで。CPU と GPU と、測りの揺れ）
const MANY = 10;
const HIDDEN_TAB_MB = 8;
// 時間は、アプリの中の時計で測る。E2E の時計で、最後のタブを開いてから Private が上限に収まるまでを測ると、Private を読む
//   1 回（PowerShell と WMI。1 人で 1〜1.6 秒、E2E を並べると 2.6 秒まで）と、下の、返るのが窓が次に描くまで遅れる分まで
//   入り、main で 19〜31 秒と、2 回に 1 回落ちた（2026-12-01）。
// 見えていないタブを縮め終えるまで（最後に描かれてから）: 描かれなくなって 5 秒（svg_tiles.rs の DROP_AFTER）の後の見張り
//   （2.5 秒ごと）で描き直しを頼み、次の見張りで、描かれていなければ縮める。5 ＋ 2.5 ＋ 2.5 ＝ 10 秒と、縮める時間（1 枚
//   数十 ms）。1 人でも、E2E を 4 本並べても 9.8〜10.0 秒。見張りが混んで 1 回遅れる分（2.5 秒）を足して 13 秒
const SHRINK_WITHIN_S = 13;
// 縮めたタブの分が、Private から返るまで: Direct3D 11 は、捨てたテクスチャの領域を次に送る（Flush・Present）まで返さない
//   ので、窓が何も描かないと、縮めた分が、次に描く時（見えているタブの見張りの描き直し。7〜9 秒後）まで返らなかった
//   （vendor/gpui の directx_atlas.rs の remove で、捨てた時に送る）。
//   返る量: タブを開き終えてから縮め終えるまでに、開いたときに GPU へ送った分（160〜170 MB）と、縮めた分（9 つで 150〜170 MB）
//   が返る（実測で 300〜341 MB）。縮めた分が返らないと 160〜170 MB。下限は、その間の、タブ 1 つにつき 24 MB（216 MB）。
//   減る量は、タブを開き終えた所（full）から測る。full を読む前に縮めたタブ（開くのが 10 秒を超えるほど遅いとき）の分は
//   full に入らないので、そのタブ 1 つにつき 24 MB を下限から引く（縮めた分の実測は 1 つ 17〜19 MB なので、引きすぎる側）
//   時間は、Private を 1 回読む時間（2.6 秒まで）を見て 3 秒。
//   縮めたことは状態（image-paint.svg_shrinks）で見る。命令（app.area）は返す前に窓の全部を描き直させるので、待つ間に
//   使うと、描かない窓で起きる遅れが E2E では起きなくなる
const RETURNED_PER_TAB_MB = 24;
const RELEASE_WITHIN_S = 3;
test('（jade-rs）大きい SVG の画像のタブを 10 開いても、見えていないタブの分は小さく、タブの数に比例して増えない', async () => {
  const files = { '文字.md': '文字\n' };
  for (let i = 0; i < MANY; i++) files[`図/f${i}.svg`] = readFileSync(join(SAMPLES, FILES[1]));
  const app = await App.launch({ files, prefs: { treeExts: 'svg png' } });
  try {
    await app.openMemo('文字');
    await sleep(1500);
    const base = memOf(app);
    const atlas0 = (await app.state()).atlas_textures[1];
    for (let i = 0; i < MANY; i++) {
      await app.click(`row:file:vault/図/f${i}.svg`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view?.in_tab && s.viewer.view.path?.endsWith(`f${i}.svg`), { message: `f${i}.svg の画像のタブが開きません` });
      await appear(app, '#image-tab-stage');
    }
    const full = memOf(app);
    // full を読み終えるまでに縮めたタブ（その分は full から抜けている）
    const early = (await app.state())['image-paint'].svg_shrinks.length;
    const returned = RETURNED_PER_TAB_MB * (MANY - 1 - early);
    // 全部が full より先に縮むと、減る量を確かめられない（下限が 0 になり、空のまま通る）。そうなるのは、10 のタブを開くのに
    //   10 秒（縮めるまでの時間）を超えたときで、それ自体が遅すぎるので落とす
    assert.ok(early < X(MANY - 1, 0), `タブを開き終える前に、見えていないタブが ${early} つとも縮んだ（開くのに 10 秒を超えた）。返る量を確かめられない`);
    // 見えていないタブ（MANY - 1）の絵を、小さい絵に持ち替え終えるまで待つ（E2E を並べて回すと遅れるので、40 秒まで）
    let shrinks = [];
    for (let t = 0; t < 40_000 && shrinks.length < MANY - 1; t += 500) {
      await sleep(500);
      shrinks = (await app.state())['image-paint'].svg_shrinks;
    }
    assert.equal(shrinks.length, X(MANY - 1, -1), `画像のタブを ${MANY} 開いて 40 秒まで待っても、見えていないタブを縮めたのは ${shrinks.length} つ`);
    // [図の番号, 最後に描いた, 描き直しを頼んだ, 縮め始め, 持ち替え終わり]（マイクロ秒）
    const slowest = Math.max(...shrinks.map(([, drawn, , , end]) => (end - drawn) / 1e6));
    assert.ok(slowest <= X(SHRINK_WITHIN_S, -1), `見えていないタブを、描かれなくなってから縮め終えるまで ${slowest.toFixed(1)} 秒かかった（上限 ${SHRINK_WITHIN_S} 秒）`);
    const t0 = performance.now();
    let after = memOf(app);
    while (full - after < returned && performance.now() - t0 < RELEASE_WITHIN_S * 1000) {
      await sleep(250);
      after = memOf(app);
    }
    assert.ok(full - after >= X(returned, 1e9), `見えていないタブを縮め終えて ${RELEASE_WITHIN_S} 秒で、Private が ${full - after} MB しか減らない（${returned} MB 以上。開き終える前に縮めたタブ ${early} つを除く）`);
    const limit = PER_SVG_MB + HIDDEN_TAB_MB * (MANY - 1);
    assert.ok(after - base <= X(limit, 0), `見えていないタブを縮め終えた後、Private が +${after - base} MB（上限 ${limit} MB）`);
    // GPU のテクスチャ: 見えているタブ 1 つ分だけ。粗い絵（400 万画素 = 16 MB まで）＋細かい絵（窓 1280×800 の枠に余白を
    //   付けた所。約 230 万画素 = 9 MB）＋字・アイコン（数 MB）で約 30 MB に、揺れを足して 48 MB。見えていないタブ 9 つの
    //   小さい絵は描かないので GPU に送らない（0 MB）。粗い絵を 1 つでも持ち続けると 16 MB 増え、9 つなら 144 MB（直す前は 175 MB）
    const atlas = ((await app.state()).atlas_textures[1] - atlas0) / 1048576;
    assert.ok(atlas <= X(48, -1e9), `画像のタブを ${MANY} 開いて待った後、GPU のテクスチャが +${Math.round(atlas)} MB（上限 48 MB）`);
  } finally {
    await app.close();
  }
});

// 見えているタブを眺めている間（何も操作せず、窓が描き直さない間）は、絵を捨てない。窓は何も変わらなければ描き直さないので、
//   「しばらく描かれていない」だけで見えていないとみなすと、眺めている図の細かい絵を捨て、次に描いたとき（マウスを動かした
//   など）に、作り直す間ぼやけた（00a6ee7b・21ebc0d8）
test('（jade-rs）見えている画像のタブを何もせずに眺めている間は、細かい絵を捨てず、描き直しても作り直さない', async () => {
  const app = await launch();
  try {
    await app.click(`row:file:vault/図/${FILES[1]}`, { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await appear(app, '#image-tab-stage');
    await app.key('1');
    await sleep(SETTLE_MS);
    const before = (await app.state()).svg_renders;
    // 何もせずに置く（見えていないタブの絵を捨てるまでの間より長く）
    await sleep(14_000);
    const [w, h] = (await app.state()).viewport;
    await app.resize(w, h + 8);
    await app.resize(w, h);
    await sleep(SETTLE_MS);
    const made = (await app.state()).svg_renders - before;
    assert.equal(made, X(0, -1), `眺めていただけなのに、描き直したときに絵を ${made} 回作り直した（捨てていた）`);
  } finally {
    await app.close();
  }
});

// 2026-12-01: 写真（4000×3000 の PNG）の画像のタブも、元の大きさ（CPU 48 MB＋GPU 約 46 MB）をタブを閉じるまで持ち、
//   10 タブで +1,075 MB だった（peak-jade.mjs の photos）。見えていないタブの写真は、窓に収めた大きさに縮めて持つ。
//   上限は、見えているタブ 1 つ分（120 MB）と、見えていないタブ 1 つにつき 24 MB（小さい絵は 100 万画素 = 4 MB まで。ほかに
//   タブ 1 つにつき 13〜17 MB が残り、持ち主は突き止めていない。解くときの一時の領域をアロケータが返さない分と見る）。
//   見えていないと決めるのは、描かれなくなって 5 秒の後に描き直しを頼み、次の見張り（2.5 秒ごと）でも描かれていないとき
//   なので、最後のタブを開いてから 16 秒置く
const HIDDEN_PHOTO_MB = 24;
const PHOTOS = 6;
const PHOTO_VISIBLE_MB = 120;
test('（jade-rs）大きい写真の画像のタブを 6 開いても、見えていないタブの分は小さく、タブの数に比例して増えない', async () => {
  const files = { '文字.md': '文字\n' };
  for (let i = 0; i < PHOTOS; i++) files[`写真/p${i}.png`] = png(30 + i, 4000, 3000);
  const app = await App.launch({ files, prefs: { treeExts: 'svg png' } });
  try {
    await app.openMemo('文字');
    await sleep(1500);
    const base = memOf(app);
    const atlas0 = (await app.state()).atlas_textures[1];
    for (let i = 0; i < PHOTOS; i++) {
      await app.click(`row:file:vault/写真/p${i}.png`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view?.in_tab && s.viewer.view.path?.endsWith(`p${i}.png`), { message: `p${i}.png の画像のタブが開きません` });
      await sleep(300);
    }
    // 見えていないタブを縮め終えるまで待つ（4 秒ごとに見て、30 秒まで）
    const limit = PHOTO_VISIBLE_MB + HIDDEN_PHOTO_MB * (PHOTOS - 1);
    let after = memOf(app);
    const seen = [after - base];
    for (let t = 0; t < 30_000 && after - base > limit; t += 4000) {
      await sleep(4000);
      after = memOf(app);
      seen.push(after - base);
    }
    console.log(`写真のタブ ${PHOTOS}: Private の増え ${seen.join(' → ')} MB`);
    const atlas = (await app.state()).atlas_textures;
    assert.ok(after - base <= X(limit, 0), `写真の画像のタブを ${PHOTOS} 開いて 30 秒まで待っても、Private が +${after - base} MB（上限 ${limit} MB。アトラス ${atlas[0]} 枚 ${Math.round(atlas[1] / 1048576)} MB）`);
    // GPU のテクスチャ: 見えているタブ 1 つ分だけ。写真 1 枚（4000×3000 = 約 46 MB）＋字・アイコン（数 MB）に揺れを足して
    //   64 MB。見えていないタブ 5 つの小さい絵は描かないので GPU に送らない（0 MB）。元の大きさを 1 枚でも持ち続けると
    //   約 46 MB 増えて超える
    const grown = (atlas[1] - atlas0) / 1048576;
    assert.ok(grown <= X(64, -1e9), `写真の画像のタブを ${PHOTOS} 開いて 30 秒まで待っても、GPU のテクスチャが +${Math.round(grown)} MB（上限 64 MB）`);
  } finally {
    await app.close();
  }
});

// 写真のタブも、眺めている間（何も操作せず、窓が描き直さない間）は縮めない。等倍では、元の画素（4000 幅で解いた物）を描く
//   （縮めた絵を伸ばしたままにしない）。SVG で起きた形（00a6ee7b・21ebc0d8）を写真でも止める
test('（jade-rs）見えている写真のタブを等倍で眺めている間は、元の大きさのまま持ち、描き直しても縮めた絵にならない', async () => {
  const app = await App.launch({ files: { '文字.md': '文字\n', '写真/p.png': png(60, 4000, 3000) }, prefs: { treeExts: 'svg png' } });
  try {
    await app.openMemo('文字');
    await app.click('row:file:vault/写真/p.png', { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await app.key('1');
    const full = async () => ((await app.state()).viewer.scaled_sizes ?? []).find(([n]) => n === 'p.png')?.[1];
    await app.waitFor(async () => (await full()) === 4000, { timeout: 10_000, message: '等倍で、元の 4000 幅で解いていない' });
    await sleep(14_000);
    const [w, h] = (await app.state()).viewport;
    await app.resize(w, h + 8);
    await app.resize(w, h);
    const now = await full();
    assert.equal(now, X(4000, -1), `眺めていただけなのに、写真を ${now} 幅に縮めていた`);
  } finally {
    await app.close();
  }
});

// R127: 本文の写真を拡大表示で開くと、元の大きさで解いた物（4000×3000 で CPU 48 MB＋GPU 約 46 MB）を本文の編集欄の
//   入れ物に入れ、閉じてもメモのタブを閉じるまで持った（5 枚を 1 枚ずつ開いて閉じると +827 MB）。閉じたら捨てる。
//   閉じた後も、解くときの一時の領域（PNG を解いた RGB・RGBA の画素など）を返さずに +160〜210 MB 残るが、15 回開いて
//   閉じても増えない（直した後の実測。アロケータ・ドライバーが持つ分と見る）。上限は 240 MB（開いている間の最大は +254 MB）で、
//   元の +827 MB（5 枚の元の大きさ）と分ける。5 枚をもう 1 回り開いて閉じても、増えは 64 MB まで（枚数・回数に比例しない）
const LIGHTBOX_PHOTO_MB = 240;
const LIGHTBOX_ROUND_MB = 64;
const LIGHTBOX_ATLAS_MB = 24;
test('（jade-rs）本文の大きい写真を拡大表示で 1 枚ずつ開いて閉じても、閉じた写真の元の大きさを持ち続けない', async () => {
  const n = 5;
  const body = '写真\n\n' + Array.from({ length: n }, (_, i) => `![写真](写真/p${i}.png)\n\n段落\n`).join('\n');
  const files = { '本文.md': body };
  for (let i = 0; i < n; i++) files[`写真/p${i}.png`] = png(80 + i, 4000, 3000);
  const app = await App.launch({ files });
  try {
    await app.openMemo('本文');
    // 本文の写真（描く幅で解く物）を、みな解かせてから測り始める（拡大表示の分だけを見る）
    for (let k = 0; k < 10; k++) {
      await app.scroll('#pane-l', 600);
      await sleep(200);
    }
    for (let k = 0; k < 10; k++) await app.scroll('#pane-l', -600);
    await sleep(SETTLE_MS);
    const base = memOf(app);
    const atlas0 = (await app.state()).atlas_textures[1];
    const doc = await app.doc();
    const round = async () => {
      for (let k = 0; k < 10; k++) await app.scroll('#pane-l', -600);
      for (let i = 0; i < n; i++) {
        const at = Buffer.byteLength(doc.slice(0, doc.indexOf(`![写真](写真/p${i}.png)`)));
        for (let k = 0; k < 40 && !(await app.shown(`#image-${at}`)); k++) {
          await app.scroll('#pane-l', 300);
          await sleep(100);
        }
        await app.click(`#image-${at}`, { clicks: 2 });
        await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
        await sleep(1500);
        await app.key('Escape');
        await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
        await sleep(1000);
      }
      await sleep(SETTLE_MS);
      return memOf(app) - base;
    };
    const first = await round();
    const second = await round();
    assert.ok(second <= X(LIGHTBOX_PHOTO_MB, 0), `写真を拡大表示で ${n} 枚ずつ 2 回り開いて閉じた後、Private が +${second} MB（上限 ${LIGHTBOX_PHOTO_MB} MB。1 回り目の後は +${first} MB）`);
    assert.ok(second - first <= X(LIGHTBOX_ROUND_MB, -1e9), `2 回り目で Private が +${second - first} MB 増えた（上限 ${LIGHTBOX_ROUND_MB} MB）`);
    // GPU のテクスチャ: 閉じた後は、本文の写真の分（始めに測った atlas0。描く幅 1024 の物が 5 枚）だけに戻るので、増えは 0 の
    //   はず。揺れ（字・アイコンの割り当ての足し）を見て 24 MB まで。元の大きさ 1 枚（4000×3000 = 約 46 MB）を持ち続けても
    //   落ちる（Private の上限だけでは、1〜2 枚の持ち続けを通してしまう）
    const atlas = ((await app.state()).atlas_textures[1] - atlas0) / 1048576;
    assert.ok(atlas <= X(LIGHTBOX_ATLAS_MB, -1e9), `拡大表示を閉じた後も、GPU のテクスチャが始めより +${Math.round(atlas)} MB 多い（上限 ${LIGHTBOX_ATLAS_MB} MB）`);
  } finally {
    await app.close();
  }
});

// 同時に解く数は、編集欄ごとに 2 つまで（scaled_images.rs の MAX_DECODES）。4000×3000 の写真は解く間に元の大きさ
//   （RGB 36 MB＋RGBA 48 MB）を作るので、写真 10 枚のメモを開くと、いくつも同時に解いて Rust の持ちが 606 MB の山になった
//   （機能 alloc-count で測った）。Private を細かく測る形は、1 回の測りが数百 ms で山を取りこぼすので使わず、入れ物が
//   数えた「同時に解いた数の最大」（状態の viewer.decode_peak）を見る。窓を縦に長くして、一度に何枚も見える形で開き、流す
test('（jade-rs）写真の多いメモを開いて流しても、同時に解く写真は 2 つまで', async () => {
  const n = 10;
  const body = '写真\n\n' + Array.from({ length: n }, (_, i) => `![写真](写真/p${i}.png)\n\n段落\n`).join('\n');
  const files = { '文字.md': '文字\n', '本文.md': body };
  for (let i = 0; i < n; i++) files[`写真/p${i}.png`] = png(110 + i, 4000, 3000);
  const app = await App.launch({ files });
  try {
    await app.resize(1280, 2400);
    await app.openMemo('本文');
    await sleep(SETTLE_MS);
    for (let k = 0; k < 10; k++) {
      await app.scroll('#pane-l', 800);
      await sleep(150);
    }
    await sleep(SETTLE_MS);
    const s = await app.state();
    const decoded = (s.viewer.scaled_sizes ?? []).length;
    assert.ok(decoded >= 3, `写真を解いていない（${decoded} 枚）`);
    assert.ok(s.viewer.decode_peak <= X(2, 0), `同時に ${s.viewer.decode_peak} 枚を解いた（上限 2）`);
  } finally {
    await app.close();
  }
});

// 本文の写真は、描く幅に縮めながら解き、元の大きさの画素を作らない（R146）。4000×3000 の PNG を元の大きさで解くと RGB だけで
//   36 MB、縮める途中の入れ物（元の幅 × 縮めた高さの f32）でさらに約 49 MB を作り、写真の多いメモを開くと、2 つずつ解いても
//   Rust の持ちの山が 183 MB になった。解くときに作った画素の入れ物の最大（状態の viewer.decode_buffer_peak_kb）を見る。
//   上限 8 MB は、縮めた後の絵（描く幅 1024 前後 × 768 = 約 3 MB）と、行ごとの入れ物（数十 KB）に余裕を足した数
test('（jade-rs）本文の大きい PNG の写真は、元の大きさの画素を作らずに、描く幅に縮めながら解く', async () => {
  const files = { '文字.md': '文字\n', '本文.md': '写真\n\n![写真](写真/p.png)\n\n段落\n', '写真/p.png': png(120, 4000, 3000) };
  const app = await App.launch({ files });
  try {
    await app.openMemo('本文');
    await app.waitFor((s) => (s.viewer.scaled_sizes ?? []).length > 0, { timeout: 10_000, message: '写真を解いていない' });
    const s = await app.state();
    const [, w] = s.viewer.scaled_sizes[0];
    assert.ok(w < 2000, `描く幅に縮めていない（${w}）`);
    assert.ok(s.viewer.decode_buffer_peak_kb <= X(8 * 1024, -1), `解くときに ${Math.round(s.viewer.decode_buffer_peak_kb / 1024)} MB の画素の入れ物を作った（上限 8 MB）`);
  } finally {
    await app.close();
  }
});
