// jade-rs の E2E の道具。Electron 版の test/e2e/lib.js にあたる。
//   release 版の jade-gpui を、ケースごとの一時フォルダ（Vault と APPDATA）で、窓を出さずに起動する（環境変数 JADE_E2E=1）。
//   キー・文字・マウスは、OS を通さずアプリの中から窓へ流す（apps/jade-gpui/src/app/e2e）。ユーザーの画面・キーボード・マウスは使わない。
//   命令は標準入力に 1 行 1 つの JSON で送り、返事は標準出力の「@e2e 」で始まる行で受ける。
//   見るものは 4 つ: 状態（app.state()。画面の文字・フォーカス・タブ・メニュー・確認の画面・押せる所の枠）、
//   描いたもの（app.painted()。四角の地と枠の色・寸法、文字の色）、ディスクのファイル（app.file()）、起動し直した後の状態（app.restart()）。
import { spawn } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, cpSync, rmSync, readdirSync, statSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, dirname, resolve, isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
export const REPO = resolve(HERE, '..', '..');
export const EXE = process.env.JADE_E2E_EXE ?? join(REPO, 'target', 'release', 'jade-gpui.exe');
// 見本の Vault（tools/e2e/vault・vault2）
export const FIXTURES = HERE;
// E2E の窓の倍率（モニターによらない）。ケースの期待（1 画素＝0.8px の許し幅・text-ink の字の量）は、この倍率で測ってある
export const E2E_SCALE = '1.25';
// 起動して一覧を読み終えるまでの上限
const START_TIMEOUT = 20_000;
// 命令を受け付けるまでの、起動の段ごとの時間切れ。stage は起動の経過（main.rs の trace_startup）の最後の段。
//   roots の後は GPUI の土台の作り（DirectX の装置を作る所）で、ドライバーがプロセスをまたいで順に処理する。lib の鍵（START_LOCK）は
//   新しい lib を使う回どうしでしか分け合えず、鍵を持たない起動（古い lib の E2E・画面の確かめなど）とも取り合うので、ここだけ長く待つ
const START_GPU_TIMEOUT = 60_000;
export const startLimit = (stage) => (stage === 'roots' ? START_GPU_TIMEOUT : START_TIMEOUT);
// 起動の経過の最後の段（まだ書いていなければ null）
const startStage = (trace) => (existsSync(trace) ? readFileSync(trace, 'utf8').trim().split(/\r?\n/).at(-1)?.split('\t')[2] ?? null : null);
// 起動の段の鍵（PC 全体で 1 つ。ほかの会話の E2E とも分け合う）。GPUI の土台の作り（DirectX の装置を作る所）は、
//   ドライバーがプロセスをまたいで順に処理するので（この PC では 1 本 1.3 秒、8 本同時で 4.7 秒、24 本で 20 秒を超えた）、
//   同時に起動しても速くならず、起動の時間切れになっていた。起動を START_SLOTS 本ずつ通し、起動の時間切れの時計は自分の番が来てから回す。
//   1 本ずつだと、ドライバーが重ねて処理できる分を捨てて全部の回しが遅くなる（1 回 195 秒。3 本までなら重ねた分が取れる）
const START_SLOTS = 3;
const START_LOCK = (i) => join(tmpdir(), `jade-e2e-start.lock.${i}`);
// 鍵を持ったままの起動が、これより長ければ、持ち主が落ちたとみなす（ふつうは 1〜2 秒）
const START_LOCK_STALE = 90_000;
// 持ち主の書かれていない鍵を、これより古ければ外す（作ってから書くまでは、ふつう 1ms もかからない。重くても数秒）
const START_LOCK_UNOWNED = 10_000;
// 鍵を待つ上限（自分より前に並んだ起動の分）
const START_LOCK_WAIT = 300_000;

// 鍵 `lock` を 1 つ取ってみる。取れたら true。ほかが持っていれば false（持ち主が終わった・長く持ちすぎの鍵は外す。次に取れる）。
//   fs はテストで差し替える（tools/e2e-lib.test.mjs）
const LOCK_FS = { mkdirSync, writeFileSync, statSync, readFileSync, rmSync };
export function tryStartLock(lock, fs = {}, { staleMs = START_LOCK_STALE, what = null } = {}) {
  const f = { ...LOCK_FS, ...fs };
  try {
    f.mkdirSync(lock);
  } catch (e) {
    // Windows は、ほかのプロセスが鍵を外して消している途中のフォルダを作ろうとすると EPERM を返す。空いていないとみなす
    //   （まとめの枝の -Repeat 3 で、ほかの会話の E2E と同時に回したときに、shape の 1 つの describe がこれで落ちた。c8d3b1d）
    if (e.code === 'EPERM') return false;
    if (e.code !== 'EEXIST') throw e;
    if (startLockStale(lock, f, staleMs)) releaseStartLock(lock, fs);
    return false;
  }
  try {
    // 何の回か（待っている側に出す）を先に書き、持ち主は最後に書く（持ち主が読めれば、鍵はでき上がっている）
    if (what) f.writeFileSync(join(lock, 'what'), what);
    f.writeFileSync(join(lock, 'owner'), String(process.pid));
  } catch {
    // 作った直後に、ほかのプロセスが古い鍵とみなして消した、か、書けなかった。取れなかったとみなし、自分で作ったフォルダが
    //   残っていて持ち主が書かれていなければ消す（持ち主の無い鍵を残さない。ほかが取り直した鍵は消さない）
    if (startLockOwner(lock, f) === null) releaseStartLock(lock, fs);
    return false;
  }
  return true;
}

// 鍵 `lock` の持ち主（プロセスの番号）。owner が無い・空・番号でなければ null（作った直後で書く前、か、書く途中で止められた）
function startLockOwner(lock, f = LOCK_FS) {
  try {
    const n = Number(f.readFileSync(join(lock, 'owner'), 'utf8').trim());
    return Number.isInteger(n) && n > 0 ? n : null;
  } catch {
    return null;
  }
}

// 鍵 `lock` を外してよいか: 持ち主のプロセスが終わった・長く持ちすぎ（START_LOCK_STALE）・持ち主が書かれないまま
//   START_LOCK_UNOWNED たった。鍵がもう無ければ false
function startLockStale(lock, f = LOCK_FS, staleMs = START_LOCK_STALE) {
  let age;
  try {
    age = Date.now() - f.statSync(lock).mtimeMs;
  } catch {
    return false; // ちょうど外された
  }
  const owner = startLockOwner(lock, f);
  if (owner === null) return age > START_LOCK_UNOWNED;
  return age > staleMs || !alive(owner);
}

// 鍵 `lock` を外す。外せたら true。
//   ほかの起動が、鍵の owner を読んでいる・鍵を見ている瞬間に当たると、Windows は EPERM（EBUSY・ENOTEMPTY）を返す。
//   少し待ってやり直し、それでも消せなければ、投げずに false を返す（消せなかった鍵は、次に見た側が外す: 持ち主が終わった・
//   長く持ちすぎ・持ち主が書かれないまま 10 秒たった、のどれか。startLockStale）。
//   2026-11-30: main の関門 ④ で、block-cut の describe が、ここの EPERM で落ちた
export function releaseStartLock(lock, fs = {}) {
  const f = { ...LOCK_FS, ...fs };
  try {
    f.rmSync(lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 20 });
    return true;
  } catch (e) {
    if (e.code === 'EPERM' || e.code === 'EBUSY' || e.code === 'ENOTEMPTY') return false;
    throw e;
  }
}

