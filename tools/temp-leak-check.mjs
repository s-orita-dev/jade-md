// 回したコマンドが、OS の一時フォルダー（%TEMP%）に作った物を消さずに残していないかを見る。
//   単体テストが %TEMP% の直下に jade-core-save-* を 9,000 個以上残し、SSD を食った（2026-12-06）。
//   やり方: コマンドを、この道具が作った空の一時フォルダー（TEMP・TMP・TMPDIR をそこへ向ける）で回し、終わったときに
//   その中に何か残っていれば、名前を出して終了コード 1 にする。
//   本物の %TEMP% の前後の数を比べないのは、関門を並列の作業ツリーが同時に回し、よその cargo test が作った物を
//   拾って誤って落とすため（この方式なら、自分のコマンドが作った物だけが残る）。
//   使い方: node tools/temp-leak-check.mjs run <名前> -- <コマンド> [引数...]
//     コマンド自体が落ちたら、その終了コードをそのまま返す（残りの確認はするが、出すだけ）。
//     専用の一時フォルダーは、確認のあとで必ず消す（この道具自身は残さない）。
//   証拠として残したい物（.audit の下の画像など）は、一時フォルダーではなく別の場所へ書くこと。
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// 子に渡す環境変数。Windows は大文字小文字を区別しないので、同じ名前の別の綴り（Temp・tmp）を先に消してから入れる
export function childEnv(base, dir) {
  const env = {};
  for (const [k, v] of Object.entries(base)) {
    if (!['TEMP', 'TMP', 'TMPDIR'].includes(k.toUpperCase())) env[k] = v;
  }
  env.TEMP = dir;
  env.TMP = dir;
  env.TMPDIR = dir;
  return env;
}

// 一時フォルダーの直下に残った物の名前（フォルダーには末尾に \ を付ける）
export function leftovers(dir) {
  return readdirSync(dir)
    .sort()
    .map((name) => (statSync(join(dir, name)).isDirectory() ? `${name}\\` : name));
}

// コマンドを専用の一時フォルダーで回し、{ code, left } を返す
export function runWithPrivateTemp(name, cmd, args, { baseEnv = process.env, stdio = 'inherit' } = {}) {
  const dir = mkdtempSync(join(tmpdir(), `jade-leak-check-${name}-`));
  try {
    const r = spawnSync(cmd, args, { env: childEnv(baseEnv, dir), stdio, shell: false });
    const code = r.error ? 1 : (r.status ?? 1);
    if (r.error) console.error(`コマンドを起動できませんでした: ${r.error.message}`);
    return { code, left: leftovers(dir), dir };
  } finally {
    // 残った物の名前は、消す前に leftovers で取ってある
    rmSync(dir, { recursive: true, force: true });
  }
}

function main(argv) {
  const [mode, name, sep, cmd, ...args] = argv;
  if (mode !== 'run' || !name || sep !== '--' || !cmd) {
    console.error('使い方: node tools/temp-leak-check.mjs run <名前> -- <コマンド> [引数...]');
    return 2;
  }
  const { code, left } = runWithPrivateTemp(name, cmd, args);
  if (left.length) {
    console.log(`一時フォルダーに残った物が ${left.length} 個あります（${name}）。作った側が終わりに消してください:`);
    for (const n of left.slice(0, 50)) console.log(`  ${n}`);
    if (left.length > 50) console.log(`  …ほか ${left.length - 50} 個`);
  } else if (code === 0) {
    console.log(`一時フォルダーに残った物はありません（${name}）`);
  }
  if (code !== 0) return code;
  return left.length ? 1 : 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  process.exit(main(process.argv.slice(2)));
}
