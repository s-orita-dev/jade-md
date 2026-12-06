// parity-e2e-extract.mjs の取り出し方と、parity-e2e-check.mjs が表の食い違いで落ちることを確かめる。
// 小さな見本（一時フォルダの Electron 版・jade-rs・表）で回し、最後に本物の表から 1 行消して落ちることも見る。
// 使い方: node --test tools/parity-e2e.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { casesOf } from './parity-e2e-extract.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const tool = join(root, 'tools', 'parity-e2e-check.mjs');

test('describe の入れ子・テンプレート・test( を拾い、コメント・文字列・正規表現の中は拾わない', () => {
  const src = [
    "const { describe, it } = require('node:test');", // 1
    "// it('コメントの中', () => {})", // 2
    "describe('外', () => {", // 3
    "  const re = /it\\('(/;", // 4  正規表現の中の ( と '
    "  it('一つ目', async () => { if (/[)}]/.test(x)) {} });", // 5
    '  for (const name of names) {', // 6
    '    describe(name, () => {', // 7  名前が文字列でない describe は入れ子に数えない
    "      it(`${name}: 二つ目 ${'}'}`, () => {});", // 8
    '    });', // 9
    '  }', // 10
    "  const s = \"it('文字列の中')\";", // 11
    '});', // 12
    "test('外の test', { skip: true }, () => {});", // 13
    "obj.it('メソッドは数えない');", // 14
  ].join('\n');
  assert.deepEqual(casesOf(src), [
    { name: '外 › 一つ目', line: 5 },
    { name: "外 › ${name}: 二つ目 ${'}'}", line: 8 },
    { name: '外の test', line: 13 },
  ]);
});

test('数の後の / は割り算、return・typeof などの後の / は正規表現と読み分ける', () => {
  // 係が書いた「(100 / 3)」を正規表現の始まりと読み、「括弧が閉じていません」で止まっていた。読み違いが打ち消し合わないよう、1 つずつ見る
  const wrap = (line) => ["describe('外', () => {", line, "  it('一つ目', () => {});", '});'].join('\n');
  for (const line of [
    '  const a = (100 / 3);', // 数の後の / は割り算（行に / が 1 つ。正規表現と読むと ) を飲み込む）
    '  const b = (x.length / 2);', // 名前の後
    '  const c = (f(1) / 2);', // ) の後
    "  const d = (typeof /[)]/ === 'object');", // typeof の後は正規表現（割り算と読むと ) が 1 つ多い）
    '  const e = () => { return /[)]/; };', // return の後
  ]) {
    assert.deepEqual(casesOf(wrap(line)), [{ name: '外 › 一つ目', line: 3 }], line);
  }
});

// 見本: Electron 版の E2E 2 ファイル・jade-rs の E2E のケース・テスト・手順・表
function fixture() {
  const dir = mkdtempSync(join(tmpdir(), 'parity-e2e-'));
  const jade = join(dir, 'jade');
  const rs = join(dir, 'rs');
  mkdirSync(join(jade, 'test', 'e2e'), { recursive: true });
  writeFileSync(join(jade, 'test', 'e2e', 'a.test.js'), "describe('保存', () => {\n  it('打つと保存される', () => {});\n  it('閉じると聞く', () => {});\n});\n");
  writeFileSync(join(jade, 'test', 'e2e', 'b.test.js'), "it('窓の zoom', () => {});\nit('見た目', () => {});\nit('無い機能', () => {});\n");
  mkdirSync(join(rs, 'tools', 'e2e', 'cases'), { recursive: true });
  writeFileSync(
    join(rs, 'tools', 'e2e', 'cases', 'flows.test.mjs'),
    "describe('主な流れ', () => {\n  it('新規メモを作って保存する', async () => {});\n});\n",
  );
  // Electron 版 b.test.js を書き起こしたもの（「無い機能」は落ちると分かっている印つき）
  writeFileSync(
    join(rs, 'tools', 'e2e', 'cases', 'b.test.mjs'),
    "it('窓の zoom', async () => {});\nit('無い機能', known('無い', '出ない', async () => {}));\n",
  );
  mkdirSync(join(rs, 'src'), { recursive: true });
  writeFileSync(join(rs, 'src', 'save.rs'), 'fn save() {}\n#[test]\nfn asks_before_close() {}\n');
  mkdirSync(join(rs, '.claude', 'skills', 'verify', 'features'), { recursive: true });
  writeFileSync(join(rs, '.claude', 'skills', 'verify', 'features', 'look.md'), '# 見た目\n');
  const table = [
    'ファイル\tケース\t状態\t根拠\tメモ\tE2E',
    'a.test.js\t保存 › 打つと保存される\te2e\tflows.test.mjs › 主な流れ › 新規メモを作って保存する\t\tflows.test.mjs › 主な流れ › 新規メモを作って保存する',
    'a.test.js\t保存 › 閉じると聞く\tunit\tsrc/save.rs::asks_before_close | src/save.rs:1\t',
    'b.test.js\t窓の zoom\tn/a\t−\tElectron の webContents に固有',
    'b.test.js\t見た目\tverify\t.claude/skills/verify/features/look.md\t',
    'b.test.js\t無い機能\tnone\t−\t[動き] 無い\tb.test.mjs',
  ].join('\n');
  writeFileSync(join(dir, 'table.tsv'), table + '\n');
  return { dir, jade, rs, table: join(dir, 'table.tsv') };
}
function run(f, extra = []) {
  const r = spawnSync(process.execPath, [tool, '--jade', f.jade, '--gpui', f.rs, '--table', f.table, ...extra], { encoding: 'utf8' });
  return { code: r.status, out: r.stdout + r.stderr };
}
// 表を書き換えて回す
function withTable(edit, extra) {
  const f = fixture();
  try {
    writeFileSync(f.table, edit(readFileSync(f.table, 'utf8')));
    return run(f, extra);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
}

test('表が Electron 版のケースと合っていれば通る', () => {
  const r = withTable((t) => t);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /2 ファイル・5 件、表 5 行（e2e 1・unit 1・verify 1・code 0・none 1・n\/a 1）、表の問題 0/);
  // n/a を除く 4 行のうち、E2E の列が空なのは 2 行（閉じると聞く・見た目）。第 1 段では落とさない
  assert.match(r.out, /E2E の列が空の行（n\/a を除く）: 2 \/ 4/);
});