// 鍵の場所の一覧 `locks` の、今の持ち主の説明（待っている間と、待ちきれなかったときに出す）
export function describeLocks(locks, f = LOCK_FS) {
  return locks
    .map((lock) => {
      let age;
      try {
        age = Math.round((Date.now() - f.statSync(lock).mtimeMs) / 1000);
      } catch {
        return `${lock}: 空き`;
      }
      const owner = startLockOwner(lock, f);
      if (owner === null) return `${lock}: 持ち主が書かれていない（${age} 秒前から）`;
      let what = '';
      try {
        what = `・${f.readFileSync(join(lock, 'what'), 'utf8').trim()}`;
      } catch {
        // 起動の鍵には書かない
      }
      return `${lock}: プロセス ${owner}（${alive(owner) ? '生きている' : '終わっている'}・${age} 秒前から持っている${what}）`;
    })
    .join('\n');
}

// ---------- 全部の回しの枠（PC 全体） ----------
// 全部の回し（関門の E2E・字の突き合わせ・長い無作為のテスト）を、PC 全体で RUN_SLOTS 本までにする。2026-11-30 に、10 ほどの
//   セッションがそれぞれ関門 ② の E2E を回して重なり、350 秒の回しが 560〜770 秒に延び、あちこちで時間切れが出た。
//   枠の持ち主は回しのプロセス。終われば（落ちても）次に見た側が外す。長く持つのは正しい（1 回 10 分ほど）ので、RUN_STALE までは
//   時間では外さない（RUN_STALE は、終わったプロセスの番号を別のプロセスが使い回したときの逃げ道）
const RUN_SLOTS = Number(process.env.JADE_E2E_RUN_SLOTS) || 2;
const RUN_LOCK = (i) => join(tmpdir(), `jade-e2e-run.lock.${i}`);
export const RUN_LOCKS = () => Array.from({ length: RUN_SLOTS }, (_, i) => RUN_LOCK(i));
// 枠を待つ上限と、待っていることを知らせる間隔
const RUN_WAIT = 90 * 60_000;
const RUN_NOTICE = 60_000;
const RUN_STALE = 2 * 60 * 60_000;

// 全部の回しの枠を 1 つ取る（空くまで待つ。待っている間は、誰が持っているかを出す）。返す値: 枠を返す関数（2 回呼んでもよい）。
//   label は持ち主の説明（「E2E の全部（作業ツリー）」など）。log は知らせを出す先。locks は枠の場所（テストで差し替える）
export async function takeRunSlot(label, { wait = RUN_WAIT, notice = RUN_NOTICE, log = (s) => process.stderr.write(s), locks = RUN_LOCKS() } = {}) {
  const t0 = Date.now();
  const all = locks;
  let next = t0;
  for (;;) {
    for (const lock of all) {
      if (tryStartLock(lock, {}, { staleMs: RUN_STALE, what: label })) {
        let held = true;
        const release = () => {
          if (held && startLockOwner(lock) === process.pid) releaseStartLock(lock);
          held = false;
        };
        process.on('exit', release);
        if (Date.now() - t0 > 1000) log(`E2E: 全部の回しの枠が空きました（${Math.round((Date.now() - t0) / 1000)} 秒待った）: ${lock}
`);
        return release;
      }
    }
    if (Date.now() - t0 > wait) throw new Error(`全部の回しの枠が ${wait / 60_000} 分空きません。枠の持ち主:
${describeLocks(all)}`);
    if (Date.now() >= next) {
      next += notice;
      log(`E2E: 全部の回しの枠（PC 全体で ${all.length} 本）が空くのを待っています（${Math.round((Date.now() - t0) / 1000)} 秒）:
${describeLocks(all)}
`);
    }
    await new Promise((r) => setTimeout(r, 500));
  }
}

// 起動の鍵の場所の一覧（止まったときの知らせに出す）
export const START_LOCKS = () => Array.from({ length: START_SLOTS }, (_, i) => START_LOCK(i));

// 鍵を待っている間に、待っていることと持ち主を知らせる間隔
const LOCK_NOTICE = 30_000;

// 空いている鍵を 1 つ取る（取った鍵の場所を返す）。待っている間は LOCK_NOTICE ごとに、誰が持っているかを出す
async function takeStartLock() {
  const t0 = Date.now();
  const end = t0 + START_LOCK_WAIT;
  const all = Array.from({ length: START_SLOTS }, (_, i) => START_LOCK(i));
  let notice = t0 + LOCK_NOTICE;
  while (Date.now() < end) {
    for (const lock of all) {
      if (tryStartLock(lock)) return lock;
    }
    if (Date.now() >= notice) {
      notice += LOCK_NOTICE;
      process.stderr.write(`E2E: 起動の順番を ${Math.round((Date.now() - t0) / 1000)} 秒待っています（プロセス ${process.pid}）:\n${describeLocks(all)}\n`);
    }
    // node の終わりを止めるタイマーで待つ（鍵を持つ起動がみな終わった間に、node が待たずに終わらないよう）
    await new Promise((r) => setTimeout(r, 25));
  }
  throw new Error(`起動の順番が ${START_LOCK_WAIT / 1000} 秒回ってきません。鍵の持ち主:\n${describeLocks(all)}`);
}
function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code === 'EPERM';
  }
}

// 1 つの命令の返事を待つ上限（命令は入力を流して描き直しを 1 回待つだけなので、ふつうは数十 ms）
const COMMAND_TIMEOUT = 10_000;
// ほかのアプリでの変更（app.write・fs）をアプリが拾うのを待つ上限。Electron 版の EXTERNAL_TIMEOUT と同じ考え（拾うことを確かめ、速さは見ない）
export const EXTERNAL_TIMEOUT = 15_000;

// ---------- 期待をわざと外す（-Break） ----------
// 環境変数 JADE_E2E_BREAK=1 のとき、X(正しい値, 外した値) は外した値を返す。落ちないチェックは何も確かめていないので、
// 新しいケースは、-Break で落ちることを確かめてから入れる
export const BREAK = process.env.JADE_E2E_BREAK === '1';
export function X(right, wrong) {
  return BREAK ? wrong : right;
}

// ---------- ケースの書き方 ----------
// describe・it・before・after は node:test のものをそのまま使う（ケースのファイルから直に呼ぶので、出力にケースの場所が出る）。
// 「落ちると分かっている」ケース（表の状態が none。jade-rs の動きが Electron 版と違う）は、it の本体を known で包む:
//   it('名前', known('理由', '落ちる所', async () => { ... }))
//   - 理由: jade-rs の動きがどう違うか（docs/parity-e2e.tsv のメモ・docs/regressions.md の番号）
//   - 落ちる所: 落ちたときのメッセージに含まれるはずの文字（assert のメッセージ・waitFor の message）。
//     違う所で落ちたら NG にする（準備の途中で落ちたのを「分かっている落ち方」と取り違えないため）
//   落ちる所で落ちれば通った扱い（「既知」と出す）、通れば NG（直ったのに印が残るのを止める）。-Break のときは回さない。
//   tools/parity-e2e-check.mjs は、it( の名前の直後の known( を見て、表の状態が none かを確かめる。
export { describe, it, test, before, after, beforeEach, afterEach } from 'node:test';
export function known(reason, failsAt, fn) {
  if (!reason || !failsAt || typeof fn !== 'function') throw new Error("known('理由', '落ちる所', 本体) の形で書きます");
  return async (t) => {
    if (BREAK) return t.skip('落ちると分かっているケースは -Break で回さない');
    let error = null;
    try {
      await fn(t);
    } catch (e) {
      error = e;
    }
    if (!error) throw new Error(`落ちると分かっている印（known: ${reason}）があるのに通りました。直ったなら印を外し、docs/parity-e2e.tsv の状態を e2e にします`);
    const msg = String(error.message);
    if (!msg.includes(failsAt)) {
      error.message = `落ちると分かっている所（「${failsAt}」）と違う所で落ちました: ${msg}`;
      throw error;
    }
    t.diagnostic(`落ちると分かっている（${reason}）: ${msg.split('\n')[0]}`);
  };
}

