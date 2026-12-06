// 長い SVG・重い SVG を、jade-gpui の画像のタブ・本文・拡大表示で開いて、出るか・時間・メモリ・操作の 1 回の時間・ぼやけを測る。
// E2E の土台（tools/e2e/lib.mjs）で、窓を出さずに release 版を動かす（ユーザーの画面・キーボード・マウスは使わない）。
// E2E の全部の回し（tools/e2e/run.mjs）には入れない。
//
//   node tools/bench-svg/bench-jade.mjs [見本の名前,…]   （既定は samples/ の全部と、重い SVG の heavy-600x1200）
//   出力: 見本ごとに 1 つの JSON を標準出力の「@result 」の行に出し、終わりに表を出す。BENCH_OUT=ファイル なら JSON をそこへ書く
//
// コマの時間は、vendor/gpui/src/e2e.rs の記録（image-paint.frames。1 コマの draw と present の時間）で見る。
// 1 回の操作の時間は、命令を送ってから、アプリが描き直しを 1 回終えて返事をするまで（往復。標準入出力の分を含む）。
import { readFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App, waitUntil } from '../e2e/lib.mjs';
import { memory, sleep, line } from '../bench-image-lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const SAMPLES = join(HERE, 'samples');

// tools/e2e/cases/image-paint.test.mjs と同じ重い SVG（細かい点 約 2 万個・ぼかしの影）
function heavySvg() {
  const dots = [];
  for (let y = 4; y < 1200; y += 6) for (let x = 4; x < 600; x += 6) dots.push(`<circle cx="${x}" cy="${y}" r="1.2"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="1200" viewBox="0 0 600 1200">
<defs><filter id="s"><feGaussianBlur stdDeviation="6"/></filter></defs>
<rect width="600" height="1200" fill="#fff"/><g fill="#23876a" filter="url(#s)">${dots.join('')}</g></svg>\n`;
}

const ALL = ['normal-1200x800', 'heavy-600x1200', 'wide-8000x300', 'wide-12000x400', 'viewbox-only-12000x400', 'tall-400x12000', 'wide-30000x600', 'tall-600x30000'];
const names = process.argv[2] ? process.argv[2].split(',') : ALL;
const svgOf = (name) => (name === 'heavy-600x1200' ? heavySvg() : readFileSync(join(SAMPLES, `${name}.svg`), 'utf8'));

const TEXT = Array.from({ length: 40 }, (_, i) => `段落 ${i} の文です。`).join('\n\n') + '\n';
const APPEAR_TIMEOUT = 60_000;
// 出るのを待つ間に、アプリの Private がこれを超えたら打ち切る（wide-30000x600 は、出ないまま 60 GB まで増えた）
const MEM_LIMIT_MB = Number(process.env.BENCH_MEM_LIMIT_MB ?? 4000);

// ---- 測る道具 ----

const now = (app) => app.area('image-paint', 'now');
const framesSince = (app, since) => app.area('image-paint', 'frames', { since });
const svgLog = (app) => app.area('image-paint', 'svg_renders');

// コマの記録 [[at, draw, present]] のまとめ（ミリ秒）
function frameStats(frames) {
  if (!frames.length) return { n: 0 };
  const draw = frames.map((f) => f[1] / 1000);
  const pres = frames.map((f) => f[2] / 1000);
  const gaps = frames.slice(1).map((f, i) => (f[0] - frames[i][0]) / 1000);
  const r = (v) => Math.round(v * 100) / 100;
  const avg = (a) => (a.length ? r(a.reduce((s, v) => s + v, 0) / a.length) : 0);
  const max = (a) => (a.length ? r(Math.max(...a)) : 0);
  return { n: frames.length, drawAvg: avg(draw), drawMax: max(draw), presAvg: avg(pres), presMax: max(pres), gapAvg: avg(gaps), gapMax: max(gaps) };
}

// 1 つの操作を測る: 往復の時間と、その間のコマ
async function timed(app, fn) {
  const since = await now(app);
  const t0 = performance.now();
  await fn();
  const ms = performance.now() - t0;
  const frames = await framesSince(app, since);
  return { ms: Math.round(ms * 10) / 10, draw: frames.length ? Math.max(...frames.map((f) => f[1])) / 1000 : 0, present: frames.length ? Math.max(...frames.map((f) => f[2])) / 1000 : 0 };
}

// 操作の並びのまとめ（往復の平均・最大、コマの draw の最大）
function opsStats(list) {
  if (!list.length) return null;
  const r = (v) => Math.round(v * 10) / 10;
  const ms = list.map((o) => o.ms);
  return { n: list.length, msAvg: r(ms.reduce((s, v) => s + v, 0) / ms.length), msMax: r(Math.max(...ms)), drawMax: r(Math.max(...list.map((o) => o.draw))), presentMax: r(Math.max(...list.map((o) => o.present))) };
}

async function settleMem(app, ms = 1200) {
  await sleep(ms);
  await app.state();
  await sleep(300);
  return memory(app.proc.pid);
}

// 描いた回数が 100ms 増えなくなるまで待つ（動きが止まった）
async function still(app) {
  let last = -1;
  await waitUntil(async () => {
    const f = (await app.state()).frames;
    const s = f === last;
    last = f;
    return s;
  }, { interval: 100, timeout: 10_000, message: '動きが止まりません' });
}

// サイドバー（Ctrl+Shift+B）・情報パネル（Ctrl+Shift+O）を 4 回開け閉めし、その間のコマと SVG を画素にした回数を見る
async function toggles(app, key) {
  await still(app);
  const s0 = await app.state();
  const since = await now(app);
  const t0 = performance.now();
  for (let i = 0; i < 4; i++) {
    await app.key(key);
    await still(app);
  }
  const ms = performance.now() - t0;
  const s1 = await app.state();
  const frames = await framesSince(app, since);
  return { ...frameStats(frames), svg: s1.svg_renders - s0.svg_renders, totalMs: Math.round(ms) };
}

// 輝度
const lum = (d, i) => 0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2];

