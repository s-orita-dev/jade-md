// 字の突き合わせ（tools/parity-text。Electron 版が画面に出す文字が、jade-rs の画面のどこかに出ているか）の比べ方と、
// 出ていなくてよい文字の表（docs/parity-text.tsv）を確かめる。アプリは起動しない。
// 使い方: node --test tools/parity-text.test.mjs（関門の「道具のテスト」が回す）
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs, { readFileSync } from 'node:fs';
import os from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { appears, applyTable, COLUMNS, missingTexts, parseTable, runsOf, visibleGlyphs } from './parity-text/compare.mjs';
import { outDir, ownsOutDir, removeOutDirOnExit } from './parity-text/out-dir.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

// GPUI の字を 1 つ作る（絵の枠。14px の字を x から 14px ずつ並べる。dy・h は、小さい字の枠のずれ）
const glyph = (text, x, y, { color = '#252523ff', order = 10, dy = 0, h = 13 } = {}) => ({
  order,
  bounds: [x, y + dy, 12, h],
  visible: [x, y + dy, 12, h],
  color,
  font: { text, size: 14 },
});
const word = (s, x, y, opts) => [...s].map((ch, i) => glyph(ch, x + i * 14, y, opts));
const scene = (glyphs, quads = []) => ({ '01': { frames: [{ glyphs, quads }] } });
const electron = (...texts) => ({ '01': { texts: texts.map((text) => ({ text, where: 'div' })) } });
const missing = (E, G) => missingTexts(E, G).map((m) => m.text);

test('出ているか: 位置・色によらず、画面のどこかにあればよい。1 字でも違えば出ていない', () => {
  const G = scene([...word('設定を開く', 900, 700, { color: '#ff0000ff' }), ...word('閉じる', 10, 10)]);
  assert.deepEqual(missing(electron('設定を開く', '閉じる', '開く'), G), []);
  assert.deepEqual(missing(electron('設定を閉じる', '設定をひらく'), G), ['設定を閉じる', '設定をひらく']);
});

test('かたまり: 記録の並びによらず横に読む。枠の高さがずれる小さい字（ッ・。・-）もつなぎ、隣の列・次の行とは分ける', () => {
  const row = [glyph('パ', 0, 0), glyph('レ', 14, 0), glyph('ッ', 28, 0, { dy: 5, h: 8 }), glyph('ト', 42, 0), glyph('。', 56, 0, { dy: 9, h: 4 })];
  const runs = runsOf([...row.reverse(), ...word('隣の列', 100, 0), ...word('次の行', 0, 20)]);
  assert.deepEqual(runs.sort(), ['パレット。', '次の行', '隣の列']);
});

test('折り返し: 切れる場所は違ってよい。続きは、別のかたまりの頭から始まること', () => {
  const runs = ['画面の出し入れに動', 'きを付ける', '前きを付けない'];
  assert.ok(appears('画面の出し入れに動きを付ける', runs));
  assert.ok(appears('出し入れに動きを付ける', runs));
  // 終わりまで続いていない・途中の字が抜けている・かたまりの途中へは続かない
  assert.ok(!appears('画面の出し入れに動きを付けない', runs));
  assert.ok(!appears('画面の出し入れ動きを付ける', runs));
});

test('「…」: 狭い欄で切れていれば、3 字から合えばよい。1・2 字では、出ているとはみなさない', () => {
  assert.ok(appears('テンプレートから新規メモ', ['テンプレ…']));
  assert.ok(!appears('テンプレートから新規メモ', ['テン…']));
  assert.ok(!appears('テンプレートから新規メモ', ['テンプレ']));
});

test('見えていない字は数えない: 後から描いた不透明な四角の下・透明な字・切り抜かれた字', () => {
  const quad = (order, background) => ({ order, background, visible: [0, 0, 200, 40] });
  assert.deepEqual(missing(electron('後ろ'), scene(word('後ろ', 0, 0), [quad(20, '#ffffffff')])), ['後ろ']);
  // 先に描いた四角・半透明の四角は隠さない
  assert.deepEqual(missing(electron('後ろ'), scene(word('後ろ', 0, 0), [quad(5, '#ffffffff'), quad(20, '#00000080')])), []);
  assert.deepEqual(visibleGlyphs([glyph('印', 0, 0, { color: '#25252300' })], []), []);
  assert.deepEqual(visibleGlyphs([{ ...glyph('外', 0, 0), visible: [0, 0, 0, 0] }], []), []);
});

