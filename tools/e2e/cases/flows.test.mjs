// jade-rs の主な流れ（Electron 版の E2E に無い、jade-rs で足したケース）。
// 2026-11-29 までの tools/e2e/run.ps1 の 10 ケースを、新しい土台に移したもの。見本の Vault は tools/e2e/vault（ルートの名前は「Vault」）。
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, waitUntil, known, X, FIXTURES, EXTERNAL_TIMEOUT } from '../lib.mjs';
import { png, withOrientation } from '../../bench-image-lib.mjs';

const vault = { fixture: join(FIXTURES, 'vault'), rootName: 'Vault' };

describe('主な流れ', () => {
  it('新規メモを作って保存する', () =>
    withApp(vault, async (app) => {
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.doc && s.focus === 'editor', { message: '新しいメモの本文にフォーカス' });
      await app.type('E2E の題');
      await app.key('Enter');
      await app.type('本文の行');
      await app.key('Ctrl+S');
      const want = X('Vault/E2E の題.md', 'Vault/違う題.md');
      await app.waitFor((s) => s.doc?.file === want && !s.doc.dirty, { message: `保存して「${want}」になる` });
      assert.match(app.file('E2E の題.md'), /本文の行/);
    }));

  it('Ctrl+P でメモを開く', () =>
    withApp(vault, async (app) => {
      const s = await app.quickOpen('手順書', X('Vault/手順書.md', 'Vault/リンク元.md'));
      const active = s.tabs.filter((t) => t.active);
      assert.deepEqual(active.map((t) => t.file), ['Vault/手順書.md'], '開いているタブが手順書でない');
    }));

  it('題を変えて保存すると名前が変わりリンクも書き換わる', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('手順書', 'Vault/手順書.md');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('手引き');
      await app.key('Ctrl+S');
      const s = await app.waitFor((s) => s.ask, { message: 'リンクを書き換えるかの確認' });
      assert.match(s.ask.message, /リンク/);
      await app.answer('リンクを書き換える');
      const want = X('Vault/手引き.md', 'Vault/手順書.md');
      await app.waitFor((s) => !s.ask && s.doc?.file === want, { message: `名前が「${want}」になる` });
      assert.ok(app.exists('手引き.md'), '手引き.md が無い');
      assert.ok(!app.exists('手順書.md'), '手順書.md が残っている');
      await app.waitFile('リンク元.md', (t) => /\[\[手引き\]\]/.test(t ?? ''));
    }));

  it('サイドバーの検索で絞り、消すと戻る', () =>
    withApp(vault, async (app) => {
      const all = (await app.state()).rows.length;
      await app.key('Ctrl+K');
      await app.type('会議');
      const want = X('memo:Vault/仕事/会議.md', 'memo:Vault/仕事/報告.md');
      await app.waitFor((s) => s.search === '会議' && s.rows.length === 1 && s.rows[0] === want, { message: `一覧が「${want}」だけになる` });
      await app.key('Ctrl+A');
      await app.key('Backspace');
      await app.waitFor((s) => s.search === '' && s.rows.length === all, { message: `一覧が元の ${all} 行に戻る` });
    }));

  // ごみ箱は E2E のごみ箱（ケースの一時フォルダの中）。ユーザーの OS のごみ箱には入れない
  it('メモを削除して元に戻す', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('報告', 'Vault/仕事/報告.md');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== 'Vault/仕事/報告.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && !s.rows.includes('memo:Vault/仕事/報告.md'), { message: '一覧から報告が消える' });
      assert.ok(!app.exists('仕事/報告.md'), '報告.md が残っている');
      assert.deepEqual(app.trashed(), X(['報告.md'], []), 'E2E のごみ箱に報告.md が無い');
      await app.click('notice:元に戻す');
      const want = X('memo:Vault/仕事/報告.md', 'memo:Vault/仕事/無い.md');
      await app.waitFor((s) => s.rows.includes(want), { message: `一覧に「${want}」が戻る` });
      assert.match(app.file('仕事/報告.md'), /結果/);
    }));

  // 元に戻すと、メモを作り直してから開く（Electron 版の editor.js の restoreMemo → openMemo。R95）
  it('メモを削除して元に戻すと、そのメモを開く', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('報告', 'Vault/仕事/報告.md');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== 'Vault/仕事/報告.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && !s.rows.includes('memo:Vault/仕事/報告.md'), { message: '一覧から報告が消える' });
      await app.click('notice:元に戻す');
      const want = X('Vault/仕事/報告.md', 'Vault/仕事/無い.md');
      await app.waitFor((s) => s.doc?.file === want, { message: `元に戻した「${want}」を開く` });
    }));

  // ほかのタブが開いていても、元に戻したメモを前に出す（削除で隣のタブに移った後。R95 のレビュー）
  it('ほかのタブを開いたままメモを削除して元に戻しても、戻したメモを開く', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('会議', 'Vault/仕事/会議.md');
      await app.quickOpen('報告', 'Vault/仕事/報告.md');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== 'Vault/仕事/報告.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && s.doc?.file === 'Vault/仕事/会議.md', { message: '隣の会議のタブに移る' });
      await app.click('notice:元に戻す');
      const want = X('Vault/仕事/報告.md', 'Vault/仕事/会議.md');
      await app.waitFor((s) => s.rows.includes('memo:Vault/仕事/報告.md') && s.doc?.file === want, { timeout: EXTERNAL_TIMEOUT, message: `元に戻した「${want}」を前に出す` });
      // 読み直しが落ち着いた後も、戻したメモのまま（読み直しの前に出していた会議に戻らない）
      await new Promise((r) => setTimeout(r, 1500));
      assert.equal((await app.state()).doc?.file, want);
    }));

  // お知らせは重ねて出す（Electron 版の dialogs.js 99〜135 行）。後から別のお知らせが出ても、前の「元に戻す」は押せる
  it('メモを削除した後に別のお知らせが出ても、元に戻すを押せる', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('報告', 'Vault/仕事/報告.md');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== 'Vault/仕事/報告.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && !s.rows.includes('memo:Vault/仕事/報告.md'), { message: '一覧から報告が消える' });
      await app.area('motion', 'notice', { text: '別のお知らせ' });
      await app.waitFor((s) => s.notice === '別のお知らせ' && !!s.targets['notice:元に戻す'], { message: '別のお知らせの後も「元に戻す」が出ている' });
      await app.click('notice:元に戻す');
      const want = X('memo:Vault/仕事/報告.md', 'memo:Vault/仕事/無い.md');
      await app.waitFor((s) => s.rows.includes(want), { message: `一覧に「${want}」が戻る` });
      // 押したお知らせは閉じ、別のお知らせは残る（dialogs.js 113〜116 行）
      const toasts = (await app.elements('toast')).filter((e) => e.visible && /(^|\/)toast-notice$/.test(e.path));
      assert.equal(toasts.length, X(2, 3), '押したお知らせが閉じていない（別のお知らせと、元に戻したお知らせの 2 件のはず）');
    }));

  // 2026-11-29 のレビュー: 1 回の処理の中でお知らせを 2 つ続けて出すと、前のお知らせが重ねて残らずに消えた
  //   （app/notice.rs が、描くときにしか入れ替わりを見ていなかった）。名前を変えた後のリンクの書き換えで、
  //   書き換えられなかったメモのエラーと、書き換えたお知らせを続けて出す所（rename.rs の rewrite_memos）で見る。
  //   Electron 版は、お知らせ（toast）の後にエラー（alert → エラーのトースト）を出す（wiki.js 127・128 行）。
  //   未保存の変更があるメモも書き換える（d5031c7。wiki.js 115〜125 行）ので、書き換えられなかったメモは、確認の窓が
  //   出ている間にほかのアプリで書き換えたメモ（読んだ後に更新されている）で作る
  it('リンクの書き換えで、書き換えたお知らせと、書き換えられなかったメモのエラーが重ねて出る', () =>
    withApp({ files: { '元.md': '# 元\n', '参照.md': '[[元]]\n', '外.md': '[[元]]\n' } }, async (app) => {
      await app.quickOpen('元', 'vault/元.md');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('先');
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.ask, { message: 'リンクを書き換えるかの確認' });
      // 確認の窓が出ている間に、ほかのアプリで書き換える（更新日時も、読んだときと違うものにする）
      app.write('外.md', '[[元]]\n外で追記\n');
      const later = new Date(Date.now() + 60_000);
      utimesSync(app.path('外.md'), later, later);
      await app.answer('リンクを書き換える');
      await app.waitFile('参照.md', (t) => t === '[[先]]\n');
      const s = await app.waitFor((s) => s.tagrename.toasts.some((t) => t.startsWith('リンクを書き換えました')), { message: '書き換えたお知らせが出ない' });
      const shown = s.tagrename.toasts;
      const ok = shown.findIndex((t) => t.startsWith('リンクを書き換えました'));
      const err = shown.findIndex((t) => t.startsWith(X('書き換えられなかったメモがあります', '無い文')));
      assert.ok(err >= 0, `書き換えられなかったメモのエラーが、重ねて残っていない: ${JSON.stringify(shown)}`);
      assert.ok(ok < err, `エラーが、書き換えたお知らせの下に出ていない: ${JSON.stringify(shown)}`);
      assert.match(shown[err], /外（/);
      assert.equal(app.file('外.md'), '[[元]]\n外で追記\n', 'ほかのアプリで書き換えたメモを上書きした');
    }));

  // 2026-11-29 のレビュー: ボタンのあるお知らせの字の所を押すと、押しが下の本文に届き、裏のメモにカーソルが飛んだ。
  //   Electron 版は、ボタンのあるお知らせだけ箱全体で押しを受け、ボタンの無いお知らせは押しを下へ通す
  //   （style.css 1153 行の #toast の pointer-events: none と、1162 行の .toast-item:has(button) の auto）
  it('ボタンのあるお知らせは押しを受け、ボタンの無いお知らせは押しを本文へ通す', () =>
    withApp({ files: { '長い.md': Array.from({ length: 80 }, (_, i) => `${i} 行目 ${'あいうえおかきくけこ'.repeat(12)}`).join('\n') + '\n' } }, async (app) => {
      await app.openMemo('長い');
      // いちばん下のお知らせの、字の所（左から 3 割の所。ボタンは右の端に並ぶ）
      const textOfLastToast = async () => {
        const items = (await app.elements('toast')).filter((e) => e.visible && /(^|\/)toast-notice$/.test(e.path));
        const [x, y, w, h] = items.map((e) => e.visible).sort((a, b) => a[1] - b[1]).at(-1);
        return [x + w * 0.3, y + h / 2];
      };
      // 閲覧専用のタブで打つと、「編集できるようにする」の付いたお知らせが出る（lock.js の notifyLocked）
      await app.key('Ctrl+Shift+E');
      await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
      await app.select(0);
      await app.keyText('a');
      await app.waitFor((s) => s.targets['notice:編集できるようにする'], { message: 'ボタンのあるお知らせが出ない' });
      await app.clickAt(...(await textOfLastToast()));
      const [anchor] = (await app.state()).doc.selection;
      assert.equal(anchor, X(0, 1), `ボタンのあるお知らせの字を押したら、下の本文にカーソルが飛んだ（${anchor}）`);
      // ボタンの無いお知らせは、押しを下の本文へ通す
      await app.area('motion', 'notice', { text: 'ボタンの無いお知らせ' });
      await app.waitFor((s) => s.notice === 'ボタンの無いお知らせ', { message: 'ボタンの無いお知らせが出ない' });
      await app.clickAt(...(await textOfLastToast()));
      await app.waitFor((s) => s.doc.selection[0] > 0, { message: 'ボタンの無いお知らせの字を押しても、下の本文にカーソルが来ない' });
    }));

  // 2026-11-29 のレビュー: 一覧でメモを開くと、今のお知らせ（「元に戻す」付き）が消えていた。
  //   Electron 版は、メモを開いてもお知らせを閉じない（お知らせを閉じるのは、時間・ボタン・閉じるボタンと、
  //   drafts.js 151 行の「元のファイルが見つからない」だけ。dialogs.js 99〜135 行）
  it('メモを削除した後に一覧で別のメモを開いても、元に戻すのお知らせは残る', () =>
    withApp({ files: { '消す.md': '消す本文\n', '次.md': '次の本文\n' } }, async (app) => {
      await app.openMemo('消す');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== 'vault/消す.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && s.targets['notice:元に戻す'], { message: '「元に戻す」のお知らせが出ない' });
      const deleted = (await app.state()).notice;
      await app.click('row:memo:vault/次.md');
      await app.waitFor((s) => s.doc?.file === 'vault/次.md', { message: '次のメモが開かない' });
      const after = await app.state();
      assert.equal(after.notice, X(deleted, null), 'メモを開いたら、削除のお知らせが消えた');
      assert.ok(after.targets['notice:元に戻す'], 'メモを開いたら、「元に戻す」が押せなくなった');
    }));

  // 2026-11-29 のレビュー: 閲覧専用のお知らせの「編集できるようにする」が、お知らせを出したメモでなく、押したときに
  //   開いているメモの鍵を切り替えていた。Electron 版は、お知らせを出したときのメモの鍵を切り替える
  //   （lock.js 92 行の run: () => toggleLock(key)）
  const lockedNoticeThenOpen = async (app, split) => {
    await app.openMemo('甲');
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc?.locked, { message: '甲が閲覧専用になりません' });
    await app.select(0);
    await app.keyText('a');
    await app.waitFor((s) => s.targets['notice:編集できるようにする'], { message: '閲覧専用のお知らせが出ない' });
    if (split) {
      await app.command('画面を右に分割');
      await app.waitFor((s) => s.statusbar.split, { message: '分割されません' });
    }
    await app.openMemo('乙');
    await app.waitFor((s) => s.doc?.file === 'vault/乙.md', { message: '乙が開かない' });
    await app.click('notice:編集できるようにする');
    await app.waitFor((s) => !s.targets['notice:編集できるようにする'], { message: 'ボタンを押したお知らせが閉じない' });
    assert.equal((await app.state()).doc.locked, X(false, true), '乙（押したときに開いていたメモ）の鍵が切り替わった');
    await app.openMemo('甲');
    await app.waitFor((s) => s.doc?.file === 'vault/甲.md', { message: '甲に戻れない' });
    assert.equal((await app.state()).doc.locked, X(false, true), '甲（お知らせを出したメモ）が閲覧専用のまま');
  };
  const lockVault = { files: { '甲.md': '甲の本文\n', '乙.md': '乙の本文\n' } };
  it('閲覧専用のお知らせのボタンは、別のメモを開いてから押しても、お知らせを出したメモの鍵を外す', () =>
    withApp(lockVault, (app) => lockedNoticeThenOpen(app, false)));
  it('閲覧専用のお知らせのボタンは、分割したもう一方のペインで別のメモを開いてから押しても、お知らせを出したメモの鍵を外す', () =>
    withApp(lockVault, (app) => lockedNoticeThenOpen(app, true)));
  // 2026-11-30 のレビュー: お知らせを出した仮開きのタブが、一覧で開いた別のメモと入れ替わって閉じていても、ボタンが
  //   そのメモの鍵を外していた（タブの有無を、タブの並びでなく、開いたことのある編集欄の控えで見ていた）。
  //   Electron 版は、閉じたタブの印を renderTabs で捨てるので、何も起きない（nav.js 247 行）
  it('（jade-rs）閲覧専用のお知らせのボタンは、お知らせを出した仮開きのタブが別のメモと入れ替わって閉じていれば、何もしない', () =>
    withApp({ ...lockVault, uiState: { locked: ['vault/甲.md'] } }, async (app) => {
      await app.openMemo('甲');
      await app.waitFor((s) => s.doc?.file === 'vault/甲.md' && s.doc.locked && s.tabs.some((t) => t.file === 'vault/甲.md' && t.preview), {
        message: '甲が閲覧専用の仮開きのタブで開かない',
      });
      await app.select(0);
      await app.keyText('a');
      await app.waitFor((s) => s.targets['notice:編集できるようにする'], { message: '閲覧専用のお知らせが出ない' });
      await app.openMemo('乙');
      await app.waitFor((s) => s.doc?.file === 'vault/乙.md' && !s.tabs.some((t) => t.file === 'vault/甲.md'), {
        message: '甲の仮開きのタブが、乙と入れ替わらない',
      });
      await app.click('notice:編集できるようにする');
      await app.waitFor((s) => !s.targets['notice:編集できるようにする'], { message: 'ボタンを押したお知らせが閉じない' });
      const unlocked = (await app.state()).notices.includes('このタブを編集できるようにしました');
      assert.equal(unlocked, X(false, true), 'タブの無い甲の鍵を外した');
      await app.openMemo('甲');
      await app.waitFor((s) => s.doc?.file === 'vault/甲.md', { message: '甲に戻れない' });
      assert.equal((await app.state()).doc.locked, true, '甲を開き直すと、閲覧専用でなくなっていた');
    }));

  // 2026-11-29 の調べ: フォルダを読み直してから 3 秒（CACHE_SAVE_DELAY）たつ前に終わると、一覧の控え（scan_cache.rs）を
  //   書き直さずに終わっていた。次の起動の 1 段目が古い一覧で始まり、終了中に名前を変えたメモが、2 段目まで消えて見える。
  //   Electron 版は、終了するときに保存待ちの控えを書き出す（memocache.js 64〜78 行の flush。window.js 347 行）
  it('（jade-rs）フォルダを読み直してすぐに終わっても、一覧の控えを書き直してから終わる', () =>
    withApp({ files: { '前.md': '本文\n' } }, async (app) => {
      const dir = join(app.appData, 'jade-gpui', 'cache');
      const cacheText = () => (existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith('.json')).map((f) => readFileSync(join(dir, f), 'utf8')).join('\n') : '');
      await waitUntil(() => cacheText().includes('前.md'), { timeout: 10000, message: '一覧の控えが書かれません' });
      await app.close({ keep: true });
      renameSync(join(app.vault, '前.md'), join(app.vault, '後.md'));
      await app.start();
      // 2 段目（フォルダを読み直した結果）が出たら、すぐに終わる
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/後.md'), { message: '名前を変えたメモが一覧に出ません' });
      await app.close({ keep: true });
      const text = cacheText();
      assert.ok(X(text.includes('後.md'), !text.includes('後.md')), '終わるときに、読み直した一覧を控えに書いていない');
      assert.ok(!text.includes('前.md'), '控えに、名前を変える前のメモが残っている');
      await app.start();
    }));

  // 2026-11-30 のレビューの疑い: 読み直しの最中に窓を閉じてトレイに隠す（main.rs で flush_cache_save を呼ぶ）と、
  //   読み直しが終わった後に、控えを書く予約が立ち直らないかもしれない。E2E はトレイを作らないので、隠すときと同じ
  //   flush_cache_save を watch の命令で呼ぶ
  it('（jade-rs）フォルダの読み直しの最中にトレイに隠しても、読み直しが終わった後に一覧の控えを書く', () =>
    withApp({ files: { '前.md': '本文\n' } }, async (app) => {
      const dir = join(app.appData, 'jade-gpui', 'cache');
      const cacheText = () => (existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith('.json')).map((f) => readFileSync(join(dir, f), 'utf8')).join('\n') : '');
      await waitUntil(() => cacheText().includes('前.md'), { timeout: 10000, message: '一覧の控えが書かれません' });
      await app.close({ keep: true });
      renameSync(join(app.vault, '前.md'), join(app.vault, '後.md'));
      // 2 段目（フォルダの読み直し）を遅らせ、その間に隠す
      app.env.JADE_TEST_SLOW_LOAD_MS = '2000';
      await app.start();
      const during = await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/前.md'), { message: '1 段目（控えの一覧）が出ません' });
      assert.ok(during.watch.reloading, '1 段目の後に、読み直しの最中になっていない');
      await app.area('watch', 'flush_cache_save', {});
      assert.ok(!(await app.state()).watch.cache_save_pending, '隠した後に、書く予約が残っている');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/後.md') && !s.watch.reloading, { message: '読み直しが終わりません' });
      assert.ok(X((await app.state()).watch.cache_save_pending, false), '読み直しが終わった後に、控えを書く予約が立ち直らない');
      await waitUntil(() => cacheText().includes('後.md') && !cacheText().includes('前.md'), { timeout: 10000, message: '読み直した一覧を、控えに書いていない' });
    }));

  it('フォルダを作って名前を変える', () =>
    withApp(vault, async (app) => {
      await app.command('新規フォルダ');
      await app.waitFor((s) => s.tree_input, { message: 'フォルダの名前の欄' });
      await app.type('新フォルダ');
      await app.key('Enter');
      await app.waitFor((s) => s.rows.includes('dir:Vault/新フォルダ'), { message: '一覧に新フォルダ' });
      assert.ok(app.exists('新フォルダ'), '新フォルダが無い');
      await app.rightClick('row:dir:Vault/新フォルダ');
      await app.click('menu:名前を変更');
      await app.waitFor((s) => s.tree_input, { message: '名前を変える欄' });
      await app.key('Ctrl+A');
      await app.type('改名');
      await app.key('Enter');
      const want = X('dir:Vault/改名', 'dir:Vault/新フォルダ');
      await app.waitFor((s) => s.rows.includes(want) && !s.rows.includes('dir:Vault/新フォルダ'), { message: `一覧が「${want}」になる` });
      assert.ok(app.exists('改名'), '改名のフォルダが無い');
      assert.ok(!app.exists('新フォルダ'), '新フォルダが残っている');
    }));

  // フォルダの削除も、E2E のごみ箱（ケースの一時フォルダの中）へ移す（e2e_outside.rs の trash）
  it('フォルダを右クリックから削除すると、中のメモごとごみ箱へ移る', () =>
    withApp(vault, async (app) => {
      await app.rightClick('row:dir:Vault/仕事');
      await app.click('menu:フォルダを削除');
      await app.answer('削除する');
      const gone = X('dir:Vault/仕事', 'dir:Vault');
      await app.waitFor((s) => !s.rows.includes(gone), { message: `一覧から「${gone}」が消える` });
      assert.ok(!app.exists('仕事'), '仕事のフォルダが残っている');
      assert.deepEqual(app.trashed(), ['仕事'], 'E2E のごみ箱にフォルダが無い');
      assert.deepEqual(app.ls(join(app.appData, 'jade-gpui', 'e2e-trash', '仕事')).sort(), ['会議.md', '報告.md']);
    }));

  it('フォルダを開くで選んだフォルダがサイドバーに出て、やめたときは何もしない', () =>
    withApp(vault, async (app) => {
      // 足すフォルダ（Vault の外）
      app.write('../別の束/束のメモ.md', '束の本文\n');
      const extra = app.path('../別の束');
      await app.pick(null, [extra]);
      // 1 回目はやめる
      await app.command('フォルダを開く（サイドバーに追加）');
      await app.waitFor((s) => s.picks.length === 1, { message: '1 回目の選ぶ画面が出る' });
      assert.ok(!(await app.state()).memos.some((m) => m.title === '束のメモ'), 'やめたのにフォルダが足された');
      // 2 回目は選ぶ
      await app.command('フォルダを開く（サイドバーに追加）');
      const want = X('束のメモ', '無いメモ');
      const s = await app.waitFor((s) => s.memos.some((m) => m.title === want), { message: `選んだフォルダの「${want}」が一覧に出る` });
      assert.equal(s.picks.length, 2);
      assert.deepEqual(s.picks[1], { kind: 'open', folders: true, multiple: false, filter: null, ok_label: 'サイドバーに開くフォルダを選択' });
    }));

  it('このメモを HTML に出力すると、保存先の画面で選んだ所に書く', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('手順書', 'Vault/手順書.md');
      await app.command('このメモを出力（HTML・画像も埋め込み）');
      const out = join(app.exportDir, X('手順書.html', '違う名前.html'));
      await app.waitFile(out, (t) => t !== null && t.includes('<html'), { timeout: 15_000 });
      const [asked] = await app.picks();
      assert.equal(asked.kind, 'save');
      assert.equal(asked.name, '手順書.html');
    }));

  it('このメモを印刷すると、印刷の画面を出さずに記録する（E2E の口）', () =>
    withApp(vault, async (app) => {
      await app.quickOpen('手順書', 'Vault/手順書.md');
      await app.command('このメモを印刷');
      const printed = await waitUntil(() => app.outside().filter((o) => o.kind === 'print').at(0), { timeout: 15_000, message: '印刷を記録しません' });
      assert.deepEqual(printed, { kind: 'print', target: X('手順書', '違う題') });
      await app.waitFor((s) => s.notice === '印刷の画面を出しました', { message: '印刷の知らせが出ません' });
    }));

  it('タグとステータスで絞る', () =>
    withApp(vault, async (app) => {
      await app.key('Ctrl+K');
      await app.type('tag:会議');
      const want = X('memo:Vault/仕事/会議.md', 'memo:Vault/仕事/報告.md');
      await app.waitFor((s) => s.rows.length === 1 && s.rows[0] === want, { message: `tag:会議 で「${want}」だけ` });
      await app.key('Ctrl+A');
      await app.type('status:done');
      await app.waitFor((s) => s.rows.length === 1 && s.rows[0] === 'memo:Vault/仕事/報告.md', { message: 'status:done で報告だけ' });
    }));

  it('設定を変えて起動し直しても残る', () =>
    withApp(vault, async (app) => {
      const before = (await app.state()).theme;
      await app.command('テーマを切り替える');
      const s = await app.waitFor((s) => s.theme && s.theme !== before, { message: 'テーマが変わる' });
      const changed = s.theme;
      await app.restart();
      const want = X(changed, before);
      await app.waitFor((s) => s.theme === want, { message: `起動し直してもテーマが「${want}」` });
      // （jade-rs）テーマは明暗の設定（appearance。stone-light なら light）で覚える（2026-12-21 から）
      const look = changed.replace(/^stone-/, '');
      assert.match(JSON.stringify(app.appFile('ui-state.json')), new RegExp(`"appearance":"${look}"`), `ui-state.json に appearance: ${look} が無い`);
    }));

  it('検索の欄に 200 字の語を入れても落ちない', () =>
    withApp(vault, async (app) => {
      const word = 'あいうえおかきくけこ'.repeat(20);
      await app.key('Ctrl+K');
      await app.type(word);
      const want = X(word, word + 'x');
      await app.waitFor((s) => s.search === want, { message: '検索の欄に 200 字がそのまま入る', timeout: 15_000 });
      assert.equal(app.exited, null, 'アプリが終わってしまった');
    }));

  // 2026-11-29: 2 つ目以降のルートのメモは、題が空になり Ctrl+S で保存できなかった（app/open.rs の real_path）。
  // それまでの確かめは、どれもルートが 1 つだった
  // E2E の回しで見つけた（files の「外部」が、重いときに開かなかった）。行の id がメモの番号だったので、押した行の番号を
  // 読み直しで受け継いだ別のメモ（押した点の下へずれてきた b）が開いていた。Electron 版（renderer/list.js の drawList）は、
  // 中身が変わると一覧を作り直すので、押した項目が消えてクリックにならず、何も開かない。押していないメモを開かないことを確かめる
  it(
    '押してから離すまでの間に、ほかのアプリで足したメモを読み直して行がずれても、押していないメモは開かない',
    () =>
      withApp({ files: { 'b.md': 'b\n', 'c.md': 'c\n' } }, async (app) => {
        const t = await app.target('row:memo:vault/c.md');
        const [x, y] = [t.x + t.w / 2, t.y + t.h / 2];
        await app.mouse('move', x, y);
        await app.mouse('down', x, y);
        // 押している間に、c より前に並ぶメモを、ほかのアプリで足す（c の番号が 1 つずれる）
        app.write('a.md', 'a\n');
        await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/a.md'), { timeout: 15_000, message: 'ほかのアプリで足したメモを読みません' });
        await app.send('frame');
        await app.mouse('up', x, y);
        await app.send('frame');
        // 開くなら、離したすぐ後に開く（直す前は、ここまでに b が開いていた）
        await new Promise((r) => setTimeout(r, 500));
        const file = (await app.state()).doc?.file ?? null;
        // 何も開かない（Electron 版と同じ）か、押した c が開く
        assert.ok(X([null, 'vault/c.md'], ['vault/b.md']).includes(file), `押していないメモが開いた: ${file}`);
      }),
  );

  it('ルートが 2 つのとき、2 つ目のメモを直して保存し、そこへ新規メモを作る', () =>
    withApp({ roots: [{ name: 'Vault', fixture: join(FIXTURES, 'vault') }, { name: '第二', fixture: join(FIXTURES, 'vault2') }] }, async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      const want = X('別紙', '違う題');
      await app.waitFor((s) => s.doc?.title === want, { message: `題の欄が「${want}」` });
      await app.key('Ctrl+End');
      await app.key('Enter');
      await app.type('足した行');
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc?.file === '第二/別紙.md' && !s.doc.dirty && /足した行/.test(s.doc.text), { message: '本文に足して保存が済む' });
      assert.match(app.file('別紙.md', '第二'), /足した行/);
      await app.click('row:dir:第二/資料');
      await app.waitFor((s) => s.focus_folder === '第二/資料', { message: '選択中のフォルダが「第二/資料」' });
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.doc && s.focus === 'editor' && s.doc.file !== '第二/別紙.md', { message: '新しいメモの本文にフォーカス' });
      await app.type('新しい紙');
      await app.key('Enter');
      await app.type('本文の行');
      await app.key('Ctrl+S');
      const file = X('第二/資料/新しい紙.md', 'Vault/新しい紙.md');
      await app.waitFor((s) => s.doc?.file === file && !s.doc.dirty, { message: `保存して「${file}」になる` });
      assert.ok(app.exists('資料/新しい紙.md', '第二'), '第二\\資料\\新しい紙.md が無い');
    }));

  // 2026-11-29: 前の画面の確かめでは、Shift_JIS のファイルを取り込んだときの知らせが写らなかった。
  //   Electron 版は alert（閉じるまで残る。importer.js 55 行）で、jade-rs は 6 秒で消える知らせだった
  it('Shift_JIS のファイルだけを取り込むと、取り込めない理由を、閉じるまで残る知らせで出す', () =>
    withApp(
      {
        files: { 'メモ.md': 'x\n' },
        beforeStart: (a) => {
          const dir = join(a.dir, '取込');
          mkdirSync(dir, { recursive: true });
          // 「議事録」を Shift_JIS で書いたもの（UTF-8 としては読めない）
          writeFileSync(join(dir, '議事録.txt'), Buffer.from([0x8b, 0x63, 0x8e, 0x96, 0x98, 0x5e, 0x0d, 0x0a]));
          a.pickedFile = join(dir, '議事録.txt');
        },
      },
      async (app) => {
        const want = X('議事録.txt（UTF-8 でないため取り込みません）', '議事録.txt（取り込みました）');
        // ファイルを選ぶ画面の答え（OS の画面は出さない。e2e_outside.rs）
        await app.pick([app.pickedFile]);
        await app.command('ファイルを取り込む');
        await app.waitFor((s) => s.notice?.includes(want), { message: `「${want}」の知らせが出ません` });
        // ふつうの知らせの消える 6 秒より長く待っても、残っている
        await new Promise((r) => setTimeout(r, 6500));
        assert.ok((await app.state()).notice?.includes(want), '取り込めない理由の知らせが、閉じる前に消えました');
      },
    ));

  // 2026-11-29: スマートフォンの縦の写真（横のまま画素を持ち、EXIF の向きで縦に見せる）が、横に倒れて出ていた。
  //   Electron 版（Chromium）は、EXIF の向きを当てて出す（CSS の image-orientation: from-image が既定）
  it('EXIF の向きのある写真は、向きを当てて、本文・拡大表示・画像のタブのどれでも縦に出す', () =>
    withApp(
      {
        files: {
          '写真.md': '写真のメモ\n\n![縦の写真](images/tall.jpg)\n',
          // 画素は 40×20（横長）で、向きは 6（右へ 90 度。見た目は 20×40 の縦長）
          'images/tall.jpg': withOrientation(readFileSync(join(FIXTURES, 'images', 'wide-40x20.jpg')), 6),
          '図/縦.jpg': withOrientation(readFileSync(join(FIXTURES, 'images', 'wide-40x20.jpg')), 6),
        },
        prefs: { treeExts: 'jpg' },
      },
      async (app) => {
        await app.openMemo('写真');
        const doc = await app.doc();
        const image = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
        await app.select(0, 0);
        // 画像は裏で解くので、解き終えて描かれる（枠が縦横とも 5px を超える）まで待ってから見る
        const box = await waitUntil(async () => { const b = await app.target(image); return b.w > 5 && b.h > 5 && b; }, { message: '本文の写真が出ません' });
        assert.ok(X(box.h > box.w, box.h < box.w), `本文の写真が横に倒れています（${box.w}×${box.h}）`);
        // 拡大表示（ダブルクリック）
        await app.click(image, { clicks: 2 });
        const lb = (await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' })).viewer.view;
        assert.ok(X(lb.h > lb.w, lb.h < lb.w), `拡大表示の写真が横に倒れています（${lb.w}×${lb.h}）`);
        await app.key('Escape');
        await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
        // 画像のタブ（ツリーの行を押す）
        await app.click('row:file:vault/図/縦.jpg');
        const tab = (await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' })).viewer.view;
        assert.ok(X(tab.h > tab.w, tab.h < tab.w), `画像のタブの写真が横に倒れています（${tab.w}×${tab.h}）`);
      },
    ));

  // 2026-11-29: Jade の窓が前に無いときに既定のアプリで開くと、開けた後も 5 秒、行のくるくる回る印が残った。
  //   Electron 版は、窓が前にあるときだけ裏に回るのを待ち、前に無ければすぐ消す（fileviewer/index.js 33 行）
  it('窓が前に無いときに既定のアプリで開くと、開けたらすぐ、開いている間の印を消す', () =>
    withApp({ files: { 'メモ.md': 'x\n', '表.xlsx': 'dummy' }, prefs: { treeExts: 'xlsx' } }, async (app) => {
      await app.waitFor((s) => 'row:file:vault/表.xlsx' in s.targets, { message: 'ファイルの行が出ません' });
      await app.activate(false);
      const t0 = Date.now();
      await app.click('row:file:vault/表.xlsx', { clicks: 2 });
      await app.waitFor(() => app.appFile('e2e-outside.log')?.includes('表.xlsx'), { message: '既定のアプリで開こうとしません' });
      await app.waitFor((s) => X(!s.viewer.opening.length, s.viewer.opening.length > 0), { timeout: 2000, message: '開けた後も、開いている間の印が残っています' });
      assert.ok(Date.now() - t0 < 4000, '印が消えるまで 4 秒より長くかかりました');
    }));

  // 2026-11-29: 「除外するもの」を打っている途中の語（archive-old の archive）で読み直し、開いていたタブが閉じて戻らなかった。
  //   Electron 版は、欄の値が決まったとき（欄を離れる・Enter。prefs.js 165 行の changed）に読み直す
  it('「除外するもの」を打っている途中では読み直さず、開いていたタブを閉じない。決めたら読み直す', () =>
    withApp({ files: { 'archive/古い.md': '古いメモ\n', 'archive-old/もっと古い.md': 'x\n', 'メモ.md': 'メモ\n' } }, async (app) => {
      // どちらもタブに残す（仮開きのタブは、次に開いたメモに入れ替わるので、一覧の行のダブルクリックで残す）
      await app.click('row:memo:vault/archive/古い.md', { clicks: 2 });
      await app.click('row:memo:vault/メモ.md', { clicks: 2 });
      const tabs = async () => (await app.state()).tabs.map((t) => t.file).sort();
      await app.waitFor((s) => s.tabs.length === 2, { message: '2 つのタブになりません' });
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.modal === 'settings', { message: '設定の画面が開きません' });
      await app.click('#set-page-3');
      await app.waitFor((s) => s.settings === '一覧', { message: '一覧の頁になりません' });
      // 「archive-old」と打つ途中の「archive」で止まる（欄は離れていない）
      await app.area('viewer', 'set_pref_text', { key: 'ignore', value: 'archive', commit: false });
      await new Promise((r) => setTimeout(r, 1500));
      assert.deepEqual(await tabs(), X(['vault/archive/古い.md', 'vault/メモ.md'], ['vault/メモ.md']), '打っている途中の語で読み直し、タブを閉じました');
      // 値を決める（Enter）と読み直し、archive-old のメモが一覧から消える
      await app.area('viewer', 'set_pref_text', { key: 'ignore', value: 'archive-old' });
      await app.waitFor((s) => !s.rows.includes('memo:vault/archive-old/もっと古い.md') && s.rows.includes('memo:vault/archive/古い.md'), { message: '決めた値で読み直しません' });
      assert.deepEqual(await tabs(), ['vault/archive/古い.md', 'vault/メモ.md']);
    }));

  // 2026-11-29: 本文の画像を元の大きさのまま画素にしていた（4000×3000 の写真 20 枚で 2.7 GB。Electron 版は約 120 MB 増えるだけ）。
  //   描く大きさに縮めて解く。描く大きさが大きくなったら、解き直す（ぼやけない）
  it('本文の写真は、描く大きさに縮めて解き、描く幅を広げると解き直す', () =>
    withApp(
      {
        files: {
          '写真.md': '写真のメモ\n\n![写真|200](images/photo.png)\n',
          'images/photo.png': png(1, 4000, 3000),
        },
      },
      async (app) => {
        const width = (s) => s.viewer.scaled?.find(([name]) => name === 'photo.png')?.[1];
        await app.openMemo('写真');
        // 幅 200 の画像は、画面の倍率を掛けて区切りで切り上げた幅（4000 より十分小さい）で解く
        const first = width(await app.waitFor((s) => width(s) > 0, { message: '写真を解きません' }));
        assert.ok(first >= 200 && first <= X(1024, 4000), `幅 200 で描く写真を、${first} 画素で解いています`);
        // 描く幅を 600 にすると、600 以上で解き直す（小さく解いたものを引き伸ばさない）
        await app.setDoc('写真のメモ\n\n![写真|600](images/photo.png)\n');
        await app.waitFor((s) => width(s) >= X(600, 100000), { message: '描く幅を広げても、解き直しません' });
      },
    ));

  // 2026-11-30: 縮めて解いた本文の写真は、パスだけで覚えていて、ほかのアプリでファイルを書き換えても、閉じるまで解き直さなかった
  //   （大きさの覚えも同じ）。Electron 版は、書き換わった画像を描き直す
  it('本文の写真をほかのアプリで書き換えると、新しい中身で解き直す', () =>
    withApp(
      {
        files: {
          '写真.md': '写真のメモ\n\n![写真|200](images/photo.png)\n',
          'images/photo.png': png(1, 4000, 3000),
        },
      },
      async (app) => {
        const width = (s) => s.viewer.scaled?.find(([name]) => name === 'photo.png')?.[1];
        await app.openMemo('写真');
        const first = width(await app.waitFor((s) => width(s) > 0, { message: '写真を解きません' }));
        assert.ok(first >= 200, `幅 200 で描く写真を、${first} 画素で解いています`);
        // 幅 100 の写真に書き換える。解き直せば、元の幅（100）を超えて解かない
        app.write('images/photo.png', png(2, 100, 75));
        await app.waitFor((s) => width(s) === X(100, 99), { timeout: EXTERNAL_TIMEOUT, message: '書き換えた写真を解き直しません' });
      },
    ));

  // 2026-11-29: 本文の画像が、編集欄の入れ物でなくアプリ全体の読み込み（閉じても捨てない）に入っていた。
  //   画像の多いメモを開いて閉じると、メモリが戻らなかった（tools/bench-image-memory.mjs で測る）
  it('本文の画像は、その編集欄の入れ物に読み込む（タブを閉じれば捨てる）', () =>
    withApp(
      {
        files: {
          '画像.md': '画像のメモ\n\n![図](images/a.svg)\n\n![図](images/b.svg)\n',
          'images/a.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>',
          'images/b.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="40"><rect width="20" height="40" fill="blue"/></svg>',
        },
      },
      async (app) => {
        const before = (await app.state()).viewer.app_assets;
        await app.openMemo('画像');
        // SVG は、描く幅で画素にする入れ物（scaled。R87）に、ほかの画像は編集欄の入れ物（cached_images）に入る。どちらも編集欄ごと
        const inEditor = (s) => (s.viewer.cached_images ?? 0) + (s.viewer.scaled?.length ?? 0);
        await app.waitFor((s) => inEditor(s) === X(2, 0), { message: '本文の画像 2 つが、編集欄の入れ物に入りません' });
        // アプリ全体の入れ物には入れない（入れると、タブを閉じても捨てない）
        const s = await app.state();
        assert.equal(s.viewer.app_assets, X(before, before + 2), '本文の画像が、アプリ全体の読み込みに入っています');
      },
    ));
});

