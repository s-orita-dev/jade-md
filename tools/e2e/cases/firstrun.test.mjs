// Electron 版の test/e2e/firstrun.test.js を書き起こしたもの。初回起動（フォルダを 1 つも開いていない）からの流れ
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X } from '../lib.mjs';

describe('初回起動', () => {
  let app;
  before(async () => {
    // roots: false … フォルダを開いていない状態で起動する。一覧を読まないので、ようこそ画面かホームを描いたら起動が済んだとみなす。
    //   「フォルダを開く」で選ばれるフォルダ（Electron 版のテスト用の vault）は、OS の画面の代わりに app.pick で答える（e2e_outside.rs）
    app = await App.launch({
      roots: false,
      beforeStart: (a) => {
        const vault = join(a.dir, 'roots', 'vault');
        mkdirSync(vault, { recursive: true });
        writeFileSync(join(vault, 'はじめて.md'), '# はじめて\n');
        a.pickedVault = vault;
        a.readyWhen = (s) => s.home?.mode != null || s.ready;
      },
    });
  });
  after(() => app?.kill());

  it('ようこそ画面が出る', async () => {
    await app.waitFor((s) => s.home?.mode === X('welcome', 'home'), { message: 'ようこそ画面が出ません' });
  });

  it('Ctrl+N はフォルダを開くか聞き、「フォルダを開く」でメモが読み込まれる', async () => {
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.ask?.buttons?.includes('フォルダを開く'), { message: '確認の画面に「フォルダを開く」が出ません' });
    await app.pick([app.pickedVault]);
    await app.answer('フォルダを開く');
    await app.waitFor((s) => s.memos.some((m) => m.title === 'はじめて'), { timeout: 8000, message: 'メモが読み込まれません' });
    // メモが読み込まれたので、ホーム画面（読み込んだメモの行）に変わる
    const s = await app.waitFor((s) => s.home?.mode === 'home', { message: 'ホーム画面に変わりません' });
    assert.ok(Object.values(s.home.sections).flat().some((r) => r?.title === X('はじめて', '無い')), '読み込んだメモの行がありません');
    // 画面全体を止める「読み込み中」の箱（busy）を出していない
    assert.notEqual(s.modal, 'busy', '画面全体の読み込み中が出ています');
  });
});
