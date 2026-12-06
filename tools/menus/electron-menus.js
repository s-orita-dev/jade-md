// Electron 版 Jade の右クリックメニューの中身を取り出して JSON に書く（jade-gpui のメニューと 1 項目ずつ比べるため）。
//   Electron 版の E2E の道具（test/e2e/lib.js）で、隠したウィンドウ・一時のデータフォルダ（KM_TEST_USER_DATA）で起動する。
//   使い方: node tools/menus/electron-menus.js [Electron 版のフォルダ]  → tools/menus/electron-menus.json
//   項目は文字列、区切り線は "-"、下の段は { "label": ..., "sub": [...] }
const path = require('path');
const fs = require('fs');

const jade = path.resolve(process.argv[2] || 'C:/projects/Jade');
const { App } = require(path.join(jade, 'test', 'e2e', 'lib.js'));
const out = path.join(__dirname, 'electron-menus.json');

// 開いている右クリックメニューを、項目の木にする
const dumpMenu = () => {
  const walk = (box) =>
    [...box.children].map((el) => {
      if (el.classList.contains('ctx-sep')) return '-';
      const sub = el.querySelector(':scope > .ctx-sub');
      const label = [...el.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent).join('').trim();
      return sub ? { label, sub: walk(sub) } : label;
    });
  const menu = document.getElementById('ctxmenu');
  return menu.hidden ? null : walk(menu);
};

(async () => {
  const app = await App.launch({
    files: {
      'メモA.md': '# メモA\n本文\n',
      'メモB.md': '# メモB\n本文\n',
      // メモ以外のファイル（画像はタブに開ける。PDF はビューアが無く、既定のアプリで開くだけ）
      '図.png': '',
      '資料.pdf': '',
    },
    prefs: { treeExts: 'png pdf' },
  });
  const result = {};
  const rclick = async (selector) => {
    await app.run((s) => document.querySelector(s).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 200, clientY: 60 })), selector);
    const items = await app.waitFor(dumpMenu, { message: `メニューが出ません: ${selector}` });
    await app.key('Escape');
    return items;
  };
  const pick = (label) => app.run((l) => [...document.querySelectorAll('#ctxmenu .ctx-item')].find((el) => el.textContent.includes(l)).click(), label);
  try {
    // メモを開いていない画面・タブの帯の空き所（分割していない）
    result.pane_empty = await rclick('.pane.active .empty');
    result.topbar_single = await rclick('.pane.active .topbar');
    // メモ以外のファイルの行（開いていない画像・ビューアの無い PDF）
    result.file_row_image = await rclick('#list li[data-file$="図.png"]');
    result.file_row_pdf = await rclick('#list li[data-file$="資料.pdf"]');
    // 画像のタブ（出しているので「開く」は無い）
    await app.run(() => document.querySelector('#list li[data-file$="図.png"]').click());
    await app.waitFor(() => document.querySelector('.pane.active .tab.on')?.textContent.includes('図'), { message: '画像のタブが開きません' });
    result.tab_image = await rclick('.pane.active .tab.on');
    await app.run(() => document.querySelector('.pane.active .tab.on').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 200, clientY: 60 })));
    await pick('タブを閉じる');
    // 一覧のクリックで開いた（仮開きの）タブ 1 つ
    await app.openMemo('メモA');
    result.tab_preview_single = await rclick('.pane.active .tab.on');
    // 開いたままにして、もう 1 つ開く（タブ 2 つ。右クリックするのは仮開きの方）
    await app.run(() => document.querySelector('.pane.active .tab.on').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 200, clientY: 60 })));
    await pick('開いたままにする');
    await app.openMemo('メモB');
    result.tab_preview_two = await rclick('.pane.active .tab.on');
    // 分割中（メモB を右のペインへ）
    await app.key('Ctrl+\\');
    await app.waitFor(() => document.body.classList.contains('split'), { message: '分割しません' });
    result.tab_split = await rclick('.pane.active .tab.on');
    result.topbar_split = await rclick('.pane.active .topbar');
    // 一覧のメモ
    const id = await app.memoId('メモA');
    result.memo_row = await rclick(`#list li.memo[data-id="${id}"]`);
  } finally {
    await app.close();
  }
  // フォルダ・ルート・一覧の何も無い所（メモの場面の移動先を変えないよう、サブフォルダのある別の Vault で起動する）
  const app2 = await App.launch({ files: { 'sub/メモC.md': '# メモC\n本文\n' } });
  try {
    const rclick2 = async (selector) => {
      await app2.run((s) => document.querySelector(s).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 200, clientY: 60 })), selector);
      const items = await app2.waitFor(dumpMenu, { message: `メニューが出ません: ${selector}` });
      await app2.key('Escape');
      return items;
    };
    await app2.waitFor(() => document.querySelector('#list li[data-folder="vault/sub"]'), { message: 'フォルダの行が出ません' });
    result.folder_row = await rclick2('#list li[data-folder="vault/sub"]');
    result.root_row = await rclick2('#list li[data-folder="vault"]');
    result.blank = await rclick2('#list');
  } finally {
    await app2.close();
  }
  fs.writeFileSync(out, JSON.stringify(result, null, 2) + '\n');
  console.log(out);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
