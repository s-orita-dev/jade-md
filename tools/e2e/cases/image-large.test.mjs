// jade-rs だけのケース: 大きい画像（1 辺が GPU のテクスチャの上限 16384 を超える物）を、画像のタブ・本文・拡大表示で開く。
//   Electron 版は、どれも出る（Chromium が縮めて描く）。jade-rs は、SVG を図の 2 倍の画素にする（vendor/gpui の img.rs）ので、
//   図の 1 辺が 8192 を超えると上限を超え、出ないうえに、描くたびに GPU のテクスチャを作って捨てず、メモリが増え続けて落ちた
//   （tools/bench-svg の測り。2026-11-30）。
//   確かめること: (a) 図が出る（描いた枠と画素がある）、(b) 開いたまま 20 回描き直させ、2 秒置いても、Private が
//   起動の直後 + 600 MB より下、(c) アプリが落ちない。
//   重いので、1 つのケースで 1 回だけ起動し、開き方ごとに別のケースにする（1 つが落ちても、ほかを見られるように）
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, App, X, REPO, processMemory } from '../lib.mjs';
import { png } from '../../bench-image-lib.mjs';

const SAMPLES = join(REPO, 'tools', 'bench-svg', 'samples');
const TEXT = Array.from({ length: 20 }, (_, i) => `段落 ${i} の文です。`).join('\n\n') + '\n';
// 開いた後に描き直させる回数と、その後に置いておく時間と、増えてよいメモリ
const REDRAWS = 20;
const HOLD_MS = 2_000;
const MEM_LIMIT_MB = 600;
const APPEAR_TIMEOUT = 20_000;

// 見本: [名前, ファイル名, 中身を作る関数]
const SAMPLE_LIST = [
  ['横 12000 の SVG', 'wide-12000x400.svg', () => readFileSync(join(SAMPLES, 'wide-12000x400.svg'))],
  ['縦 12000 の SVG', 'tall-400x12000.svg', () => readFileSync(join(SAMPLES, 'tall-400x12000.svg'))],
  ['横 30000 の SVG', 'wide-30000x600.svg', () => readFileSync(join(SAMPLES, 'wide-30000x600.svg'))],
  ['縦 30000 の SVG', 'tall-600x30000.svg', () => readFileSync(join(SAMPLES, 'tall-600x30000.svg'))],
  ['viewBox だけの SVG（12000×400）', 'viewbox-only-12000x400.svg', () => readFileSync(join(SAMPLES, 'viewbox-only-12000x400.svg'))],
  ['縦 20000 の PNG（画面の写し）', 'shot-1200x20000.png', () => png(3, 1200, 20000)],
  ['縦 40000 の PNG（画面の写し）', 'shot-1200x40000.png', () => png(5, 1200, 40000)],
];

const memOf = (app) => processMemory(app.proc.pid).priv;
const alive = (app) => app.exited === null && !app.crashed();

// 枠 box の画素に、違う色が 3 つ以上あるか（地だけでなく、図が描かれている）
async function hasDrawing(app, box) {
  const p = await app.pixels(box);
  const colors = new Set();
  for (let i = 0; i + 3 < p.data.length; i += 4 * 7) {
    colors.add((p.data[i] << 16) | (p.data[i + 1] << 8) | p.data[i + 2]);
    if (colors.size >= 3) return true;
  }
  return false;
}

// 2 つの枠の重なり（無ければ null）
function clip(a, b) {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const r = Math.min(a.x + a.w, b.x + b.w);
  const btm = Math.min(a.y + a.h, b.y + b.h);
  return r - x >= 2 && btm - y >= 2 ? { x, y, w: r - x, h: btm - y } : null;
}

