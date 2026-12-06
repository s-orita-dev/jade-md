// tools/cm-parity（CodeMirror 6 と jade-rs の編集欄の突き合わせ）の道具のテスト。Electron も jade-rs も起こさない。
//   node --test tools/cm-parity.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { KEYS, SKIPPED_KEYS, DOCS, anchorsOf, tableCases, randomRun } from './cm-parity/vocab.mjs';
import { cdpKey } from './cm-parity/cm.mjs';
import { stateDiff, viewDiff, norm } from './cm-parity/compare.mjs';
import { report, groupKey } from './cm-parity/known.mjs';
import { gpuiKey } from './e2e/lib.mjs';
import { rng } from './e2e/random/rng.mjs';

// キーの名前を、修飾キーの組と元のキーにそろえる（CodeMirror の 'Shift-Mod-ArrowLeft' と E2E の 'Ctrl+Shift+ArrowLeft' を比べるため）
function canon(name, sep) {
  const parts = name.split(sep);
  let key = parts.pop();
  if (key === '') key = sep;
  const mods = new Set(parts.map((m) => ({ Mod: 'Ctrl', Control: 'Ctrl', Cmd: 'Ctrl', Meta: 'Ctrl' })[m] ?? m));
  // CodeMirror は、大文字 1 字で Shift を表す（'Alt-A' は Shift+Alt+A）。E2E の書き方の 'Ctrl+B' の大文字は、Shift ではない
  if (sep === '-' && key.length === 1 && /[A-Z]/.test(key)) mods.add('Shift');
  return [...[...mods].sort(), key.toLowerCase()].join('+');
}

test('語彙: 編集欄に入っている割り当て（cm-bindings.json）の全部が、KEYS か SKIPPED_KEYS にある', () => {
  const bound = JSON.parse(readFileSync(new URL('./cm-parity/cm-bindings.json', import.meta.url), 'utf8'));
  const have = new Set([...KEYS, ...Object.keys(SKIPPED_KEYS)].map((k) => canon(k, '+')));
  const missing = bound.filter((k) => !have.has(canon(k, '-')));
  assert.deepEqual(missing, [], `語彙に無い割り当て: ${missing.join(', ')}（vocab.mjs の KEYS に足すか、SKIPPED_KEYS に理由を書く）`);
});

test('語彙: キーは、どれも両側の送り方に直せる（Electron 版の DevTools のキー・jade-rs の E2E のキー）', () => {
  for (const k of KEYS) {
    const ev = cdpKey(k);
    assert.ok(ev.key && ev.keyCode > 0, `${k} の key・keyCode`);
    assert.doesNotThrow(() => gpuiKey(k), `${k} を jade-rs のキーに直せる`);
  }
  // Ctrl の付いた字は、字として入らない（text が無い）。Shift+8 は US 配列の '*'（CodeMirror は keyCode で 'Mod-Shift-8' を引く）
  assert.equal(cdpKey('Ctrl+B').text, undefined);
  assert.deepEqual([cdpKey('Ctrl+Shift+8').key, cdpKey('Ctrl+Shift+8').keyCode, cdpKey('Ctrl+Shift+8').modifiers], ['*', 56, 10]);
  assert.equal(cdpKey('Enter').text, '\r');
});

test('置く所: サロゲートの組の間と CRLF の間には置かない。本文の中に収まる', () => {
  for (const [name, raw] of Object.entries(DOCS)) {
    const text = norm(raw);
    for (const p of anchorsOf(text)) {
      assert.ok(p >= 0 && p <= text.length, `${name}: ${p}`);
      assert.ok(!/[\uDC00-\uDFFF]/.test(text[p] ?? ''), `${name}: ${p} がサロゲートの組の間`);
    }
  }
  // 書記素（家族の絵文字など ZWJ でつないだ字）の途中にも置かない（2026-12-01 に、DOCS.emoji の 14 に置いた所で 27 件の測り違いが出た）
  for (const [name, raw] of Object.entries(DOCS)) {
    const text = norm(raw);
    const bounds = new Set([text.length, ...[...new Intl.Segmenter('ja', { granularity: 'grapheme' }).segment(text)].map((s) => s.index)]);
    for (const p of anchorsOf(text)) assert.ok(bounds.has(p), `${name}: ${p} は書記素の途中`);
  }
  assert.ok(!anchorsOf('👍a').includes(1));
});

