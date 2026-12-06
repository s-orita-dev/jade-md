// text-check.mjs（索引の文のファイルに、CRLF・混ざった行末・制御文字を入れない）を、一時の git リポジトリで確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { execFileSync } from 'node:child_process';
import { scan, parseEol } from './text-check.mjs';

// ユーザーの git の設定（core.autocrlf）によらず、書いた中身のまま索引に入れる
function repo(files) {
  const dir = mkdtempSync(join(tmpdir(), 'text-check-'));
  const git = (...a) => execFileSync('git', a, { cwd: dir, encoding: 'utf8' });
  git('init', '-q');
  git('config', 'core.autocrlf', 'false');
  for (const [p, text] of Object.entries(files)) {
    mkdirSync(join(dir, p, '..'), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  git('add', '-A');
  return dir;
}

// 見つかったファイル（1 つのファイルに理由が 2 つあっても 1 つ）
const files = (found) => [...new Set(found.map((f) => f.file))].sort();
const BS = '\\';
const ROWS = ['| # | 劣る所 |', '|---|---|', '| R188 | … |', '| R190 | … |', ''];

test('d737e310 の形（行末が全部 CRLF で、道のりの \\r が CR になった 1 行がある表）を見つける', () => {
  // 道具が「.audit\table-wrap\r189」の \r を CR に変えた行。この CR で git は文でないと見なし、行末をそろえなかった
  const row = '| R189 | 画像 .audit' + BS + 'table-wrap\r189' + BS + 'cmp-*.png |';
  const dir = repo({ 'docs/regressions.md': [...ROWS.slice(0, 3), row, ...ROWS.slice(3)].join('\r\n') });
  try {
    const found = scan({ cwd: dir });
    assert.deepEqual(files(found), ['docs/regressions.md']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('行末が全部 CRLF・CRLF と LF の混ざった文を見つける', () => {
  const dir = repo({ 'docs/crlf.md': ROWS.join('\r\n'), 'docs/mixed.md': 'a\r\nb\nc\n', 'docs/ok.md': ROWS.join('\n') });
  try {
    assert.deepEqual(files(scan({ cwd: dir })), ['docs/crlf.md', 'docs/mixed.md']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('道のりの \\b・\\v が制御文字（後退・垂直タブ）になった文を、行の番号つきで見つける', () => {
  const dir = repo({ 'docs/a.md': 'x\n%APPDATA%' + BS + 'jade-gpui' + BS + 'cache\box\n', 'docs/b.md': 'renderer\u000bendor\n' });
  try {
    const found = scan({ cwd: dir });
    assert.deepEqual(files(found), ['docs/a.md', 'docs/b.md']);
    assert.match(found.find((f) => f.file === 'docs/a.md').why, /^2 行目に制御文字（0x08）/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('LF の文・字のままの \\（道のり）・文でないファイル（画像など）では落とさない', () => {
  const dir = repo({
    'a.md': 'docs' + BS + 'regressions.md と `' + BS + 'r` は字のまま\n',
    'b.rs': 'fn main() {}\n',
    'icon.png': Buffer.from([0x89, 0x50, 0, 13, 10, 8, 255, 13]),
  });
  try {
    assert.deepEqual(scan({ cwd: dir }), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('作業ツリーだけ CRLF（core.autocrlf の書き出し）で、索引が LF なら落とさない', () => {
  const dir = repo({ 'a.md': 'x\ny\n' });
  try {
    writeFileSync(join(dir, 'a.md'), 'x\r\ny\r\n'); // add していない（索引は LF のまま）
    assert.deepEqual(scan({ cwd: dir }), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('git ls-files --eol の行を読む（ファイル名の空白・引用符も）', () => {
  const out = [
    'i/lf    w/crlf  attr/                 \tdocs/a b.md',
    'i/crlf  w/crlf  attr/                 \tdocs/c.md',
    'i/-text w/-text attr/-text            \tx.png',
    'i/-text w/-text attr/                 \t"docs/\\351\\200\\217.md"',
  ].join('\n');
  assert.deepEqual(parseEol(out).map((f) => f.file), ['docs/c.md', 'docs/\\351\\200\\217.md']);
});
