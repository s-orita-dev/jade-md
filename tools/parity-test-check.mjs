// テストの棚卸しの表（docs/parity-tests.tsv。説明は docs/test-inventory.md）と、Electron 版のテストを突き合わせる。
//   Electron 版の test/renderer（tests.js・properties.js・differential.js・randomops.js）と test/unit の 1 件ずつ、
//   それと test/perf・realdata・soak・visual・CI（.github/workflows/test.yml）の丸ごとを、表の行に結ぶ。
//   次のどれかがあれば、表の問題として終了コード 1:
//     ・Electron 版のテストに、表の行が無い（Electron 版にテストが増えた）
//     ・表の行に当たる Electron 版のテストが無い（名前が変わった・消えた）
//     ・状態が「ある・一部・無い・当てはまらない」のどれでもない
//     ・「ある・一部」なのに jade-rs 側が書いていない・見つからない（下の書き方）
//     ・「無い・当てはまらない」なのに、メモ（理由）が無い
//   jade-rs 側の書き方（「；」で並べる）:
//     rs:関数名            … apps・crates の .rs に `fn 関数名(` がある（Rust の単体テスト）
//     e2e:ファイル:語      … tools/e2e/cases/ファイル.test.mjs に、その語を含むケースの名前がある
//     tool:パス            … リポジトリの中にそのファイルがある（道具）
//
//   node tools/parity-test-check.mjs [--jade C:\projects\Jade] [--table docs\parity-tests.tsv] [--list]
//     --list: 表に無い Electron 版のテストを、表に貼れる行（状態は空）で出す
import { readFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import { join, dirname, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const STATES = ['ある', '一部', '無い', '当てはまらない'];

// ---------- Electron 版のテストを数える ----------

// JS の文字列の 1 つ（' " `）を、開きの位置から読む。中身と、閉じの次の位置を返す（`${}` の中は文字のまま）
function readLiteral(src, at) {
  const q = src[at];
  let out = '';
  let i = at + 1;
  while (i < src.length && src[i] !== q) {
    if (src[i] === '\\') {
      const n = src[i + 1];
      out += n === 'n' ? '\n' : n;
      i += 2;
    } else out += src[i++];
  }
  return { text: out, end: i + 1 };
}

// 行の先頭の test( / it( の、最初の引数の文字列（名前）をすべて。行の途中のもの（試しのコードを入れた文字列の中の
// `it('a'` など）は数えない
export function testCalls(src) {
  const out = [];
  for (const m of src.matchAll(/^\s*(?:test|it)\(\s*(['"`])/gm)) {
    out.push(readLiteral(src, m.index + m[0].length - 1).text);
  }
  return out;
}

// [ '名前', () => … ] の形の、名前（properties.js・differential.js・randomops.js）。行のコメントは先に除く
export function pairNames(src) {
  const code = src.replace(/^\s*\/\/.*$/gm, '');
  const out = [];
  for (const m of code.matchAll(/\[\s*(['"`])/g)) {
    const lit = readLiteral(code, m.index + m[0].length - 1);
    if (/^\s*,\s*(async\s*)?\(\)\s*=>/.test(code.slice(lit.end))) out.push(lit.text);
  }
  return out;
}

// Electron 版のテストの一覧 [{ area, file, name }]
export function electronTests(jade) {
  const out = [];
  const add = (area, file, names) => names.forEach((name) => out.push({ area, file, name }));
  const read = (...p) => readFileSync(join(jade, ...p), 'utf8');
  add('renderer', 'tests.js', testCalls(read('test', 'renderer', 'tests.js')));
  for (const f of ['properties.js', 'differential.js', 'randomops.js']) add('renderer', f, pairNames(read('test', 'renderer', f)));
  for (const f of readdirSync(join(jade, 'test', 'unit')).filter((f) => f.endsWith('.test.js')).sort()) {
    add('unit', f, testCalls(read('test', 'unit', f)));
  }
  // 丸ごとの道具（ケースに分かれていない）
  for (const [file, name] of [
    ['perf/run.js', '性能の基準と比べる（起動・大きなメモ・入力・フォーカス・メモリ）'],
    ['realdata/run.js', '実データ（自分の Vault の複製）を全部開いて保存し直す'],
    ['soak/run.js', '長時間の無作為の操作'],
    ['visual/run.js', '主な画面をテーマごとに撮り、前の基準の画像と比べる'],
    ['.github/workflows/test.yml', 'main への push と PR で全部のテストを回す（CI）'],
  ]) {
    const p = file.startsWith('.github') ? join(jade, file) : join(jade, 'test', file);
    if (existsSync(p)) out.push({ area: 'suite', file, name });
  }
  return out;
}

// ---------- jade-rs 側の参照を確かめる ----------

function rustFiles(dir, out = []) {
  for (const e of readdirSync(dir)) {
    if (e === 'target' || e === 'vendor' || e.startsWith('.')) continue;
    const p = join(dir, e);
    if (statSync(p).isDirectory()) rustFiles(p, out);
    else if (e.endsWith('.rs')) out.push(p);
  }
  return out;
}

export function makeResolver(root) {
  let rustSrc = null;
  const rust = () => (rustSrc ??= ['apps', 'crates'].flatMap((d) => (existsSync(join(root, d)) ? rustFiles(join(root, d)) : [])).map((f) => readFileSync(f, 'utf8')).join('\n'));
  const caseNames = new Map();
  const casesOf = (file) => {
    if (!caseNames.has(file)) {
      const p = join(root, 'tools', 'e2e', 'cases', `${file}.test.mjs`);
      caseNames.set(file, existsSync(p) ? testCalls(readFileSync(p, 'utf8')) : null);
    }
    return caseNames.get(file);
  };
  // 参照 1 つが見つかれば null、見つからなければその理由
  return (ref) => {
    const [kind, ...rest] = ref.split(':');
    const body = rest.join(':');
    if (kind === 'rs') return new RegExp(`fn ${body.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*[(<]`).test(rust()) ? null : `Rust の関数 ${body} が無い`;
    if (kind === 'e2e') {
      const [file, ...w] = body.split(':');
      const word = w.join(':');
      const names = casesOf(file);
      if (!names) return `E2E のファイル ${file}.test.mjs が無い`;
      return names.some((n) => n.includes(word)) ? null : `E2E ${file} に「${word}」を含むケースが無い`;
    }
    if (kind === 'tool') return existsSync(join(root, body)) ? null : `道具 ${body} が無い`;
    return `知らない書き方: ${ref}（rs: / e2e: / tool:）`;
  };
}

// ---------- 表 ----------

export function readTable(text) {
  const rows = [];
  const problems = [];
  text.split(/\r?\n/).forEach((line, i) => {
    if (!line.trim() || i === 0) return;
    const c = line.split('\t');
    if (c.length < 6) return problems.push(`${i + 1} 行目: 列が足りません（区分・ファイル・名前・状態・jade-rs・メモ）`);
    rows.push({ line: i + 1, area: c[0], file: c[1], name: c[2].replaceAll('⏎', '\n'), state: c[3], refs: c[4], memo: c[5] });
  });
  return { rows, problems };
}

export function check({ jade, table, root = ROOT }) {
  const tests = electronTests(jade);
  const { rows, problems } = readTable(readFileSync(table, 'utf8'));
  const key = (x) => `${x.area}\t${x.file}\t${x.name}`;
  const have = new Map(rows.map((r) => [key(r), r]));
  const want = new Set(tests.map(key));
  const missing = tests.filter((t) => !have.has(key(t)));
  for (const r of rows) {
    if (!want.has(key(r))) problems.push(`${r.line} 行目: Electron 版に無くなりました: ${r.area} ${r.file} ${r.name}`);
  }
  const seen = new Set();
  const resolve = makeResolver(root);
  for (const r of rows) {
    if (seen.has(key(r))) problems.push(`${r.line} 行目: 同じテストの行が 2 つあります: ${r.name}`);
    seen.add(key(r));
    if (!STATES.includes(r.state)) problems.push(`${r.line} 行目: 状態「${r.state}」は ${STATES.join('・')} のどれでもありません`);
    if (['ある', '一部'].includes(r.state)) {
      const refs = r.refs.split('；').map((s) => s.trim()).filter(Boolean);
      if (!refs.length) problems.push(`${r.line} 行目: 「${r.state}」なのに jade-rs 側が書いてありません: ${r.name}`);
      for (const ref of refs) {
        const why = resolve(ref);
        if (why) problems.push(`${r.line} 行目: ${why}（${r.name}）`);
      }
    }
    if (['無い', '当てはまらない', '一部'].includes(r.state) && !r.memo.trim()) problems.push(`${r.line} 行目: 「${r.state}」の理由（メモ）がありません: ${r.name}`);
  }
  const count = {};
  for (const r of rows) count[`${r.area}:${r.state}`] = (count[`${r.area}:${r.state}`] ?? 0) + 1;
  return { tests, rows, missing, problems, count };
}

// ---------- 実行 ----------
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const arg = (n, d) => {
    const i = process.argv.indexOf(n);
    return i >= 0 ? process.argv[i + 1] : d;
  };
  const jade = arg('--jade', process.env.JADE_DIR ?? 'C:\\projects\\Jade');
  const table = arg('--table', join(ROOT, 'docs', 'parity-tests.tsv'));
  if (!existsSync(join(jade, 'test'))) {
    console.error(`Electron 版のテストがありません: ${jade}\\test（--jade か JADE_DIR で場所を指す）`);
    process.exit(1);
  }
  const r = check({ jade, table });
  if (process.argv.includes('--list')) {
    for (const t of r.missing) console.log([t.area, t.file, t.name.replaceAll('\n', '⏎'), '', '', ''].join('\t'));
    process.exit(0);
  }
  for (const m of r.missing) r.problems.push(`表に無い: ${m.area}\t${m.file}\t${m.name}`);
  const areas = [...new Set(r.tests.map((t) => t.area))];
  const summary = areas.map((a) => `${a} ${r.tests.filter((t) => t.area === a).length} 件（${STATES.map((s) => `${s} ${r.count[`${a}:${s}`] ?? 0}`).join('・')}）`).join('、');
  console.log(`Electron 版のテスト ${r.tests.length} 件: ${summary}。表 ${r.rows.length} 行（${relative(ROOT, table)}）`);
  for (const p of r.problems) console.log(`  ${p}`);
  console.log(`表の問題 ${r.problems.length}`);
  process.exit(r.problems.length ? 1 : 0);
}
