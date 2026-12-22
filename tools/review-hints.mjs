// レビューの手がかり: 枝の差分（main...HEAD）から、レビュー役が 1 行ずつ見る 2 つの一覧を出す（docs/test-inventory.md の 13）。
//   関門 ②（tools/gate.ps1 -Stage review）の最後に呼ぶ。合否には入れない（並列の直しを、運で止めないため）。
//
//   1. テストに足された待ち・やり直し・飛ばし: テスト（tools/e2e/cases・tools の *.test.mjs・Rust の .rs）の足した行に、
//      待ちの時間・sleep・リトライ・skip／ignore／known がある所と、X（期待をわざと外す口）・確かめ（assert）が減ったファイル。
//      混雑の揺れを、待ちを延ばして隠していないかを見るため
//   2. テストの変更が無いコミット: apps・crates・vendor/gpui の src を変えているのに、テスト（#[test] の増減・
//      tools/e2e/cases・tools の *.test.mjs）を変えていないコミット。「落ちるテストを先にコミット」の決まりを見るため。
//      文書だけ・道具だけのコミットと、取り込み（merge）のコミットは出さない
//
//   node tools/review-hints.mjs [--base main]
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

// ---------- 差分を読む ----------

// git diff -U0 の文字を、足した行・消した行の並びにする [{ file, line, sign: '+' | '-', text, gone }]（line は足した行なら新しい方の行の番号）。
//   ファイルごと消したファイルは、名前が --- の行にしか無いので、そこから取り、gone を付ける（2026-12-22。名前が無いと、
//   消したテストのファイルが確かめの減りに出なかった）
export function parseDiff(text) {
  const out = [];
  let file = null;
  let oldFile = null;
  let newLine = 0;
  let oldLine = 0;
  for (const raw of text.split('\n')) {
    const l = raw.replace(/\r$/, '');
    if (l.startsWith('+++ ')) {
      file = l === '+++ /dev/null' ? null : l.replace(/^\+\+\+ (b\/)?/, '');
      continue;
    }
    if (l.startsWith('--- ')) {
      oldFile = l === '--- /dev/null' ? null : l.replace(/^--- (a\/)?/, '');
      continue;
    }
    if (l.startsWith('diff --git') || l.startsWith('index ')) continue;
    const h = l.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
    if (h) {
      oldLine = Number(h[1]);
      newLine = Number(h[2]);
      continue;
    }
    if (!file && !l.startsWith('-')) continue;
    if (l.startsWith('+')) out.push({ file, line: newLine++, sign: '+', text: l.slice(1), gone: false });
    else if (l.startsWith('-')) out.push({ file: file ?? oldFile ?? '(消したファイル)', line: oldLine++, sign: '-', text: l.slice(1), gone: !file });
  }
  return out;
}

// テストのファイルか（Rust は .rs 全部。テストの関数は本体と同じファイルにあるため。本体の足した行も拾うので、レビュー役が見分ける）
export const isTestFile = (f) => /^tools\/e2e\/cases\//.test(f) || /^tools\/.*\.test\.mjs$/.test(f) || /\.rs$/.test(f);

