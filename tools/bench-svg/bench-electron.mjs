// Electron 版 Jade で、長い SVG・重い SVG の重さを測る（読むだけ。Electron 版のフォルダは書き換えない）。
//   起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js の App）を使う。ウィンドウは表示しない（KM_TEST_HIDDEN）。
//   設定・メモは一時フォルダ（KM_TEST_USER_DATA）で、%APPDATA%\Jade と実 Vault には触れない。
//
//   node tools/bench-svg/bench-electron.mjs --jade C:\projects\Jade [見本の名前 ...] [--out 結果.json] [--shots 撮影のフォルダ] [--skip lightbox,tab]
//
// 測り方:
//   ・表示しないウィンドウでは、描画のコマが 2 秒に数回しか起きない。画面の録画（Page.startScreencast）を回している間は、
//     表示したウィンドウと同じく 1 秒に 60 コマ起きる（probe-frames.mjs で確かめた: rAF 6 → 121 回 / 2 秒）。
//     そこで、測る間は録画を回し、画面の側で requestAnimationFrame の時刻を記録して、コマの間隔を見る。
//   ・場面（group）ごとに:
//       wall   … 場面の操作を始めてから、操作の後の 2 コマ目が来るまで（ms）
//       frames … その間のコマの数、gapAvg / gapMax … コマの間隔の平均と最大（16.7 なら滑らか。gapMax が止まる時間の目安）
//       long   … 長い仕事（longtask、50ms 超）の数と最大（ms）
//       トレースから: paint（Paint の合計）・raster（ラスター化の合計）・mainMax（レンダラーの主スレッドの最も長い 1 つの仕事）・
//       gpuMax（GPU のプロセスの最も長い 1 つの仕事）（ms）
//   ・入力は CDP（Input.dispatchMouseEvent・キー）で送り、1 つ送るごとに 1 コマ待つ（人の操作と同じく、1 コマに 1 つ）
//   ・メモリは、レンダラーと GPU のプロセスを分けて（Working Set・Private・GPU の専用 / 共有メモリ。MB）
//   ・録画そのものの手間（撮った絵の符号化）は、ブラウザと GPU のプロセスに乗る。文字だけのメモで同じ測り方をした値と比べる
import { createRequire } from 'node:module';
import { join, dirname } from 'node:path';
import { readFileSync, readdirSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name) => {
  const at = args.indexOf(name);
  return at < 0 ? null : args.splice(at, 2)[1];
};
const jade = opt('--jade');
if (!jade) throw new Error('--jade <Electron 版のフォルダ> がありません');
const outFile = opt('--out');
const shotDir = opt('--shots');
const skip = (opt('--skip') ?? '').split(',').filter(Boolean); // 飛ばす場面（lightbox,tab）
const verbose = !!process.env.BENCH_VERBOSE;
const { App, sleep } = createRequire(import.meta.url)(join(jade, 'test', 'e2e', 'lib.js'));

