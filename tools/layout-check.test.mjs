// 画面の形の崩れの見つけ方（tools/e2e/layout.mjs）の道具のテスト。E2E（cases/prefs-layout）が使う判定を、作り物の要素と字で確かめる
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { BY_DESIGN, layoutDiff, layoutMarks, stackedRuns } from './e2e/layout.mjs';

const el = (path, b, v = b) => ({ id: path.split('/').pop(), path, bounds: b, visible: v });
const glyph = (text, x, y, order, size = 14, visible = null) => ({ order, bounds: [x, y, size, size], visible: visible ?? [x, y, size, size], font: { text } });
const keys = (marks) => marks.map((m) => m.key).sort();

test('縦に並ぶ: 1 字の幅に潰れた題（2026-12-02 の実例「まずはここから」）を見つける。横に並ぶ文・行番号の数字は見ない', () => {
  const squeezed = [...'まずはここから'].map((c, i) => glyph(c, 100, 100 + i * 36, 10 + i));
  assert.deepEqual(stackedRuns(squeezed).map((r) => r.text), ['まずはここから']);
  const line = [...'まずはここから'].map((c, i) => glyph(c, 100 + i * 14, 100, 10 + i));
  assert.deepEqual(stackedRuns(line), []);
  const numbers = ['1', '2', '3', '4'].map((c, i) => glyph(c, 20, 100 + i * 28, 5 + i));
  assert.deepEqual(stackedRuns(numbers), []);
  // 2 段までは見ない（短い題が 2 行に折り返しただけ）
  assert.deepEqual(stackedRuns(squeezed.slice(0, 2)), []);
});

test('はみ出し・窓の外・重なり: 親の外へ出た子、窓の外へ出た要素、同じ親の子どうしの重なりを見つける', () => {
  const els = [
    el('main', [0, 0, 500, 400]),
    el('main/bar', [-30, 10, 200, 30]),
    el('main/a', [10, 100, 100, 30]),
    el('main/b', [60, 110, 100, 30]),
  ];
  assert.deepEqual(keys(layoutMarks(els, [], [500, 400])), ['はみ出し:main>bar', '窓の外:main>bar', '重なり:a|b']);
});

test('わざとの作り: 仕切りのつまみ・浮かせた札の重なり、行の外の折りたたみの矢印は数えない', () => {
  const els = [
    el('main', [0, 0, 500, 400]),
    el('main/side-splitter', [0, 0, 6, 400]),
    el('main/e-status', [300, 360, 150, 30]),
    el('main/page', [0, 0, 480, 400]),
    el('main/page/ln-3', [40, 50, 400, 30]),
    el('main/page/ln-3/fold-toggle-3', [20, 55, 16, 16]),
  ];
  assert.deepEqual(keys(layoutMarks(els, [], [500, 400])), []);
  assert.ok(BY_DESIGN.has('はみ出し:list-box>list-label'));
});

test('字が切れる: 字より低い帯で上下を切られた字を見つけ、スクロールの端で外の入れ物に切られた字は見ない', () => {
  const bar = [el('bar', [0, 0, 300, 10])];
  const cut = glyph('字', 10, -2, 1, 14, [10, 0, 14, 10]);
  assert.deepEqual(keys(layoutMarks(bar, [cut], [500, 400])), ['字が切れる:bar']);
  // 行（高さ 30）は字を収めているが、外の入れ物の下の端で半分だけ見えている
  const row = [el('list', [0, 0, 300, 100]), el('list/row-9', [0, 90, 300, 30], [0, 90, 300, 10])];
  const half = glyph('字', 10, 96, 1, 14, [10, 96, 14, 4]);
  assert.deepEqual(keys(layoutMarks(row, [half], [500, 400])), []);
});

test('既定の設定との差: 既定の設定に無い印だけを返し、同じ印は 1 つにまとめる', () => {
  const base = [{ key: '重なり:a|b' }];
  const marks = [{ key: '重なり:a|b' }, { key: 'はみ出し:main>bar' }, { key: 'はみ出し:main>bar' }];
  assert.deepEqual(layoutDiff(base, marks).map((m) => m.key), ['はみ出し:main>bar']);
});