test('--require-e2e では、E2E の列が空の行（n/a を除く）で落ちる', () => {
  const r = withTable((t) => t, ['--require-e2e']);
  assert.equal(r.code, 1);
  assert.match(r.out, /E2E の列が空です: a\.test\.js\t保存 › 閉じると聞く/);
  assert.doesNotMatch(r.out, /E2E の列が空です: b\.test\.js\t窓の zoom/, 'n/a の行は数えない');
});

test('E2E の列の食い違いで落ちる（ケースが無い・known と none・印の無いケースと e2e）', () => {
  const cases = [
    [(t) => t.replace('\tb.test.mjs', '\tc.test.mjs'), /E2E のケースのファイルがありません: tools\/e2e\/cases\/c\.test\.mjs/],
    [(t) => t.replace('\tb.test.mjs', '\tb.test.mjs › 別の名前'), /E2E のケースがありません: b\.test\.mjs › 別の名前/],
    [(t) => t.replace('\tb.test.mjs', '\tb.mjs'), /書き方が違います/],
    // 落ちると分かっている印のケースを書き起こした行は none のまま
    [(t) => t.replace('無い機能\tnone\t−', '無い機能\tcode\tsrc/save.rs:1'), /状態は none にします（今は code）/],
    // 印の無い（通る）ケースを書き起こした行は e2e にする
    [(t) => t.replace('窓の zoom\tn/a\t−\tElectron の webContents に固有', '窓の zoom\tcode\tsrc/save.rs:1\t\tb.test.mjs'), /状態は e2e にします（今は code/],
    // 落ちると分かっているケースは、根拠にならない
    [(t) => t.replace('\tunit\tsrc/save.rs::asks_before_close', '\tunit\tb.test.mjs › 無い機能 | src/save.rs::asks_before_close'), /根拠になりません: b\.test\.mjs › 無い機能/],
  ];
  for (const [edit, want] of cases) {
    const r = withTable(edit);
    assert.equal(r.code, 1, `${want}: ${r.out}`);
    assert.match(r.out, want);
  }
});

test('表から 1 行消すと、そのケースが「表に無い」で落ちる', () => {
  const r = withTable((t) => t.replace(/a\.test\.js\t保存 › 閉じると聞く[^\n]*\n/, ''));
  assert.equal(r.code, 1);
  assert.match(r.out, /表に無い: a\.test\.js:3\t保存 › 閉じると聞く/);
});

test('Electron 版に無いケースを表に書くと落ちる', () => {
  const r = withTable((t) => t + 'a.test.js\t保存 › 消えたケース\tnone\t−\t[動き] 無い\n');
  assert.equal(r.code, 1);
  assert.match(r.out, /Electron 版に無いケースです: a\.test\.js\t保存 › 消えたケース/);
});

test('状態が 6 つ以外なら落ちる', () => {
  const r = withTable((t) => t.replace('\tnone\t', '\tpartial\t'));
  assert.equal(r.code, 1);
  assert.match(r.out, /状態「partial」は/);
});

test('同じケースが 2 行あると落ちる', () => {
  const r = withTable((t) => t + 'b.test.js\t無い機能\tnone\t−\t[動き] 二重\n');
  assert.equal(r.code, 1);
  assert.match(r.out, /同じケースです: 無い機能/);
});