// ---------- キー ----------
// Electron 版の書き方（'Ctrl+Shift+P'・'Enter'・'ArrowUp'）を、GPUI の書き方（'ctrl-shift-p'・'enter'・'up'）にする
const KEY_NAMES = {
  enter: 'enter', return: 'enter', tab: 'tab', escape: 'escape', esc: 'escape', backspace: 'backspace', delete: 'delete',
  space: 'space', ' ': 'space', arrowup: 'up', arrowdown: 'down', arrowleft: 'left', arrowright: 'right',
  up: 'up', down: 'down', left: 'left', right: 'right', home: 'home', end: 'end', pageup: 'pageup', pagedown: 'pagedown',
};
const MODS = { ctrl: 'ctrl', control: 'ctrl', shift: 'shift', alt: 'alt', meta: 'win', win: 'win' };
export function gpuiKey(combo) {
  const parts = combo.split('+');
  let name = parts.pop();
  if (name === '') name = '+'; // 'Ctrl++'
  const mods = parts.map((m) => {
    const g = MODS[m.toLowerCase()];
    if (!g) throw new Error(`知らない修飾キー: ${m}（${combo}）`);
    return g;
  });
  const lower = name.toLowerCase();
  const key = KEY_NAMES[lower] ?? (/^f\d{1,2}$/.test(lower) ? lower : name.length === 1 ? lower : null);
  if (!key) throw new Error(`知らないキー: ${combo}`);
  return [...mods, key].join('-');
}

// 待つだけの時計は unref にする（残っても、テストのプロセスの終わりを止めない）
const sleep = (ms) => new Promise((r) => setTimeout(r, ms).unref());

// 条件を満たすまで待つ（Electron 版の waitUntil と同じ）。fn が真の値を返したらそれを返す
export async function waitUntil(fn, { timeout = 5000, interval = 20, message = '条件を満たしませんでした' } = {}) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await sleep(interval);
  }
  throw new Error(`${message}（${timeout}ms）${last instanceof Error ? `: ${last.message}` : ''}`);
}

// ---------- アプリ ----------
export class App {
  // 起動する。
  //   files: { '相対パス': 中身 }（Vault に書く）。fixture: 見本のフォルダ（tools/e2e の vault など）を Vault に写す
  //   rootName: ルートの名前（既定 'vault'。Electron 版と同じ）。roots: [{ name, files?, fixture? }] で 2 つ以上のルート
  //   roots: false でフォルダを開いていない状態（初回起動）
  //   uiState: 起動の前に APPDATA\jade-gpui\ui-state.json に書く中身（roots は上の指定で決める）。prefs: その prefs
  //   motion: 画面の動きを付けたまま動かす（既定は止める。Electron 版と同じく、動きそのものを確かめるケースだけが付ける）
  //   env: 環境変数を足す。beforeStart(app): 起動の直前に呼ぶ（Electron 版と同じ。ルートを消す・ファイルを足すなど）
  //   allowPanics: true は、ケースがわざと panic を起こして（アプリが受け止めて）記録を見るとき（errorlog）。
  //   errors.log の panic の行では落としにしない（終了コードでは、ふだんどおり落としにする）
  static async launch({ files = {}, fixture = null, rootName = 'vault', roots = null, uiState = {}, prefs = null, env = {}, beforeStart = null, motion = false, allowPanics = false } = {}) {
    const app = new App();
    app.allowPanics = allowPanics;
    app.dir = mkdtempSync(join(tmpdir(), 'jade-e2e-'));
    // 起動までのどこで投げても（beforeStart・start）、作った一時フォルダは消してから知らせる。
    //   前は、beforeStart が投げると jade-e2e-* が残った（start の中で投げる物は、前から try の中で消えていた）。2026-12-06。tools/temp-leak-check.mjs
    try {
      // 持ち主（このテストのプロセス）。回しの初めの掃除（sweepTempDirs）が、持ち主の終わった一時フォルダだけを消すため
      writeFileSync(join(app.dir, 'owner'), String(process.pid));
      app.appData = join(app.dir, 'appdata');
      mkdirSync(join(app.appData, 'jade-gpui'), { recursive: true });
      const list = roots === false ? [] : roots ?? [{ name: rootName, files, fixture }];
      app.roots = {};
      for (const r of list) {
        const dir = join(app.dir, 'roots', r.name);
        mkdirSync(dir, { recursive: true });
        if (r.fixture) cpSync(r.fixture, dir, { recursive: true });
        app.roots[r.name] = dir;
        for (const [rel, text] of Object.entries(r.files ?? {})) {
          mkdirSync(dirname(join(dir, rel)), { recursive: true });
          writeFileSync(join(dir, rel), text);
        }
      }
      app.vault = list.length ? app.roots[list[0].name] : null;
      const ui = { ...uiState };
      if (list.length) ui.roots = list.map((r) => ({ name: r.name, dir: app.roots[r.name] }));
      if (prefs) ui.prefs = { ...(ui.prefs ?? {}), ...prefs };
      // 明暗を書かない設定は「システムに合わせる」で開く。書かないと、アプリが前の版の利用者とみなして Dark にする（prefs.rs の starting_prefs）。
      //   それを確かめるケースは appearance: undefined を渡す（JSON に出ないので、書かないまま開く）
      if (ui.prefs && !('appearance' in ui.prefs)) ui.prefs = { ...ui.prefs, appearance: 'system' };
      // serde_json は BOM を読めないので、BOM なしで書く
      writeFileSync(join(app.appData, 'jade-gpui', 'ui-state.json'), JSON.stringify(ui));
      app.env = { ...(motion ? { JADE_E2E_MOTION: '1' } : {}), ...env };
      await beforeStart?.(app);
      await app.start();
    } catch (e) {
      await app.cleanup();
      throw e;
    }
    return app;
  }