// 枠 target に、図の絵が描かれるまで待つ。viewer なら、拡大表示・画像のタブの画像の幅（状態の viewer.view.w）と同じ幅の絵だけを見る
//   （拡大表示の枠には、下の本文の画像も重なるため）。待つ間に落ちた・メモリが上限を超えたら、そこで落とす
async function appear(app, target, base, { viewer = false } = {}) {
  const t0 = performance.now();
  let lastMem = 0;
  for (;;) {
    assert.ok(alive(app), `アプリが落ちた（終了コード ${app.exited}）`);
    if (performance.now() - lastMem > 1000) {
      lastMem = performance.now();
      const m = memOf(app);
      assert.ok(m < base + MEM_LIMIT_MB, `図が出る前に、Private が ${m - base} MB 増えた（上限 ${MEM_LIMIT_MB} MB）`);
    }
    const stage = await app.target(target);
    const p = await app.painted(target);
    const v = viewer ? (await app.state()).viewer.view : null;
    for (const img of p.images) {
      const [x, y, w, h] = img.bounds;
      // 幅・高さとも 2%（2px より小さければ 2px）の違いまでは同じと見る。細長い図は、GPUI が画像の枠の高さを
      //   画面の画素にそろえ、縦横比を保って縮めるので、幅が数 px 狭く描かれる（678.4 → 672.8。直す前からの丸め）
      const near = (a, b) => Math.abs(a - b) <= Math.max(2, b * 0.02);
      if (viewer && !(v && near(w, v.w) && near(h, v.h))) continue;
      const box = clip({ x, y, w, h }, stage);
      if (box && (await hasDrawing(app, box))) return;
    }
    assert.ok(performance.now() - t0 < APPEAR_TIMEOUT, `図が出ません（${APPEAR_TIMEOUT}ms）`);
    await new Promise((r) => setTimeout(r, 100));
  }
}

// 開いたまま REDRAWS 回描き直させ（窓の高さを変える）、HOLD_MS 置いて、メモリが上限より下で、落ちていないこと。
//   元の不具合は、描くたびに画像 1 枚分（64〜80 MB）ずつ増えたので、時間ではなく描いた回数で見る（20 回で 1.2 GB を超える）。
//   何もしなければ描き直さないので、描いた回数が進んだことも見る。高さだけを変えるのは、幅を変えると文が折り返し直され、
//   新しい位置の字が増えるため（holdFailures と同じ 2 つの高さを使う）
async function hold(app, base) {
  let max = 0;
  const checkMem = () => {
    assert.ok(alive(app), `開いたまま置いている間に、アプリが落ちた（終了コード ${app.exited}）`);
    max = Math.max(max, memOf(app));
    assert.ok(max < base + X(MEM_LIMIT_MB, 0), `開いたまま置いている間に、Private が ${max - base} MB 増えた（上限 ${MEM_LIMIT_MB} MB）`);
  };
  const s0 = await app.state();
  const [w, h] = s0.viewport;
  for (let i = 1; i <= REDRAWS; i++) {
    await app.resize(w, h + (i % 2) * 8);
    if (i % 5 === 0) checkMem();
  }
  const s1 = await app.state();
  assert.ok(s1.frames - s0.frames >= X(REDRAWS, 1e9), `描き直していない（描いた回数 ${s1.frames - s0.frames}）`);
  await new Promise((r) => setTimeout(r, HOLD_MS));
  checkMem();
}

async function launch(file, make, env = {}) {
  const app = await App.launch({
    files: { '文字.md': TEXT, '本文.md': `本文の図\n\n![図](図/${file})\n\n${TEXT}`, [`図/${file}`]: make() },
    prefs: { treeExts: 'svg png' },
    env,
  });
  await app.openMemo('文字');
  await new Promise((r) => setTimeout(r, 500));
  return { app, base: memOf(app) };
}

