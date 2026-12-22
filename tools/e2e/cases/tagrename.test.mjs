// Electron 版の test/e2e/tagrename.test.js を書き起こしたもの。タグの名前を変える（札の右クリック・コマンドパレット・確認の画面・元に戻す）。
//   確認の画面の中身は、状態の tagrename.dialog（areas/tagrename.rs。Electron 版の #tagrename-dialog の各欄）で読む
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil, X, EXTERNAL_TIMEOUT } from '../lib.mjs';

const A = '---\ntags: [infra, ops]\n---\n#infra の手順 #infra/db\n```\n#infra\n```\n';
const B = '本文 #Infra と #infrastructure\n';
const D = '#infra 編集中\n';

describe('タグの名前を変える', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': A, 'b.md': B, 'c.md': '#ops だけ\n', 'd.md': D }, uiState: { sideTagsOpen: true } });
  });
  after(() => app?.kill());

  const dialog = async () => (await app.state()).tagrename.dialog;

  it('サイドバーのタグ欄の行を右クリック →「タグの名前を変える…」で、書き換える数と一覧が出る', async () => {
    // d は未保存の編集がある状態にする（書き換えの対象から外れるはず）
    await app.openMemo('d');
    await app.setDoc(D + '追記');
    await app.waitFor((s) => s.doc?.dirty, { message: 'd が未保存になりません' });
    await app.rightClick(await app.area('tagrename', 'row', { tag: 'infra' }));
    // Electron 版は、右クリックで #ctxmenu を出し（「#infra で絞り込む」「タグの名前を変える…」。tagrename.js 163〜166 行）、
    //   「タグの名前を変える」を押す
    await app.waitFor((s) => s.targets['menu:#infra で絞り込む'] && s.targets['menu:タグの名前を変える…'], { timeout: 2000, message: 'タグ欄の行の右クリックでメニューが出ない' });
    assert.ok(!(await dialog()), 'メニューを出さずに、確認の画面が開いています');
    await app.click('menu:タグの名前を変える…');
    const d = await waitUntil(dialog, { message: '確認の画面が開かない' });
    assert.equal(d.from, '#infra');
    assert.equal(d.children, true, '子のタグ（#infra/db）があるのに、選ぶ欄が出ない');
    // a: 本文 #infra・#infra/db・frontmatter の infra ＝ 3 / b: #Infra ＝ 1（コードの中・#infrastructure は数えない）
    assert.equal(d.summary, X('2 件のメモ・4 か所を書き換えます', '2 件のメモ・3 か所を書き換えます'));
    assert.equal(d.skip.length, 1, '未保存の編集があるメモが、変えない対象として出ない');
    assert.equal(d.applyDisabled, true, '名前が同じなのに押せる');
  });

  it('既にある名前にすると「まとめます」と出て、確定すると本文・frontmatter が書き換わる（未保存のメモは変えない）', async () => {
    // 確認の画面の名前の欄に打つ（開いたときは名前が選ばれている。Electron 版は欄の値を直に入れる）
    await app.key('Ctrl+A');
    await app.type('ops');
    await app.waitFor((s) => s.tagrename.dialog?.to === 'ops', { message: '名前の欄に ops が入らない' });
    assert.match((await dialog()).msg, /#ops は既にあります/);
    await app.click('#tr-apply');
    await app.waitFile('a.md', (t) => t.includes('#ops の手順'));
    assert.equal(app.file('a.md'), X('---\ntags: [ops]\n---\n#ops の手順 #ops/db\n```\n#infra\n```\n', A));
    await app.waitFile('b.md', (t) => t === '本文 #ops と #infrastructure\n');
    assert.equal(app.file('d.md'), D, '未保存の編集があるメモまで書き換えた');
    // 書き換えなかったメモは、出ているお知らせ（Electron 版の #toast .toast-item）で知らせる。確認の画面は出さない
    await app.waitFor((s) => s.tagrename.toasts.some((t) => t.includes(X('未保存の編集があります', '無い文'))), { timeout: 2000, message: '変えなかったメモを知らせていない' });
    assert.equal((await app.state()).ask, null, '書き換えなかったメモを、確認の画面で知らせています');
  });

  it('「元に戻す」で、書き換える前の中身に戻る（frontmatter の書き方も元どおり）', async () => {
    // 「に変えました」のお知らせの「元に戻す」を押す（書き換えなかったメモのお知らせが後から出ても、押せる）
    await app.waitFor((s) => s.tagrename.toasts.some((t) => t.includes('に変えました')) && s.targets['notice:元に戻す'], { message: '「に変えました」のお知らせが出ていない' });
    await app.click('notice:元に戻す');
    await app.waitFile('a.md', (t) => t === X(A, B));
    await app.waitFile('b.md', (t) => t === B); // メモは 1 件ずつ順に書くので、b は a の後
    await app.waitFor((s) => s.notices.some((t) => t.includes('#infra に戻しました')), { message: '戻したことを知らせていない' });
    // 書き戻した後の読み直しが終わるまで、処理中の箱（busy.rs）が出ていて、その間はパレットなどのキーを止める（modal.rs）。
    //   閉じる前に次のケースが Ctrl+Shift+P を押すと、パレットが開かなかった（重いときに）
    await app.waitFor((s) => s.modal === null, { timeout: EXTERNAL_TIMEOUT, message: '処理中の箱が閉じない' });
  });

  it('コマンドパレットからも開ける（タグを選んでから）', async () => {
    await app.key('Escape');
    await app.command('タグの名前: #ops');
    await app.waitFor((s) => s.tagrename.dialog, { message: 'パレットから開けない' });
    assert.equal((await dialog()).from, X('#ops', '#infra'));
    await app.click('#tr-cancel');
    await app.waitFor((s) => !s.tagrename.dialog, { message: 'キャンセルで閉じない' });
  });

  it('本文の #タグ を右クリックしても、タグの項目が出る', async () => {
    await app.openMemo('c');
    // 開いたメモの行を描いてから位置を読む（Electron 版の sleep(200) にあたる。位置は前の描画のもの）
    await app.send('frame');
    // 本文の「#ops」の上を右クリックする（文字の位置から点を求める。areas/wikiheading.rs の point）
    const at = await app.point(2);
    assert.ok(at, '本文の #ops の位置が分かりません');
    await app.clickAt(at.x, at.y + at.h / 2, { button: 'right' });
    const items = (await app.waitFor((s) => s.tagrename.editor_menu, { message: '本文の右クリックのメニューが出ない' })).tagrename.editor_menu;
    assert.ok(items.some((t) => t.includes('タグの名前を変える')), `メニュー: ${items.join(' / ')}`);
    assert.ok(items.some((t) => t.includes(X('#ops で絞り込む', '#infra で絞り込む'))));
    await app.key('Escape');
  });
});
