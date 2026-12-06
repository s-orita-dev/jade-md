// （jade-rs）読み直しの結果が、その間に行った操作（名前の変更・移動・削除・作成）より古いとき（R103）。
//   読み直しは、フォルダを読んでから結果を当てるまでに間がある。その間に名前を変えると、古い結果には新しい名前が無いので、
//   新しい名前のタブを「消えた」として閉じていた（タグを付けて外した直後に、題の欄で名前を変えて保存すると起きた）。
//   E2E では、読み終えた結果を当てるのを 3 秒遅らせて（JADE_E2E_SLOW_APPLY_MS）、決まった形で起こす
import assert from 'node:assert/strict';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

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