// 字の突き合わせ（tools/parity-text）の書き出しの置き場所。
//   元は既定で %TEMP%\jade-parity-text の 1 か所に書き、同じ時刻に別の作業ツリーが回すと、書き出しを取り合った
//   （自分の書いた後、比べる前に、ほかの回が同じ名前で書くと、ほかの版の書き出しで比べる。2026-12-02）。
//   指定（--out）が無ければ、回すたびに別の一時フォルダにする。--reuse は前の書き出しを読むので、--out を要る
//   その一時フォルダは 1 回に 20 MB ほどで、消さないと回すたびに %TEMP% に積もった（2026-12-06 に jade-parity-text-* が 6 個・120 MB。
//   tools\temp-leak-check.mjs）。指定が無いときは、終わりに消す（--keep を付ければ残す。--out の物は、ユーザーの物なので消さない）
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';

export function outDir(args, tmp) {
  const i = args.indexOf('--out');
  if (i >= 0) return args[i + 1];
  if (args.includes('--reuse')) throw new Error('--reuse は、前に書き出したフォルダを --out で指します');
  mkdirSync(tmp, { recursive: true });
  return mkdtempSync(join(tmp, 'jade-parity-text-'));
}

// 終わりに消してよい出力先か（--out の無い、この道具が作った一時フォルダだけ。--keep で残せる）
export function ownsOutDir(args) {
  return !args.includes('--out') && !args.includes('--keep');
}

// 終わり（process.exit も、Ctrl+C も）に、この道具が作った出力先を消す
export function removeOutDirOnExit(args, dir) {
  if (!ownsOutDir(args)) return;
  process.on('exit', () => rmSync(dir, { recursive: true, force: true }));
  process.on('SIGINT', () => process.exit(130));
}
