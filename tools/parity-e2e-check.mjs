// Electron 版 Jade の E2E のケース（parity-e2e-extract.mjs で取り出す）と、docs/parity-e2e.tsv を突き合わせる。
//   表の列: ファイル / ケース / 状態 / 根拠 / メモ / E2E。状態は STATES の 6 つのどれか。
//   E2E の列は、そのケースを書き起こした jade-rs の E2E のケース（tools/e2e/cases）。書き方は 2 つ:
//     - 'editing.test.mjs'                  … そのファイルの、Electron 版と同じ名前のケース（書き起こしは、ふつうこれ）
//     - 'flows.test.mjs › 主な流れ › 名前'  … そのファイルの、名前の違うケース
//   根拠の e2e も、同じ書き方で jade-rs の E2E のケースを指す。
//   落ちる（終了コード 1）のは次のとき:
//     - Electron 版のケースが表に無い
//     - 表にあるケースが Electron 版に無い（名前が変わった・消えた）
//     - 状態が 6 つ以外、列が足りない、同じケースが 2 行ある
//     - 根拠が jade-rs に無い（e2e: E2E のケース、unit: ファイルの中のテストの関数、verify: 手順のファイル、code: ファイルと行）
//     - E2E の列のケースが無い。落ちると分かっている印（known）のケースなのに状態が none でない。印の無いケースなのに状態が e2e でない
//     - 飛ばすケース（it の 2 つ目の引数の { skip }・{ todo }）を、E2E の列・根拠に書いた
//     - jade-rs のケースが、表のどの行にも無い（名前の書き間違いなど。行の E2E の列・根拠が指すか、同じファイル・同じ名前の行があればよい）。
//       jade-rs だけのケース（flows.test.mjs のケースと、どのファイルでも名前が「（jade-rs）」で始まるケース）は見ない
//   E2E の列が空の行（n/a を除く）は、数を出すだけで落とさない（第 1 段。全件を書き起こしたら --require-e2e を関門につなぐ）。
//
// 使い方: node tools/parity-e2e-check.mjs [--jade <Electron 版の場所>] [--gpui <jade-rs の場所>] [--table <表>] [--report] [--require-e2e]
//   --report: 状態ごとの件数と、none と自信の無い code を困る順（[データ] → [動き] → [見た目]）に並べた一覧を出す
//             （docs/parity-e2e.md の一覧の元。表に問題があっても出す）
//   --require-e2e: E2E の列が空の行（n/a を除く）も問題にする
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { extract, callsOf } from './parity-e2e-extract.mjs';

// jade-rs だけのケース（Electron 版の E2E に無い）の名前の印。表に行が無くてよい（flows.test.mjs のケースと同じ扱い）
export const JADE_ONLY = '（jade-rs）';

export const STATES = ['e2e', 'unit', 'verify', 'code', 'none', 'n/a'];
export const SEVERITIES = ['[データ]', '[動き]', '[見た目]'];

// 表を読む。返す値: { rows: [{ file, name, state, evidence, note, e2e, line }], problems: [] }
export function readTable(text) {
  const rows = [];
  const problems = [];
  const seen = new Map();
  text.split(/\r?\n/).forEach((line, i) => {
    if (i === 0 || !line.trim()) return; // 1 行目は見出し
    const [file, name, state, evidence, note = '', e2e = ''] = line.split('\t');
    const at = i + 1;
    if (!file || !name || !state || !evidence) {
      problems.push(`${at} 行目: 列が足りません: ${line}`);
      return;
    }
    if (!STATES.includes(state)) problems.push(`${at} 行目: 状態「${state}」は ${STATES.join('・')} のどれでもありません`);
    const id = `${file}\t${name}`;
    if (seen.has(id)) problems.push(`${at} 行目: ${seen.get(id)} 行目と同じケースです: ${name}`);
    seen.set(id, at);
    rows.push({ file, name, state, evidence, note, e2e: e2e.trim(), line: at });
  });
  return { rows, problems };
}