// ---------- ルートが 2 つのとき、2 つ目のルートでの操作 ----------
// 2026-11-29 の朝、2 つ目以降のルートのメモは題が空になり保存できない不具合があった（app/open.rs の real_path。直し済み）。
// 同じ所を通る操作を、2 つ目のルート（第二）のメモで行い、ディスクのファイルが 1 つ目のルートのときと同じになることを見る。
// ルートの名前: 1 つ目は Vault（tools/e2e/vault）、2 つ目は 第二（tools/e2e/vault2: 別紙.md・資料/元.md）
const twoRoots = (second = {}) => ({
  roots: [
    { name: 'Vault', fixture: join(FIXTURES, 'vault') },
    { name: '第二', fixture: join(FIXTURES, 'vault2'), files: second },
  ],
});

// メモのメニュー（ツリーの行の右クリック）の項目を押す。sub はその下の段の項目（「ファイルを移動」の移動先など）
async function memoMenu(app, file, label, sub = null) {
  await app.rightClick(`row:memo:${file}`);
  await app.waitFor((s) => s.targets[`menu:${label}`], { message: `メニューに「${label}」` });
  await app.click(`menu:${label}`);
  if (sub) {
    // 移動先は深さの分だけ全角の空白で字下げしてある（menus.rs の memo_entries）
    const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.replace(/^menu:　*/, '') === sub && k.startsWith('menu:')), { message: `下の段に「${sub}」` });
    await app.click(key);
  }
}