for (const [label, file, make] of SAMPLE_LIST) {
  test(`（jade-rs）${label}を画像のタブで開くと出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make);
    try {
      await app.click(`row:file:vault/図/${file}`);
      await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
      await appear(app, '#image-tab-stage', base, { viewer: true });
      await hold(app, base);
    } finally {
      await app.close();
    }
  });

  test(`（jade-rs）${label}を本文に貼ったメモを開くと出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make);
    try {
      await app.openMemo('本文');
      await appear(app, '#pane-l', base);
      await hold(app, base);
    } finally {
      await app.close();
    }
  });

  test(`（jade-rs）${label}を本文から拡大表示すると出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make);
    try {
      await app.openMemo('本文');
      const doc = await app.doc();
      const id = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
      await app.click(id, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
      await appear(app, '#lightbox-stage', base, { viewer: true });
      await hold(app, base);
    } finally {
      await app.close();
    }
  });
}

// ---- テクスチャの上限が 16384 より小さい装置（Direct3D の機能の水準 10_x は 8192）----
// 上限は装置から決める（vendor/gpui の assets.rs の max_image_side）。E2E では JADE_E2E_MAX_TEXTURE_SIDE で小さく見せかける。
//   確かめること: 上限を超え 16384 以下の図も、上限に収まるよう縮めて画素にし（SVG を画素にした記録・縮めて解いた幅）、出て、
//   メモリが増え続けず、落ちない。元は上限を 16384 の決め打ちにしていたので、10_x の装置ではテクスチャを作れず、図が出なかった
const SMALL_SIDE = 4096;
const SMALL_ENV = { JADE_E2E_MAX_TEXTURE_SIDE: String(SMALL_SIDE) };

// 横 w・縦 h の SVG（色の違う縦の帯を並べる）
function stripes(w, h) {
  const bands = Array.from({ length: Math.ceil(w / 200) }, (_, i) =>
    `<rect x="${i * 200}" y="0" width="200" height="${h}" fill="#${((i * 0x3a5f17) & 0xffffff).toString(16).padStart(6, '0')}"/>`,
  ).join('');
  return Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${bands}</svg>`);
}

// 図の SVG を画素にした大きさが、上限に収まっていること（アイコンは小さいので、1 辺が 1000 より大きい物だけを見る）
async function svgFits(app) {
  const big = (await app.area('image-paint', 'svg_renders')).filter((r) => r.ok && Math.max(r.w, r.h) > 1000);
  assert.ok(big.length > 0, '図の SVG を画素にしていない');
  for (const r of big) {
    assert.ok(Math.max(r.w, r.h) <= X(SMALL_SIDE, 1000), `SVG を ${r.w}×${r.h} の画素にした（上限 ${SMALL_SIDE}）`);
  }
}

// 写しの PNG（横 1200・縦 6000）を、上限に収まる大きさに縮めて解いたこと（状態の viewer.scaled_sizes。実際に解いた画素）。
//   full なら、元の大きさで描く所（画像のタブ・拡大表示）なので、上限いっぱいの 819×4095 に縮めて解いたことを見る
//   （本文は描く幅で解くので、それより小さい。本文の分だけを見て通らないように）
function pngFits(file, full) {
  return async (app) => {
    const sizes = (await app.state()).viewer.scaled_sizes ?? [];
    const mine = sizes.filter(([name]) => name === file);
    assert.ok(mine.length > 0, `${file} を縮めて解いていない（縮めて解いた物: ${JSON.stringify(sizes)}）`);
    for (const [, w, h] of mine) {
      assert.ok(Math.max(w, h) <= X(SMALL_SIDE, 100), `${file} を ${w}×${h} で解いた（上限 ${SMALL_SIDE}）`);
    }
    if (full) {
      assert.ok(mine.some(([, w, h]) => w === 819 && h === 4095), `${file} を上限いっぱいの 819×4095 で解いていない（${JSON.stringify(mine)}）`);
    }
  };
}

const PNG_FILE = 'shot-1200x6000.png';
// [名前, ファイル名, 中身を作る関数, 元の大きさで描く所の確かめ, 本文の確かめ]
const SMALL_LIST = [
  ['横 6000 の SVG', 'wide-6000x300.svg', () => stripes(6000, 300), svgFits, svgFits],
  ['縦 6000 の PNG（画面の写し）', PNG_FILE, () => png(7, 1200, 6000), pngFits(PNG_FILE, true), pngFits(PNG_FILE, false)],
];