// image-paint.test.js と同じ重い SVG（点 約 2 万個・ぼかしの影）
function heavySvg() {
  const dots = [];
  for (let y = 4; y < 1200; y += 6) for (let x = 4; x < 600; x += 6) dots.push(`<circle cx="${x}" cy="${y}" r="1.2"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="1200" viewBox="0 0 600 1200">
<defs><filter id="s"><feGaussianBlur stdDeviation="6"/></filter></defs>
<rect width="600" height="1200" fill="#fff"/><g fill="#23876a" filter="url(#s)">${dots.join('')}</g></svg>\n`;
}
const samples = Object.fromEntries(readdirSync(join(here, 'samples')).filter((f) => f.endsWith('.svg')).map((f) => [f.replace(/\.svg$/, ''), readFileSync(join(here, 'samples', f), 'utf8')]));
samples['heavy-600x1200'] = heavySvg();
const names = args.length ? args : Object.keys(samples);

const TEXT = Array.from({ length: 40 }, (_, i) => `段落 ${i} の文です。`).join('\n\n') + '\n';

// 上限つきで待つ（返らないときに、測り続けて止まらないように）
const within = (p, ms, what) => Promise.race([p, sleep(ms).then(() => Promise.reject(new Error(`時間切れ（${ms}ms）: ${what}`)))]);

// ---------- メモリ（プロセスの種類ごと） ----------
function memory(pid) {
  const script = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, WorkingSetSize, PrivatePageCount, CommandLine
$ids = New-Object System.Collections.Generic.List[int]
$ids.Add(${pid})
for ($i = 0; $i -lt $ids.Count; $i++) { foreach ($c in $all | Where-Object ParentProcessId -eq $ids[$i]) { $ids.Add([int]$c.ProcessId) } }
$paths = foreach ($id in $ids) { "\\GPU Process Memory(pid_$($id)_*)\\Dedicated Usage"; "\\GPU Process Memory(pid_$($id)_*)\\Shared Usage" }
$g = (Get-Counter $paths -ErrorAction SilentlyContinue).CounterSamples
foreach ($p in $all | Where-Object { $ids.Contains([int]$_.ProcessId) }) {
  $t = if ($p.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'main' }
  $d = ($g | Where-Object { $_.Path -like "*pid_$($p.ProcessId)_*dedicated*" } | Measure-Object CookedValue -Sum).Sum
  $s = ($g | Where-Object { $_.Path -like "*pid_$($p.ProcessId)_*shared*" } | Measure-Object CookedValue -Sum).Sum
  "$t $($p.WorkingSetSize) $($p.PrivatePageCount) $([long]$d) $([long]$s)"
}`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8', timeout: 90000 }).trim().split(/\r?\n/);
  const mb = (n) => Math.round(Number(n) / 1024 / 1024);
  const by = {};
  for (const l of out) {
    const [t, ws, priv, d, s] = l.trim().split(/\s+/);
    const key = t === 'renderer' ? 'renderer' : t === 'gpu-process' ? 'gpu' : 'other';
    const cur = { ws: mb(ws), priv: mb(priv), gpu: mb(d), shared: mb(s) };
    // レンダラーは、いちばん大きい 1 つ（画面）を見る
    if (key === 'renderer') {
      if (!by.renderer || cur.ws > by.renderer.ws) by.renderer = cur;
    } else {
      by[key] ??= { ws: 0, priv: 0, gpu: 0, shared: 0 };
      for (const k of Object.keys(cur)) by[key][k] += cur[k];
    }
  }
  return by;
}
const memLine = (m) => `レンダラー WS ${m.renderer?.ws}・Private ${m.renderer?.priv}・GPU ${m.renderer?.gpu}+共有 ${m.renderer?.shared} ／ GPU のプロセス WS ${m.gpu?.ws}・Private ${m.gpu?.priv}・GPU ${m.gpu?.gpu}+共有 ${m.gpu?.shared}`;

// ---------- トレース ----------
const CATS = 'devtools.timeline,disabled-by-default-devtools.timeline,toplevel,cc,gpu,viz,blink';
async function trace(app, body) {
  const events = [];
  const listener = (m) => {
    if (m.method === 'Tracing.dataCollected') events.push(...m.params.value);
  };
  // ブラウザ全体（GPU のプロセスも入る）を、ブラウザの接続で取る
  app.browser.listeners.push(listener);
  const complete = new Promise((resolve) => app.browser.listeners.push((m) => m.method === 'Tracing.tracingComplete' && resolve()));
  await app.browser.send('Tracing.start', { categories: CATS, transferMode: 'ReportEvents' });
  let result;
  try {
    result = await body();
  } finally {
    await app.browser.send('Tracing.end');
    await within(complete, 60000, 'トレースの終わり');
    app.browser.listeners.splice(app.browser.listeners.indexOf(listener), 1);
  }
  return { events, result };
}

// 場面の区切り（console.timeStamp）ごとに、トレースの仕事を数える
function fromTrace(events, groups) {
  const threads = new Map();
  const procs = new Map();
  for (const e of events) {
    if (e.ph === 'M' && e.name === 'thread_name') threads.set(`${e.pid}:${e.tid}`, e.args.name);
    if (e.ph === 'M' && e.name === 'process_name') procs.set(e.pid, e.args.name);
  }
  const marks = new Map();
  for (const e of events) if (e.name === 'TimeStamp' && /^(B|E):/.test(e.args?.data?.message ?? '')) marks.set(e.args.data.message, e);
  const thread = (e) => threads.get(`${e.pid}:${e.tid}`) ?? '';
  const isGpu = (e) => /GPU/i.test(procs.get(e.pid) ?? '');
  const runTask = (e) => e.name === 'ThreadControllerImpl::RunTask' || e.name === 'RunTask';
  return groups.map((g) => {
    const b = marks.get(`B:${g.id}`);
    const en = marks.get(`E:${g.id}`);
    if (!b || !en) return g;
    const main = `${b.pid}:${b.tid}`;
    const inside = events.filter((e) => e.ph === 'X' && e.ts >= b.ts && e.ts + (e.dur ?? 0) <= en.ts);
    const sum = (f) => +(inside.filter(f).reduce((n, e) => n + e.dur, 0) / 1000).toFixed(1);
    const max = (f) => +(inside.filter(f).reduce((n, e) => Math.max(n, e.dur), 0) / 1000).toFixed(1);
    return {
      ...g,
      paint: sum((e) => e.name === 'Paint'),
      raster: sum((e) => (e.name === 'RasterTask' && !isGpu(e)) || (isGpu(e) && /^RasterDecoderImpl::DoEndRasterCHROMIUM$|^RasterDecoderImpl::DoRasterCHROMIUM$/.test(e.name))),
      layout: sum((e) => e.name === 'Layout' && `${e.pid}:${e.tid}` === main),
      mainMax: max((e) => runTask(e) && `${e.pid}:${e.tid}` === main),
      gpuMax: max((e) => runTask(e) && isGpu(e) && /CrGpuMain/.test(thread(e))),
    };
  });
}

// 重い仕事の名前の上位（測る名前の当たりを付けるため。BENCH_TOP=1 のときだけ出す）
function topEvents(events) {
  const procs = new Map();
  for (const e of events) if (e.ph === 'M' && e.name === 'process_name') procs.set(e.pid, e.args.name);
  const by = new Map();
  for (const e of events) {
    if (e.ph !== 'X' || !e.dur) continue;
    const k = `${procs.get(e.pid) ?? e.pid} ${e.name}`;
    by.set(k, (by.get(k) ?? 0) + e.dur / 1000);
  }
  return [...by].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${v.toFixed(0)}ms ${k}`);
}