// 枠の中の画素の、隣どうしの輝度の差の最大と、差のある所（8 より大きい）の数。
//   くっきりした縁なら、1 画素で大きく変わる（最大の差が大きい）。伸ばしてぼやけた縁は、何画素もかけて少しずつ変わる
async function edges(app, box) {
  const p = await app.pixels(box);
  const { w, h, data } = p;
  let maxStep = 0;
  let steps = 0;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x + 1 < w; x++) {
      const d = Math.abs(lum(data, (y * w + x) * 4) - lum(data, (y * w + x + 1) * 4));
      if (d > maxStep) maxStep = d;
      if (d > 8) steps++;
    }
  }
  for (let y = 0; y + 1 < h; y++) {
    for (let x = 0; x < w; x++) {
      const d = Math.abs(lum(data, (y * w + x) * 4) - lum(data, ((y + 1) * w + x) * 4));
      if (d > maxStep) maxStep = d;
      if (d > 8) steps++;
    }
  }
  return { maxStep: Math.round(maxStep), steps, scale: p.scale };
}

// 横 1 行の画素で、いちばん大きく変わる所の x（論理ピクセル）
async function strongestEdgeX(app, box) {
  const p = await app.pixels({ x: box.x, y: box.y, w: box.w, h: 1 });
  let best = 0;
  let bx = box.w / 2;
  for (let x = 0; x + 1 < p.w; x++) {
    const d = Math.abs(lum(p.data, x * 4) - lum(p.data, (x + 1) * 4));
    if (d > best) {
      best = d;
      bx = x / p.scale;
    }
  }
  return box.x + bx;
}

const view = async (app) => (await app.state()).viewer.view;

