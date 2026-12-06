// jade-napi を Node から使って確かめる（npm test）
'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');

const { scanRoot, Vault } = require('..');
const { jade } = require('./jade-ref');

// テストごとの Vault（終わったら消す）
function makeVault(t, files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jade-napi-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  for (const [rel, content] of Object.entries(files)) {
    const full = path.join(dir, rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, content);
  }
  return dir;
}

test('scanRoot: Electron 版と同じ形のメモを返す', async (t) => {
  const dir = makeVault(t, {
    'a.md': '---\ntags: [x, y]\nstatus: active\n---\n本文\n',
    'sub/b.md': '\uFEFF# B\r\n#tag\r\n',
    'images/skip.md': 'x',
    '.git/skip.md': 'x',
    'node_modules/skip.md': 'x',
  });
  const r = await scanRoot(dir, 'V');
  assert.deepEqual(r.errors, []);
  assert.deepEqual(r.dirs, ['V/sub']);
  assert.deepEqual(r.memos.map((m) => m.file), ['V/a.md', 'V/sub/b.md']);

  const [a, b] = r.memos;
  assert.equal(a.folder, 'V');
  assert.equal(a.title, 'a');
  assert.equal(a.body, '本文\n');
  assert.deepEqual(a.meta, { '#raw': 'tags: [x, y]\nstatus: active', tags: '[x, y]', status: 'active' });
  assert.equal(a.broken, false);
  // 更新日時は fs.Stats の mtimeMs と同じ値（誤差 1ms 未満）
  assert.ok(Math.abs(a.updated - fs.statSync(path.join(dir, 'a.md')).mtimeMs) < 1);

  assert.equal(b.body, '# B\n#tag\n');
  assert.deepEqual(b.meta, {});
});

test('scanRoot: 除外するものの設定と、読めないルート', async (t) => {
  const dir = makeVault(t, { 'keep.md': 'k', 'Archive/old.md': 'o', 'x.log.md': 'l' });
  const r = await scanRoot(dir, 'V', 'archive\n*.log.md');
  assert.deepEqual(r.memos.map((m) => m.file), ['V/keep.md']);

  const missing = await scanRoot(path.join(dir, 'nothing'), 'V');
  assert.equal(missing.memos.length, 0);
  assert.equal(missing.errors.length, 1);
});

test('scanRoot: 不正な引数は例外にする', () => {
  assert.throws(() => scanRoot('', 'V'), /dir が空/);
  assert.throws(() => scanRoot('C:\\', 'a/b'), /ルート名/);
  assert.throws(() => scanRoot('C:\\', '..'), /ルート名/);
});

test('Electron 版の textfile.js・parseFile と同じ結果になる', { skip: !jade && 'Jade が見つかりません（JADE_DIR）' }, async (t) => {
  // frontmatter と文字の形の、くせのある例
  const cases = {
    'plain.md': 'no frontmatter',
    'list.md': '---\ntags:\n  - a\n  - "b"\nx: 1\n  - ignored\n---\nbody',
    'dup.md': '---\nstatus: a\nstatus: b\n---\n',
    'nonascii.md': '---\n名前: 値\nok: 1\n---\n',
    'unclosed.md': '---\ntitle: x\nbody',
    'emptyfm.md': '---\n---\nx',
    'emptyfm2.md': '---\n\n---\nx',
    'closer.md': '---\na: 1\n---x\nrest',
    'crlf.md': '---\r\na: 1\r\n---\r\nb\r\n',
    'cr.md': 'a\r\r\nb\rc',
    'bom.md': '\uFEFF---\na: 1\n---\nb',
    'sjis.md': Buffer.from([0x61, 0x82, 0xa0]),
    'fffd.md': 'a\uFFFDb',
    'spaces.md': '---\nkey:    spaced value   \nempty:\n---\n',
  };
  const dir = makeVault(t, cases);
  const r = await scanRoot(dir, 'V');
  for (const m of r.memos) {
    const buf = fs.readFileSync(path.join(dir, m.file.slice(2)));
    const { text, broken } = jade.decodeBuffer(buf);
    const { meta, body } = jade.parseFile(text);
    assert.equal(m.body, body, `${m.file} の本文`);
    assert.deepEqual(m.meta, meta, `${m.file} の frontmatter`);
    assert.equal(m.broken, broken, `${m.file} の文字化けの有無`);
  }
  assert.equal(r.memos.length, Object.keys(cases).length);
});

test('Vault: 検索・タグ・リンク', async (t) => {
  const dir = makeVault(t, {
    '手順.md': '---\ntags: [infra]\nstatus: active\n---\nDB の #infra/db\n```sql\nselect 1;\n```\n',
    'a/Note.md': 'あ𠮷 [[手順]]\n\n次の行 [[手順#準備]] [[手順]]\n`[[手順]]`',
    'b/Note.md': '#todo',
    'b/Ref.md': '[[Note]] [[a/Note]]',
  });
  const { memos } = await scanRoot(dir, 'V');
  const v = new Vault(memos);
  assert.equal(v.size, 4);

  assert.deepEqual(v.search('tag:infra').files, ['V/手順.md']);
  assert.deepEqual(v.search('lang:sql status:進行中').files, ['V/手順.md']);
  assert.deepEqual(v.search('folder:b -title:ref').files, ['V/b/Note.md']);
  assert.equal(v.search('').files.length, 4);

  const bad = v.search('/(/ x');
  assert.equal(bad.errors.length, 1);
  assert.match(bad.errors[0].text, /正規表現/);

  // バックリンクの行の先頭は JavaScript の文字列の添字（UTF-16）
  const note = memos.find((m) => m.file === 'V/a/Note.md');
  const bl = v.backlinks('V/手順.md');
  assert.deepEqual(bl.map((b) => b.file), ['V/a/Note.md']);
  assert.deepEqual(bl[0].lineStarts, [0, note.body.indexOf('次の行')]);
  assert.deepEqual(v.backlinks('V/無い.md'), []);

  assert.equal(v.resolveWiki('Note', 'V/b'), 'V/b/Note.md');
  assert.equal(v.resolveWiki('a/Note', 'V/b'), 'V/a/Note.md');
  assert.equal(v.resolveWiki('無い', 'V'), null);

  assert.deepEqual(v.tagsOf('V/手順.md'), ['infra', 'infra/db']);
  const infra = v.tagSummary().find((x) => x.tag === 'infra');
  assert.deepEqual(infra, { tag: 'infra', memos: 1, uses: 1 });
});

test('Vault: JavaScript で作ったメモ（#raw なし）からも作れる', () => {
  const v = new Vault([
    { file: 'R/x.md', folder: 'R', title: 'x', body: '#a', meta: { tags: 'b', status: 'done' }, updated: 0, broken: false },
  ]);
  assert.deepEqual(v.tagsOf('R/x.md'), ['b', 'a']);
  assert.deepEqual(v.search('status:done').files, ['R/x.md']);
});