test('場面: 送りながら撮った全部のコマから探す。同じ文字は 1 回だけ出す。jade-rs に場面が無ければ止まる', () => {
  const frames = [{ glyphs: word('上の項目', 0, 0), quads: [] }, { glyphs: word('下の項目', 0, 0), quads: [] }];
  assert.deepEqual(missing(electron('上の項目', '下の項目', '無い', '無い'), { '01': { frames } }), ['無い']);
  assert.throws(() => missingTexts(electron('a'), {}), /場面「01」/);
});

const table = (...rows) => [COLUMNS.join('\t'), ...rows.map((r) => r.join('\t'))].join('\n');

test('表: 場面（* は全部）と文字で当て、表に無い抜けと、どの抜けにも当たらなかった行を返す', () => {
  const rows = parseTable(table(['*', '形', '作り直し', '消した'], ['02', '帯', '道具', '絵で描く'], ['01', '直った', '後に回す', 'R09']));
  const m = (s, text) => ({ scene: s, text, where: '' });
  const { unknown, stale } = applyTable([m('01', '形'), m('03', '形'), m('01', '帯'), m('02', '帯')], rows);
  assert.deepEqual(unknown, [m('01', '帯')]);
  assert.deepEqual(stale.map((r) => r.text), ['直った']);
});

test('表: 見出し・列の数・分け方・理由が違う行と、何でも通す行・同じ行は、読む時点で落とす', () => {
  assert.throws(() => parseTable('場面\t文字'), /見出し/);
  assert.throws(() => parseTable(table(['01', '形', '作り直し'])), /列が/);
  assert.throws(() => parseTable(table(['01', '形', '未判断', '理由'])), /分け方/);
  assert.throws(() => parseTable(table(['01', '形', '作り直し', ' '])), /理由/);
  assert.throws(() => parseTable(table(['01', '*', '作り直し', '理由'])), /何が抜けても/);
  assert.throws(() => parseTable(table(['01', '形', '作り直し', 'a'], ['01', '形', '道具', 'b'])), /同じ行/);
});

test('本物の表（docs/parity-text.tsv）が読める', () => {
  assert.ok(parseTable(readFileSync(join(ROOT, 'docs', 'parity-text.tsv'), 'utf8')).length > 0);
});

test('出力先: 指定が無ければ、回すたびに別の一時フォルダ。--reuse は --out を要る', () => {
  const tmp = fs.mkdtempSync(join(os.tmpdir(), 'pt-out-test-'));
  try {
    const a = outDir([], tmp);
    const b = outDir([], tmp);
    assert.notEqual(a, b);
    assert.ok(a.startsWith(tmp) && b.startsWith(tmp));
    assert.equal(outDir(['--out', 'pt-out-x'], tmp), 'pt-out-x');
    assert.throws(() => outDir(['--reuse'], tmp), /--out/);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

// 終わりに消す出力先（2026-12-06）: 消さないと、回すたびに 20 MB ほどが %TEMP% に積もった
test('出力先: 指定が無いときだけ、終わりに消す（--out・--keep は消さない）', () => {
  assert.equal(ownsOutDir([]), true);
  assert.equal(ownsOutDir(['--report']), true);
  assert.equal(ownsOutDir(['--out', 'x']), false);
  assert.equal(ownsOutDir(['--keep']), false);
});

test('出力先: 終わりに消す物は、実際に process の終わりで消える（--out は残る）', () => {
  const tmp = fs.mkdtempSync(join(os.tmpdir(), 'pt-out-exit-'));
  try {
    const script = `import { outDir, removeOutDirOnExit } from ${JSON.stringify(new URL('./parity-text/out-dir.mjs', import.meta.url).href)};
const args = JSON.parse(process.argv[1]);
const d = outDir(args, process.argv[2]);
removeOutDirOnExit(args, d);
console.log(d);
process.exit(0);`;
    const run = (args) => spawnSync(process.execPath, ['--input-type=module', '-e', script, JSON.stringify(args), tmp], { encoding: 'utf8' }).stdout.trim();
    const owned = run([]);
    assert.ok(owned.startsWith(tmp));
    assert.equal(fs.existsSync(owned), false, '指定の無い出力先が残った');
    const mine = join(tmp, 'mine');
    fs.mkdirSync(mine);
    assert.equal(run(['--out', mine]), mine);
    assert.equal(fs.existsSync(mine), true, '--out の物を消した');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