for (const [label, file, make, fitsFull, fitsBody] of SMALL_LIST) {
  test(`（jade-rs）テクスチャの上限が ${SMALL_SIDE} の装置で、${label}を画像のタブで開くと、縮めて出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make, SMALL_ENV);
    try {
      await app.click(`row:file:vault/図/${file}`);
      await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
      await appear(app, '#image-tab-stage', base, { viewer: true });
      await fitsFull(app);
      await hold(app, base);
    } finally {
      await app.close();
    }
  });

  test(`（jade-rs）テクスチャの上限が ${SMALL_SIDE} の装置で、${label}を本文に貼ったメモを開くと、縮めて出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make, SMALL_ENV);
    try {
      await app.openMemo('本文');
      await appear(app, '#pane-l', base);
      await fitsBody(app);
      await hold(app, base);
    } finally {
      await app.close();
    }
  });

  test(`（jade-rs）テクスチャの上限が ${SMALL_SIDE} の装置で、${label}を本文から拡大表示すると、縮めて出て、メモリが増え続けず、落ちない`, async () => {
    const { app, base } = await launch(file, make, SMALL_ENV);
    try {
      await app.openMemo('本文');
      const doc = await app.doc();
      const id = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
      await app.click(id, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
      await appear(app, '#lightbox-stage', base, { viewer: true });
      await fitsFull(app);
      await hold(app, base);
    } finally {
      await app.close();
    }
  });
}

// ---- テクスチャの割り当てに失敗したとき（GPU のメモリが足りない・装置の上限を読み違えた、など）----
// E2E では JADE_E2E_FAIL_TEXTURE_ABOVE（1 辺の画素）で、それより大きいテクスチャを作るのに失敗させる（vendor/gpui の
//   directx_atlas.rs）。状態の atlas_failures は、アトラスに入れるのに失敗した回数（vendor/gpui の e2e.rs）。
//   確かめること: 失敗した物は覚えて、次のコマからは作り直さない（失敗の数が増え続けない）。字の割り当てに失敗しても落ちない
//   （元は、字の割り当ての結果を expect していた）

// 失敗が起きていること、続けて描き直させても（hold。窓の高さを変える）、失敗した物を作り直さず、落ちていないこと
async function holdFailures(app, base) {
  // 初めの描画が済むまで（失敗の数が 1 秒変わらなくなるまで）待つ。重いときは、開いた後に初めて描く字があり、
  //   その字の失敗（作り直しではない）が後から足される（全部を同時に回したとき、17 回）
  let s0 = await app.state();
  for (let i = 0; i < 10; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    assert.ok(alive(app), `アプリが落ちた（終了コード ${app.exited}）`);
    const s = await app.state();
    const settled = s.atlas_failures === s0.atlas_failures;
    s0 = s;
    if (settled) break;
  }
  assert.ok(s0.atlas_failures >= 1, `割り当ての失敗を起こせていない（atlas_failures: ${s0.atlas_failures}）`);
  const [w, h] = s0.viewport;
  // 2 つの高さで 1 回ずつ描かせてから数え始める（高さを変えて初めて描く字があり、その字の失敗は作り直しではない。
  //   全部を同時に回したとき、17 回足された）。同じ物を作り直すなら、この後の描き直しのたびに増える
  for (const dh of [8, 0]) {
    await app.resize(w, h + dh);
    await new Promise((r) => setTimeout(r, 500));
  }
  await hold(app, base);
  const s1 = await app.state();
  // 失敗の数（atlas_failures）は、重いときに後から初めて描く字でも増えるので、作り直したかは「同じ物で失敗し直した回数」で見る
  assert.equal(s1.atlas_repeat_failures, X(0, 1), `割り当てに失敗した物を、${s1.atlas_repeat_failures} 回作り直して失敗した`);
  // 失敗した物は、2 秒ごとに試し直す（directx_atlas.rs の RETRY_FAILED_AFTER）。描くたびに試し直すなら、20 回描き直す間に
  //   1 つにつき 20 回を超える。置いている時間（数秒）の分だけ試すので、1 つにつき 5 回までを許す
  const retries = s1.atlas_retries - s0.atlas_retries;
  assert.ok(retries <= X(5 * s1.atlas_failures, -1), `割り当てに失敗した ${s1.atlas_failures} 個を、${retries} 回試し直した（描くたびに試し直している）`);
}

