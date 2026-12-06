// deferred-selection-lint.mjs（後のコマで編集欄の選択・本文を変える書き方を止める）を、実例と、止めてはいけない形で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { findInSource, scan } from './deferred-selection-lint.mjs';

const lines = (src) => findInSource(src).map((f) => f.line);

test('実例（5759fd95 の page。after_layout の中でカーソルを動かした。種 20261330）を見つける', (t) => {
  let src;
  try {
    src = execFileSync('git', ['show', '5759fd95:apps/jade-gpui/src/editor/input.rs'], { encoding: 'utf8', maxBuffer: 64 << 20 });
  } catch {
    return t.skip('5759fd95 が無い');
  }
  const found = findInSource(src);
  assert.ok(found.some((f) => f.what.includes('after_layout') && f.what.includes('move_to')), `直す前の page を見落とした: ${JSON.stringify(found)}`);
});

test('後回しの中の、選択・本文を変える呼び出しと代入を、折れた形でも見つける', () => {
  assert.deepEqual(lines('window.on_next_frame(move |_, cx| {\n    let _ = weak.update(cx, |this, cx| this.move_to(3, false, cx));\n});'), [1]);
  assert.deepEqual(lines('cx.spawn(async move |this, cx| {\n    timer.await;\n    this.update(cx, |e, cx| {\n        e.selection = Selection::caret(0);\n    })\n})'), [1]);
  assert.deepEqual(lines('self.after_layout(window, cx, move |this, _, cx| {\n    this\n        .edit(0..1, "x", kind, cx);\n});'), [1]);
});

test('流すだけ・描き直すだけの後回しと、その場の後回し（defer・draw_now）は通す', () => {
  assert.deepEqual(lines('window.on_next_frame(move |_, cx| {\n    let _ = weak.update(cx, |this, cx| this.check_caret_shown(key, cx));\n});'), []);
  assert.deepEqual(lines('window.defer(cx, move |window, cx| {\n    this.move_to(1, false, cx);\n});'), []);
  assert.deepEqual(lines('self.draw_now(window, cx, move |this, _, cx| this.move_to(1, false, cx));'), []);
  // 比べる == は代入でない。文字列・コメントの中の括弧と語は数えない
  assert.deepEqual(lines('cx.spawn(async move |this, cx| {\n    if this.selection == s { cx.notify() }\n    let t = ")"; // .move_to(\n})'), []);
});

test('理由の印のある所は通す', () => {
  assert.deepEqual(lines('// deferred-lint: 窓を出している間は打てない\ncx.spawn(async move |this, cx| {\n    this.update(cx, |e, cx| e.insert("x", kind, cx));\n})'), []);
});

test('今のリポジトリには当たる所が無い', () => {
  assert.deepEqual(scan(), []);
});