test('場面の表: 本文ごとに、すべての操作が入っている', () => {
  const cases = tableCases();
  for (const name of Object.keys(DOCS)) {
    const keys = new Set(cases.filter((c) => c.doc === name && c.ops[0].op === 'key').map((c) => c.ops[0].key));
    assert.equal(keys.size, KEYS.length, `${name} の表に、全部のキーが入る`);
  }
});

test('無作為の並び: 同じ種からは同じ並び（やり直せる）', () => {
  const a = randomRun(rng(42));
  const b = randomRun(rng(42));
  assert.deepEqual(a, b);
  assert.notDeepEqual(randomRun(rng(43)), a);
});

test('比べ方: 本文・主の選択の違いは食い違い、ほかの選択の並びの違いは同じ', () => {
  const s = (text, sels) => ({ text, sels, topLine: 0, caretVisible: true });
  assert.equal(stateDiff(s('a', [[0, 0]]), s('a', [[0, 0]])), null);
  assert.equal(stateDiff(s('a', [[0, 0]]), s('b', [[0, 0]])), 'text');
  assert.equal(stateDiff(s('ab', [[0, 1]]), s('ab', [[1, 0]])), 'selection');
  assert.equal(stateDiff(s('abc', [[0, 0], [1, 1], [2, 2]]), s('abc', [[0, 0], [2, 2], [1, 1]])), null);
  assert.equal(stateDiff(s('abc', [[1, 1], [0, 0]]), s('abc', [[0, 0], [1, 1]])), 'selection');
});

test('既知の件数との比べ: 増えた組・新しく出た組で落とし、減った・消えた組では落とさない（関門 ②・④）', () => {
  const known = { 'a\tCtrl+B': 3, 'b\tEnter': 2 };
  assert.equal(report(known, { 'a\tCtrl+B': 3, 'b\tEnter': 2 }).bad, false);
  assert.equal(report(known, { 'a\tCtrl+B': 1 }).bad, false, '減った・消えた組は新しい食い違いではない');
  // 減った・消えた組は、既知の件数が古い印（関門は stale でも落とし、作り直させる）
  assert.equal(report(known, { 'a\tCtrl+B': 1 }).stale, true, '減った・消えた組');
  assert.equal(report(known, { ...known }).stale, false);
  // 今の既知の件数に、語彙から外したキー（SKIPPED_KEYS）の組が残っていない
  for (const f of ['known-quick.json', 'known-full.json']) {
    const g = JSON.parse(readFileSync(new URL(`./cm-parity/${f}`, import.meta.url), 'utf8')).groups;
    const left = Object.keys(g).filter((k) => Object.keys(SKIPPED_KEYS).includes(k.split('\t')[1]));
    assert.deepEqual(left, [], `${f} に、語彙から外したキーの組が残っている`);
  }
  assert.equal(report(known, { 'a\tCtrl+B': 4, 'b\tEnter': 2 }).bad, true, '増えた組');
  assert.equal(report(known, { ...known, 'c\tTab': 1 }).bad, true, '新しく出た組');
  // 組の名前: 本文・選択 | 見える位置、食い違いの種類、操作
  assert.equal(groupKey({ stateAt: { kind: 'text', op: 'Enter' } }), '本文・選択(text)\tEnter');
  assert.equal(groupKey({ view: { kind: 'caret', op: 'PageUp' } }), '見える位置(caret)\tPageUp');
  // 関門が読む既知の件数のファイルが、表の結果から作った形になっている
  const k = JSON.parse(readFileSync(new URL('./cm-parity/known-quick.json', import.meta.url), 'utf8'));
  assert.ok(k.quick && k.cases > 0 && Object.keys(k.groups).length > 0);
});

test('比べ方: 見えている位置は、カーソルが見えるかと、いちばん上の行の 1 割までの差', () => {
  const v = (topLine, caretVisible) => ({ text: '', sels: [[0, 0]], topLine, caretVisible });
  assert.equal(viewDiff(v(10, true), v(12, true), 25), null);
  assert.equal(viewDiff(v(10, true), v(14, true), 25), 'scroll');
  assert.equal(viewDiff(v(10, true), v(10, false), 25), 'caret');
});