// jade-rs の E2E のケース（tools/e2e/cases/*.test.mjs）: Map(ファイル名 → [{ name: 'describe › it', known, skipped }])。
//   known: it の名前の次が known(（落ちると分かっている印。tools/e2e/lib.mjs）
//   skipped: it の名前の次が { skip … } か { todo … }（回さないケース）
export function jadeE2eCases(gpuiRoot) {
  const dir = join(gpuiRoot, 'tools', 'e2e', 'cases');
  const out = new Map();
  if (!existsSync(dir)) return out;
  for (const file of readdirSync(dir).filter((f) => f.endsWith('.test.mjs')).sort()) {
    const src = readFileSync(join(dir, file), 'utf8');
    const calls = callsOf(src);
    const describes = calls.filter((c) => c.kind === 'describe');
    out.set(
      file,
      calls
        .filter((c) => c.kind !== 'describe')
        .map((c) => ({
          name: [...describes.filter((d) => d.start < c.start && c.start < d.end).map((d) => d.name), c.name].join(' › '),
          known: /^\s*,\s*known\(/.test(src.slice(c.after, c.after + 40)),
          skipped: /^\s*,\s*\{[^}]*\b(skip|todo)\b/.test(src.slice(c.after, c.after + 200)),
        })),
    );
  }
  return out;
}

// E2E のケースの書き方（'a.test.mjs' か 'a.test.mjs › 名前'）を読む。書き方が違えば null
function parseE2eRef(text) {
  const m = /^([\w-]+\.test\.mjs)(?: › (.+))?$/.exec(text);
  return m ? { file: m[1], name: m[2] ?? null } : null;
}

// E2E のケースを引く。名前を省いたときは、表のケースと同じ名前。返す値: { found } か { problem }
export function resolveE2e(text, rowName, jadeCases) {
  const ref = parseE2eRef(text);
  if (!ref) return { problem: `E2E のケース「${text}」の書き方が違います（'a.test.mjs' か 'a.test.mjs › 名前'）` };
  const list = jadeCases.get(ref.file);
  if (!list) return { problem: `E2E のケースのファイルがありません: tools/e2e/cases/${ref.file}` };
  const name = ref.name ?? rowName;
  const found = list.find((c) => c.name === name);
  return found ? { found } : { problem: `E2E のケースがありません: ${ref.file} › ${name}` };
}

// E2E の列の食い違い: ケースが無い・落ちると分かっている印と状態が合わない
export function e2eProblems(row, jadeCases) {
  if (!row.e2e) return [];
  const r = resolveE2e(row.e2e, row.name, jadeCases);
  if (r.problem) return [r.problem];
  if (r.found.skipped) return [`飛ばすケース（skip・todo）は、E2E の列にできません: ${row.e2e}`];
  if (r.found.known && row.state !== 'none') return [`E2E のケースに落ちると分かっている印（known）があるので、状態は none にします（今は ${row.state}）`];
  if (!r.found.known && row.state !== 'e2e') return [`E2E のケースが通るので、状態は e2e にします（今は ${row.state}。動きが違うなら、ケースに known の印を付けます）`];
  return [];
}

// 根拠が jade-rs に無いものの説明を返す（根拠は「 | 」で区切って複数書ける）
export function evidenceProblems(row, gpuiRoot, jadeCases) {
  const out = [];
  const pieces = row.evidence.split(' | ').map((s) => s.trim());
  if (row.state === 'none' || row.state === 'n/a') {
    if (row.evidence !== '−') out.push(`根拠は − にします（${row.state}）`);
    if (!row.note.trim()) out.push(`${row.state} はメモに理由を書きます`);
    return out;
  }
  const kindOf = (p) => (parseE2eRef(p) ? 'e2e' : /::/.test(p) ? 'unit' : /:\d+$/.test(p) ? 'code' : /^\.claude\//.test(p) ? 'verify' : 'other');
  for (const p of pieces) {
    // 根拠は状態の種類のほか、それより強い種類も並べてよい（点ごとに根拠が違うとき、弱い方を状態にするため）
    const fileLine = /^([\w./\\-]+\.(?:rs|md|ps1|mjs)):(\d+)$/.exec(p);
    // テストの関数の名前は日本語のこともある（doc_stats.rs など）
    const unit = /^([\w./\\-]+\.rs)::([\p{ID_Start}_][\p{ID_Continue}]*)$/u.exec(p);
    const verify = /^\.claude\/skills\/verify\/features\/[\w-]+\.md$/.test(p);
    if (kindOf(p) === 'e2e') {
      const r = resolveE2e(p, row.name, jadeCases);
      if (r.problem) out.push(`根拠: ${r.problem}`);
      else if (r.found.skipped) out.push(`根拠の飛ばすケース（skip・todo）は、根拠になりません: ${p}`);
      else if (r.found.known) out.push(`根拠の E2E のケースには落ちると分かっている印（known）があり、根拠になりません: ${p}`);
    } else if (unit) {
      const f = join(gpuiRoot, unit[1]);
      if (!existsSync(f)) out.push(`根拠のファイルがありません: ${unit[1]}`);
      else if (!new RegExp(String.raw`fn ${unit[2]}(?!\p{ID_Continue})`, 'u').test(readFileSync(f, 'utf8'))) out.push(`根拠のテストの関数がありません: ${p}`);
    } else if (fileLine) {
      const f = join(gpuiRoot, fileLine[1]);
      if (!existsSync(f)) out.push(`根拠のファイルがありません: ${fileLine[1]}`);
      else if (Number(fileLine[2]) > readFileSync(f, 'utf8').split('\n').length) out.push(`根拠の行がファイルより後ろです: ${p}`);
    } else if (verify) {
      if (!existsSync(join(gpuiRoot, p))) out.push(`根拠の手順のファイルがありません: ${p}`);
    } else {
      out.push(`根拠「${p}」が、E2E のケース（a.test.mjs › 名前）・ファイル::関数・ファイル:行・手順のファイルのどれでもありません`);
    }
  }
  if (!pieces.map(kindOf).includes(row.state)) out.push(`状態 ${row.state} の根拠がありません（根拠: ${row.evidence}）`);
  return out;
}

// 困る順の一覧（none と、メモに [自信なし] のある code）
export function worklist(rows) {
  const rank = (r) => {
    const i = SEVERITIES.findIndex((s) => r.note.startsWith(s));
    return i < 0 ? SEVERITIES.length : i;
  };
  return rows
    .map((r, i) => ({ ...r, i }))
    .filter((r) => r.state === 'none' || (r.state === 'code' && r.note.includes('[自信なし]')))
    .sort((a, b) => rank(a) - rank(b) || (a.state === b.state ? 0 : a.state === 'none' ? -1 : 1) || a.i - b.i);
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const args = process.argv.slice(2);
  const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
  const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
  const gpuiRoot = argOf('--gpui') ?? root;
  const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-e2e.tsv');

  const { files, cases } = extract(jadeDir);
  const { rows, problems } = readTable(readFileSync(tablePath, 'utf8'));
  const jadeCases = jadeE2eCases(gpuiRoot);

  const inTable = new Set(rows.map((r) => `${r.file}\t${r.name}`));
  const inElectron = new Set(cases.map((c) => `${c.file}\t${c.name}`));
  for (const c of cases) {
    if (!inTable.has(`${c.file}\t${c.name}`)) problems.push(`表に無い: ${c.file}:${c.line}\t${c.name}`);
  }
  for (const r of rows) {
    if (!inElectron.has(`${r.file}\t${r.name}`)) problems.push(`${r.line} 行目: Electron 版に無いケースです: ${r.file}\t${r.name}`);
    for (const p of evidenceProblems(r, gpuiRoot, jadeCases)) problems.push(`${r.line} 行目: ${p}`);
    for (const p of e2eProblems(r, jadeCases)) problems.push(`${r.line} 行目: ${p}`);
  }
  // jade-rs のケースが、表のどの行にも無い（名前の書き間違いなど）。jade-rs だけのケース（flows.test.mjs・名前が「（jade-rs）」で始まる物）は見ない
  const pointed = new Set();
  for (const r of rows) {
    for (const ref of [r.e2e, ...r.evidence.split(' | ').map((s) => s.trim())]) {
      const got = ref && resolveE2e(ref, r.name, jadeCases);
      if (got?.found) pointed.add(got.found);
    }
  }
  const rowNames = new Set(rows.map((r) => `${r.file.replace(/\.test\.js$/, '.test.mjs')}\t${r.name}`));
  for (const [file, list] of jadeCases) {
    if (file === 'flows.test.mjs') continue;
    for (const c of list) {
      if (c.name.split(' › ').at(-1).startsWith(JADE_ONLY)) continue;
      if (!pointed.has(c) && !rowNames.has(`${file}\t${c.name}`)) problems.push(`表のどの行にも無いケース: ${file} › ${c.name}`);
    }
  }
  // E2E の列が空の行（n/a を除く）。第 1 段では数を出すだけ（--require-e2e のときは問題にする）
  const target = rows.filter((r) => r.state !== 'n/a');
  const missing = target.filter((r) => !r.e2e);
  if (args.includes('--require-e2e')) for (const r of missing) problems.push(`${r.line} 行目: E2E の列が空です: ${r.file}\t${r.name}`);

  for (const p of problems) console.log(p);
  const count = STATES.map((s) => `${s} ${rows.filter((r) => r.state === s).length}`).join('・');
  if (args.includes('--report')) {
    for (const r of worklist(rows)) console.log(`${r.state}\t${r.file}\t${r.name}\t${r.note}`);
  }
  const jadeCount = [...jadeCases.values()].reduce((n, l) => n + l.length, 0);
  console.log(`jade-rs の E2E ${jadeCases.size} ファイル・${jadeCount} 件。E2E の列が空の行（n/a を除く）: ${missing.length} / ${target.length}`);
  console.log(`Electron 版 ${files.length} ファイル・${cases.length} 件、表 ${rows.length} 行（${count}）、表の問題 ${problems.length}`);
  process.exit(problems.length ? 1 : 0);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
