// 字の突き合わせ（文言だけ）を回す。両方の版を隠したウィンドウで起動して同じ場面を作り（scenes.json）、Electron 版が画面に出す文字が、
//   jade-rs の同じ場面のどこかに出ているかを見る（compare.mjs）。出ていない文字が、出ていなくてよい文字の表（docs/parity-text.tsv）に
//   無ければ落ちる（終了コード 1）。表の行が、どの抜けにも当たらなくても落ちる（出るようになったので、行を消す）。
// 使い方: node tools/parity-text/run.mjs [--out <フォルダ>] [--keep] [--reuse] [--report]
//   --report: 表に当たった文字も出す
//   --out: 書き出しの置き場所（既定は、回すたびに別の一時フォルダ。終わりに消す。out-dir.mjs）
//   --keep: 既定の一時フォルダを、終わりに消さずに残す（落ちた回の書き出しを見るとき）
//   --reuse: アプリを回さず、--out に前に書き出した物で比べ直す（表を直すとき）
//   Electron 版の場所は JADE_ELECTRON_REPO（既定 C:\projects\Jade）。無ければ回さずに終わる（終了コード 0）
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { applyTable, missingTexts, parseTable } from './compare.mjs';
import { outDir, removeOutDirOnExit } from './out-dir.mjs';
import { takeRunSlot } from '../e2e/lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '..', '..');
const TABLE = join(ROOT, 'docs', 'parity-text.tsv');
// 時間切れ（ふつうは 100 秒ほど。子が固まったら止めて落とす。関門 ④ が止まったままにならないよう）
const TIMEOUT = 600_000;

const args = process.argv.slice(2);
const out = outDir(args, tmpdir());
removeOutDirOnExit(args, out);
const jade = process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade';
if (!existsSync(join(jade, 'test', 'e2e', 'lib.js'))) {
  console.log(`Electron 版が無いので、字の突き合わせは回しません（${jade}。JADE_ELECTRON_REPO で場所を指せます）`);
  process.exit(0);
}
mkdirSync(out, { recursive: true });

// 子のプロセスを回し、終わるのを待つ（出力は、失敗したときだけ出す）
const run = (file, argv) =>
  new Promise((ok, ng) => {
    const p = spawn(process.execPath, [join(HERE, file), ...argv], { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
    let log = '';
    const timer = setTimeout(() => {
      p.kill();
      ng(new Error(`${file} が ${TIMEOUT / 1000} 秒で終わらないので止めました\n${log}`));
    }, TIMEOUT);
    p.stdout.on('data', (d) => (log += d));
    p.stderr.on('data', (d) => (log += d));
    p.on('exit', (code) => {
      clearTimeout(timer);
      code === 0 ? ok() : ng(new Error(`${file} が終了コード ${code} で終わりました\n${log}`));
    });
  });

const [e, g] = [join(out, 'electron.json'), join(out, 'gpui.json')];
if (!args.includes('--reuse')) {
  // アプリを回すときは、PC 全体の「全部の回し」の枠（E2E の全部と分け合う）を取ってから。枠はこのプロセスが終わると外れる
  await takeRunSlot(`字の突き合わせ（${ROOT}）`);
  await Promise.all([run('electron.cjs', [jade, ROOT, e]), run('gpui.mjs', [g])]);
}
const E = JSON.parse(readFileSync(e, 'utf8'));
const missing = missingTexts(E, JSON.parse(readFileSync(g, 'utf8')));
const { unknown, stale } = applyTable(missing, parseTable(readFileSync(TABLE, 'utf8')));

if (args.includes('--report')) for (const m of missing.filter((x) => !unknown.includes(x))) console.log(`  表にある: ${m.scene}「${m.text}」（${m.where}）`);
for (const m of unknown) console.log(`  jade-rs に出ていない文字: ${m.scene}「${m.text}」（${m.where}）`);
for (const r of stale) console.log(`  表の ${r.line} 行目は、どの抜けにも当たりませんでした（出るようになったなら行を消す）: ${r.scene}「${r.text}」`);
const total = Object.values(E).reduce((n, s) => n + s.texts.length, 0);
console.log(`字の突き合わせ: ${Object.keys(E).length} 場面・文字 ${total}・出ていない ${missing.length}（表に無い ${unknown.length}）・当たらなかった表の行 ${stale.length}`);
process.exit(unknown.length || stale.length ? 1 : 0);