// ---------- 画面の側のコマの記録 ----------
async function installRecorder(app) {
  await app.run(() => {
    if (window.__bench) return;
    const b = (window.__bench = { frames: [], longs: [], on: false });
    new PerformanceObserver((list) => {
      if (b.on) for (const e of list.getEntries()) b.longs.push(e.duration);
    }).observe({ entryTypes: ['longtask'] });
    const loop = (t) => {
      if (b.on) b.frames.push(t);
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  });
}
const nextFrames = (app, n = 2) => app.run((k) => new Promise((res) => {
  const step = () => (--k <= 0 ? res() : requestAnimationFrame(step));
  requestAnimationFrame(step);
}), n);

let seq = 0;
// 場面を 1 つ測る。body() の中で入力を送る。終わったら 2 コマ待ってから締める
async function group(app, list, label, body) {
  const id = `${label}#${seq++}`;
  if (verbose) process.stdout.write(`${id} `);
  await app.run((m) => {
    console.timeStamp(m);
    window.__bench.frames = [];
    window.__bench.longs = [];
    window.__bench.on = true;
  }, `B:${id}`);
  const t0 = performance.now();
  let error;
  try {
    await within(body(), 120000, id);
    await within(nextFrames(app, 2), 30000, `${id} の後のコマ`);
  } catch (e) {
    error = String(e.message ?? e);
    console.log(`\n${error}`);
  }
  const wall = performance.now() - t0;
  const r = await app.run((m) => {
    const b = window.__bench;
    b.on = false;
    console.timeStamp(m);
    const gaps = b.frames.slice(1).map((t, i) => t - b.frames[i]);
    return { frames: b.frames.length, gapAvg: gaps.length ? gaps.reduce((s, x) => s + x, 0) / gaps.length : null, gapMax: gaps.length ? Math.max(...gaps) : null, longN: b.longs.length, longMax: b.longs.length ? Math.max(...b.longs) : 0 };
  }, `E:${id}`);
  const g = { id, label, wall: +wall.toFixed(1), frames: r.frames, gapAvg: r.gapAvg && +r.gapAvg.toFixed(1), gapMax: r.gapMax && +r.gapMax.toFixed(1), longN: r.longN, longMax: +r.longMax.toFixed(1), ...(error ? { error } : {}) };
  list.push(g);
  return g;
}

// ---------- 操作 ----------
const mouse = (app, type, x, y, extra = {}) => app.cdp.send('Input.dispatchMouseEvent', { type, x, y, ...extra });
const wheel = (app, c, deltaY, modifiers = 0) => mouse(app, 'mouseWheel', c.x, c.y, { deltaX: 0, deltaY, modifiers });
const dbl = async (app, c) => {
  for (const clickCount of [1, 2]) {
    await mouse(app, 'mousePressed', c.x, c.y, { button: 'left', clickCount });
    await mouse(app, 'mouseReleased', c.x, c.y, { button: 'left', clickCount });
  }
};
async function centerOf(app, sel) {
  return app.run((q) => {
    const b = document.querySelector(q).getBoundingClientRect();
    return { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height / 2) };
  }, sel);
}

