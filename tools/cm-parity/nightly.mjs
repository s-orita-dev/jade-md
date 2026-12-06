// 夜に回す編集欄の突き合わせ（docs/cm-parity.md の「道具を関門に入れる案」）。回す仕掛け（いつ・どこで）は別に決める。
//   node tools/cm-parity/nightly.mjs [--runs N]
//   1. 場面の表の全部（約 14 分）を流し、known-full.json と比べる（増えた組・新しく出た組で落とす）
//   2. 無作為の並びを、その日の日付から作る種で N 本（既定 300）流す。表で出ていない食い違いは縮めて書き出す
//   結果は target/cm-parity/nightly-<日付>/ に置き、まとめを標準出力に出す。どちらかで落ちれば終了コード 1
import { spawnSync } from 'node:child_process';
import { mkdirSync, copyFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, '..', '..', 'target', 'cm-parity');
const day = new Date().toISOString().slice(0, 10);
const dir = join(OUT, `nightly-${day}`);
mkdirSync(dir, { recursive: true });
const runsArg = process.argv.indexOf('--runs');
const runs = runsArg >= 0 ? process.argv[runsArg + 1] : '300';
// 種はその日の日付（20261201 の形）。同じ日に回し直せば同じ並び
const seed = day.replaceAll('-', '');

const run = (args) => {
  const r = spawnSync(process.execPath, [join(HERE, 'run.mjs'), ...args], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  return { code: r.status ?? 1, out: `${r.stdout ?? ''}${r.stderr ?? ''}` };
};

const table = run(['table', '--check', join(HERE, 'known-full.json')]);
copyFileSync(join(OUT, 'table.jsonl'), join(dir, 'table.jsonl'));
const random = run(['random', '--seed', seed, '--runs', runs, '--avoid', join(dir, 'table.jsonl'), '--skip-docs', 'crlf,image']);
copyFileSync(join(OUT, `random-${seed}.jsonl`), join(dir, 'random.jsonl'));
// 無作為の並びは、表で出ていない（既知でない）本文・選択の食い違いがあれば落とす
const fresh = random.out.split('\n').filter((l) => /^\s*\d+\s+state:/.test(l)).length;
const summary = [
  `# 編集欄の突き合わせ（夜）${day}`,
  `表の全部: ${table.code === 0 ? '既知の件数を超えない' : '増えた組・新しく出た組がある'}`,
  table.out.split('\n').filter((l) => /通り流し|既知の件数|^(消えた|減った|増えた|新しく出た)組|^  /.test(l)).join('\n'),
  `無作為の並び（種 ${seed}・${runs} 本）: 表で出ていない本文・選択の食い違いの組 ${fresh}`,
  random.out.split('\n').filter((l) => /通り流し|^\s*\d+\s+(state|view):/.test(l)).join('\n'),
].join('\n\n');
writeFileSync(join(dir, 'summary.md'), summary + '\n');
console.log(summary);
console.log(`\n結果: ${dir}`);
process.exit(table.code !== 0 || fresh > 0 ? 1 : 0);
