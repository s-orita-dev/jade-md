// parity-css-check.mjs・parity-string-check.mjs・parity-event-check.mjs の抜き出し方を、小さな見本で確かめる。
// 使い方: node --test tools/parity-audit-tools.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseCss, citationsOf, kindsOf, droppedOnly } from './parity-css-check.mjs';
import { stringsOfJs, norm, compare } from './parity-string-check.mjs';
import { inputsOf, matchClose, kindOf } from './parity-event-check.mjs';

test('jade-rs で出さないテーマ（Jade・Deep Jade）だけに当たる規則を見分ける（R170）', () => {
  // Electron 版の themes.css・shapes.css にある形（themes.css 86・309・322 行、shapes.css 22 行）
  assert.equal(droppedOnly(':root[data-theme="jade"]'), true);
  assert.equal(droppedOnly(':root[data-theme="jade-deep"]:not([data-glass])'), true);
  assert.equal(droppedOnly(':root[data-theme="jade"] :is(:is(#list, #favpane) li.memo, .status-row) .st-on-hold .ico'), true);
  // すりガラスの枝（themes.css 301 行）・Light と並ぶ枝（shapes.css 575 行）は、出すテーマにも当たる
  assert.equal(droppedOnly(':root:is([data-theme="jade"], [data-theme="jade-deep"], [data-glass]) dialog::backdrop'), false);
  assert.equal(droppedOnly(':root[data-shape="block"]:is([data-theme="light"], [data-theme="jade"])'), false);
  assert.equal(droppedOnly(':root[data-theme="ledger"] .x'), false);
  assert.equal(droppedOnly('.x'), false);
});

test('CSS を規則に分け、行の範囲と @ の規則を持つ', () => {
  const css = [
    '/* 見出し */', // 1
    'a { color: red; }', // 2
    '.tab:hover,', // 3
    '.tab.on {', // 4
    '  cursor: pointer;', // 5
    '}', // 6
    '@media (prefers-reduced-motion: reduce) {', // 7
    '  .x { transition: none; }', // 8
    '}', // 9
    '@keyframes spin {', // 10
    '  from { transform: rotate(0) }', // 11
    '  to { transform: rotate(1turn) }', // 12
    '}', // 13
  ].join('\n');
  const rules = parseCss(css);
  assert.deepEqual(
    rules.map((r) => [r.selector, r.start, r.end]),
    [
      ['a', 2, 2],
      ['.tab:hover, .tab.on', 3, 6],
      ['.x', 8, 8],
      ['@keyframes spin', 10, 13],
    ],
  );
  assert.equal(rules[2].at, '@media (prefers-reduced-motion: reduce)');
  assert.deepEqual(kindsOf(rules[1]), ['hover', 'cursor']);
  assert.deepEqual(kindsOf(rules[2]), ['transition・animation', '@media（prefers-reduced-motion）']);
});

test('コメントの引用から、ファイル・行・名前を読む', () => {
  const c = citationsOf('// 帯（style.css 323・327・184 行。shapes.css 116〜124・506〜520 行）と themes.css の .ip-sec');
  assert.deepEqual(c[0], { file: 'style.css', lines: [[323, 323], [327, 327], [184, 184]], names: [] });
  assert.deepEqual(c[1].lines, [[116, 124], [506, 520]]);
  assert.deepEqual(c[2], { file: 'themes.css', lines: [], names: ['.ip-sec'] });
  assert.deepEqual(citationsOf('style.css 383 行の .empty')[0].names, ['.empty']);
});

test('JS の文字列を、コメント・正規表現を飛ばし、テンプレートの中の文字列も拾って読む', () => {
  const src = [
    "const a = x / 2; // 'コメントの中'",
    "toast(`「${n}」を${on ? '外し' : `付け ${k}`}ました`);",
    "if (/[「」]/.test(s)) alert(\"ダブル\");",
  ].join('\n');
  const raws = stringsOfJs(src).map((s) => s.raw);
  assert.deepEqual(raws.sort(), ['ダブル', '外し', '付け {}', '「{}」を{}ました'].sort());
  assert.equal(norm('「${name}」を {x} 件'), '「{}」を {} 件');
});

test('受け口の処理から、キー・ボタン・修飾キーを読む', () => {
  const body = "(e) => { const move = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (e.key === 'Enter') x(); if (e.button === 1) y(); if (e.ctrlKey) z(); }";
  assert.deepEqual(inputsOf(body).sort(), ['ArrowDown', 'ArrowUp', 'Enter', 'ctrl', '中ボタン'].sort());
  const src = "f(a, (e) => { g('}'); }) + 1";
  assert.equal(src.slice(1, matchClose(src, 1)), "(a, (e) => { g('}'); })");
  assert.equal(kindOf('auxclick'), 'auxclick（中ボタン）');
  assert.equal(kindOf('lostpointercapture'), 'ポインタ（押す・動かす）');
});

test('言い回しの近さは、内容の語（漢字）が違えば「無い」にする', () => {
  const match = (e, g) => compare([{ text: e }], [{ text: g, at: 'x.rs:1' }])[0].match;
  // 終わりの「〜メモがありません」が同じでも、内容の語が違えば別の文（直す前の道具は「言い回し」にして落としていた）
  assert.equal(match('該当するメモがありません', '書き換えるメモがありません'), '無い');
  assert.equal(match('削除できませんでした。', '保存できませんでした'), '無い');
  // 内容の語がそろっていれば、言い回しの違い
  assert.equal(match('フォルダ「{}」{}を削除しますか？\n（ごみ箱へ移します）', 'フォルダ「{}」を削除しますか？'), '言い回し');
  assert.equal(match('メモを削除しました。', 'メモを削除しました'), '言い回し');
});

test('jade-gpui の文には、描画のページ（assets/webview の HTML）の JS の文字列も含める', async () => {
  const { mkdtempSync, mkdirSync, writeFileSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const { gpuiTexts } = await import('./parity-string-check.mjs');
  const root = mkdtempSync(join(tmpdir(), 'jade-strings-'));
  try {
    for (const d of ['apps/jade-gpui/src', 'apps/jade-gpui/assets/webview', 'crates/jade-core/src']) {
      mkdirSync(join(root, d), { recursive: true });
    }
    writeFileSync(join(root, 'apps/jade-gpui/src/a.rs'), 'const A: &str = "本文の文";\n');
    writeFileSync(
      join(root, 'apps/jade-gpui/assets/webview/page.html'),
      '<script>\nconst t = `[画像: ${alt}]`;\n</script>\n',
    );
    const texts = gpuiTexts(root).map((g) => g.text);
    assert.ok(texts.includes('本文の文'));
    assert.ok(texts.includes(norm('[画像: ${alt}]')), JSON.stringify(texts));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