// サイドバー・情報パネルを開閉して、動きが終わるまでのコマを数える（image-paint.test.js と同じ待ち方）
async function panels(app, list, prefix) {
  for (const [label, btn] of [['sidebar-close', 'btn-sidebar'], ['sidebar-open', 'btn-sidebar'], ['info-open', 'btn-info'], ['info-close', 'btn-info']]) {
    await group(app, list, `${prefix}:${label}`, () =>
      app.run(async (b) => {
        document.getElementById(b).click();
        await new Promise((r) => requestAnimationFrame(r));
        const busy = () => document.getAnimations().some((a) => a instanceof CSSTransition && a.playState === 'running');
        const t0 = performance.now();
        while (busy() && performance.now() - t0 < 5000) await new Promise((r) => requestAnimationFrame(r));
      }, btn)
    );
  }
}

const shots = [];
async function shoot(app, name) {
  if (!shotDir) return;
  mkdirSync(shotDir, { recursive: true });
  // 撮影が返らないことがある（重い SVG を 32 倍にしたとき）。測りは止めずに、返らなかったことを記録する
  const t0 = performance.now();
  try {
    const r = await within(app.cdp.send('Page.captureScreenshot', { format: 'png' }), 60000, `撮影 ${name}`);
    writeFileSync(join(shotDir, `${name}.png`), Buffer.from(r.data, 'base64'));
    shots.push({ name, ms: Math.round(performance.now() - t0) });
  } catch (e) {
    shots.push({ name, error: String(e.message) });
    console.log(`\n${e.message}`);
  }
}

const imgInfo = (app, root) =>
  app.run((r) => {
    const img = document.querySelector(`${r} .pz-img`);
    if (!img) return null;
    const b = img.getBoundingClientRect();
    return { w: Math.round(b.width), h: Math.round(b.height), nat: [img.naturalWidth, img.naturalHeight], scale: document.querySelector(`${r} .pz-scale`)?.textContent, willChange: getComputedStyle(img).willChange };
  }, root);