test('根拠が jade-rs に無ければ落ちる（テストの関数・行・手順・e2e のケース・状態と根拠の種類）', () => {
  const cases = [
    [(t) => t.replace('::asks_before_close', '::no_such_test'), /根拠のテストの関数がありません: src\/save\.rs::no_such_test/],
    [(t) => t.replace('src/save.rs:1', 'src/save.rs:99'), /根拠の行がファイルより後ろです: src\/save\.rs:99/],
    [(t) => t.replace('features/look.md', 'features/gone.md'), /根拠の手順のファイルがありません/],
    [(t) => t.replace('\te2e\tflows.test.mjs › 主な流れ › 新規メモを作って保存する', '\te2e\t無いケース'), /根拠「無いケース」が/],
    [(t) => t.replace('\te2e\tflows.test.mjs › 主な流れ › 新規メモを作って保存する', '\te2e\tflows.test.mjs › 主な流れ › 無い'), /根拠: E2E のケースがありません: flows\.test\.mjs › 主な流れ › 無い/],
    [(t) => t.replace('\tunit\tsrc/save.rs::asks_before_close | ', '\tunit\t'), /状態 unit の根拠がありません/],
    [(t) => t.replace('\tElectron の webContents に固有', '\t'), /n\/a はメモに理由を書きます/],
  ];
  for (const [edit, want] of cases) {
    const r = withTable(edit);
    assert.equal(r.code, 1, `${want}: ${r.out}`);
    assert.match(r.out, want);
  }
});

// 見本の jade-rs のケースのファイルを書き換えて回す
function withCases(file, edit) {
  const f = fixture();
  try {
    const p = join(f.rs, 'tools', 'e2e', 'cases', file);
    writeFileSync(p, edit(readFileSync(p, 'utf8')));
    return run(f);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
}

test('飛ばすケース（{ skip }・{ todo }）は、E2E の列・根拠にできない', () => {
  for (const opt of ['{ skip: true }', "{ todo: 'あとで' }"]) {
    const r = withCases('flows.test.mjs', (t) => t.replace("it('新規メモを作って保存する', async", `it('新規メモを作って保存する', ${opt}, async`));
    assert.equal(r.code, 1, r.out);
    assert.match(r.out, /飛ばすケース（skip・todo）は/);
  }
});

test('どの行からも指されていないケース（名前の書き間違いなど）は落ちる。flows.test.mjs（jade-rs だけのケース）は見ない', () => {
  const r = withCases('b.test.mjs', (t) => t + "it('無い機のう', async () => {});\n");
  assert.equal(r.code, 1, r.out);
  assert.match(r.out, /表のどの行にも無いケース: b\.test\.mjs › 無い機のう/);
  const ok = withCases('flows.test.mjs', (t) => t.replace('});\n', "  it('jade-rs だけのケース', async () => {});\n});\n"));
  assert.equal(ok.code, 0, ok.out);
});

test('名前が「（jade-rs）」で始まるケースは、どのファイルでも、表に行が無くてよい（jade-rs で足したケースの印）', () => {
  const ok = withCases('b.test.mjs', (t) => t + "it('（jade-rs）Electron 版に無いケース', async () => {});\n");
  assert.equal(ok.code, 0, ok.out);
  // 印は名前の先頭だけ（途中にあっても印ではない）
  const ng = withCases('b.test.mjs', (t) => t + "it('途中に（jade-rs）がある', async () => {});\n");
  assert.equal(ng.code, 1, ng.out);
  assert.match(ng.out, /表のどの行にも無いケース: b\.test\.mjs › 途中に（jade-rs）がある/);
});

test('--report は none と自信の無い code を、[データ] → [動き] → [見た目] の順に出す', () => {
  const r = withTable(
    (t) =>
      t.replace('\tnone\t−\t[動き] 無い', '\tnone\t−\t[見た目] 色が違う') +
      'b.test.js\t追加1\tcode\tsrc/save.rs:1\t[データ][自信なし] 消えるかも\n' +
      'b.test.js\t追加2\tcode\tsrc/save.rs:1\t自信あり\n',
    ['--report'],
  );
  const lines = r.out.split('\n').filter((l) => /^(none|code)\t/.test(l));
  assert.deepEqual(
    lines.map((l) => l.split('\t')[2]),
    ['追加1', '無い機能'],
  );
});

const realTable = join(root, 'docs', 'parity-e2e.tsv');
const jadeDir = process.env.JADE_DIR ?? 'C:\\projects\\Jade';
test('本物の表から 1 行消すと落ちる', { skip: !existsSync(join(jadeDir, 'test', 'e2e')) && 'Electron 版が無い' }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'parity-e2e-real-'));
  try {
    const lines = readFileSync(realTable, 'utf8').split(/\r?\n/);
    const [file, name] = lines[1].split('\t');
    writeFileSync(join(dir, 'table.tsv'), [lines[0], ...lines.slice(2)].join('\n'));
    const r = spawnSync(process.execPath, [tool, '--jade', jadeDir, '--table', join(dir, 'table.tsv')], { encoding: 'utf8' });
    assert.equal(r.status, 1);
    assert.ok(r.stdout.includes(`表に無い: ${file}:`) && r.stdout.includes(`\t${name}`), r.stdout);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
