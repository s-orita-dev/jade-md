// Electron 版の test/e2e/shortcuts.test.js を書き起こしたもの。アプリ全体のショートカット（メモを探す・コマンド・タブ・分割・戻る・ヘルプ・検索・置換・新規作成）
//   「Ctrl+P: メモを名前で探して開く」と「Ctrl+N で書き始め…」は flows.test.mjs が見ている（docs/parity-e2e.tsv）。
//   Electron 版は、後のケースが前のケースの続き（開いたタブ・戻る・進むの記録）から始まるので、Ctrl+P で開くところは before で同じことをする。
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, X, waitUntil } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

describe('アプリ全体のショートカット', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'メモA.md': '# メモA\n\nAの本文\n',
        'メモB.md': '# メモB\n\nBの本文 #infra\n',
        'メモC.md': '本文 C\n\n検索する語 apple apple\n',
      },
    });
    // Electron 版の 1 件目（Ctrl+P: メモを名前で探して開く）と同じく、メモA・メモB の順に開く
    await openByPalette('メモA');
    await openByPalette('メモB');
  });
  after(() => app?.kill());

  // Ctrl+P でメモを探して開く（選んでいる候補がそのメモになってから Enter）
  async function openByPalette(title) {
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.focus === 'quick', { message: 'Ctrl+P の欄が開きません' });
    await app.type(title);
    await app.waitFor((s) => s.palette?.items[s.palette.cursor]?.t.includes(title), { message: `「${title}」が候補で選ばれません` });
    await app.key('Enter');
    await app.waitFor((s) => s.doc?.title === title, { message: `「${title}」が開きません` });
  }

  const title = async () => (await app.state()).doc?.title;

  it('Alt+← / Alt+→: 前に見ていたメモへ戻る・進む', async () => {
    await app.key('Alt+Left');
    await app.waitFor((s) => s.doc?.title === X('メモA', 'メモC'), { message: '戻れません' });
    await app.key('Alt+Right');
    await app.waitFor((s) => s.doc?.title === 'メモB', { message: '進めません' });
  });

  it('Ctrl+Tab・Ctrl+1: タブを切り替える', async () => {
    const before = await title();
    await app.key('Ctrl+Tab');
    await app.waitFor((s) => s.doc?.title !== before, { message: 'Ctrl+Tab で切り替わりません' });
    await app.key('Ctrl+1');
    await app.waitFor((s) => s.tabs[0]?.active === X(true, false), { message: 'Ctrl+1 で最初のタブになりません' });
  });

  // Electron 版は既定のメニューの Ctrl+W（ウィンドウを閉じる）を消して、タブを閉じるに割り当て直している。jade-rs は CloseTab に割り当てる
  it('Ctrl+W: タブを閉じる（ウィンドウは閉じない）', async () => {
    await openByPalette('メモC');
    const n = (await app.state()).tabs.length;
    await app.key('Ctrl+W');
    await app.waitFor((s) => s.tabs.length === X(n - 1, n + 5), { message: 'Ctrl+W でタブが閉じません' });
    assert.notEqual(await title(), 'メモC');
    assert.equal(app.exited, null, 'ウィンドウが閉じた');
  });

  it('Ctrl+Shift+P: コマンドを実行する（サイドバーの開閉）／Ctrl+Shift+B でも開閉', async () => {
    await app.command('サイドバーの開閉');
    await app.waitFor((s) => s.shortcuts.sidebar === X(false, true) && s.quick === null, { message: 'サイドバーが閉じません' });
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => s.shortcuts.sidebar === true, { message: 'サイドバーが開きません' });
  });

  it('Ctrl+\\: 画面を右に分割し、コマンドで分割を閉じる', async () => {
    await app.key('Ctrl+\\');
    await app.waitFor((s) => s.shortcuts.panes === X(2, 3), { message: '分割されません' });
    await app.command('分割を閉じる');
    await app.waitFor((s) => s.shortcuts.panes === 1, { message: '分割が閉じません' });
  });

  // 本文の位置（UTF-16）にカーソルを描く所 { x, y: 行の真ん中 }
  async function at(pos) {
    const p = await waitUntil(() => app.point(pos), { message: `位置 ${pos} の行が描かれない` });
    return { x: p.x, y: p.y + p.h / 2 };
  }

  // x1〜x2 を、高さ y でマウスでドラッグする（Electron 版の lib.js の drag と同じく 5 回に分けて動かす）
  async function drag(x1, x2, y) {
    await app.mouse('down', x1, y);
    for (let i = 1; i <= 5; i++) await app.mouse('move', x1 + ((x2 - x1) * i) / 5, y, { button: 'left' });
    await app.mouse('up', x2, y);
    await sleep(60);
  }

  // Ctrl+C（編集のコピー）を押して、クリップボードに入った文字を返す（Electron 版の copy）
  async function copy() {
    await app.setClipboard('');
    await app.key('Ctrl+C');
    await sleep(100);
    return (await app.clipboard()) ?? '';
  }

  // ヘルプのタブを閉じる（タブの × を押す）
  async function closeHelp() {
    const i = (await app.state()).tabs.findIndex((t) => t.file === 'ヘルプ');
    assert.ok(i >= 0, 'ヘルプのタブがありません');
    await app.click(`#tab-close-l-${i}`);
    await app.waitFor((s) => !s.tabs.some((t) => t.file === 'ヘルプ'), { message: 'ヘルプのタブが閉じません' });
  }

  it('ヘルプ: 文字をドラッグで選んでコピーでき（見た目どおりの文字）、Ctrl+A はヘルプの中だけを選ぶ', async () => {
    await app.key('F1');
    const s = await app.waitFor((s) => s.doc?.file === 'ヘルプ' && s.editing?.lines.length > 0, { message: 'ヘルプが開きません' });
    // 最初の見出し 2（Electron 版の .helpview .cm-h2）。画面の文字は ## を隠したもの
    const lines = s.doc.text.split('\n');
    const ix = lines.findIndex((l) => l.startsWith('## '));
    assert.ok(ix >= 0, 'ヘルプに見出し 2 がありません');
    const start = lines.slice(0, ix).join('\n').length + 1 + '## '.length;
    const h2 = lines[ix].slice(3);
    await app.area('editing', 'select_ranges', { ranges: [[0, 0]] });
    const a = await at(start);
    const b = await at(start + h2.length);
    await drag(a.x + 3, b.x - 3, a.y);
    assert.equal(await copy(), h2, '見出しをコピーできない');
    // 表の最後の行（Electron 版の .cm-table-view tr:last-child。最初の表の最後の行）
    const tableLines = s.doc.text.split('\n').map((l, i) => [l, i]).filter(([l]) => l.trimStart().startsWith('|'));
    const first = tableLines.findIndex(([, i], k) => k > 0 && i !== tableLines[k - 1][1] + 1);
    const last = tableLines[(first < 0 ? tableLines.length : first) - 1][1];
    // Electron 版の drag は、要素を画面の真ん中へ送ってから引く（scrollIntoView）。見えるまで本文を下へ送る
    const body = (await app.state()).editing.lines[0].rect;
    for (let i = 0; i < 40 && !(await app.shown(`#jade-table-row-${last}`)); i++) await app.send('scroll', { x: body[0] + 40, y: body[1] + 10, dx: 0, dy: -200 });
    const row = await app.target(`#jade-table-row-${last}`);
    await drag(row.x + 3, row.x + row.w - 3, row.y + row.h / 2);
    assert.ok((await copy()).includes('\t'), '表のセルの文字をコピーできない');
    await app.area('editing', 'select_ranges', { ranges: [[0, 0]] });
    await app.key('Ctrl+A');
    const all = await copy();
    assert.ok(all.startsWith('Jade リファレンス'), `ヘルプの先頭から選ばれていない: ${all.slice(0, 40)}`);
    assert.ok(!all.includes('メモを検索・コマンドを実行'), 'ヘルプの外（タイトルバー）まで選ばれた');
    await closeHelp();
  });

  it('F1: ヘルプをタブで開き、もう一度押しても 1 つのまま。タブを閉じると消える', async () => {
    // 前のケースが途中で落ちても、ヘルプを閉じたところから始める
    if ((await app.state()).tabs.some((t) => t.file === 'ヘルプ')) await closeHelp();
    await app.key('F1');
    await app.waitFor((s) => s.tabs.some((t) => t.file === 'ヘルプ' && t.active) && s.editing?.kinds.some((k) => k.startsWith('Heading')), { message: 'ヘルプのタブが開きません' });
    await app.key('F1');
    await app.waitFor((s) => s.tabs.filter((t) => t.file === 'ヘルプ').length === X(1, 2), { message: 'ヘルプのタブが増えました' });
    // ヘルプの中でも Ctrl+F で探せる（置換は出さない）。Esc で閉じると色付けも消える
    await app.key('Ctrl+F');
    await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開きません' });
    await app.type('Ctrl+F');
    // Electron 版は「1 / 件数」の表示を見る。jade-rs の件数の表示は、件数と今の一致の番号から作る（find_bar.rs の find_count）
    await app.waitFor((s) => s.editing?.find?.count > 0 && s.editing.find.current === 0, { message: 'ヘルプの中で探せません' });
    assert.equal(await app.shown('#find-toggle-replace'), false, '置換の欄の開閉が出ている');
    await app.key('Escape');
    await app.waitFor((s) => s.editing?.find === null, { message: '検索が閉じません' });
    await closeHelp();
  });

  it('Ctrl+Shift+F: 一覧を検索する（tag: で絞り込む）', async () => {
    await app.key('Ctrl+Shift+F');
    await app.waitFor((s) => s.focus === 'search', { message: '検索欄にフォーカスしません' });
    await app.type('tag:infra');
    const s = await app.waitFor((s) => s.search === 'tag:infra' && s.rows.length === 1, { message: 'tag: で絞り込めません' });
    const titles = s.rows.map((r) => s.memos.find((m) => `memo:${m.file}` === r)?.title);
    assert.deepEqual(titles, X(['メモB'], ['メモA']));
    // 検索の欄を空に戻す
    await app.key('Ctrl+A');
    await app.key('Backspace');
    await app.waitFor((s) => s.search === '', { message: '検索の欄が空になりません' });
  });

  it('Ctrl+F / Ctrl+H: 文書内を検索し、すべて置換する', async () => {
    await openByPalette('メモC');
    await app.key('Ctrl+F');
    await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開きません' });
    await app.type('apple');
    await app.waitFor((s) => s.editing?.find?.count === X(2, 3), { message: '一致の数が 2 になりません' });
    await app.key('Ctrl+H');
    await app.waitFor((s) => s.editing?.find?.replace, { message: '置換の欄が開きません' });
    await app.click('#replace-input');
    await app.type('pear');
    await app.click('#replace-all');
    await app.waitFor((s) => s.doc.text.includes('pear pear'), { message: '置換されません' });
    await app.key('Escape');
  });

  it(
    'Ctrl+; / Ctrl+- / Ctrl+0: 本文だけを拡大・縮小し、右下に倍率を出す（クリックで 100% に戻る）',
    async () => {
      // 本文の文字の大きさ（1 行目の 1 字目の、描いた字の高さ）と、右下の倍率の表示（出ていなければ ''）
      // 倍率を変えた直後は、行の位置が描き直しの途中のことがあるので、1 字目の所に字が描かれるまで待つ
      const look = async () => {
        const got = await waitUntil(async () => {
          const s = await app.state();
          if (!s.editing?.lines.some((l) => l.ix === 0)) return null;
          const p = await app.point(0);
          const q = await app.point(1);
          if (!p || !q) return null;
          const { glyphs } = await app.send('painted', { x: p.x + 1, y: p.y + p.h / 2 - 1, w: Math.max(1, q.x - p.x - 2), h: 2 });
          return glyphs.length > 0 ? { s, glyphs } : null;
        }, { message: '1 行目の字が描かれていない' });
        const badge = (await app.shown('#zoom-badge')) ? `${Math.round(got.s.shortcuts.zoom * 100)}%` : '';
        return { doc: got.glyphs[0].bounds[3], badge };
      };
      const base = await look();
      assert.equal(base.badge, '', '100% なのに倍率が出ている');
      await app.key('Ctrl+;');
      await app.key('Ctrl+;');
      let now = await look();
      assert.equal(now.badge, X('120%', '130%'));
      assert.ok(Math.abs(now.doc - base.doc * 1.2) < 0.5, `本文が大きくなりません（${base.doc} → ${now.doc}）`);
      await app.key('Ctrl+-', 3);
      assert.equal((await look()).badge, '90%');
      await app.key('Ctrl+0');
      assert.deepEqual(await look(), base);
      // Ctrl+ホイール（奥へ 1 目盛り回すと拡大。Windows と同じく、1 目盛りは OS の設定の行数の行の量で送る。lib の wheelAt）と、右下の表示のクリック
      const p = await app.point(0);
      await app.wheelAt(p.x + 40, p.y + p.h / 2, -1, { mods: 'Ctrl' });
      const wheel = await look();
      try {
        assert.equal(wheel.badge, '110%', `ホイールの 1 目盛りで 110% にならない（${wheel.badge}）`);
      } finally {
        await app.click('#zoom-badge');
      }
      assert.deepEqual(await look(), base);
    },
  );
});
