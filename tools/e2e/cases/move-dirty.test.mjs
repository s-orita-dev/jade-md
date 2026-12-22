// （jade-rs）R110: 未保存の変更があるメモを、一覧の右クリックの「ファイルを移動」で移す。Electron 版の editor.js 290〜301 行
//   （moveMemo）は断らずに、保存してある中身のファイルを移し、未保存の変更は編集欄に残す。編集欄は新しい場所に付け替わり、
//   次に保存すると新しい場所に書く。前の jade-rs は「保存していない変更があります。保存してから移してください」と断っていた
import assert from 'node:assert/strict';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const SAVED = '# メモ\n保存した本文\n';
const DIRTY = '# メモ\n保存した本文\n未保存の追記\n';
const files = { 'メモ.md': SAVED, '別.md': '# 別\n', '箱/置き.md': '# 置き\n' };
const OLD = 'vault/メモ.md';
const NEW = 'vault/箱/メモ.md';

// ふつうのタブとして開く（Ctrl+P で開くと、仮開きのタブが入れ替わる）
async function open(app, file) {
  await app.area('core', 'open', { file });
  await app.waitFor((s) => s.doc?.file === file, { message: `「${file}」が開く` });
}

// 一覧の右クリックの「ファイルを移動」で、メモを「箱」へ移し、一覧が新しい場所になるのを待つ
async function moveToBox(app, file) {
  await app.rightClick(`row:memo:${file}`);
  await app.waitFor((s) => s.targets['menu:ファイルを移動'], { message: 'メニューに「ファイルを移動」が無い' });
  await app.click('menu:ファイルを移動');
  const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === '箱'), { message: '移動先に「箱」が無い' });
  await app.click(key);
  // 断ったときのお知らせは数秒で消えるので、待つ間に出たものを覚えておく
  let notice = null;
  try {
    await app.waitFor((s) => {
      notice = s.notice ?? notice;
      return s.memos.some((m) => m.file === NEW) && !s.memos.some((m) => m.file === OLD);
    }, { timeout: 8000 });
  } catch {
    assert.fail(`未保存のメモが箱へ移らない（お知らせ: ${notice}）`);
  }
}

// 古い場所にファイルが戻ってこない（少しの間、見続ける）
async function oldStaysGone(app) {
  await new Promise((r) => setTimeout(r, 600));
  assert.ok(!app.exists('メモ.md'), '古い場所にファイルが戻ってきた');
}