// 出るまで待つ: 枠 target に色つきの絵（画像）が描かれるまで。出なければ、理由（落ちた・画素にできない・時間切れ）を返す。
//   viewer なら、拡大表示・画像のタブの画像の大きさ（状態の viewer.view の w）と同じ幅の絵だけを数える
//   （拡大表示の枠には、下の本文の画像も重なって見えるため）
//   待つ間、2 秒ごとにメモリと描いた回数を `series` に残す（[経った ms, Private MB, GPU MB, 描いた回数]）。
//   Private が MEM_LIMIT_MB を超えたら、ほかの会話の作業を止めないよう、そこで打ち切る（アプリは呼んだ側が止める）
async function appear(app, target, t0, svgBefore, { viewer = false } = {}) {
  const series = [];
  let lastSample = performance.now(); // 初めの 2 秒は測らない（測るのに 1〜2 秒かかり、出るまでの時間に混ざるため）
  // lib.mjs の waitUntil は、条件の中で投げた誤りを「まだ」として待ち続けるので、ここは自分で回す
  try {
    for (;;) {
      if (app.exited !== null || app.crashed()) throw new Error(`落ちた（終了コード ${app.exited}）`);
      if (performance.now() - t0 > APPEAR_TIMEOUT) throw new Error(`時間切れ（${APPEAR_TIMEOUT}ms）`);
      if (performance.now() - lastSample > 2000) {
        lastSample = performance.now();
        const m = memory(app.proc.pid);
        series.push([Math.round(performance.now() - t0), m.priv, m.gpu, (await app.state()).frames]);
        if (m.priv > MEM_LIMIT_MB) throw new Error(`Private が ${MEM_LIMIT_MB} MB を超えた（${m.priv} MB）`);
      }
      const p = await app.painted(target);
      const v = viewer ? await view(app) : null;
      // 幅・高さとも 2%（2px 未満なら 2px）までの違いは同じと見る（細長い図は、GPUI が枠の高さを画面の画素にそろえて、幅が数 px 狭く描かれる）
      const near = (a, b) => Math.abs(a - b) <= Math.max(2, b * 0.02);
      const mine = p.images.filter((i) => !viewer || (v && near(i.bounds[2], v.w) && near(i.bounds[3], v.h)));
      if (mine.length) break;
      const log = await svgLog(app);
      if (log.slice(svgBefore).some((r) => !r.ok)) throw new Error('画素にできない（大きすぎる）');
      await sleep(50);
    }
    return { shown: true, ms: Math.round(performance.now() - t0), series };
  } catch (e) {
    const ms = Math.round(performance.now() - t0);
    if (app.exited !== null) return { shown: false, ms, why: `落ちた（終了コード ${app.exited}）`, series };
    const over = e.message.includes('Private が');
    return { shown: false, ms, why: e.message.split('\n')[0], series, over };
  }
}

// この見本の SVG を画素にした記録（アイコンを除く: 図の大きさの 2 倍のもの）
function renders(log, from, natural) {
  // 縦横比が図と同じで、大きい物（アイコンを除く）。倍率は 2 か、上限に収まるよう縮めた物（vendor/gpui の fit_image_scale）
  return log.slice(from).filter((r) => r.w * r.h > 200 * 200 && Math.abs(r.w / r.h - natural[0] / natural[1]) < (natural[0] / natural[1]) * 0.01).map((r) => ({ ms: Math.round(r.us / 1000), w: r.w, h: r.h, ok: r.ok }));
}

const naturalOf = (name) => {
  const m = name.match(/(\d+)x(\d+)$/);
  return [Number(m[1]), Number(m[2])];
};

// 拡大・移動の操作を測る（画像のタブと拡大表示で同じ）。stageId は枠の id、ids はボタンの id
async function viewerOps(app, stageId, ids, result) {
  const box = await app.target(stageId);
  const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
  // 1) 全体表示から Ctrl+ホイールを 10 回続けて（拡大）
  await app.clickAt(c.x, c.y);
  await app.key('0');
  const zoom10 = [];
  for (let i = 0; i < 10; i++) zoom10.push(await timed(app, () => app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' })));
  result.zoom10 = opsStats(zoom10);
  result.zoom10Scale = (await view(app)).scale;
  // 2) ボタン（＋ を 5 回、− を 5 回）
  const buttons = [];
  for (let i = 0; i < 5; i++) buttons.push(await timed(app, () => app.click(ids.in)));
  for (let i = 0; i < 5; i++) buttons.push(await timed(app, () => app.click(ids.out)));
  result.buttons = opsStats(buttons);
  // 3) ダブルクリックの全体 ⇔ 100%（4 回）
  const dbl = [];
  await app.key('0');
  for (let i = 0; i < 4; i++) dbl.push(await timed(app, () => app.clickAt(c.x, c.y, { clicks: 2 })));
  result.dblclick = opsStats(dbl);
  // 4) 等倍・4 倍・32 倍でのぼやけと、その倍率での Ctrl+ホイール 1 回の時間。等倍で縁の強い所を探し、そこを中心に拡大する
  await app.key('1');
  await sleep(200);
  const ex = await strongestEdgeX(app, { x: box.x, y: c.y, w: box.w });
  const patch = { x: Math.max(box.x, ex - 60), y: c.y - 60, w: 120, h: 120 };
  result.blur = { at1: await edges(app, patch) };
  const zoomTo = [];
  let v = await view(app);
  for (const target of [4, 32]) {
    while (v.scale < target - 0.01) {
      zoomTo.push({ scale: v.scale, ...(await timed(app, () => app.send('scroll', { x: ex, y: c.y, dx: 0, dy: 100, mods: 'ctrl' }))) });
      v = await view(app);
    }
    await sleep(300);
    result.blur[`at${target}`] = { ...(await edges(app, patch)), scale: v.scale };
  }
  result.zoomAt = {
    s1to4: opsStats(zoomTo.filter((z) => z.scale < 4)),
    s4to32: opsStats(zoomTo.filter((z) => z.scale >= 4)),
  };
  // 5) 32 倍のまま、押したまま 30 回動かす（1 回 10px）
  const drag = [];
  await app.mouse('down', c.x, c.y);
  for (let i = 1; i <= 30; i++) drag.push(await timed(app, () => app.mouse('move', c.x - i * 10, c.y - (i % 2) * 5)));
  await app.mouse('up', c.x - 300, c.y);
  result.drag32 = opsStats(drag);
  // 全体表示から 4 倍にして、ドラッグとホイールのスクロール
  await app.key('0');
  for (let i = 0; i < 8; i++) await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' });
  const drag4 = [];
  await app.mouse('down', c.x, c.y);
  for (let i = 1; i <= 30; i++) drag4.push(await timed(app, () => app.mouse('move', c.x - i * 10, c.y - (i % 2) * 5)));
  await app.mouse('up', c.x - 300, c.y);
  result.drag = opsStats(drag4);
  const wheel = [];
  for (let i = 0; i < 10; i++) wheel.push(await timed(app, () => app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: -100 })));
  result.wheel = opsStats(wheel);
  await app.key('0');
}