  async start() {
    if (!existsSync(EXE)) throw new Error(`release 版がありません（cargo build --release -p jade-gpui）: ${EXE}`);
    // APPDATA・LOCALAPPDATA はケースの一時フォルダにする（ユーザーの %APPDATA%\Jade・jade-gpui に触らないため）。ケースの env では変えさせない
    for (const k of Object.keys(this.env)) {
      if (/^(APPDATA|LOCALAPPDATA|JADE_E2E)$/i.test(k)) throw new Error(`env の ${k} は変えられません（APPDATA はケースの一時フォルダ）`);
    }
    this.seq = 0;
    this.pending = new Map();
    this.log = '';
    this.killing = false;
    // 窓の倍率（書き間違いは、黙ってモニターの倍率に戻さず、ここで止める）
    const scale = this.env.JADE_E2E_SCALE ?? process.env.JADE_E2E_SCALE ?? E2E_SCALE;
    if (!/^\d+(\.\d+)?$/.test(scale) || Number(scale) < 0.5 || Number(scale) > 4) throw new Error(`JADE_E2E_SCALE は 0.5〜4 の数で渡します（渡された値: ${JSON.stringify(scale)}）`);
    // 起動の段は 1 本ずつ（START_LOCK）。最初の命令に返事が来たら、土台の作りは終わっているので、鍵を返す
    let lock = await takeStartLock();
    const unlock = () => {
      if (lock) releaseStartLock(lock);
      lock = null;
    };
    // exited は、今のプロセスのもの。新しいプロセスを起こすまでは、前のプロセスの終了コードのままにする
    //   （先に null にすると、起こす前に送った命令を、終わった前のプロセスに書き、返事を 10 秒待った。motion の restartDrawing）
    this.exited = null;
    this.proc = spawn(EXE, [], {
      // 起動の経過（main.rs の trace_startup）は、起動に失敗したときに添える。
      //   窓の倍率は、モニターによらず E2E_SCALE（ケース・回しが JADE_E2E_SCALE で変えられる）。前は主のモニターの倍率で描き、
      //   モニターを外して 125% から 100% になると、同じビルドの E2E が落ちた（2026-12-02。vendor の e2e_scale_override）
      //   画面の言語は、ケースが env の JADE_OS_LANG か prefs の language で選ばない限り日本語（Windows の表示言語によらない。docs/i18n.md）
      env: { ...process.env, JADE_OS_LANG: 'ja', ...this.env, JADE_E2E_SCALE: scale, APPDATA: this.appData, LOCALAPPDATA: this.appData, JADE_E2E: '1', JADE_STARTUP_TRACE: join(this.appData, 'startup-trace.log') },
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
    });
    let buf = '';
    this.proc.stdout.setEncoding('utf8');
    this.proc.stdout.on('data', (d) => {
      buf += d;
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, i).replace(/\r$/, '');
        buf = buf.slice(i + 1);
        if (!line.startsWith('@e2e ')) {
          this.addLog(line);
          continue;
        }
        const m = JSON.parse(line.slice(5));
        this.lastReplyAt = Date.now();
        const p = this.pending.get(m.id);
        if (!p) continue;
        this.pending.delete(m.id);
        clearTimeout(p.timer);
        m.ok ? p.resolve(m.value) : p.reject(new Error(m.error));
      }
    });
    this.proc.stderr.setEncoding('utf8');
    this.accepting = false;
    this.proc.stderr.on('data', (d) => {
      this.addLog(d);
      // 目印の行は、届いた分の切れ目で割れることがあるので、ためたログで探す（目印は起動の最初に 1 度だけ書く）
      if (!this.accepting && this.log.includes('E2E: 命令の受け付けを始めた')) this.accepting = true;
    });
    this.proc.stdin.on('error', () => {}); // 終わった後に書いたとき
    LIVE.add(this);
    this.closed = new Promise((r) =>
      this.proc.on('exit', (code) => {
        LIVE.delete(this);
        this.exited = code;
        for (const p of this.pending.values()) clearTimeout(p.timer), p.reject(new Error(`アプリが終了しました（${code}）\n${this.logTail()}`));
        this.pending.clear();
        r(code);
      }),
    );
    try {
      await this.untilAccepting().finally(unlock);
      // 起動が済んだとみなす条件。フォルダを開いていない初回起動（roots: false）は一覧を読まないので、beforeStart で app.readyWhen を渡す
      await this.waitFor(this.readyWhen ?? ((s) => s.ready), { timeout: START_TIMEOUT, message: '起動して一覧を読み終える' });
    } catch (e) {
      // 止めた時点でアプリが生きていたか（生きていて返事が無ければ、命令の受け付けが止まっている）と、起動の経過を添える
      const trace = join(this.appData, 'startup-trace.log');
      e.message += `\nアプリは${this.exited === null ? '生きていた' : `終わっていた（${this.exited}）`}。起動の経過:\n${existsSync(trace) ? readFileSync(trace, 'utf8').slice(-2000) : '（無い）'}`;
      // 起動しかけたアプリを止めてから知らせる（残ると、テストの終わりを止める）
      if (this.exited === null) {
        this.killing = true;
        this.proc.kill();
        await this.closed;
      }
      e.message += `\nアプリの出力の最後:\n${this.logTail()}${this.panicLog()}`;
      throw e;
    }
  }

  // アプリが落ちた・ひとりでに終わったなら、その説明（無ければ null）。
  //   - 落ちた（panic）: errlog.rs が APPDATA\jade-gpui\logs\errors.log に、kind が panic の 1 行の JSON を書く。ほかの種類の記録（error など）は
  //     ケースがわざと起こすこともある（errorlog のケース）ので、見ない
  //   - こちらが止めた（kill）のでないのに、終了コードが 0 でない
  crashed() {
    const log = join(this.appData, 'jade-gpui', 'logs', 'errors.log');
    // 記録は 1 行 1 件の JSON（errlog.rs の line。misc の 79268a7 から）。前の形（「[時刻] panic: …」）も読む
    const panicOf = (l) => {
      if (/^\[[^\]]*\] panic: /.test(l)) return l;
      try {
        const v = JSON.parse(l);
        return v?.kind === 'panic' ? `[${v.t}] panic: ${v.message}` : null;
      } catch {
        return null; // JSON でない行（書きかけ・前の形のほかの種類）は、落ちた記録ではない
      }
    };
    const panics = !this.allowPanics && existsSync(log) ? readFileSync(log, 'utf8').split(/\r?\n/).map(panicOf).filter(Boolean) : [];
    if (panics.length) return `アプリが落ちました（panic）:\n${panics.join('\n')}`;
    if (this.exited !== null && this.exited !== 0 && !this.killing) return `アプリが終わりました（終了コード ${this.exited}）\n${this.logTail()}`;
    return null;
  }

  // アプリが落ちたときの記録（errlog.rs が APPDATA\jade-gpui\logs に書く）
  panicLog() {
    const dir = join(this.appData, 'jade-gpui', 'logs');
    if (!existsSync(dir)) return '';
    return readdirSync(dir)
      .map((f) => `\n--- ${f}\n${readFileSync(join(dir, f), 'utf8').slice(-3000)}`)
      .join('');
  }

  // アプリが命令を受け付け始めるまで待つ（アプリは標準エラーに「E2E: 命令の受け付けを始めた」と書く。app/e2e/mod.rs）。
  //   時間切れは、起動の段ごと（startLimit）。止まった段を知らせに出す
  async untilAccepting() {
    const began = Date.now();
    const trace = join(this.appData, 'startup-trace.log');
    while (!this.accepting) {
      if (this.exited !== null) throw new Error(`命令を受け付ける前にアプリが終わりました（終了コード ${this.exited}）`);
      const stage = startStage(trace);
      const limit = startLimit(stage);
      if (Date.now() - began > limit) throw new Error(`起動して命令を受け付ける（${limit}ms。起動の段 ${stage ?? 'main の前'} の後で止まった）`);
      // node の終わりを止めるタイマーで待つ（unref の sleep だと、ほかに待つ物の無い台本では、node が待たずに終わる）
      await new Promise((r) => setTimeout(r, 25));
    }
  }

  addLog(text) {
    this.log = (this.log + text + '\n').slice(-20_000);
  }

  // 時間切れの見立て: 重くて間に合わなかったのか、アプリが返事をしなくなった（固まった）のか。アプリが生きているか・
  //   最後の返事からの時間・1 秒の間にアプリが使った CPU の時間・PC 全体の CPU の重さを出す
  //   CPU を測る間（3 秒ほど）も、event loop は止めない（前は止め、ほかのアプリの命令の時間切れまで遅らせた）
  async diagnose() {
    const since = this.lastReplyAt ? `最後の返事から ${((Date.now() - this.lastReplyAt) / 1000).toFixed(1)} 秒` : 'まだ返事が無い';
    if (this.exited !== null) return `見立て: アプリは終わっていた（${this.exited}。${since}）`;
    // 返事が来ているなら、アプリは動いている。待った状態にならなかった（条件が満たされない）だけ
    if (this.lastReplyAt && Date.now() - this.lastReplyAt < 2000) return `見立て: アプリは返事をしている（${since}）。待った状態にならなかった`;
    const cpu = await processCpu(this.proc.pid);
    if (!cpu) return `見立て: アプリは生きている（${since}。CPU は測れなかった）`;
    return `見立て: ${verdictOf(cpu.ms, cpu.load)}（アプリは生きている・${since}・1 秒の間にアプリが使った CPU ${cpu.ms}ms・PC の CPU ${cpu.load}%）`;
  }

  logTail(n = 15) {
    return this.log.trim().split('\n').slice(-n).join('\n');
  }

  // 命令を 1 つ送って返事を待つ
  send(cmd, args = {}) {
    if (this.exited !== null) return Promise.reject(new Error(`アプリは終了しています（${this.exited}）`));
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        this.diagnose().then((why) => reject(new Error(`命令 ${cmd} の返事がありません（${COMMAND_TIMEOUT}ms）。${why}`)));
      }, COMMAND_TIMEOUT);
      this.pending.set(id, { resolve, reject, timer });
      this.proc.stdin.write(JSON.stringify({ id, cmd, ...args }) + '\n');
    });
  }

  // 今の状態（core の項目と、領域ごとの段。apps/jade-gpui/src/app/e2e/areas）
  state() {
    return this.send('state');
  }

  // 状態が条件を満たすまで待ち、その状態を返す。時間切れなら、最後の状態の要点を添えて落とす
  async waitFor(pred, { timeout = 5000, message = '条件を満たしませんでした' } = {}) {
    let last = null;
    try {
      return await waitUntil(async () => {
        last = await this.state();
        return pred(last) ? last : null;
      }, { timeout, message });
    } catch (e) {
      // 読む前の描き直しの待ちが上限で切れていたら、前の画のまま読んだ回があることを添える（混んでいて描くのが遅れたか、の切り分け）
      if (last?.settle_timeouts) e.message += `（読む前の描き直しの待ちが、上限で ${last.settle_timeouts} 回切れていた）`;
      // 命令の返事が無くて落ちたときは、send が見立てを添えている
      if (!/返事がありません/.test(e.message)) e.message += `
${await this.diagnose()}`;
      const brief = last ? JSON.stringify({ focus: last.focus, modal: last.modal, doc: last.doc && { ...last.doc, text: last.doc.text?.slice(0, 200) }, rows: last.rows?.slice(0, 20), notice: last.notice, ask: last.ask, quick: last.quick, search: last.search }) : '（状態を読めない）';
      e.message += `\n最後の状態: ${brief}`;
      throw e;
    }
  }

  // 状態が条件を満たしたまま、ms の間変わらないことを確かめる（「一度だけ」「出ない」のように、後から崩れうる条件。
  //   waitFor は満たした時点で返るので、その後に 2 件目が出ても気づかない）
  async holds(pred, { ms = 1000, message = '条件が続きませんでした' } = {}) {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const s = await this.state();
      if (!pred(s)) throw new Error(`${message}（${ms}ms のうちに崩れた）`);
      await sleep(50);
    }
  }

  // キーを押す（Electron 版の書き方: 'Ctrl+I'・'Enter'。空白で区切ると続けて押す）
  async key(combo, times = 1) {
    const keys = combo.split(' ').filter(Boolean).map(gpuiKey).join(' ');
    for (let i = 0; i < times; i++) await this.send('key', { keys });
  }

  // 文字を入れる（IME で確定したのと同じ。Electron 版の type）
  type(text) {
    return this.send('text', { text });
  }

  // 1 字ずつキーとして押す（Electron 版の keyText）
  keyText(text) {
    return this.send('keytext', { text });
  }

  // 押せる所の、前の描画での枠（無ければ null）。{ bounds: [x, y, w, h], visible: [x, y, w, h] か null }。
  //   名前は 2 種類: アプリが e2e::target で付けた名前（'row:dir:vault/a'・'menu:名前を変更'。状態の targets にも出る）と、
  //   「#」で始まる要素の id（'#fav-pane'。描画のコードの .id(...)。'#親/子' で親の id も見る。app.elements() で一覧）
  bounds(name) {
    return this.send('bounds', { target: name });
  }

  // 押せる所が見えるまで待って、見えている枠を返す（{ x, y, w, h }）
  async target(name, { timeout = 5000 } = {}) {
    const b = await waitUntil(async () => (await this.bounds(name))?.visible, { timeout, message: `「${name}」が画面に出る` });
    const [x, y, w, h] = b;
    return { x, y, w, h };
  }

  // 押せる所が見えているか（Electron 版の「要素が表示されているか」）
  async shown(name) {
    return !!(await this.bounds(name))?.visible;
  }

  // id の付いた要素の一覧（id が prefix で始まるもの）。ケースを書くときに、押す所の id を探すのに使う
  elements(prefix = '') {
    return this.send('elements', { prefix });
  }

  // 押せる所を押す。{ button: 'right', clicks: 2, mods: 'Ctrl' }
  async click(name, { button = 'left', clicks = 1, mods = '' } = {}) {
    await this.target(name);
    await this.send('click', { target: name, button, clicks, mods: modsOf(mods) });
  }

  rightClick(name, opts = {}) {
    return this.click(name, { ...opts, button: 'right' });
  }

  // 窓の中の場所（論理ピクセル）を押す
  clickAt(x, y, { button = 'left', clicks = 1, mods = '' } = {}) {
    return this.send('click', { x, y, button, clicks, mods: modsOf(mods) });
  }

  // マウスの出来事を 1 つ（kind: down・up・move）
  //   move は、down から up までの間だけボタンを押したままの動き（ドラッグ）になり、それ以外は乗せるだけの動き（OS と同じ）
  //   move に button を渡せば、その押したままの動きにする
  mouse(kind, x, y, opts = {}) {
    const { clicks = 1, mods = '' } = opts;
    const button = opts.button ?? 'left';
    if (kind === 'down') this.pressed = button;
    const held = kind === 'move' ? (opts.button ?? this.pressed) : button;
    if (kind === 'up') this.pressed = null;
    // refresh: false で、画面の全部を描き直させずに送る（実物のマウスと同じ。描き直しを頼み忘れた不具合を見つけるため。R137）
    const refresh = opts.refresh === false ? { refresh: false } : {};
    return this.send('mouse', { kind, x, y, ...(held ? { button: held } : {}), clicks, mods: modsOf(mods), ...refresh });
  }

  // ボタンを押さずに、点 (x, y) へマウスを乗せる（押している間でも乗せるだけ）
  hover(x, y, { mods = '' } = {}) {
    return this.send('mouse', { kind: 'move', x, y, mods: modsOf(mods) });
  }

  // 本文の位置 pos（UTF-16）にカーソルを描く所 { x, y: 上の端, h: 高さ }（前の描画。その行を描いていなければ null）
  async point(pos) {
    const p = await this.area('core', 'point', { pos });
    return p && { x: p[0], y: p[1], h: p[2] };
  }

  // 本文の位置 pos の字の真ん中 { x, y }（行を描いていなければ null）。次の字が同じ行に無ければ、カーソルの所
  async charCenter(pos) {
    const a = await this.point(pos);
    if (!a) return null;
    const b = await this.point(pos + 1);
    const right = b && b.y === a.y ? b.x : a.x;
    return { x: (a.x + right) / 2, y: a.y + a.h / 2 };
  }

  // 設定を変えて、すぐ画面に当てる（{ 名前: 値 }。Electron 版の setPref。設定の画面を通さない）
  setPrefs(prefs) {
    return this.area('core', 'set_prefs', { prefs });
  }

  // 本文の倍率を 1 段上げる（1）・下げる（-1）・100% に戻す（0）。新しい倍率を返す
  zoom(step) {
    return this.area('core', 'zoom', { step });
  }

  // 押せる所の真ん中にマウスを乗せ、出た吹き出しの文字を返す（timeout までに出なければ null。Electron 版の title 属性）
  async tooltip(name, { timeout = 3000 } = {}) {
    const { x, y, w, h } = await this.target(name);
    await this.mouse('move', x + w / 2, y + h / 2);
    try {
      const tip = await waitUntil(async () => (await this.elements('tooltip:')).find((e) => e.visible), { timeout, message: '吹き出しが出る' });
      return tip.id.slice('tooltip:'.length);
    } catch {
      return null;
    }
  }


  // 押せる所の上でホイールを回す（dy が正なら下へ）
  async scroll(name, dy, dx = 0) {
    await this.target(name);
    return this.send('scroll', { target: name, dx, dy: -dy });
  }

  // 窓の中の大きさを w×h（論理ピクセル）にする（Electron 版の Emulation.setDeviceMetricsOverride）。変わるまで待つ。
  //   初めの大きさ（1280×800）は app.viewport0 に覚える（戻すときは app.resize(...app.viewport0)）
  async resize(w, h) {
    this.viewport0 ??= (await this.state()).viewport;
    return this.send('resize', { w, h });
  }

  // 押せる所の上で、マウスのホイールを notches 目盛り回す（正は手前＝下へ。Electron 版の deltaY 120 が 1 目盛り）。
  //   Windows と同じく、1 目盛りは OS の設定「一度にスクロールする行数」の行の量で、Shift を押すと横向きになる。
  //   lines を渡すと、OS の設定の代わりにその行数で送る（0xffffffff は「1 画面ずつ」）
  async wheel(name, notches = 1, { mods = '', lines } = {}) {
    await this.target(name);
    return this.send('wheel', { target: name, notches, lines, mods: modsOf(mods) });
  }

  // 窓の中の場所で、マウスのホイールを回す
  wheelAt(x, y, notches = 1, { mods = '', lines } = {}) {
    return this.send('wheel', { x, y, notches, lines, mods: modsOf(mods) });
  }

  // 押せる所の枠に重なる、描いたもの（{ quads, glyphs, underlines, … }。色は #rrggbbaa、寸法は論理ピクセル）。
  //   name は押す所の名前か、枠 { x, y, w, h }（論理ピクセル。本文の中の字など、名前の無い所を読む）
  async painted(name) {
    if (typeof name !== 'string') return this.send('painted', name);
    await this.target(name);
    return this.send('painted', { target: name });
  }

  // 描いた画面の画素を読む（表示する前の画を写し取る。Electron 版の capturePage・canvas の getImageData にあたる）。
  //   name は押す所の名前か { x, y, w, h }（論理ピクセル）。返す値の at(x, y) は、その枠の左上からの論理ピクセルの所の色（#rrggbbaa）
  async pixels(name) {
    const args = typeof name === 'string' ? (await this.target(name), { target: name }) : name;
    const p = await this.send('pixels', args);
    const data = Buffer.from(p.rgba, 'base64');
    const hex2 = (v) => v.toString(16).padStart(2, '0');
    return {
      ...p,
      data,
      // 物理ピクセルの (px, py)（枠の左上から）の色
      rawAt(px, py) {
        const i = (py * p.w + px) * 4;
        return `#${hex2(data[i])}${hex2(data[i + 1])}${hex2(data[i + 2])}${hex2(data[i + 3])}`;
      },
      // 論理ピクセルの (x, y)（枠の左上から）の色
      at(x, y) {
        return this.rawAt(Math.min(p.w - 1, Math.floor(x * p.scale)), Math.min(p.h - 1, Math.floor(y * p.scale)));
      },
    };
  }

  // 窓が active になった・外れたことにする（ほかのアプリから戻ったときの読み直しなど）
  activate(active = true) {
    return this.send('activate', { active });
  }

  // 領域の命令（apps/jade-gpui/src/app/e2e/areas の command）
  area(area, name, args = {}) {
    return this.send(`${area}.${name}`, args);
  }

  // サイドバーの一覧を絞り込む欄を出して、フォーカスする（ふだんは欄でなく、検索の窓を開く行 #search-open が出ている）
  async openFilter() {
    await this.key('Ctrl+Shift+F');
    return this.target('#search-field');
  }

  // コマンドパレットから実行する（Electron 版の command）
  async command(label) {
    await this.key('Ctrl+Shift+P');
    await this.waitFor((s) => s.quick !== null && s.focus === 'quick', { message: 'コマンドパレットが開く' });
    await this.type(label);
    await this.waitFor((s) => s.quick?.endsWith(label), { message: `パレットに「${label}」が入る` });
    await this.key('Enter');
  }

  // 一覧（ツリー）の行を押してメモを開く（Electron 版の openMemo。仮開きのタブで開く）。
  //   同じ題のメモが 2 つあるときは、file（'vault/題.md' の形。ルートの名前/相対パス）で選ぶ
  async openMemo(title, file = null) {
    const s = await this.waitFor((s) => s.memos.some((m) => m.title === title && (!file || m.file === file)), { message: `メモ「${title}」がありません` });
    const f = file ?? s.memos.find((m) => m.title === title).file;
    await this.click(`row:memo:${f}`);
    return this.waitFor((s) => s.doc?.file === f, { message: `「${title}」が開きません` });
  }

  // Ctrl+P の欄でメモを開く。file を渡せば、そのファイルが開くまで待つ（渡さなければ、題の欄がその題になるまで）
  async quickOpen(title, file = null) {
    await this.key('Ctrl+P');
    await this.waitFor((s) => s.focus === 'quick', { message: 'Ctrl+P の欄が開く' });
    await this.type(title);
    await this.waitFor((s) => s.quick === title, { message: `Ctrl+P の欄に「${title}」が入る` });
    await this.key('Enter');
    if (file) return this.waitFor((s) => s.doc?.file === file && s.quick === null, { message: `「${file}」が開く` });
    return this.waitFor((s) => s.doc?.title === title && s.quick === null, { message: `「${title}」が開く` });
  }

  // 本文を text にし、カーソルを pos（UTF-16 の位置。無ければ末尾）に置いて、本文にフォーカスする（Electron 版の setDoc）。
  //   閲覧専用でも置き換える（CodeMirror の dispatch と同じ）。Ctrl+Z で戻せ、未保存になる
  setDoc(text, pos = null) {
    return this.area('core', 'set_doc', { text, pos });
  }

  // 本文を、ファイルを読み直したのと同じく text に入れ替え、カーソルを先頭に置く。元に戻すの履歴は空になり、保存済みになる
  //   （Electron 版の randomops の mount。無作為の操作のテストが、並びごとに最初の本文から始めるために使う）。
  //   前と同じ本文でも、編集欄の状態（畳み・測った行の高さ・スクロール・上下の移動の横の位置）は、タブを開き直したのと同じに
  //   作り直す（editor/e2e.rs の e2e_load_doc。E2E load-doc-fresh）
  loadDoc(text) {
    return this.area('core', 'load_doc', { text });
  }

  // 本文の from〜to（UTF-16 の位置）を選び、本文にフォーカスする（Electron 版の select）
  select(from, to = from) {
    return this.area('core', 'select', { from, to });
  }

  // クリップボード（E2E のクリップボード。アプリのプロセスの中だけで、ユーザーの OS のクリップボードには触らない）
  async clipboard() {
    return (await this.state()).clipboard;
  }
  setClipboard(text) {
    return this.area('core', 'set_clipboard', { text });
  }

  // ファイル・フォルダを選ぶ画面の答えを、後ろに並べる（OS の画面は出さない。画面を出すたびに先頭から 1 つ使う）。
  //   答えの 1 つは [パス, …] か null（やめた）。答えが無いときは、開く画面はやめたことに、
  //   保存先の画面は exportDir に勧めた名前で保存したことにする（Electron 版の KM_TEST_EXPORT_DIR と同じ）
  pick(...answers) {
    return this.area('core', 'pick', { answers });
  }

  // 出した選ぶ画面（出した順）。[{ kind: 'open', folders, multiple, filter, ok_label } | { kind: 'save', dir, name }]
  async picks() {
    return (await this.state()).picks;
  }

  // 保存先の画面に答えを並べなかったときに書く所（Electron 版の app.exportDir）
  get exportDir() {
    return join(this.appData, 'jade-gpui', 'e2e-export');
  }

  // 前に消してからの、画面のスレッドが 1 回でふさがった時間の一番長いもの（ミリ秒）。reset なら読んだ後に消す
  //   （e2e/mod.rs の start_stall_meter。何もしていなくても、OS のタイマーの粗さ・描くのにかかる時間の分、16ms ほどは出る）
  stall({ reset = true } = {}) {
    return this.send('stall', { reset });
  }

  // E2E のごみ箱に入っている名前（削除したメモ・フォルダ。ユーザーの OS のごみ箱は使わない。同じ名前は「名前 (2).md」）
  trashed() {
    const dir = join(this.appData, 'jade-gpui', 'e2e-trash');
    return existsSync(dir) ? readdirSync(dir).sort() : [];
  }

  // 既定のアプリ・ブラウザ・エクスプローラーで開いたはずのもの（開かずに記録したもの。出た順）。
  //   [{ kind: 'open'（既定のアプリ）| 'url'（ブラウザ）| 'reveal'（エクスプローラーで場所を開く）, target }]。Electron 版の openedUrls
  outside() {
    const file = join(this.appData, 'jade-gpui', 'e2e-outside.log');
    if (!existsSync(file)) return [];
    return readFileSync(file, 'utf8').split(/\r?\n/).filter(Boolean).map((l) => JSON.parse(l));
  }

  // 本文（Electron 版の doc）
  async doc() {
    return (await this.state()).doc?.text ?? null;
  }

  // 確認の画面のボタンを押す（Electron 版の answer）
  async answer(label) {
    await this.waitFor((s) => s.ask?.buttons?.includes(label), { message: `確認の画面に「${label}」` });
    await this.click(`ask:${label}`);
  }

  // ---------- ディスク ----------
  // rel は Vault（root を渡せばそのルート）からの相対パスか、絶対パス
  path(rel, root = null) {
    // 絶対パスなら、そのまま（exportDir の中など）
    if (isAbsolute(rel)) return rel;
    return join(root ? this.roots[root] : this.vault, rel);
  }
  file(rel, root = null) {
    return readFileSync(this.path(rel, root), 'utf8');
  }
  exists(rel, root = null) {
    return existsSync(this.path(rel, root));
  }
  // ほかのアプリが書いたのと同じく、ファイルを書く
  write(rel, text, root = null) {
    const p = this.path(rel, root);
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, text);
  }
  ls(rel = '.', root = null) {
    return readdirSync(this.path(rel, root));
  }
  // ファイルが条件を満たすまで待つ（無いファイルは null を渡す）
  waitFile(rel, pred, opts = {}) {
    return waitUntil(() => pred(this.exists(rel) ? this.file(rel) : null), { message: `${rel} が条件を満たす`, ...opts });
  }
  // APPDATA\jade-gpui の中のファイル（ui-state.json など。JSON なら読んで返す）
  appFile(rel) {
    const text = readFileSync(join(this.appData, 'jade-gpui', rel), 'utf8');
    return rel.endsWith('.json') ? JSON.parse(text) : text;
  }

  // APPDATAjade-gpui の ui-state.json を書き換える（起動していない間に。Electron 版が roots.json・ui-state.json を書くのと同じ）
  editUiState(fn) {
    const file = join(this.appData, 'jade-gpui', 'ui-state.json');
    const ui = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {};
    writeFileSync(file, JSON.stringify(fn(ui) ?? ui));
  }

  // ---------- 閉じる・起動し直す ----------
  // 窓の × と同じく閉じて、終わるまで待つ。終わらなければ止める。
  //   落ちていた・終了コードが 0 でなかった（閉じる途中の下書きの保存などで落ちた）ときは投げる
  // timeout: 終わるのを待つ長さ（終了の待ちの上限を越える遅いディスクのケースで延ばす）
  async close({ keep = false, timeout = 10_000 } = {}) {
    try {
      if (this.exited === null) {
        await this.send('close').catch(() => {});
        const code = await Promise.race([this.closed, sleep(timeout).then(() => 'timeout')]);
        if (code === 'timeout') {
          this.killing = true;
          this.proc.kill();
          await this.closed;
          throw new Error(`閉じても終わりませんでした\n${this.logTail()}`);
        }
      }
      const why = this.crashed();
      if (why) throw new Error(why);
    } finally {
      if (!keep) await this.cleanup();
    }
  }

  // 閉じて、同じ Vault と APPDATA で起動し直す
  async restart() {
    await this.close({ keep: true });
    await this.start();
  }

  // 止めて片付ける（describe の after・withApp の終わり）。止める前に落ちていた・ひとりでに終わっていたら投げる
  //   （最後の確かめの後でアプリが落ちても、OK にしないため）
  async kill() {
    const why = this.crashed();
    if (this.exited === null) {
      this.killing = true;
      this.proc.kill();
      await this.closed;
    }
    await this.cleanup();
    if (why) throw new Error(why);
  }

  // 一時フォルダを消す。アプリが終わった後も、WebView2（図・PDF）のプロセスがしばらく APPDATA の中の
  //   jade-gpui\webview\profile をつかんでいて、すぐには消せない（2026-11-29、残った一時フォルダの 6 割がこれだった）。
  //   つかみ終わるまで、間を置いて 15 秒ほど消し直す。消せなければ、残ったことを出す（結果は変わらない）
  async cleanup() {
    if (process.env.JADE_E2E_KEEP === '1') return;
    try {
      await rm(this.dir, { recursive: true, force: true, maxRetries: 60, retryDelay: 250 });
    } catch (e) {
      console.error(`一時フォルダを消せませんでした（${this.dir}）: ${e.message}`);
    }
  }
}

