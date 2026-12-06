// 前のケースに頼るケースを洗い出す: ケースのファイルをまるごと回して通ったケースを、1 件ずつ単独で回し、単独では落ちるものを並べる。
//   -Case でそのケースだけを回すと落ちるのに、ファイルごと回すと通るケースがあり（前のケースが作った状態から始まる）、
//   レビューで「main でも落ちる」と誤って報告された（2026-11-30、settings の配色のケース）。見つかったケースは、単独でも通る形に
//   直す（起動からの状態を、そのケースの中で作る）。
//
//   node tools/e2e/isolate.mjs                 すべてのファイル（重い。PC が空いているときに 1 回。全部の回しの枠を取る）
//   node tools/e2e/isolate.mjs --file settings  ファイルを選ぶ（カンマで並べてもよい）
//   node tools/e2e/isolate.mjs --jobs 4         単独の回しを同時に何本回すか（既定 4）
//
// 出力: 単独で落ちたケースを 1 行ずつ（落ちた理由の 1 行目を添える）。最後に件数。単独で落ちるケースがあれば終了コード 1。
import { run } from 'node:test';
import { readdirSync } from 'node:fs';
import { join, dirname, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { takeRunSlot } from './lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const CASES = join(HERE, 'cases');
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// ファイル（とケースの名前の型）を回して、ケースごとの結果 [{ name（ケースの名前）, path（describe の入れ子を含む名前）, ok, why }] を返す
async function runCases(file, pattern = null) {
  const stream = run({ files: [join(CASES, file)], isolation: 'process', timeout: 120_000, ...(pattern ? { testNamePatterns: [pattern] } : {}) });
  const parents = new Map();
  const out = [];
  const pathOf = (d) => [...Array.from({ length: d.nesting }, (_, n) => parents.get(n)), d.name].join(' › ');
  stream.on('test:start', (d) => parents.set(d.nesting, d.name));
  const done = (ok) => (d) => {
    if (d.details?.type === 'suite' || d.name === d.file || d.skip) return;
    const e = d.details?.error;
    out.push({ name: d.name, path: pathOf(d), ok, why: ok ? '' : String(e?.cause?.message ?? e?.message ?? e).split('\n')[0] });
  };
  stream.on('test:pass', done(true));
  stream.on('test:fail', done(false));
  await new Promise((r) => {
    stream.on('end', r);
    stream.on('close', r);
    stream.resume();
  });
  return out;
}

const argv = process.argv.slice(2);
const opt = (name) => {
  const i = argv.indexOf(name);
  return i >= 0 ? argv[i + 1] : null;
};
for (const a of argv) if (a.startsWith('--') && !['--file', '--jobs'].includes(a)) throw new Error(`知らない指定: ${a}`);
const names = opt('--file')?.split(',').filter(Boolean) ?? [];
const all = readdirSync(CASES).filter((f) => f.endsWith('.test.mjs')).sort();
const files = names.length ? all.filter((f) => names.some((w) => f === `${w}.test.mjs` || f === w)) : all;
const unknown = names.filter((w) => !all.some((f) => f === `${w}.test.mjs` || f === w));
if (unknown.length) throw new Error(`ケースのファイルがありません: ${unknown.join('・')}`);
const jobs = Number(opt('--jobs') ?? 4);
if (!(Number.isInteger(jobs) && jobs >= 1)) throw new Error('--jobs は 1 以上の整数');
if (!names.length) await takeRunSlot(`単独で落ちるケースの洗い出し（${process.cwd()}）`);

const lonely = [];
let tried = 0;
for (const file of files) {
  // まず、ファイルをまるごと回す（ここで落ちたケースは、単独かどうかに関わらず落ちるので見ない）
  const whole = await runCases(file);
  const passed = whole.filter((c) => c.ok);
  const queue = [...passed];
  await Promise.all(
    Array.from({ length: Math.min(jobs, queue.length) }, async () => {
      while (queue.length) {
        const c = queue.shift();
        tried++;
        // ケースの名前で選ぶ（名前は、describe の名前と空白でつないだ形で当てられることもあるので、終わりで合わせる）
        const alone = await runCases(file, new RegExp(`(^| )${escape(c.name)}$`));
        const mine = alone.filter((r) => r.name === c.name);
        const failed = mine.find((r) => !r.ok);
        if (!mine.length) lonely.push({ file, path: c.path, why: '単独では選べなかった（名前が同じケースがほかにある見込み）' });
        else if (failed) lonely.push({ file, path: c.path, why: failed.why });
      }
    }),
  );
  console.log(`${basename(file, '.test.mjs')}: ${passed.length} 件を単独で回した`);
}
for (const l of lonely) console.log(`単独で落ちる: ${basename(l.file, '.test.mjs')} › ${l.path}: ${l.why}`);
console.log(`単独で回したケース ${tried} 件・単独で落ちたケース ${lonely.length} 件`);
process.exit(lonely.length ? 1 : 0);
