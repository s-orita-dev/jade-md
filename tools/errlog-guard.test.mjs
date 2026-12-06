// errlog-guard.mjs（単体テストが本物のエラーの記録に書いていないかを見る）を、一時の APPDATA で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, appendFileSync, rmSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { testLines, logPath, sizeOf } from './errlog-guard.mjs';

const GUARD = fileURLToPath(new URL('./errlog-guard.mjs', import.meta.url));
const row = (source, message) => JSON.stringify({ t: '2026-12-02T01:00:00.000Z', version: '2.6.0', source, kind: 'error', message }) + '\n';
// 2026-12-02 の実例（会社の PC の記録に 6 回残った行）
const FROM_TEST = row('self_update::tests::終わるときに覚えたインストーラーを一回だけ起こす', '新しい版のインストーラーを起動できませんでした（…\\Jade-Setup-9.9.9.exe）: %1 は有効な Win32 アプリケーションではありません。 (os error 216)');
const FROM_APP = row('main', '新しい版を用意できませんでした: 古い版を消せません');

function env() {
  const appdata = mkdtempSync(join(tmpdir(), 'errlog-guard-'));
  const log = logPath(appdata);
  mkdirSync(join(log, '..'), { recursive: true });
  return { appdata, log, mark: join(appdata, 'mark.txt'), done: () => rmSync(appdata, { recursive: true, force: true }) };
}
const run = (cmd, e) =>
  spawnSync(process.execPath, [GUARD, cmd, e.mark], { env: { ...process.env, APPDATA: e.appdata }, encoding: 'utf8' });

test('テストが書いた行（source が モジュール::…::テスト名）だけを拾う', () => {
  const buf = Buffer.from(FROM_APP + FROM_TEST + '書きかけ{"source":"a::b"');
  assert.deepEqual(testLines(buf, 0).map((r) => r.source), ['self_update::tests::終わるときに覚えたインストーラーを一回だけ起こす']);
  // 印より前の行は見ない（前から残っていた行では落ちない）
  assert.deepEqual(testLines(buf, Buffer.byteLength(FROM_APP + FROM_TEST)), []);
});

test('記録が前の世代に回って小さくなったら、全部を見る', () => {
  assert.equal(testLines(Buffer.from(FROM_TEST), 1_000_000).length, 1);
});

// 関門の最後の「レビューの手がかり」（tools/review-hints.mjs）の並び。合否には入れないので、書いた行があっても終了コードは 0
test('前後で、テストが書いた行が増えていたら件数と行を出し、本物のアプリが書いた行だけなら 0 件', () => {
  const e = env();
  try {
    writeFileSync(e.log, FROM_TEST); // 前から残っている行
    assert.equal(run('snapshot', e).status, 0);
    // 同じ間に、動いている本物の Jade が書いた行は、数えない
    appendFileSync(e.log, FROM_APP);
    const ok = run('check', e);
    assert.equal(ok.status, 0, ok.stdout);
    assert.match(ok.stdout, /^3\. 単体テストが本物のエラーの記録に書いた行: 0 件/);
    appendFileSync(e.log, FROM_TEST);
    const ng = run('check', e);
    assert.equal(ng.status, 0, '手がかりは、合否に入れない');
    const [head, ...rows] = ng.stdout.trim().split('\n');
    assert.equal(head, '3. 単体テストが本物のエラーの記録に書いた行: 1 件（ほかの会話の枝の行かもしれない）');
    assert.equal(rows.length, 1);
    assert.match(rows[0], /^  self_update::tests::/);
  } finally {
    e.done();
  }
});

test('記録がまだ無い PC でも、前後で何も書かなければ 0 件・書けば 1 件', () => {
  const e = env();
  try {
    assert.equal(existsSync(e.log), false);
    assert.equal(run('snapshot', e).status, 0);
    assert.match(run('check', e).stdout, /: 0 件/);
    writeFileSync(e.log, FROM_TEST);
    assert.match(run('check', e).stdout, /: 1 件/);
  } finally {
    e.done();
  }
});

test('本物の記録は読むだけ（check は記録を書き換えない）', () => {
  const e = env();
  try {
    writeFileSync(e.log, FROM_TEST);
    run('snapshot', e);
    const before = sizeOf(e.log);
    run('check', e);
    assert.equal(sizeOf(e.log), before);
  } finally {
    e.done();
  }
});
