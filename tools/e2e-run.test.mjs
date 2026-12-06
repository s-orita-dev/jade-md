// E2E の実行役（tools/e2e/run.mjs）の引数と選び方のテスト。アプリは起動しない。
//   Electron 版の test/unit/e2e-run.test.js（同時に回す本数・--failed・記録の置き場所・知らない指定）を書き起こし、
//   jade-rs の指定（--case・--file・--jobs・--repeat・--break）に合わせたもの。道具の間違いで「通った」と出るのを防ぐ
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { parseArgs, defaultJobs, selectFiles, unmatchedCases, stateFile, writeRecord, readRecord, filesToRerun } from './e2e/run.mjs';

test('引数: 既定と、--case・--file のカンマ区切り・繰り返し', () => {
  assert.deepEqual(parseArgs([]), { cases: [], files: [], brk: false, jobs: null, repeat: 1, failed: false });
  const o = parseArgs(['--case', '新規,検索', '--case', '保存', '--file', 'editing', '--jobs', '4', '--repeat', '3', '--break']);
  assert.deepEqual(o, { cases: ['新規', '検索', '保存'], files: ['editing'], brk: true, jobs: 4, repeat: 3, failed: false });
  assert.equal(parseArgs(['--failed']).failed, true);
});

test('引数: 知らない指定・値の無い指定・おかしな値は、読み替えずに止める', () => {
  assert.throws(() => parseArgs(['--fail']), /知らない指定: --fail/);
  assert.throws(() => parseArgs(['editing']), /知らない指定: editing/);
  assert.throws(() => parseArgs(['--case']), /--case の値がありません/);
  for (const bad of ['0', '-1', '1.5', '4x', 'abc', '']) {
    assert.throws(() => parseArgs(['--jobs', bad]), /--jobs は 1 以上の整数/, `--jobs「${bad}」を受け付けた`);
    assert.throws(() => parseArgs(['--repeat', bad]), /--repeat は 1 以上の整数/, `--repeat「${bad}」を受け付けた`);
  }
  // --failed は前の回の記録で選ぶので、ほかの選び方とは一緒に使えない
  assert.throws(() => parseArgs(['--failed', '--file', 'editing']), /--failed は --case・--file と一緒に使えません/);
  assert.throws(() => parseArgs(['--failed', '--case', '新規']), /--failed は --case・--file と一緒に使えません/);
});

test('同時に回すファイルの数の既定: 論理コアの半分、2〜8', () => {
  assert.equal(defaultJobs(16), 8);
  assert.equal(defaultJobs(8), 4);
  assert.equal(defaultJobs(4), 2);
  assert.equal(defaultJobs(2), 2);
  assert.equal(defaultJobs(1), 2);
  assert.equal(defaultJobs(64), 8);
});

test('--file: 名前（.test.mjs あり・なし）で選び、どれにも当たらない名前を返す（1 つでも外れたら止めるため）', () => {
  const all = ['editing.test.mjs', 'files.test.mjs', 'sidebar.test.mjs'];
  assert.deepEqual(selectFiles(all, []), { files: all, unknown: [] });
  assert.deepEqual(selectFiles(all, ['editing', 'files.test.mjs']), { files: ['editing.test.mjs', 'files.test.mjs'], unknown: [] });
  // 1 つは当たるが、1 つは書き間違い。前は黙って当たった分だけを回し、書き間違えた方が回らないまま「通った」になった
  assert.deepEqual(selectFiles(all, ['editing', 'sidbar']), { files: ['editing.test.mjs'], unknown: ['sidbar'] });
});

test('--case: 回したケースの名前のどれにも含まれない語を返す（書き間違えた語を、0 件で「通った」にしない）', () => {
  const ran = ['files › ファイルの流れ › 新規メモを保存する', 'editing › 編集 › 検索して置き換える'];
  assert.deepEqual(unmatchedCases(['新規', '置き換え'], ran), []);
  assert.deepEqual(unmatchedCases(['新規', '置きかえ'], ran), ['置きかえ']);
  assert.deepEqual(unmatchedCases([], ran), []);
});

test('前の回の記録は、作業ツリーごとに分ける（別の作業ツリーの記録を使わない）', () => {
  const a = stateFile('C:\\work\\a', 'T');
  assert.equal(a, stateFile('c:\\WORK\\a', 'T'), '同じ場所なのに、大文字・小文字で別の記録になった');
  assert.notEqual(a, stateFile('C:\\work\\b', 'T'));
  assert.match(a, /jade-e2e-rerun-[0-9a-f]{12}\.json$/);
});

test('--failed: 前の回に落ちたケースのあるファイルを、まるごと回し直す（記録が無ければ止める）', () => {
  const dir = mkdtempSync(join(tmpdir(), 'jade-e2e-run-test-'));
  try {
    const file = join(dir, 'rec.json');
    assert.throws(() => filesToRerun(readRecord(file), ['a.test.mjs']), /前の回の記録がありません/);
    writeRecord(file, { files: ['a.test.mjs', 'b.test.mjs', 'c.test.mjs'], failedFiles: ['b.test.mjs', 'gone.test.mjs'] });
    // 消したファイルは回さない（今あるファイルだけ）
    assert.deepEqual(filesToRerun(readRecord(file), ['a.test.mjs', 'b.test.mjs', 'c.test.mjs']), ['b.test.mjs']);
    writeRecord(file, { files: ['a.test.mjs'], failedFiles: [] });
    assert.deepEqual(filesToRerun(readRecord(file), ['a.test.mjs']), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