// ---- 見本 1 つ ----

// 見本 1 つを、起動を 2 回に分けて測る（1 回目: 文字だけのメモと画像のタブ、2 回目: 本文と拡大表示）。
//   片方で落ちても、もう片方を測れるように
function launch(name) {
  const body = `本文の図\n\n![図](図/${name}.svg)\n\n${TEXT}`;
  return App.launch({
    files: { '文字.md': TEXT, '本文.md': body, [`図/${name}.svg`]: svgOf(name) },
    prefs: { treeExts: 'svg', motion: true },
    motion: true,
  });
}

const alive = (app) => app.exited === null;

// 起動 1 回の終わり: 落ちたか・SVG を画素にした記録・アプリの出力の最後を残して止める
async function finish(app, out, key) {
  out[`${key}Crashed`] = alive(app) ? (app.crashed() ?? false) : `終了コード ${app.exited}`;
  out[`${key}Renders`] = alive(app) ? (await svgLog(app).catch(() => [])).filter((r) => r.w > 200 || !r.ok) : null;
  out[`${key}LogTail`] = app.logTail(8);
  await app.kill().catch(() => {});
}

async function benchOne(name) {
  const natural = naturalOf(name);
  const out = { name, natural, kb: Math.round(svgOf(name).length / 1024) };

  // 1 回目: 文字だけのメモ（比べる元）と、(a) ツリーから画像のタブで開く
  let app = await launch(name);
  try {
    await app.openMemo('文字');
    out.memStart = await settleMem(app);
    out.textSidebar = await toggles(app, 'Ctrl+Shift+B');
    out.textPanel = await toggles(app, 'Ctrl+Shift+O');
    const r = {};
    out.tab = r;
    const log0 = (await svgLog(app)).length;
    const t0 = performance.now();
    await app.click(`row:file:vault/図/${name}.svg`);
    Object.assign(r, await appear(app, '#image-tab-stage', t0, log0, { viewer: true }));
    if (alive(app)) {
      r.renders = renders(await svgLog(app), log0, natural);
      r.mem = await settleMem(app);
      r.view = await view(app);
    }
    if (r.shown) {
      r.sidebar = await toggles(app, 'Ctrl+Shift+B');
      r.panel = await toggles(app, 'Ctrl+Shift+O');
      const svgBefore = (await app.state()).svg_renders;
      await viewerOps(app, '#image-tab-stage', { in: '#it-in', out: '#it-out' }, r);
      r.svgDuringOps = (await app.state()).svg_renders - svgBefore;
      r.memAfterOps = await settleMem(app);
      // タブを切り替えて戻る（仮開きをやめてから）
      await app.click(`row:file:vault/図/${name}.svg`, { clicks: 2 });
      await app.openMemo('文字');
      const i = (await app.state()).tabs.findIndex((t) => t.file === `vault/図/${name}.svg`);
      const svgB = (await app.state()).svg_renders;
      const t1 = performance.now();
      if (i >= 0) {
        await app.click(`#tab-l-${i}`);
        r.switchBack = await appear(app, '#image-tab-stage', t1, (await svgLog(app)).length, { viewer: true });
        r.switchBackSvg = (await app.state()).svg_renders - svgB;
        r.memSwitchBack = await settleMem(app);
        // 閉じる
        const t2 = performance.now();
        await app.key('Ctrl+W');
        await app.waitFor((s) => !s.tabs.some((t) => t.file === `vault/図/${name}.svg`), { message: '画像のタブが閉じません' });
        r.closeMs = Math.round(performance.now() - t2);
        r.memClosed = await settleMem(app, 2000);
      }
    }
  } catch (e) {
    out.tabError = e.message.split('\n')[0];
  } finally {
    await finish(app, out, 'tab');
  }

  // 2 回目: (b) 本文に貼ったメモを開く、(c) 本文の画像を拡大表示する（ダブルクリック）
  app = await launch(name);
  try {
    await app.openMemo('文字');
    out.memStart2 = await settleMem(app);
    const r = {};
    out.body = r;
    let log0 = (await svgLog(app)).length;
    let t0 = performance.now();
    await app.openMemo('本文');
    Object.assign(r, await appear(app, '#pane-l', t0, log0));
    if (alive(app)) {
      r.renders = renders(await svgLog(app), log0, natural);
      r.mem = await settleMem(app);
    }
    if (r.shown) {
      r.drawn = (await app.painted('#pane-l')).images[0]?.bounds;
      r.sidebar = await toggles(app, 'Ctrl+Shift+B');
      r.panel = await toggles(app, 'Ctrl+Shift+O');
    }
    if (alive(app) && !r.over) {
      const l = {};
      out.lightbox = l;
      const doc = await app.doc();
      const id = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
      log0 = (await svgLog(app)).length;
      t0 = performance.now();
      try {
        await app.click(id, { clicks: 2 });
        await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { timeout: 10_000, message: '拡大表示が出ません' });
        Object.assign(l, await appear(app, '#lightbox-stage', t0, log0, { viewer: true }));
      } catch (e) {
        Object.assign(l, { shown: false, why: alive(app) ? e.message.split('\n')[0] : `落ちた（終了コード ${app.exited}）` });
      }
      if (alive(app)) {
        l.renders = renders(await svgLog(app), log0, natural);
        l.mem = await settleMem(app);
      }
      if (l.shown) {
        const svgBefore = (await app.state()).svg_renders;
        await viewerOps(app, '#lightbox-stage', { in: '#lb-in', out: '#lb-out' }, l);
        l.svgDuringOps = (await app.state()).svg_renders - svgBefore;
        l.memAfterOps = await settleMem(app);
        await app.key('Escape');
        await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
        l.memClosed = await settleMem(app);
        // 本文のメモも閉じて、文字だけのメモにする（拡大表示の画像を持ち続けるか）
        await app.key('Ctrl+W');
        await app.openMemo('文字');
        l.memAllClosed = await settleMem(app, 2000);
      }
    }
  } catch (e) {
    out.bodyError = e.message.split('\n')[0];
  } finally {
    await finish(app, out, 'body');
  }
  return out;
}

// lib.mjs の待ち（起動の順番の鍵など）は unref の時計なので、ほかの会話が鍵を持っている間に node が待たずに終わらないよう、時計を 1 つ持つ
const keepAlive = setInterval(() => {}, 1000);
const results = [];
for (const name of names) {
  console.error(`== ${name}`);
  const r = await benchOne(name);
  results.push(r);
  console.log(`@result ${JSON.stringify(r)}`);
}
clearInterval(keepAlive);
if (process.env.BENCH_OUT) writeFileSync(process.env.BENCH_OUT, JSON.stringify(results, null, 2));
for (const r of results) {
  const one = (k, v) => (v ? `${k}: ${v.shown ? `出る ${v.ms}ms` : `出ない（${v.why}）`} ${v.mem ? line(v.mem) : ''}` : `${k}: -`);
  console.log(`${r.name}  ${one('タブ', r.tab)} | ${one('本文', r.body)} | ${one('拡大', r.lightbox)}${r.tabError ? ` | 誤り（タブ）: ${r.tabError}` : ''}${r.bodyError ? ` | 誤り（本文）: ${r.bodyError}` : ''}`);
}
