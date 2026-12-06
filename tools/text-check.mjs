// 索引（コミットに入る中身）の文のファイルが、行末が LF だけで、制御文字を含まないことを確かめる。
//   2026-12-02 に、docs/regressions.md を書き換える道具が、道のりの \v・\b・\r を制御文字（垂直タブ・後退・CR）に変え、
//   その CR で git がファイルを文でない（-text）と見なして行末をそろえず、行末が全部 CRLF のままコミットした（d737e310）。
//   表の 1 行を足すだけの差分が 841 行になり、次の取り込みが全部ぶつかった。main の文書にも、同じ形の制御文字が 5 つ残っていた。
//   作業ツリーの行末は git の設定（core.autocrlf）で CRLF になってよい。見るのは索引だけ。
//
//   見る物:
//     1. 行末が CRLF・CRLF と LF の混ざった文のファイル（git ls-files --eol の i/crlf・i/mixed）
//     2. 文のはずの拡張子なのに、git が文でないと見なすファイル（i/-text。CR だけの行末か NUL を含む）
//     3. 文のファイルの中の制御文字（タブ・改行・行末の CR のほか。git grep を 1 回）
//
//   node tools/text-check.mjs            関門 ①（tools/gate.ps1）
//   node tools/text-check.mjs --cached   コミットの前のフック（.githooks/pre-commit）。索引を見るのは同じ
//   見つかれば、ファイル（と行）を出して終了コード 1。git を 2 回呼ぶだけ（1 秒より短い）
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

// 文のはずのファイルの拡張子（2 の「文でないと見なす」を落とす物）
export const TEXT_EXT = ['md', 'rs', 'mjs', 'cjs', 'js', 'ts', 'json', 'tsv', 'csv', 'toml', 'ps1', 'sh', 'txt', 'css', 'html', 'yml', 'yaml', 'svg'];

// 見逃してよいファイル（道具のテストの入力など）。今は無い
export const ALLOW = [];

// 見ないフォルダ: 外から持ってきてそのまま置く、縮めたスクリプト（mermaid.min.js などは、中に制御文字を字として持つ）
export const SKIP_DIRS = ['apps/jade-gpui/assets/webview/'];
const skipped = (file) => SKIP_DIRS.some((d) => file.startsWith(d));

const extOf = (file) => (file.match(/\.([^./\\]+)$/)?.[1] ?? '').toLowerCase();

// git ls-files --eol の出力（i/<索引> w/<作業ツリー> attr/<属性> <TAB> ファイル）から、行末と文でない扱いの問題を並べる
export function parseEol(output) {
  return output
    .split(/\r?\n/)
    .filter(Boolean)
    .map((l) => {
      const m = l.match(/^i\/(\S*)\s+w\/\S*\s+attr\/.*?\t(.+)$/);
      if (!m) return null;
      const file = m[2].replace(/^"(.*)"$/, '$1');
      if (m[1] === 'crlf' || m[1] === 'mixed') return { file, why: `行末が ${m[1]}` };
      if (m[1] === '-text' && TEXT_EXT.includes(extOf(file))) return { file, why: '文でない扱い（CR だけの行末か NUL を含む）' };
      return null;
    })
    .filter((x) => x && !ALLOW.includes(x.file) && !skipped(x.file));
}

// git grep の出力（ファイル:行:中身）から、制御文字の行を並べる
export function parseGrep(output) {
  return output
    .split(/\n/)
    .filter(Boolean)
    .map((l) => {
      const m = l.match(/^(.+?):(\d+):(.*)$/);
      if (!m) return null;
      const codes = [...m[3]].map((c) => c.charCodeAt(0)).filter((c) => c < 32 && c !== 9 && c !== 13);
      return { file: m[1], why: `${m[2]} 行目に制御文字（${codes.map((c) => `0x${c.toString(16).padStart(2, '0')}`).join('・')}）` };
    })
    .filter((x) => x && !ALLOW.includes(x.file) && !skipped(x.file));
}

// 索引を調べる。cwd はリポジトリの中
export function scan({ cwd = process.cwd() } = {}) {
  const run = (args) => execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  const eol = parseEol(run(['ls-files', '--eol']));
  let ctrl = [];
  try {
    // -I: 文でないファイル（画像など）は見ない。文のはずの物が文でない扱いなら、上の 2 で見つかる
    ctrl = parseGrep(run(['grep', '--cached', '-I', '-n', '-P', '[\\x01-\\x08\\x0B\\x0C\\x0E-\\x1F]', '--', ...TEXT_EXT.map((e) => `*.${e}`), ...SKIP_DIRS.map((d) => `:(exclude)${d}**`)]));
  } catch (e) {
    if (e.status !== 1) throw e; // git grep は、見つからなければ終了コード 1
  }
  return [...eol, ...ctrl];
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const found = scan();
  if (found.length) {
    console.log('索引の文のファイルに、CRLF・混ざった行末・制御文字があります。直してから、もう一度 add してください:');
    for (const f of found) console.log(`  ${f.file}  ${f.why}`);
    console.log('（道のりの \\ を含む文を、エスケープを解く道具で書くと、\\b・\\v・\\r が制御文字になります。字のまま書いてください）');
    process.exit(1);
  }
  console.log('索引の文のファイル: 行末は LF・制御文字無し');
}