function modsOf(mods) {
  return mods ? mods.split('+').map((m) => MODS[m.toLowerCase()] ?? m.toLowerCase()).join('-') : '';
}

// ケースごとにアプリを起動し、終わったら必ず止める。fn(app) の中で確かめる。
//   使い方: it('名前', () => withApp({ files: { 'a.md': '...' } }, async (app) => { ... }))
export async function withApp(opts, fn) {
  const app = await App.launch(opts);
  try {
    await fn(app);
  } catch (e) {
    // 落ちたのが原因なら、それを先に書く
    const why = app.crashed();
    e.message = (why ? `${why}\n` : '') + `${e.message}\nアプリの出力の最後:\n${app.logTail()}`;
    await app.kill().catch(() => {});
    throw e;
  }
  // ケースが通っても、アプリが落ちていた・ひとりでに終わっていたら落とす
  await app.kill();
}

// アプリを count 本、同時に起動する。launch は 1 本を起動する関数（既定は App.launch）。
//   1 本でも起動に失敗したら、全部の起動が終わるのを待ち、起動できた物をすべて止めてから、最初の失敗を投げる。
//   Promise.all だと、失敗を先に投げて、後から起動できた物を誰も止めない。2026-12-12 の関門 ① で、5 本の 1 本が
//   起動に失敗し、残った 4 本が node --test を終わらせず、3 時間以上ほかの会話の関門を止めた
export async function launchAll(count, launch = () => App.launch()) {
  const results = await Promise.allSettled(Array.from({ length: count }, () => launch()));
  const failed = results.find((r) => r.status === 'rejected');
  if (!failed) return results.map((r) => r.value);
  // 止めるときの失敗（落ちていた、など）は、起動の失敗より後のことなので、投げずにほかの物を止め続ける
  await Promise.allSettled(results.filter((r) => r.status === 'fulfilled').map((r) => r.value.kill()));
  throw failed.reason;
}