describe('ルートが 2 つのとき、2 つ目のルートのメモの操作', () => {
  it('ステータスを書くと、2 つ目のルートのファイルの frontmatter に入る', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('このメモのステータス: 進行中');
      await app.waitFile(app.path('別紙.md', '第二'), (t) => /status: active/.test(t ?? ''));
      // 改行は元のファイルの形（見本は CRLF）のまま
      assert.match(app.file('別紙.md', '第二'), new RegExp(`^---\\r?\\nstatus: ${X('active', 'done')}\\r?\\n---\\r?\\n# 別紙`));
    }));

  it('同じルートの中のフォルダへ移し、1 つ目のルートへも移せる', () =>
    withApp(twoRoots(), async (app) => {
      await memoMenu(app, '第二/別紙.md', 'ファイルを移動', '資料');
      await app.waitFor((s) => s.rows.includes('memo:第二/資料/別紙.md'), { message: '一覧が「第二/資料/別紙」になる' });
      assert.ok(app.exists('資料/別紙.md', '第二'), '第二\\資料\\別紙.md が無い');
      assert.ok(!app.exists('別紙.md', '第二'), '第二\\別紙.md が残っている');
      await memoMenu(app, '第二/資料/別紙.md', 'ファイルを移動', 'Vault');
      const want = X('memo:Vault/別紙.md', 'memo:第二/別紙.md');
      await app.waitFor((s) => s.rows.includes(want), { message: `一覧が「${want}」になる` });
      assert.match(app.file('別紙.md', 'Vault'), /一行目の文/);
      assert.ok(!app.exists('資料/別紙.md', '第二'), '第二\\資料\\別紙.md が残っている');
    }));

  it('削除すると E2E のごみ箱へ移り、元に戻すと 2 つ目のルートに戻る', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('このメモを削除');
      const s = await app.waitFor((s) => s.ask || (s.notice && s.doc?.file !== '第二/別紙.md'), { message: '削除の確認か、削除のお知らせ' });
      if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
      await app.waitFor((s) => !s.ask && !s.rows.includes('memo:第二/別紙.md'), { message: '一覧から別紙が消える' });
      assert.ok(!app.exists('別紙.md', '第二'), '別紙.md が残っている');
      assert.deepEqual(app.trashed(), X(['別紙.md'], []), 'E2E のごみ箱に別紙.md が無い');
      await app.click('notice:元に戻す');
      await app.waitFor((s) => s.rows.includes('memo:第二/別紙.md'), { message: '一覧に「第二/別紙」が戻る' });
      assert.match(app.file('別紙.md', '第二'), /一行目の文/);
    }));

  it('2 つ目のルートにフォルダを作り、名前を変え、消す', () =>
    withApp(twoRoots(), async (app) => {
      await app.click('row:dir:第二');
      await app.waitFor((s) => s.focus_folder === '第二', { message: '選択中のフォルダが「第二」' });
      await app.command('新規フォルダ');
      await app.waitFor((s) => s.tree_input, { message: 'フォルダの名前の欄' });
      await app.type('新フォルダ');
      await app.key('Enter');
      await app.waitFor((s) => s.rows.includes('dir:第二/新フォルダ'), { message: '一覧に「第二/新フォルダ」' });
      assert.ok(app.exists('新フォルダ', '第二'), '第二\\新フォルダが無い');
      await app.rightClick('row:dir:第二/新フォルダ');
      await app.click('menu:名前を変更');
      await app.waitFor((s) => s.tree_input, { message: '名前を変える欄' });
      await app.key('Ctrl+A');
      await app.type('改名');
      await app.key('Enter');
      const want = X('dir:第二/改名', 'dir:第二/新フォルダ');
      await app.waitFor((s) => s.rows.includes(want), { message: `一覧が「${want}」になる` });
      assert.ok(app.exists('改名', '第二') && !app.exists('新フォルダ', '第二'), '第二の中で名前が変わっていない');
      await app.rightClick('row:dir:第二/改名');
      await app.click('menu:フォルダを削除');
      await app.answer('削除する');
      await app.waitFor((s) => !s.rows.includes('dir:第二/改名'), { message: '一覧から「第二/改名」が消える' });
      assert.ok(!app.exists('改名', '第二'), '第二\\改名が残っている');
      assert.deepEqual(app.trashed(), X(['改名'], []), 'E2E のごみ箱にフォルダが無い');
    }));

  it('履歴を開いて前の版に戻し、保存すると 2 つ目のルートのファイルが前の版になる', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      for (const n of ['一', '二']) {
        await app.setDoc(`# 別紙\n\n版その${n}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { message: `版その${n}の保存が済む` });
      }
      assert.match(app.file('別紙.md', '第二'), /版その二/);
      await app.command('このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === 'history' && s.files.history >= 2, { message: '履歴に 2 つの版が出る' });
      // 版は新しい順。先頭は「版その二」を保存する前の「版その一」
      await app.click('#hist-0');
      await app.click('#hist-restore');
      await app.waitFor((s) => s.modal === null && /版その一/.test(s.doc?.text ?? ''), { message: '本文が「版その一」に戻る' });
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc && !s.doc.dirty, { message: '戻した版の保存が済む' });
      assert.match(app.file('別紙.md', '第二'), new RegExp(X('版その一', '版その二')));
    }));

  // 開いた直後は「閉じる」にフォーカスがある（HTML の dialog の showModal は、中の最初の押せる部品へ移す。index.html 353 行）。
  //   Enter・Space は、フォーカスのあるボタンを押す。Tab で「この版に戻す」へ移る（Electron 版で確かめた）
  it('履歴の画面は、開いた直後の Enter で閉じ、Tab の後の Enter で選んだ版に戻す', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      for (const n of ['一', '二']) {
        await app.setDoc(`# 別紙\n\n版その${n}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { message: `版その${n}の保存が済む` });
      }
      await app.command('このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === 'history' && s.files.history >= 2, { message: '履歴の画面が開く' });
      await app.key('Enter');
      await app.waitFor((s) => s.modal === null && /版その二/.test(s.doc?.text ?? ''), { message: '開いた直後の Enter で、何も変えずに閉じる' });
      await app.command('このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === 'history', { message: '履歴の画面が開き直る' });
      await app.key('Tab');
      await app.key('Enter');
      await app.waitFor((s) => s.modal === null && new RegExp(X('版その一', '版その二')).test(s.doc?.text ?? ''), { message: 'Tab の後の Enter で、選んだ版（版その一）に戻す' });
    }));

  // 履歴が空でも画面を開き、空の一覧の文を出す（Electron 版の history.js 33・85 行。お知らせだけで済ませない）
  it('履歴がまだ無いメモでも、履歴の画面を開く', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('このメモの履歴（以前の版に戻す）');
      await app.waitFor((s) => s.modal === X('history', 'none') && s.files.history === 0, { message: '空の履歴の画面が開く' });
      await app.key('Escape');
      await app.waitFor((s) => s.modal === null, { message: 'Esc で閉じる' });
    }));

  it('Markdown と HTML に出力すると、保存先に 2 つ目のルートのメモの中身を書く', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('このメモを出力（.md）');
      const md = join(app.exportDir, '別紙.md');
      await app.waitFile(md, (t) => t !== null, { timeout: 15_000 });
      assert.match(app.file(md), new RegExp(X('一行目の文', '無い文')));
      await app.command('このメモを出力（HTML・画像も埋め込み）');
      const html = join(app.exportDir, '別紙.html');
      await app.waitFile(html, (t) => t !== null && t.includes('<html'), { timeout: 15_000 });
      assert.match(app.file(html), /一行目の文/);
    }));

  it('2 つ目のルートのフォルダへファイルを取り込む', () =>
    withApp(twoRoots(), async (app) => {
      app.write('../取込元/持ち込み.md', '# 持ち込み\n\n外のファイル\n');
      await app.pick([app.path('../取込元/持ち込み.md')]);
      await app.rightClick('row:dir:第二/資料');
      await app.click('menu:ここにファイルを取込');
      await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出る' });
      await app.click('#imp-apply');
      await app.waitFile(app.path('資料/持ち込み.md', '第二'), (t) => /外のファイル/.test(t ?? ''), { timeout: 15_000 });
      const want = X('memo:第二/資料/持ち込み.md', 'memo:Vault/持ち込み.md');
      await app.waitFor((s) => s.rows.includes(want), { message: `一覧に「${want}」が出る` });
    }));

  it('エクスプローラーで表示は、2 つ目のルートの実際のファイルの場所を開く（E2E では記録だけ）', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('エクスプローラーで表示');
      const shown = await waitUntil(() => app.outside().find((o) => o.kind === 'reveal'), { message: 'エクスプローラーで表示を記録しません' });
      assert.equal(shown.target.toLowerCase(), X(app.path('別紙.md', '第二'), app.path('別紙.md', 'Vault')).toLowerCase());
    }));

  it('お気に入りに足すと欄に出て、開き直しても残る', () =>
    withApp(twoRoots(), async (app) => {
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.command('このメモをお気に入りに追加');
      await app.waitFor((s) => s.sidebar?.favorites.some((f) => f.file === '第二/別紙.md'), { message: 'お気に入りの欄に別紙が出る' });
      await app.restart();
      const want = X('第二/別紙.md', 'Vault/別紙.md');
      await app.waitFor((s) => s.sidebar?.favorites.some((f) => f.file === want), { timeout: 8000, message: `開き直しても「${want}」がお気に入りに残る` });
    }));

  it('2 つ目のルートのメモの名前を変えると、1 つ目のルートのメモのリンクも書き換わる', () =>
    withApp(twoRoots(), async (app) => {
      app.write('参照.md', '# 参照\n\n[[別紙]] を見る。\n');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'Vault/参照.md'), { message: '参照のメモを読む' });
      await app.quickOpen('別紙', '第二/別紙.md');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('別紙改');
      await app.key('Ctrl+S');
      const s = await app.waitFor((s) => s.ask, { message: 'リンクを書き換えるかの確認' });
      assert.match(s.ask.message, /リンク/);
      await app.answer('リンクを書き換える');
      await app.waitFor((s) => !s.ask && s.doc?.file === '第二/別紙改.md', { message: '名前が「第二/別紙改」になる' });
      assert.ok(app.exists('別紙改.md', '第二') && !app.exists('別紙.md', '第二'), '第二の中で名前が変わっていない');
      await app.waitFile('参照.md', (t) => new RegExp(`\\[\\[${X('別紙改', '別紙')}\\]\\]`).test(t ?? ''));
    }));

  it('タグの名前を変えると、両方のルートのメモの本文が書き換わる', () =>
    withApp(twoRoots({ 'タグ付き.md': '# タグ付き\n\n本文 #旧タグ\n' }), async (app) => {
      app.write('こちら.md', '# こちら\n\n#旧タグ も付ける\n');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'Vault/こちら.md'), { message: '1 つ目のルートのメモを読む' });
      await app.command('タグの名前: #旧タグ');
      await app.waitFor((s) => s.tagrename?.dialog, { message: 'タグの名前を変える画面' });
      await app.key('Ctrl+A');
      await app.type('新タグ');
      await app.waitFor((s) => s.tagrename.dialog?.to === '新タグ', { message: '名前の欄に新タグが入る' });
      await app.click('#tr-apply');
      await app.waitFile(app.path('タグ付き.md', '第二'), (t) => new RegExp(`#${X('新タグ', '旧タグ')}`).test(t ?? ''), { timeout: 15_000 });
      await app.waitFile('こちら.md', (t) => /#新タグ/.test(t ?? ''), { timeout: 15_000 });
    }));
});
