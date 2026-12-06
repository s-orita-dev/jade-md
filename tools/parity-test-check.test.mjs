// parity-test-check.mjs（テストの棚卸しの表の確かめ）が、名前を正しく抜き出し、表の問題を見つけるかを確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { testCalls, pairNames, check } from './parity-test-check.mjs';

test('test( と it( の名前は、行の先頭の物だけを数える（試しのコードを入れた文字列の中の it( は数えない）', () => {
  const src = "test('一つ目', () => {\n  run(\"it('a', () => {})\");\n});\n  it(\n    '二つ目（改行の後）', async () => {});\nit(`三つ目`, () => {});\n";
  assert.deepEqual(testCalls(src), ['一つ目', '二つ目（改行の後）', '三つ目']);
});

test('[名前, () => …] の形の名前を数える（行のコメントを挟んでも）', () => {
  const src = "export const t = [\n  ['性質 A', () => {}],\n  [\n    // 説明\n    '性質 B',\n    async () => {},\n  ],\n  ['関数でない', 1],\n];";
  assert.deepEqual(pairNames(src), ['性質 A', '性質 B']);
});

// 小さな Electron 版と jade-rs を一時フォルダに作って、表の問題を数える
function fixture(rows) {
  const dir = mkdtempSync(join(tmpdir(), 'parity-test-'));
  const jade = join(dir, 'Jade');
  for (const sub of ['renderer', 'unit']) mkdirSync(join(jade, 'test', sub), { recursive: true });
  writeFileSync(join(jade, 'test', 'renderer', 'tests.js'), "test('表示 A', () => {});\ntest('表示 B', () => {});\n");
  for (const f of ['properties.js', 'differential.js', 'randomops.js']) writeFileSync(join(jade, 'test', 'renderer', f), '');
  writeFileSync(join(jade, 'test', 'unit', 'x.test.js'), "test('単体 C', () => {});\n");
  const root = join(dir, 'rs');
  mkdirSync(join(root, 'crates', 'c', 'src'), { recursive: true });
  writeFileSync(join(root, 'crates', 'c', 'src', 'lib.rs'), '#[test]\nfn 表示を確かめる() {}\n');
  const table = join(dir, 't.tsv');
  writeFileSync(table, ['区分\tファイル\t名前\t状態\tjade-rs\tメモ', ...rows].join('\n'));
  return { dir, jade, root, table };
}

test('全部の行がそろい、参照が実在すれば、問題は無い', () => {
  const f = fixture([
    'renderer\ttests.js\t表示 A\tある\trs:表示を確かめる\t',
    'renderer\ttests.js\t表示 B\t当てはまらない\t\tCodeMirror に固有',
    'unit\tx.test.js\t単体 C\t無い\t\t機能はあるがテストが無い',
  ]);
  try {
    const r = check({ jade: f.jade, table: f.table, root: f.root });
    assert.deepEqual([r.missing.length, r.problems], [0, []]);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});

test('表に無いテスト・消えたテスト・見つからない参照・理由の無い「無い」を、それぞれ問題にする', () => {
  const f = fixture([
    'renderer\ttests.js\t表示 A\tある\trs:無い関数\t',
    'renderer\ttests.js\t消えたテスト\tある\trs:表示を確かめる\t',
    'unit\tx.test.js\t単体 C\t無い\t\t',
  ]);
  try {
    const r = check({ jade: f.jade, table: f.table, root: f.root });
    assert.deepEqual(r.missing.map((m) => m.name), ['表示 B']);
    const text = r.problems.join('\n');
    assert.match(text, /Rust の関数 無い関数 が無い/);
    assert.match(text, /Electron 版に無くなりました: renderer tests\.js 消えたテスト/);
    assert.match(text, /「無い」の理由（メモ）がありません: 単体 C/);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});
