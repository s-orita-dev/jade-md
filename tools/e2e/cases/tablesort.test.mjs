// Electron 版の test/e2e/tablesort.test.js を書き起こしたもの。表の列の値での並べ替え（editor/table_edit.rs）
//   表示中の表のセルを右クリック →「表」→「この列で並べ替え」→ 昇順 / 降順。見出し行は動かさず、Ctrl+Z 1 回で戻る。
//   コマンドパレットからも並べ替えられる
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const TBL = '| サーバー | 台数 |\n| --- | ---: |\n| web | 10 |\n| db | 2 |\n| app | 1,200 |';
const DOC = `# 台帳\n\n${TBL}\n\n最後の行\n`;
const firstCol = (doc) => doc.split('\n').filter((l) => l.startsWith('|')).slice(2).map((l) => l.split('|')[1].trim());

describe('表の列の値での並べ替え', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '台帳.md': DOC } });
    await app.openMemo('台帳');
  });
  after(() => app?.kill());

  // 本文の行の番号（0 から）と、その行の列の番号を、文字の text のセルから求める（Electron 版は文字でセルを探す）
  function cellOf(doc, text) {
    const lines = doc.split('\n');
    for (let row = 0; row < lines.length; row++) {
      if (!lines[row].startsWith('|')) continue;
      const col = lines[row].split('|').slice(1, -1).findIndex((c) => c.trim() === text);
      if (col >= 0) return { row, col };
    }
    throw new Error(`文字が「${text}」のセルがありません`);
  }

  // 表示中の表の、文字が text のセルを右クリックして、メニューの「この列で並べ替え（label…）」を押す。
  //   Electron 版のメニューは「表」→「この列で並べ替え」→「昇順」の入れ子。jade-rs の表示中の表の右クリックは、
  //   表の操作だけの平らなメニュー（editor/table_ops.rs の table_menu_items）で、「この列で並べ替え（昇順・…）」がじかに並ぶ
  async function cellMenu(text, label) {
    // カーソルを表の外へ（表を罫線付きの表示にする）
    await app.select(DOC.length);
    const { row, col } = cellOf(await app.doc(), text);
    const cell = `#jade-table-row-${row}/jade-table-cell-${col}`;
    await waitUntil(() => app.shown(cell), { message: '表が表の表示になりません' });
    await app.rightClick(cell);
    const hit = (t) => t.startsWith('この列で並べ替え') && t.includes(label);
    const s = await app.waitFor((s) => s.tablesort?.table_menu?.some(hit), { message: `メニューに「${label}」がありません` });
    await app.click(`#table-menu-${s.tablesort.table_menu.findIndex(hit)}`);
  }

  it('右クリック → この列で並べ替え（昇順）: 数として並べ、見出しは動かさない。Ctrl+Z 1 回で戻る', async () => {
    await cellMenu('10', '昇順');
    await app.waitFor((s) => s.doc?.text.includes('| db '), { message: '並べ替わりません' });
    assert.deepEqual(firstCol(await app.doc()), X(['db', 'web', 'app'], ['app', 'db', 'web']));
    assert.match(await app.doc(), /^# 台帳\n\n\| サーバー \|/, '見出し行が動いた');
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), DOC, 'Ctrl+Z 1 回で元に戻りません');
  });

  it('右クリック → この列で並べ替え（降順）', async () => {
    await cellMenu('10', '降順');
    await app.waitFor((s) => /\| app\s/.test(s.doc?.text.split('\n')[4]), { message: '降順に並べ替わりません' });
    assert.deepEqual(firstCol(await app.doc()), X(['app', 'web', 'db'], ['db', 'web', 'app']));
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), DOC);
  });

  it('コマンドパレット（カーソルが表の中）から並べ替える', async () => {
    const at = DOC.indexOf('web') + 1; // 「サーバー」の列
    await app.select(at, at);
    await app.command('この列で並べ替え（昇順）');
    await app.waitFor((s) => s.doc?.text.split('\n')[4].includes('app'), { message: 'パレットから並べ替わりません' });
    assert.deepEqual(firstCol(await app.doc()), X(['app', 'db', 'web'], ['db', 'app', 'web']));
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), DOC);
  });
});
