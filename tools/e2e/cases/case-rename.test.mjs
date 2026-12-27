// （jade-rs）開いているメモの名前の大文字・小文字だけが、ほかのアプリで変わったとき。
//   一覧は名前の大文字・小文字を区別しない（Windows のファイル名と同じ）が、編集欄は開いたときの名前のままで覚えていたので、
//   同じファイルの編集欄が 2 つになり、未保存の変更があるタブを押しても、もう一方（ディスクの中身）が出た。起動し直すまで、
//   打った字を見ることも保存することもできなかった
import assert from 'node:assert/strict';
import { readdirSync, renameSync, unlinkSync } from 'node:fs';
import { describe, it, X, withApp, EXTERNAL_TIMEOUT } from '../lib.mjs';

const files = { 'memo.md': 'ディスク\n', '別.md': '別の本文\n', 'sub/中.md': '中の本文\n' };
const UNSAVED = '未保存 ディスク\n';

// 外で名前を変えて、一覧が新しい名前になる（読み直しが済む）まで待つ
async function renameOutside(app, from, to, listed = to) {
  renameSync(app.path(from), app.path(to));
  await app.activate(false);
  await app.activate(true);
  await app.waitFor((s) => s.memos.some((m) => m.file === `vault/${listed}`) && !s.watch.reloading, {
    timeout: EXTERNAL_TIMEOUT,
    message: `一覧に ${listed} が出る`,
  });
}
// memo.md を開いて、未保存の字を打つ
async function typeUnsaved(app) {
  await app.openMemo('memo');
  await app.select(0);
  await app.type('未保存 ');
  await app.waitFor((s) => s.doc.dirty && s.doc.text === UNSAVED);
}
const same = (a, b) => a.toLowerCase() === b.toLowerCase();
// 今のペインにある、その名前（大文字・小文字は区別しない）のタブの番号
const tabsOf = (s, file) => s.tabs.flatMap((t, i) => (same(t.file, file) ? [i] : []));
const bodies = (app) => (app.appFile('ui-state.json').drafts ?? []).map((d) => d.body);

