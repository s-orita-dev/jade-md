// parity-cursor-check.mjs の決まりを、小さな見本で確かめる（R130）。使い方: node --test tools/parity-cursor-check.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cursorDecls, parseTable, checkRows } from './parity-cursor-check.mjs';

const CSS = { 'style.css': 'a { color: red; }\n.e-body [data-href] { cursor: pointer; }\n#splitter { width: 6px; cursor: col-resize; }\n' };
const HEAD = 'ファイル\t行\tセレクタ\tcursor\t状態\tjade-gpui の場所\t確かめ\tメモ\n';
const SRC = [
  '/// リンクの上は指（style.css 598 行 cursor_pointer）',
  'fn link_row(x: u32) -> Div {',
  '    let f = format!("{x}");',
  '    div().when(true, |d| {',
  '        d.cursor_pointer()',
  '    })',
  '}',
  '',
  'fn text_row() -> Div {',
  '    // cursor_pointer() とコメントにだけ書いた',
  '    div().cursor_text()',
  '}',
  '',
  'fn split_row() -> Div {',
  '    div().cursor(gpui::CursorStyle::ResizeColumn)',
  '}',
].join('\n');
const make = (src) => ({
  'apps/jade-gpui/src/editor/input.rs': src,
  'tools/e2e/cases/link.test.mjs': "it('リンクは指', () => {});\nit('まだ', known('理由', 'x', () => {}));\n",
});
const envOf = (files) => ({ exists: (p) => p.replaceAll('\\', '/') in files, read: (p) => files[p.replaceAll('\\', '/')], rNumbers: new Set(['R64', 'R130']) });
const env = envOf(make(SRC));
const check = (rows, e = env) => checkRows(cursorDecls(CSS), parseTable(HEAD + rows.join('\n')), e);
const ok = [
  'style.css\t2\t.e-body [data-href]\tpointer\t済\tapps/jade-gpui/src/editor/input.rs:link_row\tlink.test.mjs › リンクは指\t',
  'style.css\t3\t#splitter\tcol-resize\t済\tapps/jade-gpui/src/editor/input.rs:split_row\t\t',
];
const at = (place, e = env) => check([ok[0].replace('input.rs:link_row', place), ok[1]], e).join('\n');

test('ポインターの形の宣言だけを拾う', () => {
  assert.deepEqual(cursorDecls(CSS).map((d) => [d.selector, d.cursor]), [['.e-body [data-href]', 'pointer'], ['#splitter', 'col-resize']]);
});

test('全部の宣言に行があり、決まりに合えば問題なし', () => {
  assert.deepEqual(check(ok), []);
});

test('済の場所は関数の名前で留める: 上に行を足して（ずらして）も通る（行の番号で留めて、ほかの直しで外れた。R130 の関門 ④）', () => {
  const shifted = envOf(make(`// 足した行 1\n// 足した行 2\nfn added() {}\n\n${SRC}`));
  assert.deepEqual(check(ok, shifted), []);
});

test('関数の中の呼び出しを消す・コメントにだけある・違う形・近くの別の関数の呼び出し・無い関数・行の番号は止める', () => {
  assert.match(at('input.rs:link_row', envOf(make(SRC.replace('d.cursor_pointer()', 'd')))), /link_row の中に、pointer のポインターの形を頼む呼び出しが無い/);
  assert.match(at('input.rs:text_row'), /text_row の中に、pointer のポインターの形を頼む呼び出しが無い/);
  assert.match(at('input.rs:split_row'), /split_row の中に、pointer の/);
  assert.match(at('input.rs:no_such_fn'), /関数 no_such_fn が無い/);
  assert.match(at('input.rs:5'), /関数の名前で書く/);
});

test('表に無い宣言・場所の無い済・R 番号の無い違いは止める', () => {
  assert.match(check([ok[0]]).join('\n'), /#splitter.*表に無い/);
  assert.match(at('nothing.rs:link_row'), /場所が無い/);
  assert.match(check([ok[0], ok[1].replace('\t済\tapps/jade-gpui/src/editor/input.rs:split_row\t\t', '\t違い\t\t\tR999')]).join('\n'), /R 番号が無い/);
});

test('確かめのケースが無い・known で包まれていたら止める（リンクの上の指のケースが無かった main を止める）', () => {
  assert.match(check([ok[0].replace('リンクは指', '無いケース'), ok[1]]).join('\n'), /「無いケース」が link\.test\.mjs に無い/);
  assert.match(check([ok[0].replace('リンクは指', 'まだ'), ok[1]]).join('\n'), /known で包まれている/);
  assert.match(check([ok[0].replace('link.test.mjs', 'gone.test.mjs'), ok[1]]).join('\n'), /ファイル .*gone\.test\.mjs が無い/);
});

test('GPUI に無い形（help など）は済にできず、未には R 番号が要る', () => {
  const css = { 'style.css': '.tip { cursor: help; }\n' };
  const rows = (state, memo) => parseTable(`${HEAD}style.css\t1\t.tip\thelp\t${state}\tapps/jade-gpui/src/editor/input.rs:link_row\t\t${memo}`);
  assert.match(checkRows(cursorDecls(css), rows('済', ''), env).join('\n'), /GPUI に無い形/);
  assert.match(checkRows(cursorDecls(css), rows('未', ''), env).join('\n'), /R 番号が無い/);
  assert.deepEqual(checkRows(cursorDecls(css), rows('未', 'R130 確かめていない'), env), []);
});
