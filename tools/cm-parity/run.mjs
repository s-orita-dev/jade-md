// CodeMirror 6（Electron 版）と jade-rs の編集欄の突き合わせを回す（docs/cm-parity.md）。
//   node tools/cm-parity/run.mjs table [--doc 名前] [--key 名前の一部] [--limit N]   … 場面の表（本文 × 置く所 × 操作 1 つ）
//   node tools/cm-parity/run.mjs random --seed S --runs N [--max-ops K]             … 無作為の並び（種つき。食い違いは縮める）
//   node tools/cm-parity/run.mjs replay '<並びの JSON>'                              … 1 つの並びをやり直し、操作ごとの両側を出す
//   node tools/cm-parity/run.mjs table --quick --check tools/cm-parity/known-quick.json … 短い表を既知の件数と比べる（関門 ②・④）。
//       増えた組・新しく出た組があれば終了コード 1。Electron 版が無ければ、飛ばしたと出して 0
//   node tools/cm-parity/run.mjs table [--quick] --write-known <file>               … 今の結果を既知の件数として書く（直した波を取り込んだ後）
//   node tools/cm-parity/run.mjs bindings                                           … 編集欄の割り当てを cm-bindings.json に書く
//   jade-rs は release 版（JADE_E2E_EXE で替えられる）、Electron 版は C:\projects\Jade（JADE_ELECTRON_REPO）を読むだけで使う。
//   結果は target/cm-parity/<名前>.jsonl（食い違い 1 つにつき 1 行）と、まとめを標準出力に出す。
import { mkdirSync, writeFileSync, appendFileSync, readFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchBoth } from './sides.mjs';
import { Cm, JADE_ELECTRON } from './cm.mjs';
import { countGroups, report, readKnown, writeKnown } from './known.mjs';
import { play } from './compare.mjs';
import { tableCases, randomRun, describeOp, QUICK_DOCS } from './vocab.mjs';
import { rng, shrink } from '../e2e/random/rng.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, '..', '..', 'target', 'cm-parity');

const [mode, ...rest] = process.argv.slice(2);
const arg = (name, def = null) => {
  const i = rest.indexOf(`--${name}`);
  return i >= 0 ? rest[i + 1] : def;
};

if (mode === 'bindings') {
  const cm = await Cm.launch();
  try {
    await cm.load('', 800, 600);
    const keys = [...new Set((await cm.eval('cm.bindings()')).map((b) => b.key))].sort();
    writeFileSync(join(HERE, 'cm-bindings.json'), JSON.stringify(keys, null, 1) + '\n');
    console.log(`${keys.length} 個の割り当てを cm-bindings.json に書きました`);
  } finally {
    await cm.close();
  }
  process.exit(0);
}

// 関門で回すとき、Electron 版（とビルド済みの CodeMirror）が無い所では、比べずに飛ばしたと出す（何も比べずに OK と出さない）
if (arg('check') && !['node_modules/electron/dist/electron.exe', 'renderer/vendor/codemirror.js'].every((f) => existsSync(join(JADE_ELECTRON, f)))) {
  console.log(`--  編集欄の突き合わせ（Electron 版が ${JADE_ELECTRON} に無いか、npm install・renderer/vendor のビルドが済んでいないので飛ばした）`);
  process.exit(0);
}

mkdirSync(OUT, { recursive: true });
let both = await launchBoth();
const visibleLines = Math.floor((both.rs.viewBottom - both.rs.viewTop) / 28.8);

// 1 つの並びを流す。どちらかが落ちた・返事が無いときは、両側を起こし直して「error」として返す
async function safePlay(run) {
  try {
    return await play(both, run, { visibleLines });
  } catch (e) {
    await Promise.allSettled([both.cm.close(), both.rs.close()]);
    both = await launchBoth();
    return { error: String(e?.message ?? e).slice(0, 800) };
  }
}

const sig = (r, res) => {
  const d = res.stateAt ?? res.view;
  return `${res.stateAt ? 'state' : 'view'}:${d.kind}\t${d.op}\t${r.doc}`;
};

const counts = new Map();
let runs = 0;
let stateDiffs = 0;
let viewDiffs = 0;
let knownDiffs = 0;
let errors = 0;
let skipped = 0;
const file = join(OUT, `${mode}${rest.includes('--quick') ? '-quick' : ''}${arg('doc') ? `-${arg('doc')}` : ''}${arg('key') ? '-key' : ''}${arg('seed') ? `-${arg('seed')}` : ''}.jsonl`);
writeFileSync(file, '');
const record = (o) => appendFileSync(file, JSON.stringify(o) + '\n');

function tally(run, res) {
  runs++;
  if (res.error) {
    errors++;
    record({ run, error: res.error });
    return;
  }
  skipped += res.skipped;
  if (res.stateAt) stateDiffs++;
  if (res.view) viewDiffs++;
  if (res.known) knownDiffs++;
  for (const r of [res.stateAt && { stateAt: res.stateAt }, res.view && { view: res.view }].filter(Boolean)) {
    const k = `${res.known && r.stateAt ? '既知 ' : ''}${sig(run, r)}`;
    counts.set(k, (counts.get(k) ?? 0) + 1);
  }
  if (res.stateAt || res.view) record({ run, ...res });
}

