// flex-margin-lint.mjs（縮まない物に負の余白を付けるのを止める）を、実例と、止めてはいけない形で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { findInSource } from './flex-margin-lint.mjs';

// 2.4.0 の実例（app/panes.rs の render_tabs。同じ名前のタブのフォルダ名の見分け。R121）
const HINT_BEFORE = `
                .children(hint.map(|h| {
                    div()
                        .flex_none()
                        .ml(px(-2.))
                        .max_w(px(120.))
                        .truncate()
                        .child(crate::ellipsis::ellipsis(h))
                }))`;

test('2.4.0 の実例（flex_none と ml(-2) の見分け）を見つける', () => {
  assert.deepEqual(findInSource(HINT_BEFORE), [5]);
});

test('縮む物にした直しは通す', () => {
  assert.deepEqual(findInSource(HINT_BEFORE.replace('                        .flex_none()\n', '')), []);
});

test('1 行に並べた呼び出しも見る', () => {
  assert.deepEqual(findInSource('    row.child(div().flex_none().ml(px(-shift)).child(styled))'), [1]);
  assert.deepEqual(findInSource('    .child(grid.flex_none().mr(-x))'), [1]);
});

test('子の flex_none は、親の負の余白と別の物なので通す', () => {
  const src = `
            div()
                .flex()
                .mt(px(-6.))
                .child(div().w(px(150.)).flex_none())`;
  assert.deepEqual(findInSource(src), []);
});

test('子の中身（深い字下げ）は、親の呼び出しに数えない', () => {
  const src = `
            div()
                .ml(px(-4.))
                .child(
                    div()
                        .flex_none()
                        .child("x"),
                )`;
  assert.deepEqual(findInSource(src), []);
});

test('「flex-margin-lint: 理由」を書いた所は通す', () => {
  const src = `
            div()
                .flex_none()
                // flex-margin-lint: 決まった幅の中で組む
                .ml(px(-4.))`;
  assert.deepEqual(findInSource(src), []);
});

test('正の余白・コメントの中の負の余白は数えない', () => {
  assert.deepEqual(findInSource('    div().flex_none().ml(px(2.))'), []);
  assert.deepEqual(findInSource('    // div().flex_none().ml(px(-2.))'), []);
});
