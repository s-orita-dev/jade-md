// （jade-rs）読み直しの結果が、その間に行った操作（名前の変更・移動・削除・作成）より古いとき（R103）。
//   読み直しは、フォルダを読んでから結果を当てるまでに間がある。その間に名前を変えると、古い結果には新しい名前が無いので、
//   新しい名前のタブを「消えた」として閉じていた（タグを付けて外した直後に、題の欄で名前を変えて保存すると起きた）。
//   E2E では、読み終えた結果を当てるのを 3 秒遅らせて（JADE_E2E_SLOW_APPLY_MS）、決まった形で起こす
import assert from 'node:assert/strict';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT, withApp } from '../lib.mjs';

describe('読み直しの結果が古いとき', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '前.md': '前のメモ\n', '名前.md': '---\ntags: [a]\n---\n名前を変える本文\n' },
      env: { JADE_E2E_SLOW_APPLY_MS: '3000' },
    });
  });
  after(() => app?.kill());

  // タイトルの下のタグ欄で、タグを 1 つ足す（書くと、裏で読み直しが始まる）
  async function addTag(name) {
    await app.click('#tag-add');
    await app.waitFor((s) => s.status.tag_input !== null, { message: 'タグの入力欄が出ません' });
    await app.type(name);
    await app.key('Enter');
  }

  it('（jade-rs）タグを足した直後に題の欄で名前を変えて保存しても、名前を変えたメモのタブは閉じない', async () => {
    await app.openMemo('前');
    await app.openMemo('名前');
    await app.waitFor((s) => s.doc?.title === '名前', { message: '開けません' });
    await addTag('b');
    await app.waitFile('名前.md', (t) => t?.includes('tags: [a, b]'));
    // 読み直し（タグを書いたときに始まった）がフォルダを読んだ後、結果を当てる前に、名前を変える
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('新しい名前');
    await app.key('Ctrl+S');
    await app.waitFor(() => app.exists('新しい名前.md'), { message: '名前が変わりません' });
    // 古い結果が当たり、続けて新しい読み直しが終わるまで待つ
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/新しい名前.md'), { timeout: EXTERNAL_TIMEOUT, message: '一覧に新しい名前が出ません' });
    const s = await app.state();
    assert.equal(s.doc?.title, X('新しい名前', 'x'), `名前を変えたメモを出していない（出しているもの: ${s.doc?.title ?? 'なし'}）`);
    assert.ok(s.tabs.some((t) => t.file === 'vault/新しい名前.md'), `名前を変えたメモのタブが閉じた: ${JSON.stringify(s.tabs.map((t) => t.file))}`);
  });

  // 同じ形の穴: 古い結果の間に作ったメモ
  it('（jade-rs）タグを足した直後に新しいメモを作って保存しても、そのタブは閉じない', async () => {
    await app.openMemo('前');
    await app.waitFor((s) => s.doc?.title === '前', { message: '開けません' });
    await addTag('c');
    await app.waitFile('前.md', (t) => t?.includes('tags: [c]'));
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.doc?.file === '' || s.doc?.title === '', { message: '新しいメモが開きません' }).catch(() => {});
    await app.type('作ったメモ');
    await app.key('Ctrl+S');
    await app.waitFor(() => app.exists('作ったメモ.md'), { message: '保存できません' });
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/作ったメモ.md'), { timeout: EXTERNAL_TIMEOUT, message: '一覧に作ったメモが出ません' });
    const s = await app.state();
    assert.equal(s.doc?.title, X('作ったメモ', 'x'), `作ったメモを出していない（出しているもの: ${s.doc?.title ?? 'なし'}）`);
    assert.ok(s.tabs.some((t) => t.file === 'vault/作ったメモ.md'), `作ったメモのタブが閉じた: ${JSON.stringify(s.tabs.map((t) => t.file))}`);
  });

  // 片付けを後に回しても、本当に消えたメモのタブは、続く読み直しで閉じる（直しで、閉じなくならないことの見張り）
  it('（jade-rs）読み直しの間に外でメモを消すと、続く読み直しの後に、そのタブは閉じる', async () => {
    app.write('消す.md', '消すメモ\n');
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/消す.md'), { timeout: EXTERNAL_TIMEOUT, message: '一覧に出ません' });
    await app.openMemo('消す');
    await app.waitFor((s) => s.doc?.title === '消す', { message: '開けません' });
    await addTag('d');
    await app.waitFile('消す.md', (t) => t?.includes('tags: [d]'));
    rmSync(join(app.vault, '消す.md'));
    await app.waitFor((s) => !s.memos.some((m) => m.file === 'vault/消す.md'), { timeout: EXTERNAL_TIMEOUT, message: '一覧から消えません' });
    await app.waitFor((s) => !s.tabs.some((t) => t.file === 'vault/消す.md'), { timeout: EXTERNAL_TIMEOUT, message: '消したメモのタブが閉じません' });
  });

  // レビューの指摘 A の見張り: 古い結果の間に、並びで前に来るメモが外で足されても、出しているメモの指し先はずれない
  //   （出しているメモは番号ではなく仮想パス（MemoRef）で持ち、使うたびに引き直す）。名前を変えた直後の「このメモを削除」は、
  //   古い名前を指すが、そのファイルはもう無いので、何も消さない
  it('（jade-rs）名前を変えた直後（古い結果の間）に、前に来るメモを外で足して「このメモを削除」しても、別のメモは消えない', async () => {
    await app.openMemo('前');
    await app.waitFor((s) => s.doc?.title === '前', { message: '開けません' });
    await addTag('e');
    await app.waitFile('前.md', (t) => t?.includes('e'));
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('後ろ');
    await app.key('Ctrl+S');
    await app.waitFor(() => app.exists('後ろ.md'), { message: '名前が変わりません' });
    app.write('あ.md', '並びで前に来るメモ\n');
    await app.command('このメモを削除');
    const s = await app.waitFor((s) => s.ask || s.notice, { timeout: 2000 }).catch(() => app.state());
    if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/あ.md'), { timeout: EXTERNAL_TIMEOUT, message: '足したメモが一覧に出ません' });
    const files = ['あ.md', '後ろ.md', '作ったメモ.md'];
    assert.deepEqual(files.filter((f) => app.exists(f)), X(files, []), '別のメモが消えた');
  });
});
// 古い結果に、右クリックで出したメニューのメモが無いとき（消した直後に「元に戻す」で戻したメモ）。
//   古い結果では、無いことを理由にした片付け（タブを閉じるなど）を後に回すのに、右クリックのメニューだけは閉じていた。
//   続く読み直しでメモは一覧に戻るのに、メニューは消えたまま（PC が混んでいるときの delete-stall の落ち。2026-12-12）。
//   監視を止め（JADE_E2E_NO_WATCH）、読み直しはフォルダの「再読み込み」で決まった時に始め、結果を当てるのを 3 秒遅らせる
describe('（jade-rs）古い結果に、右クリックしたメモが無いとき', () => {
  const opts = { files: { 'a/消す.md': '# 消す\n', 'a/残す.md': '# 残す\n' }, env: { JADE_E2E_NO_WATCH: '1', JADE_E2E_SLOW_APPLY_MS: '3000' } };

  it('（jade-rs）消した直後に元に戻したメモの右クリックのメニューは、古い結果が当たっても閉じない', () =>
    withApp(opts, async (app) => {
      await app.waitFor((s) => s.memos.length === 2, { message: 'メモが読めません' });
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '削除のお知らせが出ません' });
      // 消した後に読み直しを始める（フォルダを読むと、消す.md は無い）。結果を当てる前に、元に戻して、右クリックする
      await app.rightClick('row:dir:vault');
      await app.click('menu:再読み込み');
      const stale = (await app.waitFor((s) => s.watch.reloading, { message: '読み直しが始まりません' })).watch.load_seq;
      await app.click('notice:元に戻す');
      await app.waitFor(() => app.exists('a/消す.md'), { message: '元に戻りません' });
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.target('menu:メモを削除');
      // 古い結果が当たる。前提: その結果に消す.md が無い（無ければ、このケースは何も確かめていない）
      const mid = await app.waitFor((s) => s.watch.load_done >= stale, { timeout: 10000, message: '古い結果が当たりません' });
      assert.ok(!mid.rows.includes('memo:vault/a/消す.md'), '古い結果に消す.md がある（元に戻すのが、読み直しがフォルダを読むより先だった）');
      // 続く読み直し（元に戻した後に読む）が当たると、メモは一覧に戻り、メニューも出ている
      const s = await app.waitFor((s) => s.watch.load_done > stale && !s.watch.reloading, { timeout: 10000, message: '続く読み直しが終わりません' });
      assert.ok(s.rows.includes('memo:vault/a/消す.md'), '元に戻したメモが一覧に戻らない');
      assert.equal(!!s.targets['menu:メモを削除'], X(true, false), '古い結果が当たったときに、右クリックのメニューが閉じた');
    }));
});