// 動いているアプリ。テストのプロセスが終わるときに、残っていれば止めて一時フォルダを消す
//   （node:test が時間切れでケースを打ち切ると、withApp・after の後片付けが回らないため）
const LIVE = new Set();
process.on('exit', () => {
  for (const app of LIVE) {
    try {
      app.proc.kill();
    } catch {
      // もう終わっている
    }
    if (process.env.JADE_E2E_KEEP !== '1') {
      try {
        rmSync(app.dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
      } catch {
        // テストのプロセスの終わりなので、残っても次の回の結果は変わらない
      }
    }
  }
});

// プロセスのメモリ（MB）。Private Bytes（priv）と Working Set（ws）。pid のプロセスと、その子のプロセスの合計。
//   tools/bench-image-lib.mjs の memory と同じく、Win32_Process を外から PowerShell で読む（GPU のメモリは読まない。速さのため）
import { execFileSync, execFile } from 'node:child_process';
// 時間切れの見立ての文。ms: 1 秒の間にアプリが使った CPU の時間、load: PC 全体の CPU の重さ（%）。
//   PC の CPU が埋まっているときは、アプリが CPU を使えていないのが、固まったからか、順番が回ってこないからかを分けられない
//   （2026-11-30 の関門 ②: PC の CPU 100% の中で、アプリが 1 秒に 0〜16ms しか使えず、単独で回し直すと通った）
export function verdictOf(ms, load) {
  if (ms >= 20) return '重くて間に合わなかった見込み';
  if (load >= 80) return 'PC の CPU が埋まっていて、アプリに CPU が回っていない（固まったかは、この重さでは分けられない）';
  return 'アプリが返事をしなくなった（固まった）見込み';
}

// プロセス pid が 1 秒の間に使った CPU の時間（ms）と、PC 全体の CPU の重さ（%）。測れなければ null（時間切れの見立てに使う）
//   PowerShell は execFile で回し、待つ間も event loop を止めない
export function processCpu(pid) {
  const script = `$p = Get-Process -Id ${Number(pid)} -ErrorAction Stop; $a = $p.TotalProcessorTime; Start-Sleep -Milliseconds 1000; $p.Refresh()
"$([long]($p.TotalProcessorTime - $a).TotalMilliseconds) $((Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average)"`;
  return new Promise((resolve) =>
    execFile('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8', timeout: 20_000, windowsHide: true }, (err, out) => {
      // 測れない（プロセスが終わっていた・PowerShell が時間切れ）ときは null。見立ての文で「測れなかった」と出す
      if (err) return resolve(null);
      const [ms, load] = out.trim().split(/\s+/).map(Number);
      resolve(Number.isFinite(ms) ? { ms, load: Math.round(load) } : null);
    }),
  );
}