// 失敗が止んだ（GPU のメモリに空きができた、など）後、描き直させているうちに、check が通る（出直す）こと。
//   割り当ての失敗は一時の物でありうるので、覚えた失敗も、しばらく後にもう一度試す（directx_atlas.rs）。
//   元は窓を閉じるまで試し直さず、字は二度と出なかった（字には remove が来ないため）
const RECOVER_TIMEOUT = 10_000;
async function recovers(app, check, what) {
  await app.area('image-paint', 'fail_textures_above', { side: 0 });
  const [w, h] = (await app.state()).viewport;
  const t0 = performance.now();
  for (let i = 1; ; i++) {
    await app.resize(w, h + (i % 2) * 8);
    if (await check()) return;
    assert.ok(alive(app), `アプリが落ちた（終了コード ${app.exited}）`);
    assert.ok(performance.now() - t0 < X(RECOVER_TIMEOUT, 0), `割り当ての失敗が止んでも、${what}が出直さない（${RECOVER_TIMEOUT}ms）`);
    await new Promise((r) => setTimeout(r, 200));
  }
}

// 枠 target に描いた画像のどれかに、図の絵があるか
async function drawnIn(app, target) {
  const stage = await app.target(target);
  for (const img of (await app.painted(target)).images) {
    const [x, y, w, h] = img.bounds;
    const box = clip({ x, y, w, h }, stage);
    if (box && (await hasDrawing(app, box))) return true;
  }
  return false;
}

test('（jade-rs）画像のテクスチャの割り当てに失敗すると、次のコマからは作り直さず、落ちない。失敗が止むと出直す', async () => {
  // 横 6000 の SVG は、2 倍の 12000×600 の画素にする（上限 16384 には収まる）。8192 より大きいテクスチャを作るのに失敗させる
  //   （機能の水準 10_x の装置の上限を、16384 と読み違えたときと同じ）
  const file = 'wide-6000x300.svg';
  const { app, base } = await launch(file, () => stripes(6000, 300), { JADE_E2E_FAIL_TEXTURE_ABOVE: '8192' });
  try {
    await app.click(`row:file:vault/図/${file}`);
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await holdFailures(app, base);
    assert.equal(await drawnIn(app, '#image-tab-stage'), X(false, true), '割り当てに失敗させているのに、図が出た');
    await recovers(app, () => drawnIn(app, '#image-tab-stage'), '図');
  } finally {
    await app.close();
  }
});

test('（jade-rs）割り当てに失敗した画像を試し直すときに、画素にするのにも失敗すると、描くたびには試し直さない', async () => {
  // 割り当てに失敗するほどメモリが足りないときは、画素にし直す（大きい SVG を画素にする）のも失敗しうる。
  //   元は、試し直しで画素にするのに失敗すると、失敗の記録（時刻）を書き直さずに抜け、次のコマからは描くたびに試し直した
  //   （毎コマ大きい SVG を画素にし直す）
  const file = 'wide-6000x300.svg';
  const { app } = await launch(file, () => stripes(6000, 300), { JADE_E2E_FAIL_TEXTURE_ABOVE: '8192' });
  try {
    await app.click(`row:file:vault/図/${file}`);
    await app.waitFor((s) => s.viewer.view?.in_tab && s.atlas_failures >= 1, { message: '割り当ての失敗を起こせていない' });
    await app.area('image-paint', 'fail_retry_builds', { on: true });
    // 試し直すまで（2 秒。directx_atlas.rs の RETRY_FAILED_AFTER）待ち、1 回試し直させてから数える
    const [w, h] = (await app.state()).viewport;
    await new Promise((r) => setTimeout(r, 2500));
    await app.resize(w, h + 8);
    await app.resize(w, h);
    const s0 = await app.state();
    assert.ok(s0.atlas_retries >= 1, `試し直していない（atlas_retries: ${s0.atlas_retries}）`);
    const t0 = performance.now();
    for (let i = 1; i <= REDRAWS; i++) await app.resize(w, h + (i % 2) * 8);
    const elapsed = performance.now() - t0;
    const s1 = await app.state();
    assert.ok(alive(app), `アプリが落ちた（終了コード ${app.exited}）`);
    assert.ok(s1.frames - s0.frames >= REDRAWS, `描き直していない（描いた回数 ${s1.frames - s0.frames}）`);
    // 2 秒ごとの試し直しは、描き直した時間の分だけ（20 回描き直す間は 1 秒ほどで、多くて 1 回）。描くたびに試し直すなら 20 回
    const retries = s1.atlas_retries - s0.atlas_retries;
    const allowed = Math.floor(elapsed / 2000) + 1;
    assert.ok(retries <= X(allowed, -1), `画素にするのに失敗した後、${REDRAWS} 回描き直す間に ${retries} 回試し直した（${Math.round(elapsed)}ms で ${allowed} 回まで。描くたびに試し直している）`);
  } finally {
    await app.close();
  }
});

