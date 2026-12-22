// 無作為のテストの道具（tools/e2e/random）の、アプリを使わない部分のテスト。node --test で回す（関門の「道具のテスト」）
import test from 'node:test';
import assert from 'node:assert/strict';
import { rng, shrink } from './e2e/random/rng.mjs';
import { makeRun, DOCS, SELF_DOC, knownOf, kindOf } from './e2e/random/editor.mjs';

const PANIC = '3 番目の操作（キー Alt+ArrowDown）のあと: アプリが落ちました（panic）:\n[t] panic: panicked at apps\\jade-gpui\\src\\editor\\mod.rs:832:57:\nend byte index 70 is out of bounds for string of length 69';

test('編集欄の既知の落ち方（R105）は、行を移すキーの直後の、editor/mod.rs の切り出しの panic だけに当たる', () => {
  assert.ok(knownOf(PANIC));
  assert.equal(knownOf(PANIC.replace('Alt+ArrowDown', 'Ctrl+B')), null, 'ほかのキーの直後の panic まで既知にしている');
  assert.equal(knownOf(PANIC.replace('editor\\mod.rs', 'editor\\render.rs')), null, 'ほかのファイルの panic まで既知にしている');
});

test('縮めるときの破れの種類: panic は場所のファイル、約束の破れは何番目の操作かと数を除いた文で比べる', () => {
  assert.equal(kindOf(PANIC), 'panic apps\\jade-gpui\\src\\editor\\mod.rs');
  const a = kindOf('5 番目の操作（入力 "x"）のあと: 選択（3〜5）が本文（長さ 10）の外にある');
  const b = kindOf('2 番目の操作（キー Enter）のあと: 選択（7〜9）が本文（長さ 8）の外にある');
  assert.equal(a, b);
  assert.notEqual(a, kindOf('2 番目の操作（キー Enter）のあと: 本文が手本と違う'));
});
import { PRESETS } from './e2e/random/app.mjs';

test('アプリ全体の無作為の操作は、テーマごとの標準の配色 2 つ（Dawn・Dusk）を、色の付いた形で読む', () => {
  assert.deepEqual(PRESETS.map((p) => [p.name, p.appearance]).sort(), [['Dawn', 'light'], ['Dusk', 'dark']]);
  for (const p of PRESETS) {
    assert.ok(Object.keys(p.colors).length >= 5, `${p.name} の色が少ない`);
    assert.ok(Object.values(p.colors).every((c) => /^#[0-9a-f]{6}$/.test(c)), `${p.name} の色の形`);
  }
});

test('同じ種なら同じ列、違う種なら違う列になる', () => {
  const take = (seed) => Array.from({ length: 6 }, rng(seed).float);
  assert.deepEqual(take(42), take(42));
  assert.notDeepEqual(take(42), take(43));
  assert.ok(take(1).every((v) => v >= 0 && v < 1));
});

test('jade-core の seeded.rs と同じ SplitMix64 の列を出す（種でやり直すとき、どちらの道具でも同じ考えで扱えるように）', () => {
  // SplitMix64 の種 0 の最初の値（よく知られた値 0xe220a8397b1dcdaf）の上の 53 ビット
  assert.equal(rng(0).float(), Number(0xe220a8397b1dcdafn >> 11n) / 2 ** 53);
});

test('縮めると、失敗に要る操作だけが残る', async () => {
  const ops = Array.from({ length: 40 }, (_, i) => i);
  // 7 と 23 の両方を含むと失敗する
  const fails = async (cand) => cand.includes(7) && cand.includes(23);
  assert.deepEqual(await shrink(ops, fails), [7, 23]);
});

test('縮めるのは、試す回数の上限で止まる', async () => {
  let calls = 0;
  const out = await shrink(Array.from({ length: 64 }, (_, i) => i), async () => (calls++, false), { tries: 5 });
  assert.equal(calls, 5);
  assert.equal(out.length, 64);
});

test('編集欄の並びは種から決まり、最初の本文は Electron 版の 8 種か、自分を指すリンクの本文（jade-rs）のどれか', () => {
  assert.deepEqual(makeRun(9), makeRun(9));
  let self = 0;
  let hovers = 0;
  for (let s = 0; s < 50; s++) {
    const r = makeRun(s, 25);
    assert.ok(DOCS.includes(r.doc) || r.doc === SELF_DOC);
    if (r.doc === SELF_DOC) self++;
    // 乗せる手（hover）は、操作の後に挟む分。それを除いた操作の数は 1〜25
    const main = r.ops.filter((o) => o.op !== 'hover');
    hovers += r.ops.length - main.length;
    assert.ok(main.length >= 1 && main.length <= 25);
    // 入力に改行は入れない（改行は Enter のキーで入れる。text の命令は IME の確定と同じ道のため）
    assert.ok(r.ops.every((o) => o.op !== 'type' || !o.text.includes('\n')));
  }
  // 自分を指すリンクの本文と、乗せる手が、ある程度は出る（別の種で決める。SELF_DOC_RATE・HOVER_RATE）
  assert.ok(self >= 3 && hovers >= 20, `自分のリンクの本文 ${self}・乗せる手 ${hovers}`);
});
