// conflict-markers.mjs（取り込みのぶつかりの印を残したコミットを止める）を、一時の git リポジトリで確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { execFileSync } from 'node:child_process';
import { scan } from './conflict-markers.mjs';

function repo(files) {
  const dir = mkdtempSync(join(tmpdir(), 'conflict-markers-'));
  const git = (...a) => execFileSync('git', a, { cwd: dir, encoding: 'utf8' });
  git('init', '-q');
  for (const [p, text] of Object.entries(files)) {
    mkdirSync(join(dir, p, '..'), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  git('add', '-A');
  return { dir, git };
}

// 2026-11-30 の実例: docs/regressions.md の表の行の間に、取り込みのぶつかりの印が残った形
const CONFLICTED = [
  '| R94 | 取り込みで上書きした… | … |',
  '<<<<<<< HEAD',
  '| R99 | サイドバーを隠したまま再起動すると… | … |',
  '=======',
  '| R100 | 出力の #a&b の札が… | … |',
  '>>>>>>> claude/post2-export-tag-amp',
  '| R106 | 新しいメモを保存してから… | … |',
  '',
].join('\n');

test('表の行の間に残った印を、コミットに入る中身（index）から見つけ、ファイル:行で出す', () => {
  const { dir } = repo({ 'docs/regressions.md': CONFLICTED, 'a.rs': 'fn main() {}\n' });
  try {
    const found = scan({ cached: true, cwd: dir });
    assert.deepEqual(found.map((f) => `${f.file}:${f.line}`), ['docs/regressions.md:2', 'docs/regressions.md:6']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('Markdown の見出しの下線（=======）と、行の途中の <<<<<<< では落とさない', () => {
  const { dir } = repo({ 'docs/a.md': '見出し\n=======\n\n本文の中の <<<<<<< は印ではない\n`>>>>>>>` も同じ\n' });
  try {
    assert.deepEqual(scan({ cached: true, cwd: dir }), []);
    assert.deepEqual(scan({ cached: false, cwd: dir }), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('index に入れていない作業ツリーだけの印は、フック（--cached）では止めない。関門（追跡しているファイル）では、追跡しているものだけを見る', () => {
  // add したので a.md は追跡しているファイル。その後に作業ツリーだけを書き換える
  const { dir } = repo({ 'a.md': 'きれい\n' });
  try {
    writeFileSync(join(dir, 'a.md'), '<<<<<<< HEAD\nx\n>>>>>>> b\n'); // まだ add していない
    assert.deepEqual(scan({ cached: true, cwd: dir }), [], 'add していない変更で止めた');
    assert.equal(scan({ cached: false, cwd: dir }).length, 2, '作業ツリーの追跡しているファイルの印を見つけない');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