const t0 = Date.now();
if (mode === 'table') {
  let cases = tableCases();
  if (rest.includes('--quick')) cases = cases.filter((c) => QUICK_DOCS.includes(c.doc));
  if (arg('doc')) cases = cases.filter((c) => c.doc === arg('doc'));
  if (arg('key')) cases = cases.filter((c) => describeOp(c.ops[0]).includes(arg('key')));
  if (arg('limit')) cases = cases.slice(0, Number(arg('limit')));
  for (const [i, c] of cases.entries()) {
    tally(c, await safePlay(c));
    if (i % 200 === 199) console.error(`… ${i + 1}/${cases.length}（${Math.round((Date.now() - t0) / 1000)} 秒）`);
  }
} else if (mode === 'random') {
  const seed = Number(arg('seed', Date.now() % 1e9));
  const n = Number(arg('runs', 50));
  const maxOps = Number(arg('max-ops', 12));
  const r = rng(seed);
  // --avoid 表の結果.jsonl: その表で、選択の無いカーソルから 1 つだけで、4 つ以上の本文で本文・選択が食い違った操作
  //   （割り当てが無い・決まりが違う物。どこで押しても食い違う）は並べない。並びの多くがそこで止まり、
  //   組み合わせでだけ出る食い違いに届かないため。表で 1 つだけで食い違ったことのあるほかの操作（known）は並べるが、
  //   そこで食い違ったら「既知」として数え、縮めない
  const avoid = new Set();
  const known = new Set();
  // --skip-docs crlf,image: その本文の候補は並びに使わず、避ける操作を決めるときにも数えない
  const skipDocs = (arg('skip-docs') ?? '').split(',').filter(Boolean);
  if (arg('avoid')) {
    const docsOf = new Map();
    for (const line of readFileSync(arg('avoid'), 'utf8').split('\n').filter(Boolean)) {
      const rec = JSON.parse(line);
      if (skipDocs.includes(rec.run.doc) || !rec.stateAt || rec.run.ops.length !== 1) continue;
      const name = describeOp(rec.run.ops[0]);
      known.add(name);
      if (rec.run.start[0] !== rec.run.start[1]) continue;
      if (!docsOf.has(name)) docsOf.set(name, new Set());
      docsOf.get(name).add(rec.run.doc);
    }
    for (const [name, docs] of docsOf) if (docs.size >= 4) avoid.add(name);
    console.log(`並べない操作（${avoid.size}）: ${[...avoid].join('・')}`);
  }
  for (let i = 0; i < n; i++) {
    const run = randomRun(r, maxOps, avoid, skipDocs);
    let res = await safePlay(run);
    if (res.stateAt && known.has(res.stateAt.op)) {
      tally(run, { ...res, known: true });
    } else if (res.stateAt) {
      // 本文・選択の食い違いは、並びを縮める（同じ食い違いの種類が出続ける並びのうち、短いもの）
      const want = res.stateAt.kind;
      const ops = await shrink(run.ops, async (ops) => (await safePlay({ ...run, ops })).stateAt?.kind === want, { tries: 40 });
      const small = { ...run, ops };
      res = { ...(await safePlay(small)), original: run.ops.length };
      tally(small, res);
    } else tally(run, res);
    if (i % 20 === 19) console.error(`… ${i + 1}/${n}`);
  }
  console.log(`種 ${seed}・${n} 本（1 本 ${maxOps} 操作まで）`);
} else if (mode === 'replay') {
  const run = JSON.parse(rest[0]);
  for (let k = 1; k <= run.ops.length; k++) {
    const res = await safePlay({ ...run, ops: run.ops.slice(0, k) });
    const d = res.stateAt ?? res.view;
    console.log(`${k}. ${describeOp(run.ops[k - 1])}: ${d ? `${res.stateAt ? '本文・選択' : '見える位置'}が違う（${d.kind}）` : '同じ'}`);
    if (d) console.log(`   CodeMirror: ${JSON.stringify(d.cm)}\n   jade-rs   : ${JSON.stringify(d.rs)}`);
    if (res.error) console.log(`   ${res.error}`);
  }
} else {
  console.error('使い方は run.mjs の頭のコメント');
  process.exit(2);
}

await Promise.allSettled([both.cm.close(), both.rs.close()]);
if (mode !== 'replay') {
  console.log(`\n${runs} 通り流し、本文・選択の食い違い ${stateDiffs}（うち表で出ていた操作 ${knownDiffs}）、見える位置の食い違い ${viewDiffs}、押せずに打ち切り ${skipped}、落ちた・返事なし ${errors}（${Math.round((Date.now() - t0) / 1000)} 秒）`);
  console.log(`詳しくは ${file}\n`);
  for (const [k, n] of [...counts].sort((a, b) => b[1] - a[1])) console.log(`${String(n).padStart(4)}  ${k}`);
}

// 既知の件数と比べる・書く（table だけ）
if (mode === 'table' && (arg('check') || arg('write-known'))) {
  const records = readFileSync(file, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  const now = countGroups(records);
  if (arg('write-known')) {
    writeKnown(arg('write-known'), now, { cases: runs, date: new Date().toISOString().slice(0, 10), quick: rest.includes('--quick') });
    console.log(`既知の件数を ${arg('write-known')} に書きました（${Object.keys(now).length} 組）`);
  }
  if (arg('check')) {
    const known = readKnown(arg('check'));
    const r = report(known.groups, now);
    console.log(`\n既知の件数（${arg('check')}・${known.date}）と比べる\n${r.text}`);
    if (errors) console.log(`落ちた・返事なしが ${errors} 件ある`);
    if (r.bad || errors) {
      console.log('\n増えた組・新しく出た組がある。直すか、わざとなら理由を docs/cm-parity.md に書いて --write-known で既知の件数を作り直す');
      process.exit(1);
    }
    if (r.stale) {
      console.log('\n減った組・消えた組がある（既知の件数が古い）。同じコミットで --write-known を回して、既知の件数を作り直す');
      process.exit(1);
    }
  }
}
