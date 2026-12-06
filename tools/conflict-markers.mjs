// 取り込みのぶつかりの印（行の頭の `<<<<<<< `・`>>>>>>> `）を残したまま、コミットしないように止める。
//   2026-11-30 に 2 回、docs/regressions.md の表の行の間に印を残してコミットした（気づいて作り直した・次のコミットで外した）。
//   `=======` だけの行は、Markdown の見出しの下線（Setext）で正しく使うので数えない（`<<<<<<<` か `>>>>>>>` が必ず一緒に残るので、
//   その 2 つだけを探せば足りる）。
//
//   node tools/conflict-markers.mjs            追跡しているファイル（関門 ①。tools/gate.ps1）
//   node tools/conflict-markers.mjs --cached   コミットに入る中身（index。コミットの前のフック .githooks/pre-commit）
//   印があれば、ファイル:行を出して終了コード 1。git grep を 1 回呼ぶだけ（1 秒より短い）
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

// 見本として印を含めてよいファイル（道具のテストの入力など）。今は無い
export const ALLOW = [];

// git grep の出力（ファイル:行:中身）を、許したファイルを除いて並べる
export function parseGrep(output) {
  return output
    .split(/\r?\n/)
    .filter(Boolean)
    .map((l) => {
      const m = l.match(/^(.+?):(\d+):(.*)$/);
      return m ? { file: m[1], line: Number(m[2]), text: m[3] } : null;
    })
    .filter((x) => x && !ALLOW.includes(x.file));
}

// 印の行を探す（cached なら index、無ければ作業ツリーの追跡しているファイル）。cwd はリポジトリの中
export function scan({ cached = false, cwd = process.cwd() } = {}) {
  const args = ['grep', '-n', '-I', '-E', '-e', '^<{7}( |$)', '-e', '^>{7}( |$)'];
  if (cached) args.splice(1, 0, '--cached');
  try {
    return parseGrep(execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }));
  } catch (e) {
    if (e.status === 1) return []; // git grep は、見つからなければ終了コード 1
    throw e;
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const cached = process.argv.includes('--cached');
  const found = scan({ cached });
  if (found.length) {
    console.log(`取り込みのぶつかりの印が残っています（${cached ? 'コミットに入る中身' : '追跡しているファイル'}）。外してからコミットしてください:`);
    for (const f of found) console.log(`  ${f.file}:${f.line}  ${f.text.slice(0, 80)}`);
    process.exit(1);
  }
  console.log('取り込みのぶつかりの印: 無し');
}
