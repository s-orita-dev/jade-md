// （jade-rs）更新の置き場所（APPDATA\jade-gpui\updates）の片付けで消せなかった物の知らせ方（self_update.rs の clear_updates。R220）。
//   2.11.0 に入れ替えた直後の最初の起動で、確認が最新になり、置き場所を片付けようとして、まだ動いている入れ替えの
//   インストーラーを消せず（アクセスが拒否されました (os error 5)）、エラーとして記録し、次の起動で
//   「予期しないエラーが記録されました」と出た（会社の PC。2026-12-09）。次の起動で消える無害な物なので、記録しない。
//   続けて 2 回の起動で消せない物（権限が無いなど、待っても直らない物）は、今までどおり記録して知らせる。
//   動いているインストーラーの代わりに、Windows の ping を置き場所に写して動かす（本物の名前のインストーラーは動かさない）。
//   E2E では起動のときの確認はしないので、設定 → 情報 の「更新を確認」で確かめる
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X } from '../lib.mjs';

const NOTICE = '予期しないエラーが記録されました';

// 置き場所に、動いている exe を置いた Jade を起動する（確認先の版は古いので、確認は「最新の版です」になる）
async function launch(ctx) {
  ctx.app = await App.launch({
    files: { 'a.md': 'x\n' },
    beforeStart: (a) => {
      const share = join(a.dir, 'share');
      mkdirSync(share);
      writeFileSync(join(share, 'Jade-latest.json'), JSON.stringify({ version: '0.0.1' }));
      a.editUiState((ui) => {
        ui.prefs = { ...(ui.prefs ?? {}), updateDir: share };
      });
      const updates = join(a.appData, 'jade-gpui', 'updates');
      mkdirSync(updates, { recursive: true });
      ctx.exe = join(updates, 'busy-installer.exe');
      copyFileSync(join(process.env.SystemRoot, 'System32', 'ping.exe'), ctx.exe);
      // 長さは 1 つの describe に要る時間（ふつう 10 秒ほど）に余裕を足した 90 秒ほど。回す側が after の前に落ちても、
      //   それより長くは残らない。ふつうに終わるときは、プロセスの終わりでも止める（after が呼ばれない終わり方の備え）
      ctx.busy = spawn(ctx.exe, ['-n', '90', '127.0.0.1'], { stdio: 'ignore', windowsHide: true });
      const busy = ctx.busy;
      process.once('exit', () => busy.kill());
    },
  });
}

// 置き場所の exe がまだ動いているか（動いている間だけ消せない、が確かめの前提）
function assertBusy(ctx) {
  assert.equal(ctx.busy.exitCode, null, '置き場所の exe が、確かめの途中で終わった（ping の長さが足りない）');
}

// 動いている exe を終わらせて待つ（一時フォルダを消せるように。失敗しても必ず呼ぶ）
async function stopBusy(ctx) {
  if (ctx.busy && ctx.busy.exitCode === null && ctx.busy.signalCode === null) {
    ctx.busy.kill();
    await once(ctx.busy, 'exit');
  }
}

const errorLines = (app) => {
  const f = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
  return existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean) : [];
};

// 設定 → 情報 の「更新を確認」を押し、「最新の版です」が出る（確認が終わる）まで待つ。
//   前の確認の「最新の版です」が出たままだと、同じ文は出し直しても見分けられないので、消えるのを待つ
//   （数秒で消えるお知らせで、閉じるボタンは無い）
async function checkNow(app) {
  await app.waitFor((s) => !s.notice, { timeout: 15000, message: '前のお知らせが消えません' });
  await app.key('Ctrl+,');
  await app.click('#set-page-5');
  await app.waitFor((s) => s.settings === '情報', { message: '情報のページになりません' });
  await app.click('#settings-update-check');
  await app.waitFor((s) => s.notice?.includes('最新の版です'), { message: '確認が終わりません' });
  await app.key('Escape');
  await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
}

const noticeShown = (s) => s.notices.some((t) => t.includes(NOTICE));

describe('更新の置き場所: 入れ替えに使ったインストーラーが動いている間の片付け', () => {
  const ctx = {};
  before(() => launch(ctx));
  after(async () => {
    await stopBusy(ctx);
    await ctx.app?.kill();
  });

  it('（jade-rs）消せなくても記録せず、次の起動で「エラーが記録されました」を出さない', async () => {
    const { app } = ctx;
    await checkNow(app);
    // 同じ起動のうちに確かめ直しても（手で押した「更新を確認」）、まだ記録しない
    await checkNow(app);
    assertBusy(ctx);
    assert.ok(existsSync(ctx.exe), '動いている exe が消えた（置き場所に動いている物を置けていない）');
    assert.deepEqual(errorLines(app), X([], ['x']), '動いているインストーラーが残っただけで、エラーとして記録した');
    await app.restart();
    const s = await app.waitFor((s) => s.ready, { message: '起動が終わりません' });
    assert.equal(noticeShown(s), false, '次の起動で、エラーが記録されたと知らせた');
  });

  it('（jade-rs）インストーラーが終わった後の確認で、置き場所が片付き、記録もしない', async () => {
    const { app } = ctx;
    await stopBusy(ctx);
    await checkNow(app);
    assert.equal(existsSync(join(app.appData, 'jade-gpui', 'updates')), X(false, true), '置き場所が片付きません');
    assert.deepEqual(errorLines(app), []);
    await app.restart();
    const s = await app.waitFor((s) => s.ready, { message: '起動が終わりません' });
    assert.equal(noticeShown(s), false);
  });
});

describe('更新の置き場所: 続けて 2 回の起動で消せない物', () => {
  const ctx = {};
  before(() => launch(ctx));
  after(async () => {
    await stopBusy(ctx);
    await ctx.app?.kill();
  });

  it('（jade-rs）記録して、次の起動で知らせる（待っても直らない物には気づける）', async () => {
    const { app } = ctx;
    await checkNow(app);
    assert.deepEqual(errorLines(app), [], '1 回目の起動で記録した');
    await app.restart();
    await app.waitFor((s) => s.ready, { message: '起動が終わりません' });
    await checkNow(app);
    assertBusy(ctx);
    const lines = errorLines(app);
    assert.equal(lines.length, X(1, 0), `2 回目の起動で消せなかった物を記録しない: ${JSON.stringify(lines)}`);
    assert.match(JSON.parse(lines[0]).message, /更新の置き場所.*os error 5/);
    await app.restart();
    await app.waitFor((s) => noticeShown(s), { timeout: 8000, message: '次の起動で、記録したエラーを知らせません' });
  });
});
