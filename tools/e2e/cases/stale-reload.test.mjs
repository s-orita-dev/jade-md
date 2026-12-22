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

  // 片付けを後に回しても、本当に消えたメモのタブは、続く読み直しで閉じる（直しで、閉じなくならないことの見張り）。
  //   タブが閉じるのを待つのでは、-Break で落ちない（X が無く、待ちが通るだけ）。消した後に始めた読み直しが当たり、
  //   読み直しが止むまで待ってから、タブを見る
  it('（jade-rs）読み直しの間に外でメモを消すと、続く読み直しの後に、そのタブは閉じる', async () => {
    app.write('消す.md', '消すメモ\n');
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/消す.md'), { timeout: EXTERNAL_TIMEOUT, message: '一覧に出ません' });
    await app.openMemo('消す');
    await app.waitFor((s) => s.doc?.title === '消す', { message: '開けません' });
    await addTag('d');
    await app.waitFile('消す.md', (t) => t?.includes('tags: [d]'));
    rmSync(join(app.vault, '消す.md'));
    // 消した時に始まっていた読み直しの番号。これより後の番号は、消した後に始めた読み直し（フォルダに消す.md は無い）
    const before = (await app.state()).watch.load_seq;
    const s = await app.waitFor((s) => s.watch.load_done > before && !s.watch.reloading, { timeout: EXTERNAL_TIMEOUT, message: '消した後の読み直しが終わりません' });
    assert.ok(!s.memos.some((m) => m.file === 'vault/消す.md'), '消した後の読み直しの後も、一覧に消す.md がある');
    assert.equal(s.tabs.some((t) => t.file === 'vault/消す.md'), X(false, true), '消したメモのタブが、続く読み直しの後も閉じない');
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
//   監視を止め（JADE_E2E_NO_WATCH）、読み直しはフォルダの「再読み込み」で決まった時に始め、結果を当てるのを 5 秒遅らせる
describe('（jade-rs）古い結果に、右クリックしたメモが無いとき', () => {
  const opts = { files: { 'a/消す.md': '# 消す\n', 'a/残す.md': '# 残す\n' }, env: { JADE_E2E_NO_WATCH: '1', JADE_E2E_SLOW_APPLY_MS: '5000' } };

  // 消す.md を消して、読み直しを始め、元に戻して右クリックし、古い結果（消す.md が無い）が当たるまで進める。
  //   ここから続く読み直しが当たるまで（5 秒）、メニューは描かれていない。古い結果の読み直しの番号を返す
  async function hideMenu(app) {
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
    // 古い結果が当たる。前提: その結果に消す.md が無く、メニューは描かれていない（でなければ、このケースは何も確かめていない）
    const mid = await app.waitFor((s) => s.watch.load_done >= stale, { timeout: 10000, message: '古い結果が当たりません' });
    assert.ok(!mid.rows.includes('memo:vault/a/消す.md'), '古い結果に消す.md がある（元に戻すのが、読み直しがフォルダを読むより先だった）');
    assert.ok(!mid.targets['menu:メモを削除'], '古い結果の間に、メニューが描かれている');
    return stale;
  }

  // 続く読み直し（元に戻した後に読む）が当たるまで待つ
  async function settled(app, stale) {
    const s = await app.waitFor((s) => s.watch.load_done > stale && !s.watch.reloading, { timeout: 10000, message: '続く読み直しが終わりません' });
    assert.ok(s.rows.includes('memo:vault/a/消す.md'), '元に戻したメモが一覧に戻らない');
    return s;
  }

  it('（jade-rs）消した直後に元に戻したメモの右クリックのメニューは、古い結果が当たっても閉じない', () =>
    withApp(opts, async (app) => {
      const stale = await hideMenu(app);
      // 続く読み直しが当たると、メモは一覧に戻り、メニューも出ている
      const s = await settled(app, stale);
      assert.equal(!!s.targets['menu:メモを削除'], X(true, false), '古い結果が当たったときに、右クリックのメニューが閉じた');
    }));

  // 描いていないメニューは、外を押しても閉じない（外を受ける幕も描かない）。残っていると、一覧の何も無い所の右クリックが、
  //   行の右クリックでメニューを決めた後と見て、何も出さなかった（folder_ops.rs の open_blank_menu。preview-nocover のレビュー）
  it('（jade-rs）古い結果でメニューが描かれていない間も、一覧の何も無い所の右クリックでメニューが出て、元のメニューは出直さない', () =>
    withApp(opts, async (app) => {
      const stale = await hideMenu(app);
      const [x, y, w, h] = (await app.bounds('#side-blank')).visible;
      await app.clickAt(x + w / 2, y + h - 8, { button: 'right' });
      await app.send('frame');
      const now = await app.state();
      assert.ok(now.watch.load_done === stale, '続く読み直しが、何も無い所を押す前に当たった（このケースは何も確かめていない）');
      assert.equal(!!now.targets['menu:新規メモを追加'], X(true, false), '描いていないメニューが残っていて、何も無い所の右クリックでメニューが出ない');
      const s = await settled(app, stale);
      assert.ok(!s.targets['menu:メモを削除'], '何も無い所のメニューを出した後に、元のメモのメニューも出た');
    }));

  it('（jade-rs）古い結果でメニューが描かれていない間に、ほかのメモを押したら、続く読み直しの後もメニューは出ない', () =>
    withApp(opts, async (app) => {
      const stale = await hideMenu(app);
      await app.click('row:memo:vault/a/残す.md');
      await app.send('frame');
      assert.ok((await app.state()).watch.load_done === stale, '続く読み直しが、メモを押す前に当たった（このケースは何も確かめていない）');
      const s = await settled(app, stale);
      assert.equal(!!s.targets['menu:メモを削除'], X(false, true), 'ほかを押した後に、前に右クリックしたメモのメニューが出た');
    }));

  // Esc は、右クリックのメニューを閉じるのに使うと、ほかの Esc の働きへ渡さない（ctx_menu.rs の capture_menu_escape。根の capture で
  //   先に受ける）。描いていないメニューを閉じるのに使うと、見えている物は何も変わらないのに、確認の画面の Esc（取り消し）が効かなかった
  //   （preview-nocover のレビュー）。検索の帯・コマンドパレットの Esc は、キーの割り当て（CloseFind・CloseQuick）で、GPUI は割り当てを
  //   key_down より先に動かすので、この穴には当たらない。当たるのは key_down で Esc を受ける所（確認の画面・設定の選ぶ欄・本文の右クリック）。
  //   確認の画面は、マウスを使わずに出す（押すと、描いていないメニューを閉じるので、Esc の穴を確かめられない）
  it('（jade-rs）古い結果でメニューが描かれていない間の Esc は、確認の画面を取り消す', () =>
    withApp(opts, async (app) => {
      await app.openMemo('残す', 'vault/a/残す.md');
      const stale = await hideMenu(app);
      await app.setDoc('# 残す\n保存していない\n');
      await app.command('このメモを削除');
      await app.waitFor((s) => s.ask?.buttons?.includes('削除する'), { message: '未保存の確認が出ません' });
      await app.key('Escape');
      const now = await app.state();
      assert.ok(now.watch.load_done === stale, '続く読み直しが、Esc の前に当たった（このケースは何も確かめていない）');
      assert.equal(!now.ask, X(true, false), '描いていないメニューが Esc を使い、確認の画面が取り消されない');
      if (now.ask) await app.click('ask:キャンセル').catch(() => {});
      const s = await settled(app, stale);
      assert.ok(!s.targets['menu:メモを削除'], 'Esc の後に、前に右クリックしたメモのメニューが出た');
      assert.ok(app.exists('a/残す.md'), '取り消したのに、残す.md が消えた');
    }));
});