// 残った一時フォルダ（%TEMP%\jade-e2e-*）を消す。持ち主（owner）のプロセスが終わったもの、と、持ち主の書かれていない古いもの
//   （owner を書く前の lib の回の物。今動いているかが分からないので、keepMs より古いものだけ）。鍵のフォルダは消さない。
//   返す値: 消した数。2026-11-30 に、落ちた回・止めた回の 1,810 個が残っていた
export function sweepTempDirs({ root = tmpdir(), keepMs = 12 * 60 * 60_000 } = {}) {
  let n = 0;
  for (const name of readdirSync(root)) {
    if (!name.startsWith('jade-e2e-') || /\.lock\.\d+$/.test(name)) continue;
    const dir = join(root, name);
    try {
      const st = statSync(dir);
      if (!st.isDirectory()) continue;
      let owner = null;
      try {
        owner = Number(readFileSync(join(dir, 'owner'), 'utf8').trim()) || null;
      } catch {
        // 持ち主が書かれていない
      }
      const gone = owner ? !alive(owner) : Date.now() - st.mtimeMs > keepMs;
      if (!gone) continue;
      rmSync(dir, { recursive: true, force: true });
      n++;
    } catch {
      // ちょうど消された・つかまれていて消せない（次の回で消す）
    }
  }
  return n;
}

export function processMemory(pid) {
  const script = `$m = Get-CimInstance Win32_Process -Filter "ProcessId=${Number(pid)} OR ParentProcessId=${Number(pid)}"
"$([long]($m | Measure-Object PrivatePageCount -Sum).Sum) $([long]($m | Measure-Object WorkingSetSize -Sum).Sum)"`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
  const [priv, ws] = out.split(/\s+/).map(Number);
  const mb = (n) => Math.round(n / 1024 / 1024);
  return { priv: mb(priv), ws: mb(ws) };
}
