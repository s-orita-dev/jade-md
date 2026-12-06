// temp-leak-check.mjs（一時フォルダーに残った物を止める）を、残す子・消す子・落ちる子で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { childEnv, runWithPrivateTemp } from './temp-leak-check.mjs';

const node = process.execPath;
// 一時フォルダーに、名前つきのフォルダーを作る子（jade-core-save-* の実例と同じ形）
const makeDir = "require('fs').mkdirSync(require('path').join(require('os').tmpdir(),'jade-core-save-x-1234'))";
// 作って、終わりに消す子
const makeAndRemove = `const d=require('path').join(require('os').tmpdir(),'jade-core-save-x-1234');require('fs').mkdirSync(d);require('fs').rmSync(d,{recursive:true})`;

test('消さずに残した子は、名前が出る（jade-core-save-* の実例）', () => {
  const r = runWithPrivateTemp('t1', node, ['-e', makeDir], { stdio: 'ignore' });
  assert.equal(r.code, 0);
  assert.deepEqual(r.left, ['jade-core-save-x-1234\\']);
});

test('終わりに消した子は、何も残らない', () => {
  const r = runWithPrivateTemp('t2', node, ['-e', makeAndRemove], { stdio: 'ignore' });
  assert.equal(r.code, 0);
  assert.deepEqual(r.left, []);
});

test('専用の一時フォルダーは、確認のあとで消える（この道具自身が残さない）', () => {
  const r = runWithPrivateTemp('t3', node, ['-e', makeDir], { stdio: 'ignore' });
  assert.equal(existsSync(r.dir), false);
});

test('子の終了コードは、そのまま返る', () => {
  const r = runWithPrivateTemp('t4', node, ['-e', 'process.exit(7)'], { stdio: 'ignore' });
  assert.equal(r.code, 7);
});

test('環境変数は、同じ名前の別の綴り（Temp・tmp）も消して、3 つとも専用の場所へ向ける', () => {
  const env = childEnv({ Temp: 'C:\\real', tmp: 'C:\\real', PATH: 'p' }, 'C:\\private');
  assert.equal(env.TEMP, 'C:\\private');
  assert.equal(env.TMP, 'C:\\private');
  assert.equal(env.TMPDIR, 'C:\\private');
  assert.equal(env.Temp, undefined);
  assert.equal(env.tmp, undefined);
  assert.equal(env.PATH, 'p');
});
