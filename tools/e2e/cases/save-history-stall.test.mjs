// 保存・ステータスの変更で、前の版を履歴に残す間、画面が止まらない（R162）。保存は、メモのファイルを書く前に、書き換える前の
//   中身を履歴（%APPDATA%\Jade\history）に残す（jade_core::history::snapshot）。前は、これも画面のスレッドで書いていたので、
//   ディスクを 300ms 遅く見せかけると、保存は 2 回分（約 600ms）止まった（tools/perf/disk-stall.mjs）。
//   版は、履歴の移し替え（R117）と同じ 1 本のスレッドで、頼んだ順に書く（history_move.rs）。
//   ファイルそのものを書く 300ms の 1 回分は、まだ画面のスレッドで待つ（保存を裏へ出すのは別の直し）。なので止まりの上限は、
//   その 1 回分に、ゆとり 150ms を足した 450ms を、3 回の一番短いもので
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp } from '../lib.mjs';

const LIMIT_MS = 450;
const TRIES = 3;
const files = { 'メモ.md': '# メモ\n元の本文\n', '別.md': '# 別\n別の本文\n' };
const slow = { files, env: { JADE_E2E_SLOW_DISK_MS: '300' } };

async function shortest(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) {
    await new Promise((r) => setTimeout(r, 800));
    await app.stall();
    await fn(i);
    await new Promise((r) => setTimeout(r, 900));
    all.push(await app.stall());
  }
  assert.ok(Math.min(...all) < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

/// 履歴の画面を開き、版の数を返して閉じる
async function versions(app, atLeast) {
  await app.command('このメモの履歴（以前の版に戻す）');
  const s = await app.waitFor((s) => s.modal === 'history' && s.files.history >= atLeast, { timeout: 10000, message: `履歴に ${atLeast} つ以上の版が出る` });
  await app.key('Escape');
  await app.waitFor((s) => s.modal === null, { message: '履歴の画面が閉じる' });
  return s.files.history;
}

describe('前の版を履歴に残す間、画面が止まらない', () => {
  it('（jade-rs）Ctrl+S の保存で、履歴の版を書くのを画面のスレッドで待たない', () =>
    withApp(slow, async (app) => {
      await app.openMemo('メモ', 'vault/メモ.md');
      await shortest(app, 'Ctrl+S の保存', async (i) => {
        await app.setDoc(`# メモ\n版 ${i}\n`, 0);
        await new Promise((r) => setTimeout(r, 900)); // 下書き（画面の状態）を書き終えてから測る
        await app.stall();
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: `版 ${i} の保存が済む` });
      });
      // 版は、保存した数だけ残る（3 回の保存の、それぞれ前の中身）
      assert.ok((await versions(app, TRIES)) >= TRIES);
    }));

  it('（jade-rs）ステータスを変えても、履歴の版を書くのを画面のスレッドで待たない', () =>
    withApp(slow, async (app) => {
      await app.openMemo('メモ', 'vault/メモ.md');
      const labels = ['完了', '保留', '中止'];
      await shortest(app, 'ステータスの変更', async (i) => {
        const before = app.file('メモ.md');
        await app.command(`このメモのステータス: ${labels[i]}`);
        await app.waitFile('メモ.md', (t) => t != null && t !== before, { timeout: 10000 });
      });
    }));

  // 版は頼んだ順に書く。保存して、すぐ名前を変えても、版は新しい名前の履歴に移る（版を書く前に移し替えが走らない）
  it('（jade-rs）続けて保存してすぐ名前を変えても、前の版が新しい名前の履歴に、古い順に残る', () =>
    withApp(slow, async (app) => {
      await app.openMemo('メモ', 'vault/メモ.md');
      for (const n of ['一', '二']) {
        await app.setDoc(`# メモ\n版その${n}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: `版その${n}の保存が済む` });
      }
      await app.command('このメモの名前を変更');
      await app.key('Ctrl+A');
      await app.type('新しい名前');
      await app.key('Enter');
      await app.waitFor((s) => s.doc?.file === 'vault/新しい名前.md', { timeout: 10000, message: '名前が変わる' });
      await app.command('このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === 'history' && s.files.history >= 2, { timeout: 10000, message: '新しい名前の履歴に 2 つの版が出る' });
      // 版は新しい順。先頭は「版その二」を保存する前の「版その一」
      await app.click('#hist-0');
      await app.click('#hist-restore');
      await app.waitFor((s) => s.modal === null && /版その一/.test(s.doc?.text ?? ''), { message: '先頭の版が「版その一」' });
    }));

  // 終わるときは、頼んだ版を書き終えてから終わる（R117 の移し替えと同じ待ち）
  it('（jade-rs）保存してすぐ窓を閉じても、前の版が履歴に残る', () =>
    withApp(slow, async (app) => {
      await app.openMemo('メモ', 'vault/メモ.md');
      await app.setDoc('# メモ\n閉じる前の本文\n', 0);
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: '保存が済む' });
      await app.close({ keep: true });
      await app.start();
      await app.openMemo('メモ', 'vault/メモ.md');
      assert.ok((await versions(app, 1)) >= 1);
    }));

  // 版を残せなかったら、保存はできたまま、そのことを知らせ、errors.log に残す（黙って捨てない）
  it('（jade-rs）前の版を履歴に残せなかったら、知らせて errors.log に残す', () =>
    withApp({ files }, async (app) => {
      // 履歴の置き場所をファイルにして、フォルダを作れなくする
      mkdirSync(join(app.appData, 'Jade'), { recursive: true });
      writeFileSync(join(app.appData, 'Jade', 'history'), 'フォルダではない');
      await app.openMemo('メモ', 'vault/メモ.md');
      await app.setDoc('# メモ\n書き換えた本文\n', 0);
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.notice?.includes('前の版を履歴に残せませんでした'), { timeout: 10000, message: '残せなかったお知らせが出る' });
      assert.match(app.file('メモ.md'), /書き換えた本文/, '本文は保存されている');
      const log = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
      assert.ok(existsSync(log) && readFileSync(log, 'utf8').includes('履歴'), 'errors.log に、履歴に残せなかったことが無い');
    }));
});
