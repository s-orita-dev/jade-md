// （jade-rs）起動のときのタブの開き直し（R107）。タブは起動の 1 段目（前の控えだけの一覧）で開き直すので、控えに無いメモ
//   （この起動で作ったばかりで、控えに書く前に終わったメモ）は「無くなった」として捨てていた。分割した右のペインでは、
//   ペインごと閉じていた。1 段目に無いメモのタブは、2 段目（フォルダの読み直し）まで待って開き直す
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

describe('起動のときのタブの開き直し', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'a の本文\n', 'b.md': 'b の本文\n', 'c.md': 'c の本文\n', 'd.md': 'd の本文\n', '箱/置き.md': '箱の中\n' } });
  });
  after(() => app?.kill());

  // 新しいメモを作って保存する（本文の 1 行目が名前になる）
  async function createMemo(name) {
    await app.key('Ctrl+N');
    await app.type(name);
    await app.key('Ctrl+S');
    await app.waitFor(() => app.exists(`${name}.md`), { message: `${name}.md を保存できません` });
  }

  it('（jade-rs）分割した右のペインに、この起動で作ったメモを開いて再起動しても、右のペインとタブが戻る', async () => {
    await app.openMemo('a');
    await app.waitFor((s) => s.doc?.title === 'a', { message: 'a を開けません' });
    await app.key('Ctrl+\\');
    await app.waitFor((s) => s.other_tabs !== null, { message: '分割できません' });
    await createMemo('新');
    await app.key('Ctrl+Alt+Left');
    await app.waitFor((s) => s.active_left === true, { message: '左のペインへ移れません' });
    await app.restart();
    await app.waitFor((s) => s.ready && s.memos.some((m) => m.file === 'vault/新.md'), { message: '再起動の後に読み込みが終わりません' });
    const s = await app.waitFor((s) => s.other_tabs?.includes('vault/新.md'), { timeout: 6000 }).catch(async () => app.state());
    assert.deepEqual(s.other_tabs, X(['vault/新.md'], ['x']), `右のペインと作ったメモのタブが戻らない（左: ${JSON.stringify(s.tabs.map((t) => t.file))}）`);
  });

  it('（jade-rs）分割せずに、この起動で作ったメモを開いて再起動しても、そのタブが戻る', async () => {
    // 前のケースの続き。分割を閉じてから作る
    if ((await app.state()).other_tabs !== null) {
      await app.command('分割を閉じる');
      await app.waitFor((s) => s.other_tabs === null, { message: '分割を閉じられません' });
    }
    await createMemo('左の新');
    await app.restart();
    await app.waitFor((s) => s.ready && s.memos.some((m) => m.file === 'vault/左の新.md'), { message: '再起動の後に読み込みが終わりません' });
    const s = await app.waitFor((s) => s.tabs.some((t) => t.file === 'vault/左の新.md'), { timeout: 6000 }).catch(async () => app.state());
    assert.ok(s.tabs.some((t) => t.file === X('vault/左の新.md', 'x')), `作ったメモのタブが戻らない: ${JSON.stringify(s.tabs.map((t) => t.file))}`);
  });

  // タブを 1 つの名前で開いたまま、すぐ再起動して、そのタブが戻るか
  async function restartAndExpectTab(file) {
    await app.restart();
    await app.waitFor((s) => s.ready && s.memos.some((m) => m.file === file), { message: '再起動の後に読み込みが終わりません' });
    const s = await app.waitFor((s) => s.tabs.some((t) => t.file === file), { timeout: 6000 }).catch(async () => app.state());
    assert.ok(s.tabs.some((t) => t.file === X(file, 'x')), `タブが戻らない（${file}）: ${JSON.stringify(s.tabs.map((t) => t.file))}`);
  }

  it('（jade-rs）題の欄で名前を変えて、すぐ再起動しても、新しい名前のタブが戻る', async () => {
    await app.openMemo('c');
    await app.waitFor((s) => s.doc?.title === 'c', { message: 'c を開けません' });
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('c2');
    await app.key('Ctrl+S');
    await app.waitFor(() => app.exists('c2.md'), { message: '名前が変わりません' });
    await restartAndExpectTab('vault/c2.md');
  });

  it('（jade-rs）フォルダへ移して、すぐ再起動しても、移した先のタブが戻る', async () => {
    await app.openMemo('d');
    await app.waitFor((s) => s.doc?.title === 'd', { message: 'd を開けません' });
    await app.rightClick('row:memo:vault/d.md');
    await app.waitFor((s) => s.targets['menu:ファイルを移動'], { message: 'メニューに「ファイルを移動」が無い' });
    await app.click('menu:ファイルを移動');
    const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === '箱'), { message: '移動先に「箱」が無い' });
    await app.click(key);
    await app.waitFor(() => app.exists('箱/d.md'), { message: '移せません' });
    await restartAndExpectTab('vault/箱/d.md');
  });
});