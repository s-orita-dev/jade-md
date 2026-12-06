// 保存を裏へ出した後に、ファイルを動かす・消す操作が、待っている書き込みを知らずに動いて、打った字を失う道（save-async の
//   1 人目のレビュー。R162 の 3）。どれも main 59a2d941（同期の保存）では起きない。ディスクの遅れは JADE_E2E_SLOW_DISK_MS。
//   直す形: Vault のファイルを書く・動かす・消す仕事を、全部 1 本の列に頼んだ順に入れ、待っている書き込みは、書く時に、
//   それより後に済んだ移動を当てて今の道を引く。ファイルを作るのは、新しいメモの最初の保存だけ
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const mds = (app) => readdirSync(app.vault).filter((f) => f.endsWith('.md')).sort();

async function renameFolder(app, from, to) {
  await app.rightClick(`row:dir:vault/${from}`);
  await app.click('menu:名前を変更');
  await app.waitFor((s) => s.tree_input, { message: '名前を変える欄' });
  await app.key('Ctrl+A');
  await app.type(to);
  await app.key('Enter');
}

describe('ファイルを動かす操作と、待っている書き込みの順', () => {
  // レビューの重要 1: メモ0 の保存の後ろで待つ 箱/置き の保存が、箱 の名前の変更の後に、古い場所に作り直していた
  it('（jade-rs）待っている保存の後にフォルダの名前を変えても、保存した本文は新しい場所に入り、古い場所は作り直されない', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n元\n', '箱/置き.md': '# 置き\n元\n' }, env: { JADE_E2E_SLOW_DISK_MS: '1500' } }, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.setDoc('# メモ0\n書いた\n', 0);
      await app.openMemo('置き', 'vault/箱/置き.md');
      await app.setDoc('# 置き\n保存した本文\n', 0);
      await app.waitFor((s) => s.doc?.dirty);
      await sleep(3000); // 下書き（画面の状態）を書き終える
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+S');
      await app.openMemo('置き', 'vault/箱/置き.md');
      await app.key('Ctrl+S');
      await renameFolder(app, '箱', '改箱');
      await app.waitFor(() => app.exists('改箱/置き.md') && app.file('改箱/置き.md') === '# 置き\n保存した本文\n', { timeout: 20000, message: '保存した本文が新しい場所に入る' });
      await sleep(3000);
      assert.ok(!app.exists('箱'), `古い場所（箱）が作り直された: ${JSON.stringify(app.exists('箱/置き.md') ? app.file('箱/置き.md') : '空')}`);
      assert.equal(app.file('メモ0.md'), '# メモ0\n書いた\n');
      const s = await app.state();
      assert.equal(s.doc?.file, 'vault/改箱/置き.md');
      assert.equal(s.doc?.text, '# 置き\n保存した本文\n', '編集欄から打った字が消えた');
      assert.ok(!(s.notice ?? '').includes('保存できませんでした'), `保存できなかったと出た: ${s.notice}`);
    }));

  // レビューの重要 2: 保存 → ステータス → 題の欄で名前の変更、で、古い名前のファイルが「ステータス + 保存する前の本文」で作り直されていた
  it('（jade-rs）保存の途中にステータスを変え、続けて題で名前を変えても、新しい名前のファイルだけに、ステータスと保存した本文が入る', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n元\n', 'メモ1.md': '# メモ1\n' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.setDoc('# メモ0\n保存した本文\n', 0);
      await app.waitFor((s) => s.doc?.dirty);
      await sleep(800);
      await app.key('Ctrl+S');
      await app.command('このメモのステータス: 完了');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('改名');
      await app.key('Ctrl+S');
      await app.waitFor(() => app.exists('改名.md') && /status: done/.test(app.file('改名.md')), { timeout: 15000, message: '新しい名前のファイルにステータスが入る' });
      await sleep(2000);
      assert.deepEqual(mds(app), ['メモ1.md', '改名.md'], '古い名前のファイルが作り直された・ファイルが 2 つに分かれた');
      assert.match(app.file('改名.md'), /保存した本文/, '新しい名前のファイルに、保存した本文が無い');
    }));

  // 細かい (a): フォルダの削除が保存と重なると、消した 箱 が空のまま作り直されていた。保存（先に頼んだ）を書いてから消す
  it('（jade-rs）保存の直後にフォルダを削除しても、消したフォルダは作り直されず、保存した本文ごとごみ箱へ移る', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n', '箱/置き.md': '# 置き\n元\n' }, env: { JADE_E2E_SLOW_DISK_MS: '1500' } }, async (app) => {
      await app.openMemo('置き', 'vault/箱/置き.md');
      await app.setDoc('# 置き\n保存した本文\n', 0);
      await app.waitFor((s) => s.doc?.dirty);
      await sleep(2500);
      await app.key('Ctrl+S');
      await app.rightClick('row:dir:vault/箱');
      await app.click('menu:フォルダを削除');
      await app.answer('削除する');
      await app.waitFor(() => app.trashed().includes('箱'), { timeout: 20000, message: 'フォルダがごみ箱へ移る' });
      await sleep(6000);
      assert.ok(!app.exists('箱'), '消したフォルダ（箱）が作り直された');
      const trashed = join(app.appData, 'jade-gpui', 'e2e-trash', '箱', '置き.md');
      assert.ok(existsSync(trashed) && readFileSync(trashed, 'utf8') === '# 置き\n保存した本文\n', 'ごみ箱へ移したフォルダに、保存した本文が無い');
    }));

  // 2 人目のレビューの重要: 保存のスレッドの仕事が panic すると、未保存のまま知らせず、タブも閉じず、窓を閉じても終わらなかった
  //   （前は画面のスレッドで書いていたので、同じ panic ならアプリが落ちた）。panic を「保存できませんでした」として返し、
  //   保存のスレッドは続ける。JADE_E2E_PANIC_SAVE は最初の 1 回の保存の仕事だけ panic する（e2e_outside::panic_once）
  it('（jade-rs）保存の仕事が panic しても、未保存のまま知らせ、次の保存は書け、タブを閉じると破棄を聞き、窓を閉じると終わる', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n元\n', 'メモ1.md': '# メモ1\n' }, env: { JADE_E2E_PANIC_SAVE: '1' }, allowPanics: true }, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.setDoc('# メモ0\n一回目\n', 0);
      await app.waitFor((s) => s.doc?.dirty);
      await app.key('Ctrl+S');
      const s = await app.waitFor((s) => (s.notice ?? '').includes('保存できませんでした'), { timeout: 10000, message: '保存できなかったお知らせが出る' });
      assert.ok(s.doc.dirty, 'panic したのに保存済みになった');
      assert.equal(app.file('メモ0.md'), '# メモ0\n元\n');
      // 保存のスレッドは続いている: 次の保存は書ける
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: '2 回目の保存は書ける' });
      assert.equal(app.file('メモ0.md'), '# メモ0\n一回目\n');
      // 打ってタブを閉じると、破棄を聞く（固まらない）
      await app.key('Ctrl+End');
      await app.type('未保存');
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.ask, { timeout: 10000, message: '破棄の確認が出る' });
      await app.click('ask:キャンセル');
      // 窓を閉じると終わる（10 秒より前に）。打った字は下書きに残る
      await sleep(1200);
      await app.close({ keep: true });
      await app.start();
      await app.openMemo('メモ0', 'vault/メモ0.md');
      const back = await app.waitFor((s) => s.doc?.file === 'vault/メモ0.md', { message: '開く' });
      assert.match(back.doc.text, /未保存/, '打った字が下書きに残っていない');
    }));

  // 細かい (b): 新しいメモを保存した直後（書いている間）に窓を閉じると、起動し直したときにそのタブが戻らなかった
  // 1 人目のレビュー（polish-perf）: 保存が終了の待ち（10 秒）を越えて遅いとき、Ctrl+S の後に打った字が、閉じて起動し直すと
  //   戻らなかった（JADE_E2E_SLOW_DISK_MS 12000）。待ちの上限を越えたら、書けていない本文は必ず下書きに残す
  for (const [what, uiState] of [['画面の状態はふつうの速さ', '0'], ['画面の状態も同じく遅い', '12000']]) {
    it(`（jade-rs）保存が終了の待ちを越えて遅くても、保存の後に打った字は、起動し直すと下書きから戻る（${what}）`, () =>
      withApp({ files: { 'メモ0.md': '# メモ0\n元\n' }, env: { JADE_E2E_SLOW_DISK_MS: '12000', JADE_E2E_SLOW_UI_STATE_MS: uiState } }, async (app) => {
        await app.openMemo('メモ0', 'vault/メモ0.md');
        await app.setDoc('# メモ0\n保存した字\n', 0);
        await app.key('Ctrl+S');
        await sleep(300);
        await app.setDoc('# メモ0\n保存した字\n後で打った字\n', 0);
        await app.close({ keep: true, timeout: 60_000 });
        // 待ちの上限で切ったことと、書けていないメモの題を記録に残す（本文は入れない）
        const log = readFileSync(join(app.appData, 'jade-gpui', 'logs', 'errors.log'), 'utf8');
        assert.match(log, /書けていないメモ: メモ0/, `記録に書けていないメモの題が無い: ${log}`);
        assert.doesNotMatch(log, /後で打った字/, '記録に本文が入った');
        await app.start();
        const s = await app.waitFor((s) => s.doc?.file === 'vault/メモ0.md', { timeout: 30000, message: '起動し直すとメモが開く' }).catch(() => app.state());
        assert.match(s.doc?.text ?? '', /後で打った字/, `保存の後に打った字が戻らない: ${JSON.stringify(s.doc?.text)}`);
      }));
  }

  it('（jade-rs）新しいメモを保存してすぐ窓を閉じても、起動し直すとそのメモのタブが戻る', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n元\n' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      await app.key('Ctrl+N');
      await app.type('新しい本文の行');
      await app.key('Ctrl+S');
      await app.close({ keep: true });
      assert.ok(app.exists('新しい本文の行.md'), '保存した新しいメモのファイルが無い');
      await app.start();
      const s = await app.waitFor((s) => s.tabs?.some((t) => t.file === 'vault/新しい本文の行.md'), { timeout: 10000, message: '起動し直すと、保存した新しいメモのタブが戻る' }).catch(async () => app.state());
      assert.ok(s.tabs?.some((t) => t.file === 'vault/新しい本文の行.md'), `タブが戻らない: ${JSON.stringify(s.tabs?.map((t) => t.file))}`);
    }));

  // 細かい (c): 書いている間に打って、元に戻して書いた本文に戻してから閉じると、起動し直したときに「未保存の編集内容を復元しました」と出ていた
  it('（jade-rs）書いている間に打って元に戻し、書いた本文に戻してから閉じると、起動し直しても下書きを戻さない', () =>
    withApp({ files: { 'メモ0.md': '# メモ0\n元\n', 'メモ1.md': '# メモ1\n' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.setDoc('# メモ0\n一つ目\n', 0);
      await app.waitFor((s) => s.doc?.dirty);
      await sleep(1200);
      await app.key('Ctrl+S');
      await app.key('Ctrl+End');
      await app.type('x');
      await app.key('Ctrl+Z');
      await app.close({ keep: true });
      assert.equal(app.file('メモ0.md'), '# メモ0\n一つ目\n');
      await app.start();
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await sleep(800);
      const s = await app.state();
      assert.ok(!s.doc?.dirty, '保存した本文なのに、未保存として戻った');
      assert.ok(!(s.notice ?? '').includes('復元'), `下書きを戻したと出た: ${s.notice}`);
    }));

  // 無作為の操作の種 33 の 769 回目（「このメモのステータス: 保留」の直後に 改名5番 を 箱 へ移した後、そのタブが無くなり、
  //   道具は 改名5番 のつもりで別のメモに打って保存し、「保存した本文がファイルに入らない」と落ちた）を縮めたもの。
  //   列がファイルを移し終えてから、画面がその移動を当てる（タブ・編集欄を新しい道に付け替える）までの間に、ステータスの書き込みが
  //   起こした読み直しが終わると、読み直しの結果には古い道のメモが無いので、「外で消えた」としてプレビューのタブを閉じた
  //   （10 回に 4 回。main 59a2d941 の同期の移動では 10 回とも残る）
  it('（jade-rs）ステータスを変えた直後に、プレビューのタブのメモを別のフォルダへ移しても、タブは新しい場所のメモとして残る', () =>
    withApp({ files: { '棚/甲.md': '# 甲\n元\n', '箱/乙.md': '# 乙\n' }, env: { JADE_E2E_SLOW_DISK_MS: '300' } }, async (app) => {
      const STATUSES = ['保留', '進行中', '完了', '中止'];
      let at = '棚';
      await app.openMemo('甲', 'vault/棚/甲.md');
      // 起きるのは 10 回に 4 回ほどなので、行き来して 8 回くり返す（直す前に 8 回とも残る見込みは 2% 未満）
      for (let i = 0; i < 8; i++) {
        const to = at === '棚' ? '箱' : '棚';
        assert.ok((await app.state()).tabs.find((t) => t.file === `vault/${at}/甲.md`)?.preview, `${i + 1} 回目: プレビューのタブで始まらない`);
        await app.command(`このメモのステータス: ${STATUSES[i % STATUSES.length]}`);
        await app.rightClick(`row:memo:vault/${at}/甲.md`);
        await app.click('menu:ファイルを移動');
        const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === to), { message: `移動先に「${to}」が無い` });
        await app.click(key);
        await app.waitFor((s) => (s.notice ?? '').includes(`移しました: vault/${to}/甲.md`), { timeout: 10000, message: `${i + 1} 回目: 移し終えない` });
        // 移した後の読み直しが終わるのを待ってから見る
        await sleep(1500);
        const s = await app.state();
        assert.deepEqual(s.tabs.map((t) => t.file), [`vault/${to}/甲.md`], `${i + 1} 回目: 移したメモのタブが無くなった（タブ ${JSON.stringify(s.tabs)}）`);
        assert.equal(s.doc?.file, `vault/${to}/甲.md`, `${i + 1} 回目: 移したメモを出していない`);
        at = to;
      }
    }));
});
