// 撮り比べの場面のファイル（tools/visual/*scenes.json）の key が、run.ps1 の ConvertTo-SendKeys で SendKeys に直せるか。
//   run.ps1 は知らないキーで止まる（2026-12-01、input-scenes.json の Backspace で止まり、入力候補の場面を撮れなかった）。
//   撮り比べは画面を使うので関門では回さず、止まるのは撮る人が回したときになる。場面を足したときに関門 ① で気づけるよう、ここで見る
//   node --test tools/visual-scene-keys.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const VISUAL = join(dirname(fileURLToPath(import.meta.url)), 'visual');

// run.ps1 の ConvertTo-SendKeys が知っているキーの名前（switch の 'Enter' { ... } の形の行）と、修飾キー
function knownKeys() {
  const src = readFileSync(join(VISUAL, 'run.ps1'), 'utf8');
  const body = src.slice(src.indexOf('function ConvertTo-SendKeys'));
  // 関数の終わり（行の頭の }）まで。run.ps1 は CRLF のことがある
  const fn = body.slice(0, body.search(/\r?\n\}\r?\n/) + 1);
  const keySwitch = fn.slice(fn.indexOf('$key = switch'));
  const named = new Set([...keySwitch.matchAll(/'([A-Za-z]+)' \{/g)].map((m) => m[1]));
  const mods = new Set([...fn.matchAll(/'(Ctrl|Shift|Alt)' \{/g)].map((m) => m[1]));
  return { named, mods };
}

// ConvertTo-SendKeys と同じ決まりで直せるか: 修飾キーは mods、名前は named か F1〜F12 か 1 文字
function convertible(combo, { named, mods }) {
  const parts = combo.split('+');
  const name = parts.at(-1);
  if (!parts.slice(0, -1).every((m) => mods.has(m))) return false;
  return named.has(name) || /^F\d{1,2}$/.test(name) || [...name].length === 1;
}

test('場面のファイルの key は、どれも run.ps1 で SendKeys に直せる', () => {
  const known = knownKeys();
  assert.ok(known.named.has('Enter') && known.mods.has('Ctrl'), 'run.ps1 のキーの表を読めません（ConvertTo-SendKeys の形が変わった）');
  const bad = [];
  for (const f of readdirSync(VISUAL).filter((f) => f.endsWith('scenes.json'))) {
    const doc = JSON.parse(readFileSync(join(VISUAL, f), 'utf8'));
    for (const s of doc.steps) if (s.key && !convertible(s.key, known)) bad.push(`${f}: ${s.key}`);
  }
  assert.deepEqual(bad, [], `run.ps1 が知らないキー: ${bad.join(' / ')}`);
});
