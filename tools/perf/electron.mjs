// Electron 版の性能の測り（C:\projects\Jade の test/perf/run.js）を、同じ PC で回して、回ごとの値を読み取る。
//   jade-rs の測り（tools/perf/run.mjs）と交互に回して、同じ PC の状態で並べるために使う（docs/PERF.md の「性能の基準の関門」）。
//   Electron 版は一時の設定フォルダ（KM_TEST_USER_DATA）で、窓を出さずに起動する。%APPDATA%\Jade には触れない。
//   Electron 版の run.js は、その PC の基準値が無いと Electron 版のリポジトリの baseline.json に書き込むので、無ければ回さない。
//   回した前後で baseline.json が変わっていないことも確かめる。
//
//   実行: node tools/perf/electron.mjs [--runs 7] [--json <file>] [--ignore-busy]
//     各回の前と後に、この PC が混んでいないかを見る（tools/perf/run.mjs と同じ決め方）。混んだ回は捨てる
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { median, baselineFor, machineKey, machineInfo } from './compare.mjs';
import { busyReason, machineLoad, waitQuiet } from './run.mjs';

const JADE = process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade';
const BASELINE = join(JADE, 'test', 'perf', 'baseline.json');

// Electron 版の run.js の 1 回分の行（「測定 1/1 … startMs=369 openMs=99.5 …」）から、項目の値を読む
export function parseRun(text) {
  const line = text.split(/\r?\n/).find((l) => /^測定 \d+\/\d+ … /.test(l));
  if (!line) return null;
  return Object.fromEntries(
    [...line.matchAll(/(\w+)=([\d.]+|-)/g)].map(([, k, v]) => [k, v === '-' ? null : Number(v)]),
  );
}

function argValue(name) {
  const i = process.argv.indexOf(name);
  return i >= 0 ? process.argv[i + 1] : undefined;
}

async function main() {
  const runs = Number(argValue('--runs') ?? 7);
  const ignoreBusy = process.argv.includes('--ignore-busy');
  const jsonOut = argValue('--json');
  if (!existsSync(join(JADE, 'test', 'perf', 'run.js'))) {
    console.error(`Electron 版がありません: ${JADE}（JADE_ELECTRON_REPO で場所を指せる）`);
    return 1;
  }
  const hash = () => createHash('sha1').update(readFileSync(BASELINE)).digest('hex');
  if (!existsSync(BASELINE) || !baselineFor(JSON.parse(readFileSync(BASELINE, 'utf8')), machineKey())) {
    console.error(`この PC（${machineKey()}）の基準値が Electron 版に無いので回しません（Electron 版の run.js が、Electron 版のリポジトリに書き込むため）`);
    return 1;
  }
  const before = hash();
  const samples = [];
  let discarded = 0;
  while (samples.length < runs) {
    const why = ignoreBusy ? null : await waitQuiet(30);
    if (why) {
      console.error(`この PC が混んでいて測れませんでした（${why}）`);
      return 2;
    }
    let out;
    try {
      out = execFileSync('node', ['test/perf/run.js', '--runs', '1'], { cwd: JADE, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (e) {
      // 劣化と判定されると終了コード 1 で終わるが、値は出ている
      out = `${e.stdout ?? ''}`;
    }
    const s = parseRun(out);
    if (!s) throw new Error(`Electron 版の測りの出力が読めません:\n${out.slice(-800)}`);
    const after = ignoreBusy ? null : busyReason(machineLoad());
    console.log(`Electron 版 ${samples.length + 1}/${runs} … ${Object.entries(s).map(([k, v]) => `${k}=${v}`).join(' ')}${after ? `  → 捨てる（${after}）` : ''}`);
    if (after) {
      if (++discarded > 6) return 2;
      continue;
    }
    samples.push(s);
  }
  if (hash() !== before) throw new Error(`Electron 版の baseline.json が変わりました（${BASELINE}）。元に戻すかを人が決めてください`);
  const keys = Object.keys(samples[0]);
  const medians = Object.fromEntries(keys.map((k) => [k, median(samples.map((s) => s[k]).filter((v) => v != null))]));
  console.log(`\nElectron 版の中央値（${runs} 回）: ${Object.entries(medians).map(([k, v]) => `${k}=${v}`).join(' ')}`);
  if (jsonOut) writeFileSync(jsonOut, JSON.stringify({ machine: machineInfo(), samples, medians }, null, 2) + '\n');
  return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(
    (code) => process.exit(code),
    (e) => {
      console.error(`\nElectron 版の測りを最後まで回せませんでした: ${e.stack || e}`);
      process.exit(1);
    },
  );
}
