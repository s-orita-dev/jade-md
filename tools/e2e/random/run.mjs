// 無作為のテストを長く回す（docs/parity-random.md）。関門 ② の E2E は短く回すので、時間をかけて不具合を探すときはこれを使う。
//   ウィンドウを出さない release 版を使い、画面の鍵も取らない（ユーザーが同じ PC で作業していても回せる）。
//
//   node tools/e2e/random/run.mjs editor --runs 500 [--seed 123] [--max-ops 40]
//     編集欄の無作為の操作（editor.mjs）を、種 seed から runs 通り回す
//   node tools/e2e/random/run.mjs app --minutes 20 [--seed 123]
//     アプリ全体の無作為の操作（app.mjs。Electron 版の test/soak/run.js）を、決めた時間だけ回す
//
//   失敗したら、種と並び（editor は縮めたもの）を出し、終了コード 1。種を省くと時刻から決める（出力の最初の行に出すので、後から同じ並びをやり直せる）
import { App } from '../lib.mjs';
import { explore, report } from './editor.mjs';

function parse(argv) {
  const [kind, ...rest] = argv;
  if (!['editor', 'app'].includes(kind)) throw new Error('最初の引数は editor か app');
  const opt = { kind, runs: 200, minutes: 10, seed: Date.now() % 1e9, maxOps: 25 };
  for (let i = 0; i < rest.length; i += 2) {
    const [k, v] = [rest[i], rest[i + 1]];
    const n = Number(v);
    if (v === undefined || !Number.isInteger(n) || n < 0) throw new Error(`${k} の値は 0 以上の整数: ${v}`);
    if (k === '--runs') opt.runs = n;
    else if (k === '--minutes') opt.minutes = n;
    else if (k === '--seed') opt.seed = n;
    else if (k === '--max-ops') opt.maxOps = n;
    else throw new Error(`知らない指定: ${k}`);
  }
  return opt;
}

async function editor(opt) {
  console.log(`編集欄の無作為の操作: 種 ${opt.seed} から ${opt.runs} 通り（1 通り最大 ${opt.maxOps} 操作）`);
  // メモを 1 つ開いたアプリ（落ちた並びを縮めるときは、試すごとに起動し直す）
  const fresh = async () => {
    const a = await App.launch({ files: { '乱.md': '' } });
    await a.openMemo('乱');
    return a;
  };
  let app = await fresh();
  const started = Date.now();
  let failure = null;
  const known = [];
  try {
    ({ failure, app } = await explore(app, {
      seed: opt.seed,
      runs: opt.runs,
      maxOps: opt.maxOps,
      fresh,
      onKnown: (id, s) => known.push(`${id}（種 ${s}）`),
      onProgress: (n) => n % 50 === 0 && console.log(`  ${n} 通り（${Math.round((Date.now() - started) / 1000)} 秒）`),
    }));
  } catch (e) {
    failure = { message: e.message };
  }
  if (known.length) console.log(`当たった既知の不具合: ${known.join('・')}`);
  if (!failure) {
    await (app.crashed() ? app.kill().catch(() => {}) : app.close());
    console.log(`約束は破れませんでした（${opt.runs} 通り、${Math.round((Date.now() - started) / 1000)} 秒）`);
    return 0;
  }
  console.error(failure.ops ? report(failure) : `回せませんでした: ${failure.message}`);
  await app.kill().catch((e) => console.error(e.message));
  return 1;
}

const opt = parse(process.argv.slice(2));
const run = opt.kind === 'editor' ? editor : (await import('./app.mjs')).soak;
process.exit(await run(opt));