// 拡大・縮小・移動。root: 枠の親（拡大表示は .lightbox、画像のタブは .pane.active .fileview）
async function zoomOps(app, list, prefix, root, name) {
  const c = await centerOf(app, `${root} .pz-stage`);
  const info = {};
  const btn = (k) => app.run((r, kk) => document.querySelector(`${r} [data-pz="${kk}"]`).click(), root, k);
  // 拡大表示は、枠のクリックで閉じる（画像は pointer-events: none なので、画像の上のクリックも枠に届く）。
  //   ダブルクリックの 1 回目で閉じるので、拡大表示ではキーの 1（100%）・0（全体）で代える
  const to100 = prefix === 'lb' ? () => app.key('1') : () => dbl(app, c);
  const toFit = prefix === 'lb' ? () => app.key('0') : () => dbl(app, c);
  info.fit = await imgInfo(app, root);
  await shoot(app, `${name}-${prefix}-fit`);
  await group(app, list, `${prefix}:idle`, () => nextFrames(app, 20));
  // Ctrl+ホイールを続けて 10 回（全体表示から。1 コマに 1 つ）
  await group(app, list, `${prefix}:ctrlwheel-in x10`, async () => {
    for (let i = 0; i < 10; i++) {
      await wheel(app, c, -100, 2);
      await nextFrames(app, 1);
    }
  });
  info.afterWheel = await imgInfo(app, root);
  await group(app, list, `${prefix}:ctrlwheel-out x10`, async () => {
    for (let i = 0; i < 10; i++) {
      await wheel(app, c, 100, 2);
      await nextFrames(app, 1);
    }
  });
  // ボタン 1 回ずつ
  await group(app, list, `${prefix}:btn-in`, () => btn('in'));
  await group(app, list, `${prefix}:btn-out`, () => btn('out'));
  await btn('fit');
  await nextFrames(app, 3);
  // 全体 → 100% → 全体
  await group(app, list, `${prefix}:to-100`, to100);
  info.at100 = await imgInfo(app, root);
  await shoot(app, `${name}-${prefix}-100`);
  await group(app, list, `${prefix}:to-fit`, toFit);
  // 100% から 4 倍（Ctrl+ホイール 8 回 = 4.3 倍）
  await to100();
  await nextFrames(app, 3);
  await group(app, list, `${prefix}:ctrlwheel 1→4x`, async () => {
    for (let i = 0; i < 8; i++) {
      await wheel(app, c, -100, 2);
      await nextFrames(app, 1);
    }
  });
  info.at4 = await imgInfo(app, root);
  await shoot(app, `${name}-${prefix}-4x`);
  await drag(app, list, `${prefix}:drag x30 @4x`, c);
  await scroll(app, list, `${prefix}:wheel-scroll x10 @4x`, c);
  // 32 倍（さらに 12 回で上限の 32 倍）
  await group(app, list, `${prefix}:ctrlwheel 4→32x`, async () => {
    for (let i = 0; i < 12; i++) {
      await wheel(app, c, -100, 2);
      await nextFrames(app, 1);
    }
  });
  info.at32 = await imgInfo(app, root);
  await shoot(app, `${name}-${prefix}-32x`);
  await drag(app, list, `${prefix}:drag x30 @32x`, c);
  await scroll(app, list, `${prefix}:wheel-scroll x10 @32x`, c);
  // 全体表示でのドラッグ
  // 32 倍から全体へ戻した直後の描き直しを、全体表示のドラッグの値に混ぜないよう、別に測ってから落ち着くのを待つ
  await group(app, list, `${prefix}:32x→fit`, () => btn('fit'));
  await group(app, list, `${prefix}:idle after fit`, () => nextFrames(app, 30));
  await drag(app, list, `${prefix}:drag x30 @fit`, c);
  await btn('fit');
  await nextFrames(app, 3);
  return info;
}

// 押したまま 30 回動かす（1 コマに 1 つ）
function drag(app, list, label, c) {
  return group(app, list, label, async () => {
    await mouse(app, 'mousePressed', c.x, c.y, { button: 'left', clickCount: 1 });
    for (let i = 1; i <= 30; i++) {
      const dx = Math.round(Math.sin(i / 5) * 120);
      const dy = Math.round(Math.cos(i / 5) * 60) - 60;
      await mouse(app, 'mouseMoved', c.x + dx, c.y + dy, { button: 'left', buttons: 1 });
      await nextFrames(app, 1);
    }
    await mouse(app, 'mouseReleased', c.x, c.y, { button: 'left', clickCount: 1 });
  });
}
// ホイールのスクロール 10 回（縦 5 回・Shift で横 5 回）
function scroll(app, list, label, c) {
  return group(app, list, label, async () => {
    for (let i = 0; i < 10; i++) {
      await wheel(app, c, 100, i < 5 ? 0 : 8);
      await nextFrames(app, 1);
    }
  });
}

