// jade-rs の E2E を回す（tools/e2e/run.ps1 から呼ぶ）。tools/e2e/cases/*.test.mjs を node:test で並べて回し、1 ケース 1 行で出す。
//
//   node tools/e2e/run.mjs                         すべてのケース
//   node tools/e2e/run.mjs --case 新規 --case 検索  名前に含む語で選ぶ（どれかを含むもの。カンマで並べてもよい）
//   node tools/e2e/run.mjs --file editing          ケースのファイルで選ぶ（cases/editing.test.mjs）
//   node tools/e2e/run.mjs --break                 期待をわざと外す（X の外した値）。すべてのケースが落ちれば正しい（終了コード 0）
//   node tools/e2e/run.mjs --jobs 8                同時に回すファイルの数（既定: 論理コア数の半分、2〜8）
//   node tools/e2e/run.mjs --repeat 10             同じケースを続けて回す（1 回目で通るかを確かめる。やり直しの仕組みは無い）
//   node tools/e2e/run.mjs --failed                前の回に落ちたケースのあるファイルを、まるごと回し直す（記録は %TEMP% に作業ツリーごと）。
//                                                  ケースは前のケースの状態に頼ることがあるので、落ちたケースだけでなくファイルごと回す。
//                                                  --failed で通っても、全部が通ったことにはならない（全部は関門で回す）
//
// 出力: OK・NG・既知（落ちると分かっている印のケースが、分かっている所で落ちた）・飛ばし を 1 行ずつ。最後に件数と全体の時間。
// NG があれば終了コード 1（--break のときは、落ちなかったケースがあれば 1）。
//
// 全部の回し（--case・--file を付けない）は、PC 全体の枠（lib の takeRunSlot。2 本）を取ってから回す。空くまで待ち、待っている間は
// 誰が持っているかを出す。ファイルのどれかが STALL の間、何も進まなければ、そのケースと鍵の持ち主を出して、回しを止めて落とす。
import { run } from 'node:test';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, dirname, basename, resolve } from 'node:path';
import { availableParallelism, tmpdir } from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { E2E_SCALE, takeRunSlot, describeLocks, RUN_LOCKS, START_LOCKS, sweepTempDirs } from './lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const CASES = join(HERE, 'cases');

// 引数を読む。知らない指定・値の無い指定・おかしな値は、読み替えずに投げる
export function parseArgs(argv) {
  const out = { cases: [], files: [], brk: false, jobs: null, repeat: 1, failed: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const val = () => {
      const v = argv[++i];
      if (v === undefined) throw new Error(`${a} の値がありません`);
      return v;
    };
    if (a === '--case') out.cases.push(...val().split(',').filter(Boolean));
    else if (a === '--file') out.files.push(...val().split(',').filter(Boolean));
    else if (a === '--break') out.brk = true;
    else if (a === '--failed') out.failed = true;
    else if (a === '--jobs') out.jobs = Number(val());
    else if (a === '--repeat') out.repeat = Number(val());
    else throw new Error(`知らない指定: ${a}`);
  }
  // Number('') は 0、Number('4x') は NaN なので、どちらも下で止まる
  if (out.jobs !== null && !(Number.isInteger(out.jobs) && out.jobs >= 1)) throw new Error('--jobs は 1 以上の整数');
  if (!(Number.isInteger(out.repeat) && out.repeat >= 1)) throw new Error('--repeat は 1 以上の整数');
  if (out.failed && (out.cases.length || out.files.length)) throw new Error('--failed は --case・--file と一緒に使えません（前の回の記録で選ぶため）');
  return out;
}

// 同時に回すファイルの数の既定。アプリ 1 つは、起動と描画で CPU を使う。並べすぎると描画が詰まって遅くなるので、論理コアの半分（2〜8）
export const defaultJobs = (cores) => Math.min(8, Math.max(2, Math.floor(cores / 2)));