test('（jade-rs）字のテクスチャの割り当てに失敗しても、次のコマで落ちず、作り直さない。失敗が止むと出直す', async () => {
  // アトラスのテクスチャは 1 辺 1024 から作るので、512 より大きいものを失敗させると、字もアイコンも割り当てられない
  const { app, base } = await launch('wide-6000x300.svg', () => stripes(6000, 300), { JADE_E2E_FAIL_TEXTURE_ABOVE: '512' });
  try {
    await app.openMemo('本文');
    await holdFailures(app, base);
    const glyphs = async () => (await app.painted('#pane-l')).glyphs.length;
    assert.equal(await glyphs(), X(0, -1), '割り当てに失敗させているのに、字が描かれた');
    await recovers(app, async () => (await glyphs()) > 0, '字');
  } finally {
    await app.close();
  }
});

// 2026-11-30（R87）: 本文の SVG を、描く幅でなく図の大きさの 2 倍で画素にしていた（8000×300 の図は 16000×600、約 38 MB。
//   8000×6000 の図は 1 枚 512 MB）。Electron 版（Chromium）は描く大きさで描く（style.css 693 行）。
//   本文の幅（窓 1280 の既定で 1000 px ほど）× 画面の倍率で画素にすること（区切りで切り上げても 2048 を超えない）
test('（jade-rs）本文の SVG は、描く幅で画素にする（図の大きさの 2 倍にしない）', async () => {
  const { app } = await launch('wide-8000x300.svg', () => stripes(8000, 300));
  try {
    const since = await app.area('image-paint', 'now');
    await app.openMemo('本文');
    // 横に長い図（縦横比 8000:300）を画素にした記録（アイコンは縦横が近いので除く）
    const figure = async () =>
      (await app.area('image-paint', 'svg_renders')).filter((r) => r.at >= since && r.ok && r.w > r.h * 10);
    const start = performance.now();
    while (!(await figure()).length) {
      assert.ok(performance.now() - start < APPEAR_TIMEOUT, '本文の SVG を画素にしていない');
      await new Promise((r) => setTimeout(r, 100));
    }
    const widest = Math.max(...(await figure()).map((r) => r.w));
    assert.ok(widest <= X(2048, 1), `本文に描く SVG を、幅 ${widest} の画素にした（描く幅に見合わない）`);
  } finally {
    await app.close();
  }
});

// 2026-11-30: 本文の大きい SVG は、画素にし終えるまで（数百 ms）枠の高さが 0 で、できた時に下の行が押し下がった
//   （本物の窓ではなく、描いた画面の画素で見つけた）。解き終える前から、図の縦横比の枠を取っておく。
//   見張り: このケースは、直す前（a3e24f4）も直した後も通る（app.target が、描き終えて枠が落ち着くのを待ってから読むため、
//   読み込み中の高さを捕まえられない）。直したことは、描いた画面の画素の PNG（開いて 150ms）で目で確かめた
test('（jade-rs）見張り: 本文の大きい SVG の枠は、図の縦横比になる', async () => {
  const { app } = await launch('puml-9680x1820.svg', () => readFileSync(join(SAMPLES, 'puml-9680x1820.svg')));
  try {
    await app.openMemo('本文');
    const doc = await app.doc();
    const image = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
    // 開いた直後（画素にし終える前）の枠
    const box = await app.target(image);
    const want = (box.w * 1820) / 9680;
    assert.ok(Math.abs(box.h - want) <= X(4, -1), `開いた直後の枠が ${box.w}×${box.h}（縦横比なら高さ ${want.toFixed(1)}）`);
  } finally {
    await app.close();
  }
});
