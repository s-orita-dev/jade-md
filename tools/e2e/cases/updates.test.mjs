// Electron 版の test/e2e/updates.test.js を書き起こしたもの。更新のお知らせ（app/update.rs）。
//   起動時のお知らせを見逃しても、その起動のうちに新しい版へ入れ替えられること。
//   確認先は一時フォルダに置く（外のネットワークへは出ない）。インストールした Jade として扱うのは、
//   Electron 版の KM_TEST_UPDATE_INSTALLED にあたる updates.check_installed（入れ替えの用意はしない）
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X } from '../lib.mjs';

const VERSION = '99.0.0';

describe('更新: 起動時のお知らせを見逃したあと', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { 'a.md': 'x\n' },
      beforeStart: (a) => {
        const share = join(a.dir, 'share');
        mkdirSync(share);
        writeFileSync(join(share, 'Jade-latest.json'), JSON.stringify({ version: VERSION, file: `Jade-Setup-${VERSION}.exe` }));
        writeFileSync(join(share, `Jade-Setup-${VERSION}.exe`), 'dummy');
        a.editUiState((ui) => {
          ui.prefs = { ...(ui.prefs ?? {}), updateDir: share };
        });
      },
    });
    // 起動の後の確認でお知らせが出るのを待ち、見逃したことにして閉じる
    await app.area('updates', 'check_installed');
    await app.waitFor((s) => s.notice?.includes(VERSION) && s.targets['notice:今すぐ再起動'], {
      message: '起動時の更新のお知らせが出ません',
    });
    await app.click('#toast-close');
    await app.waitFor((s) => !s.notice, { message: 'お知らせが閉じません' });
  });
  after(() => app?.kill());

  it('コマンドパレットから、用意した版に入れ替えて再起動できる（確認のダイアログが出る）', async () => {
    await app.command(`新しい版（${X(VERSION, '98.0.0')}）に入れ替えて再起動`);
    const s = await app.waitFor((s) => s.ask, { message: '確認のダイアログが出ません' });
    assert.ok(s.ask.message.includes('新しい版'), '再起動の確認ではない');
    await app.answer('キャンセル');
  });

  it('設定 → 情報 に、用意した版と「今すぐ再起動」が出て、押すと確認のダイアログが出る', async () => {
    await app.key('Ctrl+,');
    await app.click('#set-page-5');
    await app.waitFor((s) => s.settings === '情報', { message: '情報のページになりません' });
    await app.waitFor((s) => s.updates?.status.includes(X(VERSION, '98.0.0')), { message: '設定に用意した版が出ません' });
    await app.target('#settings-update-install');
    await app.click('#settings-update-install');
    await app.waitFor((s) => s.ask?.message.includes('新しい版'), { message: '確認のダイアログが出ません' });
    await app.answer('キャンセル');
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
  });

  it('設定 → 情報 の「更新を確認」で、確かめ直せる', async () => {
    await app.key('Ctrl+,');
    await app.click('#set-page-5');
    await app.waitFor((s) => s.settings === '情報', { message: '情報のページになりません' });
    const before = (await app.state()).notices.length;
    await app.click('#settings-update-check');
    await app.waitFor((s) => s.notices.slice(before).some((n) => n.includes(X(VERSION, '98.0.0'))), {
      message: '確かめ直したお知らせが出ません',
    });
    await app.key('Escape');
  });
});