describe('（jade-rs）名前の大文字・小文字だけが外で変わったメモ', () => {
  it('（jade-rs）出している未保存のタブは、そのまま出ていて、新しい名前のファイルに保存できる', () =>
    withApp({ files }, async (app) => {
      await typeUnsaved(app);
      await renameOutside(app, 'memo.md', 'Memo.md');
      const s = await app.state();
      assert.equal(s.doc.text, X(UNSAVED, 'ディスク\n'));
      assert.equal(s.doc.file, 'vault/Memo.md');
      assert.equal(s.doc.title, 'Memo');
      assert.equal(tabsOf(s, 'vault/memo.md').length, 1, '同じファイルのタブが 2 つある');
      await app.key('Ctrl+S');
      await app.waitFile('Memo.md', (t) => t === UNSAVED);
      await app.waitFor((s) => !s.doc.dirty);
      assert.deepEqual(readdirSync(app.vault).filter((f) => same(f, 'memo.md')), ['Memo.md'], '名前が元に戻った');
    }));

  it('（jade-rs）出していない未保存のタブを押しても、一覧から開いても、未保存の本文が出る', () =>
    withApp({ files }, async (app) => {
      await typeUnsaved(app);
      await app.openMemo('別');
      await renameOutside(app, 'memo.md', 'Memo.md');
      assert.equal((await app.state()).doc.title, '別');
      await app.openMemo('Memo');
      assert.equal((await app.state()).doc.text, X(UNSAVED, 'ディスク\n'));
      await app.openMemo('別');
      const [i, ...more] = tabsOf(await app.state(), 'vault/memo.md');
      assert.deepEqual(more, [], '同じファイルのタブが 2 つある');
      await app.click(`#tab-l-${i}`);
      await app.waitFor((s) => s.doc.title === 'Memo');
      assert.equal((await app.state()).doc.text, UNSAVED);
    }));

  it('（jade-rs）もう一方のペインの未保存のタブも、未保存の本文のまま', () =>
    withApp({ files }, async (app) => {
      await typeUnsaved(app);
      await app.openMemo('別');
      await app.click('#tab-l-0');
      await app.waitFor((s) => s.doc.text === UNSAVED);
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.active_left === false && s.doc.text === UNSAVED);
      await app.click('#tab-l-0');
      await app.waitFor((s) => s.active_left === true && s.doc.title === '別');
      await renameOutside(app, 'memo.md', 'Memo.md');
      const s = await app.state();
      assert.deepEqual(s.other_tabs, ['vault/Memo.md']);
      assert.deepEqual(tabsOf(s, 'vault/memo.md'), []);
      await app.click('#tab-r-0');
      await app.waitFor((s) => s.active_left === false);
      assert.equal((await app.state()).doc.text, X(UNSAVED, 'ディスク\n'));
    }));

  it('（jade-rs）フォルダの名前の大文字・小文字だけが変わっても、未保存の本文が出て、保存できる', () =>
    withApp({ files }, async (app) => {
      await app.openMemo('中');
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await renameOutside(app, 'sub', 'Sub', 'Sub/中.md');
      const s = await app.state();
      assert.equal(s.doc.text, X('未保存 中の本文\n', '中の本文\n'));
      assert.equal(s.doc.file, 'vault/Sub/中.md');
      assert.equal(tabsOf(s, 'vault/sub/中.md').length, 1);
      await app.key('Ctrl+S');
      await app.waitFile('Sub/中.md', (t) => t === '未保存 中の本文\n');
    }));

  it('（jade-rs）打ち替えた題（まだ保存していない）は、外で変わった名前で上書きしない', () =>
    withApp({ files }, async (app) => {
      await app.openMemo('memo');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('新しい題');
      await app.waitFor((s) => s.doc.title === '新しい題' && s.doc.dirty);
      await renameOutside(app, 'memo.md', 'Memo.md');
      const s = await app.state();
      assert.equal(s.doc.title, X('新しい題', 'Memo'));
      assert.equal(tabsOf(s, 'vault/memo.md').length, 1);
      await app.key('Ctrl+S');
      await app.waitFor(() => app.exists('新しい題.md'), { message: '題の名前になる' });
    }));

  it('（jade-rs）起動し直しても、未保存の本文は 1 件のまま戻る', () =>
    withApp({ files }, async (app) => {
      await typeUnsaved(app);
      await renameOutside(app, 'memo.md', 'Memo.md');
      await app.close({ keep: true });
      assert.deepEqual(bodies(app), [X(UNSAVED, '')]);
      await app.start();
      await app.waitFor((s) => s.doc?.text === UNSAVED, { message: '未保存の本文が戻る' });
      const s = await app.state();
      assert.equal(tabsOf(s, 'vault/memo.md').length, 1);
      assert.equal(app.file('Memo.md'), 'ディスク\n');
    }));

  // 保存を裏で書いている間は、名前の付け替えを書き終わりまで待つ。待っている間も、同じファイルの編集欄を 2 つ作らない。
  //   書いた後のファイルの名前は、どちらの書き方でもよい（前の名前の場所へ書くと、OS が前の名前に戻すことがある）
  it('（jade-rs）保存を書いている間に外で名前が変わっても、続けて打った字が出たまま、保存も終わる', () =>
    withApp({ files, env: { JADE_E2E_SLOW_DISK_MS: '1500' } }, async (app) => {
      await typeUnsaved(app);
      await app.key('Ctrl+S');
      await app.type('続き ');
      const both = '未保存 続き ディスク\n';
      await app.waitFor((s) => s.doc.text === both && s.queue.editors.some((e) => e.writing), { message: '書いている間に打つ' });
      await renameOutside(app, 'memo.md', 'Memo.md');
      const s = await app.state();
      assert.equal(s.doc.text, X(both, 'ディスク\n'));
      assert.equal(tabsOf(s, 'vault/memo.md').length, 1, '同じファイルのタブが 2 つある');
      await app.waitFor((s) => s.queue.editors.every((e) => !e.writing) && !s.watch.reloading, { timeout: EXTERNAL_TIMEOUT, message: '書き終える' });
      await app.key('Ctrl+S');
      await app.waitFor((s) => !s.doc.dirty && s.queue.editors.every((e) => !e.writing), { timeout: EXTERNAL_TIMEOUT, message: '続きも保存できる' });
      const names = readdirSync(app.vault).filter((f) => same(f, 'memo.md'));
      assert.equal(names.length, 1);
      assert.equal(app.file(names[0]), both);
      const last = await app.waitFor((s) => !s.watch.reloading && s.memos.some((m) => m.file === s.doc.file), { timeout: EXTERNAL_TIMEOUT, message: 'タブの名前が一覧とそろう' });
      assert.equal(last.doc.text, both);
      assert.equal(tabsOf(last, 'vault/memo.md').length, 1);
    }));

  // 結果を当てるのを遅らせて、このアプリで名前を変える前に読んだ古い結果（前の名前のまま）を当てる
  it('（jade-rs）このアプリで大文字・小文字だけ変えた直後に、前の名前の古い読み直しが当たっても、打った字が出たまま', () =>
    withApp({ files, env: { JADE_E2E_SLOW_APPLY_MS: '3000' } }, async (app) => {
      await app.openMemo('memo');
      app.write('足した.md', '足した\n');
      await app.waitFor((s) => s.watch.reloading, { timeout: EXTERNAL_TIMEOUT, message: '読み直しが始まる' });
      await new Promise((r) => setTimeout(r, 500)); // フォルダを読み終えるまで（この後、当てるまで 3 秒待つ）
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('Memo');
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc.file === 'vault/Memo.md', { message: '名前が変わる' });
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.text === UNSAVED);
      const stale = await app.waitFor((s) => s.memos.some((m) => m.title === '足した'), { timeout: EXTERNAL_TIMEOUT, message: '古い結果が当たる' });
      assert.ok(stale.memos.some((m) => m.file === 'vault/memo.md'), '古い結果になっていない');
      assert.equal(stale.doc.text, X(UNSAVED, 'ディスク\n'));
      assert.equal(tabsOf(stale, 'vault/memo.md').length, 1);
      const s = await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/Memo.md'), { timeout: EXTERNAL_TIMEOUT, message: '続く読み直しが当たる' });
      assert.equal(s.doc.text, UNSAVED);
      assert.equal(s.doc.file, 'vault/Memo.md');
      assert.equal(tabsOf(s, 'vault/memo.md').length, 1);
    }));

  it('（jade-rs）外で消されたメモの未保存のタブは、大文字・小文字だけ違う名前の新しいメモを保存した後も出せる', () =>
    // 監視は止めて、読み直す時を決める（保存の前に読んだ結果が保存の後に当たると、新しいメモのタブが閉じる）
    withApp({ files, env: { JADE_E2E_NO_WATCH: '1' } }, async (app) => {
      await typeUnsaved(app);
      unlinkSync(app.path('memo.md'));
      await app.activate(false);
      await app.activate(true);
      await app.waitFor((s) => !s.memos.some((m) => m.title === 'memo') && !s.watch.reloading, { timeout: EXTERNAL_TIMEOUT, message: '一覧から消える' });
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.tabs.length === 2);
      await app.type('Memo');
      await app.key('Ctrl+S');
      await app.waitFor((s) => s.doc.title === 'Memo' && !s.doc.dirty && app.exists('Memo.md'), { message: '新しいメモを保存する' });
      await app.activate(false);
      await app.activate(true);
      await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/Memo.md') && !s.watch.reloading, { timeout: EXTERNAL_TIMEOUT, message: '新しいメモが一覧に出る' });
      assert.equal((await app.state()).doc.text, 'Memo');
      await app.click('#tab-l-0');
      await app.waitFor((s) => s.doc.text === X(UNSAVED, 'Memo'), { message: '未保存の本文が出る' });
      await app.click('#tab-l-1');
      await app.waitFor((s) => s.doc.text === 'Memo', { message: '新しいメモが出る' });
    }));
});
