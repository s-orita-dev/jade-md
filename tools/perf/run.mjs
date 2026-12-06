// 性能の基準の関門（Electron 版の test/perf/run.js の書き起こし）: release 版の jade-gpui を、ウィンドウを出さない E2E の起動
//   （tools/e2e/lib.mjs）で動かし、起動・大きなメモを開く・入力・フォーカス・タブ・サイドバー・検索・読み直し・メモリを測り、
//   この PC の基準値（tools/perf/baseline.json の machines）と比べる。重くなったら落ちる。
//
//   実行: node tools/perf/run.mjs              … 測って基準値と比べる。劣化があれば終了コード 1
//         node tools/perf/run.mjs --write-baseline … 測った値を、この PC の基準値として書き込む（初めての PC・意図して重くした・速くしたとき。
//                                                PC が空いているときに回す）
//         node tools/perf/run.mjs --add-new    … 基準値に無い項目だけを、測った値で書き足す（ある項目は変えない）
//         node tools/perf/run.mjs --runs 3     … 回数を変える（既定 7）
//         node tools/perf/run.mjs --json <file> … 回ごとの値と中央値を JSON に書く（揺れを調べるとき）
//         node tools/perf/run.mjs --ignore-busy … 混み具合を見ずに測る（道具を直すとき。基準値とは比べず、書きもしない）
//   この PC の基準値が無ければ、測らずに終了コード 3 で止める（通さない。基準値を作るのは --write-baseline だけ）。
//   劣化の幅（compare.mjs の RATIO と項目ごとの下限）は、Ryzen 7 9800X3D の揺れから決めた。ほかの PC では、基準値を作る前に
//   同じ揺れの測り（--runs 7 を 3 組、--json で回ごとの値を見る）をする（docs/PERF.md）。
//   Electron 版の基準値（C:\projects\Jade\test\perf\baseline.json。読むだけ）に同じ PC があれば、並べて出す。
//
//   混み具合: ほかのセッションのビルド（rustc・cargo）や重い処理が同じ PC で動いていると、値が揺れる。
//     測る前と各回の後に、この PC が混んでいないか（ビルドのプロセス・CPU の使用率・空きメモリ）を見て、混んでいれば待つ
//     （--wait-min 分まで。既定 30）。回の途中で混んだら、その回を捨てて測り直す（--max-discard 回まで。既定 6）。
//     待っても空かなければ、終了コード 2（測れなかった。劣化とも通ったとも言わない）
//
//   時間は、アプリの中の時計で「処理の時間 + その後に描いた 1 コマの時間」を測る（e2e/mod.rs の timed）。
//   隠した窓は vsync ごとに描くので、外から返事までを測ると、次の vsync までの待ち（0〜16ms）が混ざり、1ms 台の差が見えないため
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App, REPO, processMemory, waitUntil } from '../e2e/lib.mjs';
import { bigMemo } from './bigmemo.mjs';
import { png } from '../realdata/samples.mjs';
import { METRICS, DETAILS, RATIO, SHAKY, median, percentile, spread, compare, compareElectron, addMissing, baselineFor, putBaseline, machineKey, machineInfo } from './compare.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const BASELINE = join(HERE, 'baseline.json');
const ELECTRON_BASELINE = join(process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade', 'test', 'perf', 'baseline.json');

const RUNS = 7; // 1 回ごとにアプリを起動し直して測る。各項目は、この回数の中央値で比べる
const LINES = 20000; // 大きなメモの行数（Electron 版と同じ）
const TYPED = 100; // 入力を測る文字数（1 文字ずつ。中央値を 1 文字の時間とする。Electron 版と同じ）
const FOCUS_MOVES = 40; // フォーカスを動かす回数（Electron 版と同じ）
const TAB_SWITCHES = 20; // タブを切り替える回数
const SIDEBAR_TOGGLES = 20; // サイドバーを閉じる・開く回数（偶数。終わりに開いた状態へ戻す）
const MANY = 2000; // 検索・読み直し・メモリの測りに使う Vault のメモの数
const SEARCH_QUERY = 'メモ012'; // 1 文字ずつ打って、1 文字ぶんの時間を測る
const SEARCH_ROUNDS = 3;
const RELOADS = 5;
const OPEN_MANY = 50; // 「メモを 50 開いた後」のメモリ
const IMAGES = 10; // 画像（PNG）と SVG を 10 ずつ
const SETTLE_MS = 1500; // メモリを測る前に待つ時間（開いた物を描き終え、捨てる物を捨てるまで）
const BIG = bigMemo(LINES);

// ---------- 混み具合 ----------
// 混んでいる理由（空いていれば null）。ビルドのプロセス・ほかのセッションの E2E・CPU の使用率（全体の平均）・空きメモリを見る
const BUSY_PROCESSES = ['rustc', 'cargo', 'clippy-driver', 'link', 'cl'];
const BUSY_CPU = 25; // %
const BUSY_FREE_MB = 1500;
export function busyReason({ builds, apps, e2e, cpu, freeMB }) {
  if (builds > 0) return `ほかのビルドが動いている（${builds} 個のプロセス）`;
  if (e2e > 0) return `ほかの E2E が動いている（${e2e} 個の node）`;
  if (apps > 0) return `ほかの jade-gpui が動いている（${apps} 個）`;
  if (cpu > BUSY_CPU) return `CPU の使用率が ${cpu}%（${BUSY_CPU}% より上）`;
  if (freeMB < BUSY_FREE_MB) return `空きメモリが ${freeMB}MB（${BUSY_FREE_MB}MB より下）`;
  return null;
}
// 測る前と各回の後（自分の起こしたアプリは閉じた後）に読む。そのとき動いている jade-gpui.exe は、どれもほかのセッションの物
//   （E2E・verify・手で起こした開発版）。node は、コマンドラインに tools/e2e か tools\e2e を含む物（ほかのセッションの E2E の回し手）を数える。
//   自分（この node と、親の node）は除く
export function machineLoad() {
  const script = `$b = @(Get-Process ${BUSY_PROCESSES.join(',')} -ErrorAction SilentlyContinue).Count
$a = @(Get-Process jade-gpui -ErrorAction SilentlyContinue).Count
$e = @(Get-CimInstance Win32_Process -Filter "Name='node.exe'" | Where-Object { $_.ProcessId -ne ${process.pid} -and $_.ProcessId -ne ${process.ppid} -and $_.CommandLine -match 'tools[\\\\/]e2e' }).Count
$c = [int]((Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average)
$m = [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024)
"$b $a $e $c $m"`;
  const [builds, apps, e2e, cpu, freeMB] = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim().split(/\s+/).map(Number);
  return { builds, apps, e2e, cpu, freeMB };
}
// 空くまで待つ（waitMin 分まで）。空いたら null、待っても混んでいれば理由
export async function waitQuiet(waitMin) {
  const until = Date.now() + waitMin * 60_000;
  let said = null;
  for (;;) {
    // CPU の使用率は一瞬で跳ねるので、続けて 2 回空いていたら空いたとする
    const a = busyReason(machineLoad());
    const why = a ?? (await new Promise((r) => setTimeout(r, 1000)), busyReason(machineLoad()));
    if (!why) return null;
    if (Date.now() > until) return why;
    if (why !== said) console.log(`  混んでいるので待ちます: ${why}`);
    said = why;
    await new Promise((r) => setTimeout(r, 15_000));
  }
}

// ---------- 測る ----------
const ms = (us) => us / 1000;
// timed の結果を、処理と描く時間（ms）にする。描き直しが無ければ投げる（測った物が、思っている処理でない）
function work(t, what) {
  if (t.draw_us == null) throw new Error(`${what}: 描き直しがありませんでした（処理が画面を変えていない）`);
  return { handle: ms(t.handle_us), draw: ms(t.draw_us), present: ms(t.present_us ?? 0), total: ms(t.handle_us + t.draw_us) };
}
const timed = (app, inner) => app.send('timed', { inner });

function traceOf(app) {
  const file = join(app.appData, 'startup-trace.log');
  // 1 行: 壁の時計（ms）\t main からの ms\t 名前
  return existsSync(file) ? readFileSync(file, 'utf8').split(/\r?\n/).filter(Boolean).map((l) => l.split('\t')).map(([, since, name]) => ({ since: Number(since), name })) : [];
}

// 大きなメモで: 開く・入力・フォーカス・タブ・サイドバーと、起動し直して一覧が出るまで・メモリ
async function measureBig() {
  const app = await App.launch({ files: { '大きなメモ.md': BIG, 'ほか.md': 'ほかのメモ\n' } });
  try {
    const out = {};
    // 開く（一覧の行を押すのと同じ開き方。処理と、開いた画を描く 1 コマ）
    const open = work(await timed(app, { cmd: 'core.open', file: 'vault/大きなメモ.md' }), '大きなメモを開く');
    const s = await app.state();
    if (s.doc?.file !== 'vault/大きなメモ.md' || s.doc.text.length !== BIG.length) throw new Error('大きなメモが開きません（本文の長さが違う）');
    Object.assign(out, { openMs: open.total, openHandleMs: open.handle, openDrawMs: open.draw });

    // 真ん中の行の末尾で、1 文字ずつ入力する（IME で確定した「あ」。Electron 版と同じ位置と文字）
    const mid = BIG.indexOf('\n', Math.floor(BIG.length / 2));
    await app.select(mid);
    const types = [];
    for (let i = 0; i < TYPED; i++) types.push(work(await timed(app, { cmd: 'text', text: 'あ' }), '入力'));
    const after = await app.doc();
    if (after.length !== BIG.length + TYPED || after.slice(mid, mid + TYPED) !== 'あ'.repeat(TYPED)) throw new Error('打った文字が本文に入っていません');
    Object.assign(out, {
      typeMs: median(types.map((t) => t.total)),
      typeHandleMs: median(types.map((t) => t.handle)),
      typeDrawMs: median(types.map((t) => t.draw)),
      typePresentMs: median(types.map((t) => t.present)),
      typeP95Ms: percentile(types.map((t) => t.total), 0.95),
    });

    // フォーカスを、編集欄と検索欄の間で動かす
    const focus = [];
    let last = null;
    for (let i = 0; i < FOCUS_MOVES; i++) {
      const t = await timed(app, { cmd: 'perf.focus_toggle' });
      if (t.value === last) throw new Error('フォーカスが動いていません');
      last = t.value;
      focus.push(work(t, 'フォーカス').total);
    }
    out.focusMs = median(focus);
    if (last !== 'editor') await app.area('perf', 'focus_toggle');

    // タブを切り替える（大きなメモと、ほかのメモ）
    await app.area('core', 'open', { file: 'vault/ほか.md' });
    const tabs = [];
    for (let i = 0; i < TAB_SWITCHES; i++) {
      const before = (await app.state()).doc?.file;
      const t = work(await timed(app, { cmd: 'key', keys: 'ctrl-tab' }), 'タブの切り替え');
      if ((await app.state()).doc?.file === before) throw new Error('Ctrl+Tab でタブが切り替わりません');
      tabs.push(t.total);
    }
    out.tabMs = median(tabs);

    // サイドバーを閉じる・開く
    const side = [];
    for (let i = 0; i < SIDEBAR_TOGGLES; i++) side.push(work(await timed(app, { cmd: 'key', keys: 'ctrl-shift-b' }), 'サイドバー').total);
    out.sidebarMs = median(side);

    // 大きなメモのタブを前にして閉じ、起動し直す。起動の経過（main.rs の trace_startup）から、main から一覧を当てるまで
    await app.area('core', 'open', { file: 'vault/大きなメモ.md' });
    await app.key('Ctrl+S');
    await app.restart();
    await app.waitFor((s) => s.doc?.file === 'vault/大きなメモ.md', { timeout: 30000, message: '起動し直したあと、大きなメモが戻りません' });
    const trace = traceOf(app);
    const lastMain = trace.map((t) => t.name).lastIndexOf('main');
    const since = trace.slice(lastMain);
    const list = since.find((t) => t.name === 'list_cached' || t.name === 'list_ready');
    const first = since.find((t) => t.name === 'first_frame');
    if (!list) throw new Error('起動の経過に、一覧を当てた目印（list_cached・list_ready）がありません');
    out.startMs = list.since;
    out.firstFrameMs = first?.since ?? null;
    // Electron 版の startMs と同じ範囲（窓を作り始めてから。main から Application::new の終わりまでの、GPU と字の土台の用意を含めない）
    const openWindow = since.find((t) => t.name === 'open_window');
    out.startUiMs = openWindow ? list.since - openWindow.since : null;

    // 大きなメモを開いた状態の、アプリ全体のメモリ（落ち着くまで待つ）
    await new Promise((r) => setTimeout(r, SETTLE_MS));
    out.memMB = processMemory(app.proc.pid).priv;
    await app.close();
    return out;
  } catch (e) {
    await app.kill().catch(() => {});
    throw e;
  }
}

// メモの多い Vault で: 検索・読み直し・メモを 50 開いた後と画像を開いた後のメモリ
function manyFiles() {
  const files = {};
  for (let i = 0; i < MANY; i++) {
    const n = String(i).padStart(4, '0');
    files[`フォルダ${i % 20}/メモ${n}.md`] = `---\ntags: [タグ${i % 30}]\n---\n# メモ${n}\n本文 ${n} の段落。[[メモ${String((i + 1) % MANY).padStart(4, '0')}]] と #話題${i % 40}\n${'- 項目\n'.repeat(i % 10)}`;
  }
  for (let i = 0; i < IMAGES; i++) {
    files[`画像/写真${i}.png`] = png(1200, 800, [(i * 25) % 256, 120, 200]);
    files[`画像/図${i}.svg`] = `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900"><rect width="1600" height="900" fill="#${(0x335577 + i * 0x101010).toString(16).slice(-6)}"/><circle cx="800" cy="450" r="${300 + i * 10}" fill="#eee"/><text x="100" y="150" font-size="80">図 ${i}</text></svg>`;
  }
  return files;
}

async function measureMany() {
  const app = await App.launch({ files: manyFiles(), prefs: { treeExts: 'png svg' } });
  try {
    const out = {};
    const s0 = await app.state();
    if (s0.memos.length !== MANY) throw new Error(`メモが ${s0.memos.length} 件（${MANY} 件のはず）`);
    // 一覧を検索する（検索欄に 1 文字ずつ打つ。打つたびに一覧を絞り直して描く）
    const search = [];
    for (let r = 0; r < SEARCH_ROUNDS; r++) {
      await app.key('Ctrl+Shift+F');
      await app.waitFor((s) => s.focus === 'search', { message: '検索欄にフォーカスが移りません' });
      for (const ch of SEARCH_QUERY) search.push(work(await timed(app, { cmd: 'text', text: ch }), '検索').total);
      const s = await app.state();
      // 「メモ012」は題の メモ0120〜0129 と、本文のリンク [[メモ0120]]（メモ0119）に当たる
      const hits = s.rows.filter((r) => r.startsWith('memo:')).length;
      if (s.search !== SEARCH_QUERY || hits < 10 || hits > 20) throw new Error(`検索で絞り込めていません（${s.search}・メモ ${hits} 件）`);
      await app.key('Ctrl+A');
      await app.key('Backspace');
      await app.waitFor((s) => s.search === '', { message: '検索欄が空になりません' });
    }
    out.searchMs = median(search);

    // フォルダを読み直す（読み直しを始めてから、終わるまで。外から 2ms ごとに聞く）
    const reloads = [];
    for (let i = 0; i < RELOADS; i++) {
      const t0 = performance.now();
      await app.area('perf', 'reload');
      await waitUntil(() => app.area('perf', 'loading').then((l) => !l), { timeout: 30000, interval: 2, message: '読み直しが終わりません' });
      reloads.push(performance.now() - t0);
    }
    out.reloadMs = median(reloads);

    // メモを 50 開いた後のメモリ（普通のタブで開く。開いたメモの編集欄は残る）
    for (const m of s0.memos.slice(0, OPEN_MANY)) await app.area('core', 'open', { file: m.file });
    if ((await app.state()).tabs.length < OPEN_MANY) throw new Error('メモが 50 開いていません');
    await new Promise((r) => setTimeout(r, SETTLE_MS));
    out.mem50MB = processMemory(app.proc.pid).priv;

    // 画像と SVG を開いた後のメモリ
    const images = Object.keys(manyFiles()).filter((f) => /\.(png|svg)$/.test(f));
    for (const f of images) {
      await app.area('core', 'open', { file: `vault/${f}` });
      await app.waitFor((s) => s.tabs.some((t) => t.active && t.file === `vault/${f}`), { message: `${f} が開きません` });
    }
    await app.send('frame');
    await new Promise((r) => setTimeout(r, SETTLE_MS));
    out.memImagesMB = processMemory(app.proc.pid).priv;
    await app.close();
    return out;
  } catch (e) {
    await app.kill().catch(() => {});
    throw e;
  }
}

// ---------- 回す ----------
const ALL = { ...METRICS, ...DETAILS };
const fmt = (v, unit) => (v == null || Number.isNaN(v) ? '-' : unit === 'MB' ? v.toFixed(0) : v < 10 ? v.toFixed(2) : Math.round(v).toString());
const mediansOf = (samples) =>
  Object.fromEntries(
    Object.keys(ALL).map((k) => {
      const v = samples.map((s) => s[k]).filter((x) => x != null);
      return [k, v.length ? median(v) : null];
    }),
  );
const shakyOf = (samples) => Object.keys(METRICS).filter((k) => spread(samples.map((s) => s[k])) > SHAKY);

function argValue(name) {
  const i = process.argv.indexOf(name);
  return i >= 0 ? process.argv[i + 1] : undefined;
}

async function main() {
  const update = process.argv.includes('--write-baseline');
  const addNew = process.argv.includes('--add-new');
  if (process.argv.includes('--update')) throw new Error('--update はありません。基準値を書くのは --write-baseline です');
  if (update && addNew) throw new Error('--write-baseline と --add-new は一緒に使えません（--write-baseline は全項目、--add-new は足りない項目だけを書きます）');
  const runs = Number(argValue('--runs') ?? RUNS);
  if (!Number.isInteger(runs) || runs < 1) throw new Error(`--runs には 1 以上の整数を書いてください（${argValue('--runs')}）`);
  const waitMin = Number(argValue('--wait-min') ?? 30);
  const maxDiscard = Number(argValue('--max-discard') ?? 6);
  const jsonOut = argValue('--json');
  // 混み具合を見ずに測る（道具を直すとき。値は混み具合で揺れるので、基準値とは比べず、書きもしない）
  const ignoreBusy = process.argv.includes('--ignore-busy');
  if (ignoreBusy && (update || addNew)) throw new Error('--ignore-busy で測った値は、基準値に書けません（--write-baseline・--add-new と一緒に使えません）');
  // 基準値は PC ごと。この PC の基準値が無ければ、測らずに止める（通さない）。混んでいる時に初めて回して、遅い値が
  //   基準になるのを避けるため、基準値を作るのは --write-baseline だけにする（PC が空いたときに測ってコミットする）
  const cpu = machineKey();
  const data = existsSync(BASELINE) ? JSON.parse(readFileSync(BASELINE, 'utf8')) : undefined;
  const base = baselineFor(data, cpu);
  //   --json だけを付けたときは、基準値が無くても測って値を書く（基準値を作る前の、揺れの測り。比べない）
  if (!base && !update && !ignoreBusy && !jsonOut) {
    console.error(
      `この PC（${cpu}）の基準値がありません（${relative(process.cwd(), BASELINE)}）。PC が空いているときに ` +
        'node tools/perf/run.mjs --write-baseline で測って書き、コミットしてください（docs/PERF.md の「性能の基準の関門」）',
    );
    return 3;
  }

  const samples = [];
  let discarded = 0;
  while (samples.length < runs) {
    const why = ignoreBusy ? null : await waitQuiet(waitMin);
    if (why) {
      console.error(`\nこの PC が ${waitMin} 分待っても混んでいるので、測れませんでした（${why}）`);
      return 2;
    }
    process.stdout.write(`測定 ${samples.length + 1}/${runs} … `);
    const s = { ...(await measureBig()), ...(await measureMany()) };
    // 回の途中でほかのビルドが始まったら、その回は捨てる（値に混ざっているかもしれない）
    const after = ignoreBusy ? null : busyReason(machineLoad());
    console.log(Object.keys(METRICS).map((k) => `${k}=${fmt(s[k], METRICS[k].unit)}`).join(' ') + (after ? `  → 捨てる（${after}）` : ''));
    if (after) {
      if (++discarded > maxDiscard) {
        console.error(`\n混んだ回が ${discarded} 回あり、測れませんでした（${after}）`);
        return 2;
      }
      continue;
    }
    samples.push(s);
  }
  const all = mediansOf(samples);
  const current = Object.fromEntries(Object.keys(METRICS).map((k) => [k, all[k]]));
  if (jsonOut) writeFileSync(jsonOut, JSON.stringify({ machine: machineInfo(), samples, medians: all }, null, 2) + '\n');

  console.log(`\n内訳（${runs} 回の中央値。判定には使わない）`);
  for (const [k, m] of Object.entries(DETAILS)) console.log(`  ${m.label}: ${fmt(all[k], m.unit)}${m.unit}`);
  const shaky = shakyOf(samples);
  if (shaky.length) console.log(`\n注意: 揺れが大きい項目があります（${shaky.join('・')}。回ごとの幅が中央値の ${SHAKY * 100}% を超えた）`);

  // Electron 版の基準値（同じ PC）と並べる（判定には使わない。劣化の一覧に載せるかを人が決める）
  if (existsSync(ELECTRON_BASELINE)) {
    const e = baselineFor(JSON.parse(readFileSync(ELECTRON_BASELINE, 'utf8')), cpu);
    if (e) {
      console.log(`\nElectron 版の基準値（${e.version}・${e.date}）と並べる（jade-rs ÷ Electron 版）`);
      for (const r of compareElectron(all, e.metrics)) {
        if (r.electron == null) continue;
        const mark = r.worse ? '[遅い]' : r.scope ? '[範囲が違う]' : '[同じくらいか速い]';
        console.log(`  ${mark} ${r.label}: ${fmt(r.value, r.unit)}${r.unit} / Electron 版 ${fmt(r.electron, r.unit)}${r.unit} (${r.ratio.toFixed(2)} 倍)`);
        if (r.scope) console.log(`      （${r.scope}）`);
      }
    }
  }

  if (ignoreBusy) {
    console.log('\n--ignore-busy で測ったので、基準値とは比べません（混み具合を見ていない）');
    return 0;
  }
  if (!base && !update) {
    console.log(`\nこの PC の基準値が無いので、比べません（回ごとの値は ${jsonOut}）`);
    return 0;
  }

  const commit = (() => {
    try {
      return execFileSync('git', ['rev-parse', '--short', 'HEAD'], { cwd: REPO, encoding: 'utf8' }).trim();
    } catch {
      return null;
    }
  })();
  if (update) {
    const entry = {
      machine: machineInfo(),
      commit,
      date: new Date().toISOString().slice(0, 10),
      runs,
      metrics: Object.fromEntries(Object.entries(current).map(([k, v]) => [k, Math.round(v * 100) / 100])),
    };
    writeFileSync(BASELINE, JSON.stringify(putBaseline(data, cpu, entry), null, 2) + '\n');
    console.log(`\nこの PC（${cpu}）の基準値を書き込みました: ${relative(process.cwd(), BASELINE)}。コミットしてください`);
    return 0;
  }

  const rows = compare(base.metrics, current);
  console.log(`\n項目（${runs} 回の中央値。基準値（${base.commit ?? '?'}・${base.date}）の ${RATIO} 倍以上、かつ差が下限を超えたら劣化）`);
  for (const r of rows) {
    const mark = r.regressed ? '劣化' : r.isNew ? '新規' : 'OK';
    const ratio = r.ratio == null ? '' : ` (${r.ratio.toFixed(2)} 倍)`;
    console.log(`  [${mark}] ${r.label}: ${fmt(r.value, r.unit)}${r.unit} / 基準 ${fmt(r.base, r.unit)}${r.unit}${ratio}`);
  }
  if (addNew) {
    const { metrics, added } = addMissing(base.metrics, current);
    if (added.length) {
      writeFileSync(BASELINE, JSON.stringify(putBaseline(data, cpu, { ...base, metrics }), null, 2) + '\n');
      console.log(`\n基準値に無かった項目（${added.join('・')}）だけを書き足しました: ${relative(process.cwd(), BASELINE)}。コミットしてください`);
    } else console.log('\n基準値に無い項目はありません（書き足していません）');
  } else if (rows.some((r) => r.isNew)) {
    console.log('\n「新規」の項目は、この PC の基準値にまだ無いので、判定していません。足りない項目だけを書き足すときは --add-new');
  }
  const bad = rows.filter((r) => r.regressed);
  if (bad.length) {
    const shakyBad = bad.filter((r) => shaky.includes(r.key));
    if (shakyBad.length) console.error(`\n劣化した項目のうち、${shakyBad.map((r) => r.label).join('・')} は揺れが大きい回でした。PC が落ち着いてから測り直すと、通ることがあります`);
    console.error(`\n性能が劣化しました（${bad.map((r) => r.label).join('・')}）。原因を直すか、意図した変化なら node tools/perf/run.mjs --write-baseline で基準値を書き直してください`);
    return 1;
  }
  console.log('\n劣化はありません');
  return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(
    (code) => process.exit(code),
    (e) => {
      console.error(`\n性能の測りを最後まで回せませんでした: ${e.stack || e}`);
      process.exit(1);
    },
  );
}
