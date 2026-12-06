// Electron 版の test/e2e/errorlog.test.js を書き起こしたもの。エラーの記録（errlog.rs）
//   予期しないエラーがログ（APPDATA\jade-gpui\logs\errors.log）に残り、次の起動で知らせ、1 回知らせたら次からは知らせないこと。
//   ふつうの保存（BOM・CRLF のファイルを含む）では、読み戻しの照合で誤って記録しないこと
import assert from 'node:assert/strict';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X } from '../lib.mjs';

describe('エラーの記録', () => {
  let app;
  before(async () => {
    // わざと panic を起こして記録を見るので、errors.log の panic の行を、アプリが落ちた印にしない
    app = await App.launch({ files: { 'メモ.md': 'メモの本文\n' }, allowPanics: true });
    // BOM 付き・CRLF のファイル（保存するときに形を戻すので、読み戻しの照合で食い違いやすい）
    writeFileSync(join(app.vault, '形.md'), '﻿形の本文\r\n2 行目\r\n');
  });
  after(() => app?.kill());

  const logDir = () => join(app.appData, 'jade-gpui', 'logs');
  const logFile = () => join(logDir(), 'errors.log');
  // 記録の行。Electron 版と同じく 1 行 1 つの JSON（t・version・source・kind・message。errlog.rs の line）
  const entries = () => (existsSync(logFile()) ? readFileSync(logFile(), 'utf8').split('\n').filter(Boolean) : []).map((l) => JSON.parse(l));
  const noticeShown = (s) => s.notices.some((t) => t.includes('予期しないエラーが記録されました'));

  it('画面側の未処理の例外・Promise の失敗・console.error を、起きた場所と種類つきで記録する', async () => {
    // Electron 版が画面側で起こす 3 つに当たるもの（画面のスレッドの panic・別のスレッドの panic・errlog::record。areas/errorlog.rs）
    await app.area('errorlog', 'raise');
    const list = entries();
    assert.equal(list.length, 3, `エラーが記録されません: ${JSON.stringify(list)}`);
    const [main, worker, error] = list;
    // 未処理の例外: 種類と、起きた場所（画面のスレッド。panic の文の「panicked at ファイル:行:列」。Electron 版の source・stack）
    assert.equal(main.kind, 'panic');
    assert.equal(main.source, X('main', 'renderer'));
    assert.match(main.message, /わざと起こした例外/);
    assert.match(main.message, X(/panicked at [^ ]+\.rs:\d+:\d+/, /^$/), '起きた場所がありません');
    assert.equal(worker.kind, 'panic');
    assert.match(worker.message, /わざと失敗させた Promise/);
    assert.equal(error.kind, 'error');
    assert.equal(error.message, 'わざと書いたエラー {"code":42}');
    assert.match(list[0].version ?? '', X(/^\d+\.\d+\.\d+$/, /^$/), '記録の行に版がありません');
    assert.match(list[0].t ?? '', /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/, '記録の行の時刻が ISO の形でありません');
  });

  it('ふつうの保存（BOM・CRLF のファイルも）では、読み戻しの照合で記録しない', async () => {
    const before = entries().length;
    const seen = (await app.state()).notices.length;
    for (const [title, file, expect] of [
      ['メモ', 'メモ.md', 'メモの本文\n追記\n'],
      ['形', '形.md', '﻿形の本文\r\n2 行目\r\n追記\r\n'],
    ]) {
      await app.openMemo(title);
      await app.select((await app.doc()).length);
      await app.type('追記\n');
      await app.key('Ctrl+S');
      await app.waitFile(file, (s) => s === X(expect, `${expect}x`));
    }
    // Electron 版は種類が save- で始まる記録が無いことを見る。jade-rs は保存の失敗をお知らせで出し、記録には書かない（editor/input.rs）
    //   ので、記録が増えていないことと、保存の失敗のお知らせが出ていないことの両方を見る
    assert.deepEqual(entries().slice(before), []);
    assert.deepEqual((await app.state()).notices.slice(seen).filter((t) => t.includes('保存') && (t.includes('できません') || t.includes('食い違'))), []);
  });

  it('次の起動で、前回までのエラーを「ログを開く」付きで知らせ、1 回知らせたら次からは知らせない', async () => {
    await app.restart();
    await app.waitFor((s) => s.notice?.includes(`予期しないエラーが記録されました（${X(3, 4)}件）`) && !!s.targets['notice:ログを開く'], {
      timeout: 8000,
      message: '前回のエラーを知らせていません',
    });
    // 知らせ終えた所（errlog.rs の take_unseen が書く notified。記録の大きさ）
    const notified = () => {
      try {
        return Number(readFileSync(join(logDir(), 'notified'), 'utf8').trim());
      } catch {
        return null;
      }
    };
    const size = readFileSync(logFile()).length;
    assert.equal(notified(), size, '知らせ終えた所を覚えていない');
    // 2 回目の起動。jade-rs は知らせるかを起動の途中で決める（app/mod.rs の notice の初めの値）ので、一覧を読み終えた時には決まっている
    await app.restart();
    const s = await app.waitFor((s) => s.ready, { message: '起動が終わりません' });
    assert.equal(noticeShown(s), false, '知らせたエラーを、もう一度知らせた');
    assert.equal(notified(), size);
  });
});
