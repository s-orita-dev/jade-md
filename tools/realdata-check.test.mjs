// 実データの点検（tools/realdata/run.mjs）の部品のテスト: ファイルの本文の読み方（jade-core の textfile::decode と
//   frontmatter::parse と同じ規則）と、食い違いの位置の出し方（中身を長く出さない）
import test from 'node:test';
import assert from 'node:assert/strict';
import { bodyOf, statusLine, firstDiff, firstByteDiff, markOwnerGone, crashSummary, unexpectedText, SafeError } from './realdata/run.mjs';
import { sampleFiles } from './realdata/samples.mjs';

test('前の回の写しを消すのは、印の持ち主が終わったと言い切れるときだけ（空・書きかけ・数でない印は消さない）', () => {
  const dead = () => false;
  const alive = () => true;
  assert.equal(markOwnerGone('1234', dead), true);
  assert.equal(markOwnerGone('1234\r\n', dead), true);
  assert.equal(markOwnerGone('1234', alive), false);
  // 同時に 2 つの点検を始めた一瞬（相手が印を書く途中）や、壊れた印は、生きているとみなす
  for (const text of ['', '  ', '0', 'abc', '12a', '-5', 'NaN']) assert.equal(markOwnerGone(text, dead), false, JSON.stringify(text));
});

test('落ちたときの文は、既定では panic の場所だけを出し、文（メモの本文の一部を含みうる）は --show-paths のときだけ出す', () => {
  // Rust の文字列の切り出しの panic は、文に切り出した文字列を含む（見本の本文で作る）
  const body = '本文の段落。**太字**と秘密の語';
  const why = `アプリが落ちました（panic）:\n[2026-11-30T12:00:00Z] panic: panicked at apps\\jade-gpui\\src\\doc.rs:123:45:\nbyte index 7 is not a char boundary; it is inside '段' (bytes 6..9) of \`${body}\``;
  const masked = crashSummary(why, false);
  assert.ok(!masked.includes(body) && !masked.includes('段'), masked);
  assert.match(masked, /panic/);
  assert.match(masked, /apps\\jade-gpui\\src\\doc\.rs:123:45/);
  assert.equal(crashSummary(why, true), why);
  // 終了コードで終わったとき（アプリの出力の最後を添えた文）も、既定では終了コードだけ
  const exited = `アプリが終わりました（終了コード 3）\n${body}`;
  assert.equal(crashSummary(exited, false), 'アプリが終わりました（終了コード 3）');
  // 予期しない例外の文と e.stack（仮想パスが乗りうる）は、既定では種類だけ。自分で伏せて作った文はそのまま
  const unexpected = new TypeError(`vault/秘密のメモ.md: ${body}`);
  assert.ok(!unexpectedText(unexpected, false).includes(body) && !unexpectedText(unexpected, false).includes('秘密'));
  assert.match(unexpectedText(unexpected, false), /TypeError/);
  assert.equal(unexpectedText(new SafeError('点検の途中で落ちました: アプリが落ちました（panic）'), false), '点検の途中で落ちました: アプリが落ちました（panic）');
});

const b = (s) => Buffer.from(s, 'utf8');

test('本文: BOM を除き、CRLF と単独の CR を LF にそろえ、先頭の frontmatter を除く', () => {
  assert.equal(bodyOf(b('\uFEFF---\r\ntags: [a]\r\n---\r\n本文\r\n')), '本文\n');
  assert.equal(bodyOf(b('一\r二\r\n三\n')), '一\n二\n三\n');
  assert.equal(bodyOf(b('---\ntags: [a]\n---')), '');
  assert.equal(bodyOf(b('---\n---\n本文')), '---\n---\n本文', '中身の無い --- の組は frontmatter ではない（\\n.*?\\n には 1 行要る）');
  assert.equal(bodyOf(b('---\n\n---\n本文')), '本文');
  assert.equal(bodyOf(b('本文\n---\ntitle: x\n---\n')), '本文\n---\ntitle: x\n---\n', '先頭でなければ frontmatter ではない');
  assert.equal(bodyOf(b('---\ntitle: 閉じない\n本文\n')), '---\ntitle: 閉じない\n本文\n');
});

test('ステータスの行: frontmatter の中の status だけを読む', () => {
  assert.equal(statusLine(b('---\ntitle: a\nstatus: wip\n---\nstatus: 本文\n')), 'wip');
  assert.equal(statusLine(b('status: 本文だけ\n')), null);
  assert.equal(statusLine(b('---\r\nstatus: done\r\n---\r\n')), 'done');
});

test('食い違いの位置: 最初に違う位置と、その前後の数文字だけを出す（中身を長く出さない）', () => {
  const a = `${'あ'.repeat(100)}X${'い'.repeat(100)}`;
  const c = `${'あ'.repeat(100)}Y${'い'.repeat(100)}`;
  const d = firstDiff(a, c);
  assert.match(d, /^100 文字目/);
  assert.ok(d.length < 120, d);
  assert.match(firstByteDiff(b('abc\r\n'), b('abc\n')), /^3 バイト目/);
});

test('見本: BOM・改行・frontmatter の揺れ・空・UTF-8 でない文字コード・記号と絵文字の名前・画像を含む', () => {
  const files = sampleFiles();
  const names = Object.keys(files);
  const text = (n) => (Buffer.isBuffer(files[n]) ? files[n] : Buffer.from(files[n]));
  assert.ok(names.some((n) => text(n)[0] === 0xef && text(n)[1] === 0xbb), 'BOM 付き');
  assert.ok(names.some((n) => /\r\n/.test(files[n]) && /[^\r]\n/.test(files[n])), 'CRLF と LF の混在');
  assert.ok(names.some((n) => typeof files[n] === 'string' && files[n].length && !files[n].endsWith('\n')), '末尾の改行なし');
  assert.ok(names.some((n) => files[n] === ''), '空のファイル');
  assert.ok(names.some((n) => Buffer.isBuffer(files[n]) && n.endsWith('.md')), 'UTF-8 でないメモ');
  assert.ok(names.some((n) => /\p{Extended_Pictographic}/u.test(n)), '絵文字の名前');
  assert.ok(names.some((n) => /[()&#]/.test(n)), '記号の名前');
  assert.ok(names.some((n) => n.endsWith('.svg')) && names.some((n) => n.endsWith('.png')), '画像と SVG');
  assert.ok(names.some((n) => typeof files[n] === 'string' && files[n].split('\n').length >= 20000), '大きいファイル');
});