// 待ち・やり直し・飛ばしの印（足した行に出たら一覧に出す）
//   （日本語の「やり直し」は、元に戻すのやり直し・種でやり直す、の説明にも出るので印にしない。
//    Rust の `.skip(1)` は並びの読み飛ばしなので、テストの飛ばし（it.skip・t.skip・describe.skip・#[ignore]）だけを見る）
const WAIT_PATTERNS = [
  ['待ちの時間', /\btimeout\s*[:=]\s*\d|Duration::from_(?:secs|millis)\(|\bwaitUntil\(|\bholds\(/],
  ['sleep', /\bsleep\(|setTimeout\(|thread::sleep|Start-Sleep/],
  ['やり直し', /\bretr(?:y|ies)\b|リトライ|--repeat\b|\brepeat\s*:/i],
  ['飛ばし', /\b(?:it|t|test|describe)\.skip\b|#\[ignore|\bknown\(|\.todo\(/],
];
// コメントだけの行（説明の文）は見ない
const isComment = (text) => /^\s*(?:\/\/|\/\*|\*|#(?!\[))/.test(text);

// 一覧 1: テストに足された待ち・やり直し・飛ばし。[{ where, kind, text }]
export function waitHints(rows) {
  const out = [];
  for (const r of rows) {
    if (r.sign !== '+' || !isTestFile(r.file) || isComment(r.text)) continue;
    for (const [kind, re] of WAIT_PATTERNS) {
      if (re.test(r.text)) {
        out.push({ where: `${r.file}:${r.line}`, kind, text: r.text.trim() });
        break;
      }
    }
  }
  // ファイルごとに、X（期待をわざと外す口）・assert の数が減ったか
  const files = [...new Set(rows.filter((r) => isTestFile(r.file)).map((r) => r.file))];
  for (const f of files) {
    const count = (sign, re) => rows.filter((r) => r.file === f && r.sign === sign).reduce((n, r) => n + (r.text.match(re) ?? []).length, 0);
    for (const [kind, re] of [['X の外し', /\bX\(/g], ['確かめの減り', /\bassert(?:_eq|_ne)?!?[.(]|\bassert\b(?=\.)/g]]) {
      const [minus, plus] = [count('-', re), count('+', re)];
      const gone = rows.some((r) => r.file === f && r.gone) ? '。ファイルごと消した' : '';
      if (minus > plus) out.push({ where: f, kind, text: `${minus - plus} 個減った（消した ${minus}・足した ${plus}${gone}）` });
    }
  }
  return out;
}

// ---------- コミットを読む ----------

// 本体のコードのファイルか（テストのファイルは除く）
const isCode = (f) => /^(apps\/[^/]+\/src|crates\/[^/]+\/src|vendor\/gpui\/src)\//.test(f);
const isTestOnlyFile = (f) => /^tools\/e2e\/cases\//.test(f) || /^tools\/.*\.test\.mjs$/.test(f);

// 一覧 2: テストの変更が無いコミット。commits は [{ sha, subject, files, rsTestLines }]（rsTestLines は、.rs の差分で
// #[test] を足した・消した行の数）。本体のコードを変えていて、テストを変えていない物
export function commitsWithoutTests(commits) {
  return commits.filter((c) => c.files.some(isCode) && !c.files.some(isTestOnlyFile) && !c.rsTestLines);
}

function git(args) {
  return execFileSync('git', args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
}

export function readCommits(base) {
  const list = git(['log', '--no-merges', '--format=%H%x09%s', `${base}..HEAD`]).split('\n').filter(Boolean);
  return list.map((l) => {
    const [sha, subject] = l.split('\t');
    const files = git(['show', '--name-only', '--format=', sha]).split('\n').filter(Boolean);
    const rs = files.some((f) => f.endsWith('.rs')) ? git(['show', '--format=', '-U0', sha, '--', '*.rs']) : '';
    const rsTestLines = rs.split('\n').filter((l) => /^[+-](?![+-]).*#\[(?:gpui::)?test\]/.test(l)).length;
    return { sha, subject, files, rsTestLines };
  });
}

// ---------- 実行 ----------
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const i = process.argv.indexOf('--base');
  const base = i >= 0 ? process.argv[i + 1] : 'main';
  const rows = parseDiff(git(['diff', '-U0', `${base}...HEAD`]));
  const hints = waitHints(rows);
  console.log(`レビューの手がかり（${base}...HEAD。合否に入れない。レビュー役が 1 行ずつ見る）`);
  console.log(`1. テストに足された待ち・やり直し・飛ばし: ${hints.length} 件（待ちを延ばして揺れを隠していないか）`);
  for (const h of hints) console.log(`  ${h.where}  [${h.kind}]  ${h.text.slice(0, 160)}`);
  const bare = commitsWithoutTests(readCommits(base));
  console.log(`2. テストの変更が無いコミット（本体のコードを変えている物）: ${bare.length} 件（落ちるテストを先にコミットしたか）`);
  for (const c of bare) console.log(`  ${c.sha.slice(0, 10)}  ${c.subject}`);
}