// ---------- 見本 1 つ ----------
async function runSample(name) {
  const svg = samples[name];
  const fileRow = `#list li.file[data-file="vault/図/${name}.svg"]`;
  const app = await App.launch({
    files: {
      '文字.md': TEXT,
      '図入り.md': `${TEXT.slice(0, 40)}\n![図](images/${name}.svg)\n\n${TEXT}`,
      [`図/${name}.svg`]: svg,
      [`images/${name}.svg`]: svg,
    },
    prefs: { treeExts: 'svg', motion: true },
    motion: true,
  });
  const r = { name, kb: Math.round(svg.length / 1024), mem: {}, times: {}, info: {}, groups: [] };
  // 録画を回す（表示しないウィンドウでも 60 コマ出す）。撮った絵は受け取ったと返すだけ
  await app.cdp.send('Page.enable');
  app.cdp.listeners.push((m) => {
    if (m.method === 'Page.screencastFrame') app.cdp.send('Page.screencastFrameAck', { sessionId: m.params.sessionId }).catch(() => {});
  });
  await app.cdp.send('Page.startScreencast', { format: 'jpeg', quality: 10, everyNthFrame: 1 });
  await installRecorder(app);
  const phase = async (body) => {
    const { events, result } = await trace(app, async () => {
      const list = [];
      // 場面の途中で失敗しても、そこまでの記録は残す
      try {
        await body(list);
      } catch (e) {
        list.error = String(e.message ?? e);
        console.log(`\n場面の失敗: ${list.error}`);
      }
      return list;
    });
    if (process.env.BENCH_TOP) console.log(topEvents(events).join('\n'));
    if (result.error) (r.phaseErrors ??= []).push(result.error);
    r.groups.push(...fromTrace(events, result));
  };
  try {
    await app.openMemo('文字');
    await sleep(1500);
    r.mem.text = memory(app.proc.pid);
    // ---- 文字だけのメモで開閉（比べる元） ----
    await phase((list) => panels(app, list, 'text'));

    // ---- 本文に貼ったメモ ----
    await phase(async (list) => {
      await group(app, list, 'body:open', async () => {
        await app.openMemo('図入り');
        await app.waitFor(() => {
          const i = document.querySelector('.pane.active img.cm-image');
          return i && i.complete && i.naturalWidth > 0;
        }, { timeout: 60000, message: '本文の画像が出ません' });
      });
      r.info.body = await app.run(() => {
        const i = document.querySelector('.pane.active img.cm-image');
        const b = i.getBoundingClientRect();
        return { w: Math.round(b.width), h: Math.round(b.height), nat: [i.naturalWidth, i.naturalHeight] };
      });
      await shoot(app, `${name}-body`);
      await sleep(1500);
      r.mem.body = memory(app.proc.pid);
      await panels(app, list, 'body');
    });

    // ---- 拡大表示 ----
    if (!skip.includes('lightbox')) {
      await phase(async (list) => {
        await group(app, list, 'lb:open', async () => {
          await app.run(() => document.querySelector('.pane.active .cm-image').dispatchEvent(new MouseEvent('dblclick', { bubbles: true })));
          await app.waitFor(() => {
            const i = document.querySelector('.lightbox .pz-img');
            return i && i.complete && i.naturalWidth > 0 && /%$/.test(document.querySelector('.lightbox .pz-scale').textContent);
          }, { timeout: 60000, message: '拡大表示が出ません' });
        });
        await sleep(1500);
        r.mem.lightbox = memory(app.proc.pid);
        r.info.lightbox = await zoomOps(app, list, 'lb', '.lightbox', name);
        r.mem.lightboxAfterOps = memory(app.proc.pid);
        // ダブルクリックで閉じてしまうかを確かめる（閉じなければ Esc で閉じる）
        await dbl(app, await centerOf(app, '.lightbox .pz-stage'));
        await sleep(300);
        r.info.lbClosedByDblClick = await app.run(() => !document.querySelector('.lightbox'));
        if (!r.info.lbClosedByDblClick) await app.key('Escape');
        await app.waitFor(() => !document.querySelector('.lightbox'), { message: '拡大表示が閉じません' });
        await sleep(1500);
        r.mem.lightboxClosed = memory(app.proc.pid);
      });
    }

    // ---- ツリーから画像のタブ ----
    if (!skip.includes('tab')) {
      await phase(async (list) => {
        await group(app, list, 'tab:open', async () => {
          await app.click(fileRow);
          await app.waitFor(() => {
            const i = document.querySelector('.pane.active .fileview:not([hidden]) .pz-img');
            return i && i.complete && i.naturalWidth > 0 && !!window.__km.shownFileState();
          }, { timeout: 60000, message: '画像のタブが出ません' });
        });
        await sleep(1500);
        r.mem.tab = memory(app.proc.pid);
        await panels(app, list, 'tab(fit)');
        r.info.tab = await zoomOps(app, list, 'tab', '.pane.active .fileview', name);
        r.mem.tabAfterOps = memory(app.proc.pid);
        // 拡大した状態（4 倍）で、サイドバー・情報パネルの開閉
        const c = await centerOf(app, '.pane.active .fileview .pz-stage');
        await app.run(() => document.querySelector('.pane.active .fileview [data-pz="actual"]').click());
        for (let i = 0; i < 8; i++) await wheel(app, c, -100, 2);
        await nextFrames(app, 3);
        await panels(app, list, 'tab(4x)');
        // 仮開きをやめて（ダブルクリック）、文字のメモへ移って戻る
        const dc = await centerOf(app, fileRow);
        await dbl(app, dc);
        await app.waitFor(() => !document.querySelector('.pane.active .tab.on.preview'), { message: '仮開きがやめになりません' });
        await app.openMemo('文字');
        await sleep(1500);
        r.mem.tabAway = memory(app.proc.pid);
        await group(app, list, 'tab:switch-back', async () => {
          await app.run(() => [...document.querySelectorAll('.pane.active .tab')].find((t) => t.textContent.includes('.svg')).click());
          await app.waitFor(() => {
            const i = document.querySelector('.pane.active .fileview:not([hidden]) .pz-img');
            return i && i.complete && i.naturalWidth > 0;
          }, { timeout: 60000, message: '画像のタブに戻れません' });
        });
        r.info.tabBack = await imgInfo(app, '.pane.active .fileview');
        await sleep(1500);
        r.mem.tabBack = memory(app.proc.pid);
        await group(app, list, 'tab:close', () => app.key('Ctrl+W'));
        await sleep(1500);
        r.mem.tabClosed = memory(app.proc.pid);
      });
    }
    r.errors = app.errors;
    r.shots = shots.splice(0);
  } finally {
    await app.cdp.send('Page.stopScreencast').catch(() => {});
    await app.close();
  }
  return r;
}

const all = [];
for (const name of names) {
  const t0 = Date.now();
  try {
    const r = await runSample(name);
    all.push(r);
    console.log(`\n== ${name}（${r.kb}KB、${((Date.now() - t0) / 1000).toFixed(0)} 秒）`);
    console.log('info', JSON.stringify(r.info));
    for (const [k, m] of Object.entries(r.mem)) console.log(`mem ${k}: ${memLine(m)}`);
    console.table(Object.fromEntries(r.groups.map((g) => [g.label, Object.fromEntries(Object.entries(g).filter(([k]) => !['id', 'label'].includes(k)))])));
    if (r.errors?.length) console.log('errors', r.errors);
  } catch (e) {
    console.log(`\n== ${name}: 失敗 ${e.stack}`);
    all.push({ name, error: String(e) });
  }
  if (outFile) writeFileSync(outFile, JSON.stringify(all, null, 1));
}
process.exit(0);