describe('（jade-rs）未保存の変更があるメモを、ファイルを移動で移す（R110）', () => {
  it('（jade-rs）断らずに保存した中身のファイルを移し、未保存の変更は編集欄に残り、保存すると新しい場所に書く', () =>
    withApp({ files }, async (app) => {
      await open(app, OLD);
      await app.setDoc(DIRTY);
      await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
      await moveToBox(app, OLD);
      // ファイルは保存した中身のまま移る
      await app.waitFile('箱/メモ.md', (t) => t === SAVED, { timeout: 5000 });
      assert.ok(!app.exists('メモ.md'), '古い場所にファイルが残った');
      // 編集欄は新しい場所に付け替わり、未保存の変更が残る
      const s = await app.waitFor((s) => s.doc?.file === NEW, { message: '編集欄が新しい場所に付け替わる' });
      assert.equal(s.doc.text, DIRTY, '未保存の変更が編集欄から消えた');
      assert.ok(s.doc.dirty, '未保存の印が消えた');
      assert.deepEqual(s.tabs.map((t) => [t.file, t.dirty]), [[NEW, true]]);
      // 保存すると新しい場所に書く
      await app.key('Ctrl+S');
      await app.waitFile('箱/メモ.md', (t) => t === DIRTY, { timeout: 5000 });
      await app.waitFor((s) => s.doc?.file === NEW && !s.doc.dirty, { message: '保存して未保存の印が消える' });
      await oldStaysGone(app);
    }));

  it('（jade-rs）移した後にタブを閉じる（Ctrl+W）と、未保存の確認が出る', () =>
    withApp({ files }, async (app) => {
      await open(app, OLD);
      await app.setDoc(DIRTY);
      await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
      await moveToBox(app, OLD);
      await app.waitFor((s) => s.doc?.file === NEW, { message: '編集欄が新しい場所に付け替わる' });
      await app.key('Ctrl+W');
      await app.waitFor((s) => s.ask, { message: '未保存の確認が出ない（黙って閉じた）' });
      await app.click('ask:キャンセル');
      const s = await app.waitFor((s) => !s.ask, { message: '確認が閉じる' });
      assert.equal(s.doc?.text, DIRTY, 'キャンセルしたのに未保存の変更が消えた');
      assert.equal(app.file('箱/メモ.md'), SAVED);
    }));

  // 同じメモは左右の両方には開かない（open.rs の activate。Electron 版と同じ）ので、操作していない側のペインのメモを移す
  it('（jade-rs）分割の、操作していない側のペインの未保存のメモを移すと、そのペインのタブが新しい場所になり、保存すると新しい場所に書く', () =>
    withApp({ files }, async (app) => {
      await open(app, 'vault/別.md');
      await open(app, OLD);
      await app.setDoc(DIRTY);
      await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.other_tabs && !s.active_left && s.doc?.file === OLD, { message: 'メモが右に分かれる' });
      await app.key('Ctrl+Alt+Left');
      await app.waitFor((s) => s.active_left && s.other_tabs?.includes(OLD), { message: '左のペインを操作する' });
      await moveToBox(app, OLD);
      const s = await app.waitFor((s) => s.other_tabs?.includes(NEW), { message: '右のペインのタブが新しい場所になる' });
      assert.deepEqual(s.other_tabs, [NEW]);
      assert.deepEqual(s.tabs.map((t) => t.file), ['vault/別.md']);
      await app.key('Ctrl+Alt+Right');
      const r = await app.waitFor((s) => !s.active_left && s.doc?.file === NEW, { message: '右のペインへ移る' });
      assert.equal(r.doc.text, DIRTY, '未保存の変更が消えた');
      assert.ok(r.doc.dirty, '未保存の印が消えた');
      await app.key('Ctrl+S');
      await app.waitFile('箱/メモ.md', (t) => t === DIRTY, { timeout: 5000 });
      await oldStaysGone(app);
    }));

  // 移した直後にアプリが落ちても、下書きは新しい場所のメモに戻る（古い場所の下書きのままだと、元のファイルが見つからない
  //   下書きとして、新しいメモに戻ってしまう）
  it('（jade-rs）移した後に落ちても、下書きが新しい場所のメモのタブとして戻る', () =>
    withApp({ files }, async (app) => {
      const drafts = () => {
        try {
          return app.appFile('ui-state.json').drafts ?? [];
        } catch {
          return []; // 書きかけ・まだ無い
        }
      };
      await open(app, OLD);
      await app.select((await app.doc()).length);
      await app.type('未保存の追記');
      await waitUntil(() => drafts().some((d) => d.file === OLD), { timeout: 8000, message: '下書きが書かれない' });
      await moveToBox(app, OLD);
      await waitUntil(() => drafts().some((d) => d.file === NEW) && !drafts().some((d) => d.file === OLD), {
        timeout: 8000,
        message: '下書きが新しい場所に付いていかない',
      });
      app.killing = true;
      app.proc.kill();
      await app.closed;
      app.killing = false;
      await app.start();
      const s = await app.waitFor((s) => s.doc?.file === NEW, { timeout: 8000, message: '新しい場所のメモのタブとして戻らない' });
      assert.match(s.doc.text, /未保存の追記/, '下書きの本文が戻らない');
      assert.ok(s.doc.dirty, '未保存として戻らない');
      assert.deepEqual(s.drafts?.orphans ?? [], [], '元のファイルが見つからない下書きとして戻った');
      assert.equal(app.file('箱/メモ.md'), SAVED, '保存していないのにファイルが変わった');
      assert.ok(!app.exists('メモ.md'), '古い場所にファイルができた');
    }));
});