// --file の名前（.test.mjs あり・なし）で、ケースのファイル all から選ぶ。返す値: { files, unknown（どれにも当たらない名前） }
export function selectFiles(all, names) {
  if (!names.length) return { files: all, unknown: [] };
  const hit = (f, w) => f === w + '.test.mjs' || f === w;
  return { files: all.filter((f) => names.some((w) => hit(f, w))), unknown: names.filter((w) => !all.some((f) => hit(f, w))) };
}

// --case の語のうち、回したケースの名前（ran）のどれにも含まれない語
export const unmatchedCases = (words, ran) => words.filter((w) => !ran.some((n) => n.includes(w)));

// 前の回の記録（--failed で使う）の置き場所。作業ツリーごとに 1 つ（場所の文字から名前を作る。大文字・小文字は同じ場所）
export const stateFile = (cwd, tmp = tmpdir()) => join(tmp, `jade-e2e-rerun-${createHash('sha256').update(resolve(cwd).toLowerCase()).digest('hex').slice(0, 12)}.json`);

// 記録 { files（回したファイル）, failedFiles（落ちたケースのあるファイル） } を書く・読む（無ければ null）
export const writeRecord = (file, rec) => writeFileSync(file, JSON.stringify({ ...rec, at: new Date().toISOString() }));
export function readRecord(file) {
  try {
    return JSON.parse(readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
}

// --failed で回すファイル: 記録の落ちたファイルのうち、今あるもの（記録が無ければ投げる）
export function filesToRerun(rec, all) {
  if (!rec) throw new Error('前の回の記録がありません（先に、--failed を付けずに回します）');
  return rec.failedFiles.filter((f) => all.includes(f));
}

// ファイルがこれだけ何も進まなければ、止まったとみなす（ケースの時間切れ 120 秒・起動の順番待ち 300 秒より長く）
const STALL = Number(process.env.JADE_E2E_STALL_MS) || 10 * 60_000;

const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// 1 回分を回して、ケースごとの結果を出す。count に数を足す
async function runOnce(files, opt, jobs, count, passedInBreak) {
  const abort = new AbortController();
  const stream = run({
    signal: abort.signal,
    files: files.map((f) => join(CASES, f)),
    // ファイルごとに 1 つのプロセスで、ファイルを並べて回す（ケースごとにアプリと一時フォルダが別なので混ざらない）
    concurrency: jobs,
    isolation: 'process',
    testNamePatterns: opt.cases.length ? opt.cases.map((c) => new RegExp(escape(c))) : undefined,
    timeout: 120_000,
  });
  const pathOf = new Map(); // describe の入れ子（ファイル・深さ → 名前）
  const nameOf = (d) => {
    const parents = [];
    for (let n = 0; n < d.nesting; n++) parents.push(pathOf.get(`${d.file}\t${n}`));
    return [basename(d.file ?? '', '.test.mjs'), ...parents, d.name].join(' › ');
  };
  const secOf = (d) => ((d.details?.duration_ms ?? 0) / 1000).toFixed(1);
  // 通ったケースは、すぐには出さない。「落ちると分かっている」の知らせ（known の diagnostic）が、通った知らせの後に来るため。
  // 同じファイルの次の知らせが来たとき（か、終わり）に出す
  const pending = new Map(); // ファイル → { d, known }
  // 止まりの見張り: 回し全体で STALL の間、何の知らせも来なければ、止まったとみなす。
  //   node:test は、ケースが始まった知らせ（test:dequeue）はすぐ出すが、通った・落ちた・ファイルの終わり（test:pass・fail・summary）は、
  //   前のファイルが終わるまで出さずにためる（順番をそろえるため）。そのため、ファイルごとに「終わったか」を、その時には分けられない
  //   （ファイルごとに見たら、終わったファイルを止まったとみなし、関門 ② の回しを 2 回誤って止めた。2026-11-30）。
  //   止まったときは、まだ終わりの知らせの来ていないファイルを、最後に始まったケースと一緒に出す（このどれかで止まっている）
  let lastEvent = Date.now();
  const started = new Map(); // ファイル → { at, name }（最後に始まったケース）
  const summarized = new Set(); // 終わりの知らせ（test:summary）の来たファイル
  const touch = (d, kind) => {
    lastEvent = Date.now();
    if (!d.file || d.name === d.file) return;
    if (kind === 'start') started.set(d.file, { at: Date.now(), name: nameOf(d) });
  };
  const watch = setInterval(() => {
    const now = Date.now();
    if (now - lastEvent <= STALL) return;
    const open = [...started].filter(([f]) => !summarized.has(f));
    if (!open.length) return;
    count.ng++;
    console.log(`NG  止まった: ${Math.round(STALL / 1000)} 秒、どのファイルからも知らせが来ません。回しを止めます。終わりの知らせの来ていないファイル（このどれかで止まっている）:`);
    for (const [f, p] of open) {
      count.failedFiles.add(basename(f));
      console.log(`    ${basename(f, '.test.mjs')}: 最後に始まったケースは「${p.name}」（${Math.round((now - p.at) / 1000)} 秒前）`);
    }
    console.log(`    起動の鍵:\n${describeLocks(START_LOCKS()).replace(/^/gm, '      ')}`);
    console.log(`    全部の回しの枠:\n${describeLocks(RUN_LOCKS()).replace(/^/gm, '      ')}`);
    clearInterval(watch);
    abort.abort();
  }, 15_000);
  stream.on('test:summary', (d) => {
    lastEvent = Date.now();
    if (d.file) summarized.add(d.file);
  });
  const flush = (file) => {
    const p = pending.get(file);
    if (!p) return;
    pending.delete(file);
    if (p.known) {
      count.known++;
      count.ran.push(nameOf(p.d));
      console.log(`既知 ${nameOf(p.d)}（${secOf(p.d)} 秒）: ${p.known}`);
    } else {
      count.ok++;
      count.ran.push(nameOf(p.d));
      if (opt.brk) passedInBreak.push(nameOf(p.d));
      console.log(`OK  ${nameOf(p.d)}（${secOf(p.d)} 秒）`);
    }
  };
  // describe の入れ子の名前は、始まりの知らせで覚える（終わりの知らせは子より後に来る）
  stream.on('test:dequeue', (d) => touch(d, 'start'));
  stream.on('test:start', (d) => {
    touch(d, 'start');
    flush(d.file);
    pathOf.set(`${d.file}\t${d.nesting}`, d.name);
  });
  stream.on('test:diagnostic', (d) => {
    const p = pending.get(d.file);
    if (p && d.message.startsWith('落ちると分かっている') && p.d.line === d.line && p.d.column === d.column) p.known = d.message;
  });
  stream.on('test:pass', (d) => {
    touch(d, 'end');
    flush(d.file);
    // describe と、--case で 1 件も選ばれなかったファイル（ファイルそのものが 1 件として来る）は出さない
    if (d.details?.type === 'suite' || d.name === d.file) return;
    if (d.skip) {
      count.skip++;
      count.ran.push(nameOf(d));
      console.log(`--  ${nameOf(d)}（飛ばし: ${d.skip === true ? '' : d.skip}）`);
      return;
    }
    pending.set(d.file, { d, known: null });
  });
  stream.on('test:fail', (d) => {
    touch(d, 'end');
    flush(d.file);
    const err = d.details?.error;
    // 中のケースが落ちた describe は、ケースの方で出す
    if (d.details?.type === 'suite' && err?.failureType === 'subtestsFailed') return;
    count.ng++;
    count.ran.push(nameOf(d));
    if (d.file) count.failedFiles.add(basename(d.file));
    const msg = String(err?.cause?.message ?? err?.message ?? err)
      .split('\n')
      .map((l, i) => (i ? `    ${l}` : l))
      .join('\n');
    console.log(`NG  ${nameOf(d)}（${secOf(d)} 秒）: ${msg}`);
  });
  await new Promise((resolve) => {
    stream.on('end', resolve);
    stream.on('close', resolve);
    stream.resume();
  });
  clearInterval(watch);
  for (const f of [...pending.keys()]) flush(f);
}

async function main() {
  const opt = parseArgs(process.argv.slice(2));
  if (opt.brk) process.env.JADE_E2E_BREAK = '1';
  const all = readdirSync(CASES).filter((f) => f.endsWith('.test.mjs')).sort();
  const record = stateFile(process.cwd());
  let files;
  if (opt.failed) {
    files = filesToRerun(readRecord(record), all);
    if (!files.length) {
      console.log(`前の回に落ちたケースはありません（記録: ${record}）`);
      process.exit(0);
    }
    console.log(`前の回に落ちたケースのあるファイルを回し直します: ${files.join('・')}`);
  } else {
    const sel = selectFiles(all, opt.files);
    // 1 つでも書き間違えた名前があれば止める（当たった分だけを回して「通った」にしない）
    if (sel.unknown.length) throw new Error(`ケースのファイルがありません: ${sel.unknown.join('・')}`);
    files = sel.files;
  }
  if (!files.length) throw new Error('回すケースのファイルがありません');
  const jobs = opt.jobs ?? defaultJobs(availableParallelism());
  // 全部の回しは、PC 全体の枠を取ってから（--case・--file・--failed で一部だけ回すときは取らない）
  const release = opt.files.length || opt.cases.length || opt.failed ? () => {} : await takeRunSlot(`E2E の全部（${process.cwd()}）`);
  // 前の回（落ちた・止めた回）が残した一時フォルダを消す（持ち主の終わった物だけ）
  if (process.env.JADE_E2E_KEEP !== '1') {
    const swept = sweepTempDirs();
    if (swept) console.log(`前の回が残した一時フォルダを ${swept} 個消しました`);
  }
  const started = Date.now();
  const count = { ok: 0, ng: 0, known: 0, skip: 0, ran: [], failedFiles: new Set() };
  const passedInBreak = [];
  for (let round = 1; round <= opt.repeat; round++) {
    if (opt.repeat > 1) console.log(`--- ${round} 回目`);
    await runOnce(files, opt, jobs, count, passedInBreak);
  }
  release();
  const sec = ((Date.now() - started) / 1000).toFixed(1);
  console.log(`OK ${count.ok}・NG ${count.ng}・既知 ${count.known}・飛ばし ${count.skip}（${files.length} ファイル、同時に ${jobs}・窓の倍率 ${process.env.JADE_E2E_SCALE ?? E2E_SCALE}）。全体 ${sec} 秒`);
  // 前の回の記録（--failed で使う）。--failed の回は、まだ落ちるファイルだけを残す（続けて --failed で狭められる）
  if (!opt.brk) writeRecord(record, { files, failedFiles: [...count.failedFiles].sort() });
  if (opt.failed) console.log('--failed で回したのは、前の回に落ちたファイルだけです（全部が通ったことにはなりません）');
  // 1 件も回らなかったのは、--case・--file の書き間違い（通ったことにしない）
  if (count.ok + count.ng + count.known + count.skip === 0) {
    console.log('1 件も回りませんでした（--case・--file の名前を確かめます）');
    process.exit(1);
  }
  // --case の語のうち 1 件にも当たらなかった語（書き間違い。ほかの語が当たっても、通ったことにしない）
  const missed = unmatchedCases(opt.cases, count.ran);
  if (missed.length) {
    console.log(`どのケースの名前にも当たらなかった --case の語: ${missed.join('・')}`);
    process.exit(1);
  }
  if (opt.brk) {
    // 期待を外しても通ったケースは、何も確かめていない
    for (const n of passedInBreak) console.log(`落ちなかった（期待を X で書いていない）: ${n}`);
    process.exit(passedInBreak.length ? 1 : 0);
  }
  process.exit(count.ng ? 1 : 0);
}

// 道具のテスト（tools/e2e-run.test.mjs）が読み込むときは回さない
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main().catch((e) => {
    console.error(e.message);
    process.exit(2);
  });
}
