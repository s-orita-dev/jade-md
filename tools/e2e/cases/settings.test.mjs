// Electron 版の test/e2e/settings.test.js を書き起こしたもの。設定の構成・定義の一覧から作る欄と、テンプレートから新規メモ。
//   設定の画面の欄・見出し・選択肢・テーマの表の行・説明は、app/settings.rs が描くときに付ける名前（s.targets）で読む:
//   head:見出し・item:設定の名前・label:項目名・hint:説明・input:設定の名前・select:設定の名前:選んでいる名前・
//   choice:設定の名前:表示の名前・theme:キー:番号|名前|明暗|色の数|操作・theme-head:見出し・md-row:書式の色:色・
//   md-warn:書式の色:注意・md-scheme-state:文・color-field:HEX。
//   見た目を決めている値（テーマ・形・書式の色・字体）は settings.info で読む（app/e2e/areas/settings.rs）
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, it, before, after, App, known, X, waitUntil } from '../lib.mjs';

// 窓の中の大きさを変え、変わるまで待つ（lib の resize）
const resize = (app, w, h) => app.resize(w, h);

// ページの番号（#set-page-N。Page::ALL の並び）
const PAGE = { look: 0, editor: 1, memo: 2, list: 3, window: 4, info: 5 };
const PAGE_NAME = { look: '外観', editor: '本文', memo: 'メモとタブ', list: '一覧', window: 'ウィンドウ', info: '情報' };

// s.targets の枠は [左, 上, 幅, 高さ]
const box = (v) => ({ x: v[0], y: v[1], w: v[2], h: v[3] });
const targetsOf = (s, prefix) =>
  Object.entries(s.targets)
    .filter(([k]) => k.startsWith(prefix))
    .map(([k, v]) => [k, box(v)])
    .sort(([, a], [, b]) => a.y - b.y || a.x - b.x);
// 設定の本文の欄はスクロールするので、押す・測る前に、見える所まで送る（# は描いた要素、それ以外は名前を付けた所）
async function boundsOf(app, name) {
  if (name.startsWith('#')) {
    const id = name.slice(1);
    const e = (await app.elements(id)).find((e) => e.id === id || e.path.endsWith(`/${id}`));
    return e ? box(e.bounds) : null;
  }
  const v = (await app.state()).targets[name];
  return v ? box(v) : null;
}
async function reveal(app, name, scroller = '#set-body') {
  for (let i = 0; i < 60; i++) {
    // 送る欄の枠は毎回読み直す（中の欄を送ると、外の欄も一緒に送られることがある）
    const body = await app.target(scroller);
    let b = await boundsOf(app, name);
    for (let w = 0; !b && w < 50; w++) {
      await app.state();
      b = await boundsOf(app, name);
    }
    if (!b) throw new Error(`${name} がありません`);
    // 1px までのはみ出しは見えているとみる（GPUI の送れる量は枠の線の分（0.8px ほど）を引かないので、最後の行がその分だけ線に掛かる）
    if (b.y >= body.y - 1 && b.y + b.h <= body.y + body.h + 1) return b;
    const dy = b.y < body.y ? b.y - body.y - 8 : b.y + b.h - (body.y + body.h) + 8;
    // 一度に送る量は、欄の高さの半分まで（送りすぎると、外の欄まで送ってしまう）
    await app.scroll(scroller, Math.sign(dy) * Math.min(Math.abs(dy), body.h * 0.5));
  }
  throw new Error(`${name} を見える所まで送れません（${JSON.stringify([await app.target(scroller), await boundsOf(app, name), await app.target("#set-body")])}）`);
}
async function press(app, name, scroller) {
  await reveal(app, name, scroller);
  await app.click(name);
}
const namesOf = (s, prefix) => targetsOf(s, prefix).map(([k]) => k.slice(prefix.length));

async function openSettings(app) {
  const s = await app.state();
  if (!s.settings) await app.key('Ctrl+,');
  await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
}
async function page(app, pane) {
  await openSettings(app);
  await app.click(`#set-page-${PAGE[pane]}`);
  const s = await app.waitFor((s) => s.settings === PAGE_NAME[pane], { message: `${PAGE_NAME[pane]}のページになりません` });
  // 前のページで送ったスクロールを、上の端へ戻す
  await app.scroll('#set-body', -100000);
  return s.settings ? app.state() : s;
}
// 選択欄を開いて、表示の名前で選ぶ（一覧の下の方の選択肢は、一覧をホイールで送って見える所に出してから押す）
async function choose(app, key, label) {
  const s = await app.waitFor((s) => targetsOf(s, `select:${key}:`).length, { message: `選択欄 ${key} がありません` });
  await press(app, targetsOf(s, `select:${key}:`)[0][0]);
  await app.waitFor((s) => s.targets[`choice:${key}:${label}`], { message: `選択欄 ${key} に「${label}」がありません` });
  await press(app, `choice:${key}:${label}`, '#set-select-list');
  await app.waitFor((s) => s.targets[`select:${key}:${label}`], { message: `選択欄 ${key} が「${label}」になりません` });
}
// 入力欄の中を全部打ち直して Enter
async function retype(app, name, text) {
  await press(app, name);
  await app.key('Ctrl+A');
  await app.type(text);
  await app.key('Enter');
}
const prefs = (app) => app.appFile('ui-state.json')?.prefs ?? {};
const info = (app) => app.area('settings', 'info');
// 設定の画面の中で、フォーカスのある所の名前（app/settings.rs の TabStops。page:番号・theme:キー・select:名前・input:名前 など）
const focused = async (app) => (await info(app)).focused;
// フォーカスのあるボタンを Enter（Space）で押す。GPUI はキーを離したときにクリックを送る。土台の key は、押した出来事を
//   描いてから離した出来事も送る（土台の bac45d6）ので、key だけでよい。描き終わるまで待つ
async function pressKey(app, key = 'Enter') {
  await app.key(key);
  await app.send('frame');
}

describe('設定 → 一覧・メモとタブ とテンプレート', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'a.md': 'x\n',
        'tpl/議事録.md': '---\ntitle: 議事録 %date%\ntags: [meeting]\n---\n## %title%\n',
        'node_modules/n.md': 'node\n',
        'logs/x.log.md': 'log\n',
      },
    });
  });
  after(() => app?.kill());

  it(
    '読まないフォルダ・ファイル: 既定は node_modules。足すとすぐ読み直して、一覧から外れる',
    async () => {
      let s = await app.waitFor((s) => s.ready, { message: '読み込みが済みません' });
      assert.ok(!s.memos.some((m) => m.file.includes('node_modules')), 'node_modules のメモが一覧にあります');
      await page(app, 'list');
      await press(app, '#set-line-add');
      await press(app, 'input:ignore:1');
      await app.type('*.log.md');
      // 値を決める（Enter。Electron 版のケースは欄の change を送る。読み直すのは値が決まったとき。viewer の f530893）
      await app.key('Enter');
      await app.waitFor(() => prefs(app).ignore === 'node_modules\n*.log.md', { message: '除外するものに足せません' });
      await app.waitFor((s) => !s.memos.some((m) => m.title === X('x.log', 'a')), { timeout: 2000, message: '読まないファイルが一覧に残っています' });
    },
  );

  it('数値の欄は、範囲の外の値を端の値にそろえる', async () => {
    await page(app, 'memo');
    const s = await app.state();
    await retype(app, targetsOf(s, 'input:autoSaveDelay:')[0][0], '30');
    await app.waitFor((s) => s.targets[`input:autoSaveDelay:${X('10', '30')}`], { message: '範囲の外の値が端の値になりません' });
    // 設定のファイルは裏のスレッドで書く（R162）。画面が変わった直後に読むと、書く前の中身を読む（ディスクを遅くすると毎回落ちた）
    await waitUntil(() => prefs(app).autoSaveDelay === 10, { message: `ui-state.json の autoSaveDelay が 10 になりません（${prefs(app).autoSaveDelay}）` });
  });

  it('テンプレートから新規メモ: title の %date% と本文の %title% を置き換え、tags を引き継いで保存する', async () => {
    await page(app, 'memo');
    await choose(app, 'templateFolder', 'vault/tpl');
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定が閉じません' });
    await app.rightClick('row:dir:vault');
    const item = await app.target('menu:テンプレートから新規メモ');
    await app.mouse('move', item.x + item.w / 2, item.y + item.h / 2);
    await app.waitFor((s) => s.targets['menu:議事録'], { message: 'テンプレートがメニューに出ません' });
    await app.click('menu:議事録');
    const d = new Date();
    const today = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    await app.waitFor((s) => s.doc?.title === X(`議事録 ${today}`, '議事録 %date%'), { message: '題が置き換わりません' });
    await app.key('Ctrl+S');
    await app.waitFile(`議事録 ${today}.md`, (t) => t !== null);
    assert.equal(app.file(`議事録 ${today}.md`), `---\ntags: [meeting]\n---\n## 議事録 ${today}\n`);
  });
});

// ページの並び・見出し・置く欄（Electron 版の id を、jade-rs の設定の名前に置き換えた）
describe('設定画面の構成', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'x\n' } });
  });
  after(() => app?.kill());

  // 欄は「item:設定の名前」か、id（#…）か、見出しの中の欄（head:…）で探す
  const PAGES = [
    // 言語（language）は jade-rs だけの欄（docs/i18n.md）
    { pane: 'look', name: '外観', heads: ['テーマ', '書式の色', '言語', '画面'], ids: ['theme-head:', 'item:windowGlass', 'md-row:', 'item:language', 'item:uiFont', 'item:uiFontLatin', 'item:uiSize', 'item:motion', '#set-reset'] },
    {
      pane: 'editor',
      name: '本文',
      heads: ['文字', 'レイアウト', '表示'],
      ids: ['item:docFont', 'item:docFontLatin', 'item:docSize', 'item:titleSize', 'item:lineHeight', 'item:letterSpacing', 'item:pageWidth', 'item:pageFit', 'item:lineWrap', 'item:lineNumbers', 'item:alwaysShowMarks', 'item:activeLine', 'item:statusBar', 'item:formatBar', 'item:linkPreview'],
    },
    { pane: 'memo', name: 'メモとタブ', heads: ['新規メモ', 'タブと保存'], ids: ['item:newMemoFolder', 'item:newMemoTitle', 'item:templateFolder', 'item:previewTabs', 'item:autoSave', 'item:autoSaveDelay'] },
    { pane: 'list', name: '一覧', heads: ['ツリー', '隠したフォルダ'], ids: ['item:ignore', 'item:treeExts', 'item:sidePath', 'head:隠したフォルダ'] },
    { pane: 'window', name: 'ウィンドウ', heads: ['起動', '常駐', '共有モード'], ids: ['item:startup', 'item:hotkey', 'item:captureHotkey', 'item:closeAction', 'item:shareEdit'] }, // 書き留め窓の呼び出しのキー（captureHotkey）は jade-rs だけの欄
    { pane: 'info', name: '情報', heads: ['使い方', '更新', 'アプリのデータの保存先'], ids: ['#set-help', 'item:updateDir', '#settings-update-check', '#set-open-data'] },
  ];
  // そのページに出ている欄か（item: は前方一致、# は描いた要素）
  async function present(s, id) {
    if (id.startsWith('#')) return (await boundsOf(app, id)) !== null;
    return Object.keys(s.targets).some((k) => k === id || (id.endsWith(':') && k.startsWith(id)));
  }
  // ページの見出しと、置いていない欄
  async function check(p) {
    const s = await page(app, p.pane);
    const heads = namesOf(s, 'head:');
    const misplaced = [];
    for (const id of p.ids) if (!(await present(s, id))) misplaced.push(id);
    return { heads, misplaced };
  }

  it('ページは 外観・本文・メモとタブ・一覧・ウィンドウ・情報 の順に並ぶ', async () => {
    await openSettings(app);
    const nav = [];
    for (let i = 0; i < 6; i++) {
      await app.click(`#set-page-${i}`);
      nav.push((await app.waitFor((s) => s.settings && (i === 0 || s.settings !== nav[i - 1]), { message: 'ページが変わりません' })).settings);
    }
    assert.deepEqual(nav, X(PAGES.map((p) => p.name), ['本文']));
  });

  for (const page of PAGES) {
    it(
      `${page.name}: 見出しは ${page.heads.join('・')}。欄はすべてこのページにある`,
      known(
        '2.0.0 の後: 本文のページに「文字間」の欄が無い（R09。GPUI の文字の並べ方に手が要る（1〜2 日））。情報のページの Electron 版に無い見出し「このアプリについて」は、劣っていない（版を見せるだけ）',
        '本文・情報のページが Electron 版と違う',
        async () => {
          // このページを確かめる（違えば、分かっている所とは違う所で落ちる）
          const got = await check(page);
          const diff = { 本文: { misplaced: ['item:letterSpacing'] }, 情報: { heads: ['使い方', '更新', 'このアプリについて', 'アプリのデータの保存先'] } }[page.name] ?? {};
          assert.deepEqual(got.heads, diff.heads ?? page.heads, `${page.name}: 見出しが違う`);
          assert.deepEqual(got.misplaced, diff.misplaced ?? [], `${page.name}: このページに無い欄があります`);
          // Electron 版と違うページ（本文・情報）を確かめる
          const editor = await check(PAGES[1]);
          const infoPage = await check(PAGES[5]);
          assert.ok(editor.misplaced.length === 0 && infoPage.heads.join() === PAGES[5].heads.join(), '本文・情報のページが Electron 版と違う');
        },
      ),
    );
  }

  it('定義の一覧の欄は、どれもどこかのページに出ている', async () => {
    const keys = (await info(app)).keys;
    const seen = new Set();
    for (const p of PAGES) {
      const s = await page(app, p.pane);
      for (const name of namesOf(s, 'item:')) seen.add(name);
    }
    const missing = keys.filter((k) => !seen.has(k));
    assert.deepEqual(missing, X([], ['（なし）']));
    // PAGES に書いた欄の数とも合う（定義に足した欄を、PAGES にも書き足す。文字間は R09 で定義に無い）
    const want = PAGES.flatMap((p) => p.ids).filter((id) => id.startsWith('item:') && id !== 'item:letterSpacing').length;
    assert.equal(seen.size, want);
  });

  it('オン・オフの欄にも、左の列に項目名が付いている', async () => {
    const toggles = (await info(app)).toggles;
    const empty = [];
    for (const p of PAGES) {
      const s = await page(app, p.pane);
      for (const [name, row] of targetsOf(s, 'item:')) {
        const key = name.slice('item:'.length);
        if (!toggles.includes(key)) continue;
        // 行の中の項目名の欄（label:項目名）。空なら label: だけ
        const label = targetsOf(s, 'label:').find(([, b]) => b.y >= row.y - 1 && b.y + b.h <= row.y + row.h + 1);
        if (!label || label[0] === 'label:') empty.push(key);
      }
    }
    assert.ok(toggles.length > 0, 'オン・オフの欄がありません');
    assert.deepEqual(empty, X([], ['（なし）']));
  });
});

// 設定画面の並べ方（S1）: ページの切り替えは上の同じ幅の箱、テーマは表の 1 行、ほかの欄は 名前の列・操作の列・説明の列 の行
describe('設定画面の並べ方（S1）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'x\n' }, prefs: { theme: 'light' } });
    await openSettings(app);
  });
  after(() => app?.kill());

  // ページの箱: 位置・幅・現在地か・現在地の印（● の分だけ字が多い）
  async function navState() {
    const s = await app.state();
    const out = [];
    for (const [pane, i] of Object.entries(PAGE)) {
      const b = await app.target(`#set-page-${i}`);
      const mark = (await app.elements('set-page-mark')).some((e) => e.path.includes(`set-page-${i}/`));
      out.push({ pane, top: Math.round(b.y), width: Math.round(b.w), on: s.settings === PAGE_NAME[pane], mark });
    }
    return out;
  }

  it('ページの箱は横一列に同じ幅で並び、現在地の箱だけに印が付く', async () => {
    await page(app, 'look');
    const nav = await navState();
    assert.equal(new Set(nav.map((b) => b.top)).size, 1, `箱が横一列に並んでいない: ${nav.map((b) => b.top)}`);
    assert.ok(Math.max(...nav.map((b) => b.width)) - Math.min(...nav.map((b) => b.width)) <= 1, `箱の幅がそろっていない: ${nav.map((b) => b.width)}`);
    assert.deepEqual(nav.filter((b) => b.on).map((b) => b.pane), X(['look'], ['editor']));
    assert.deepEqual(nav.filter((b) => b.mark).map((b) => b.pane), ['look'], '現在地の印が、現在地の箱だけに付いていない');
  });

  it(
    '箱の上で ← → Home End を押すと、隣のページへ移り、フォーカスも移る（Tab・Enter の操作も前のまま）',
    async () => {
      // 箱を押すと、その箱にフォーカスが入る（Electron 版の button）
      await page(app, 'look');
      assert.equal(await focused(app), 'page:0', '押した箱にフォーカスが無い');
      await app.key('ArrowRight');
      await app.waitFor((s) => s.settings === '本文', { message: '→ で本文のページに移りません' });
      assert.equal(await focused(app), X('page:1', 'page:0'), 'フォーカスが箱に移らない');
      await app.key('End');
      await app.waitFor((s) => s.settings === '情報', { message: 'End で情報のページに移りません' });
      assert.equal(await focused(app), 'page:5', 'フォーカスが箱に移らない');
      await app.key('ArrowRight'); // 端からは反対の端へ回る
      await app.waitFor((s) => s.settings === '外観', { message: '端から反対の端へ回りません' });
      await app.key('ArrowLeft');
      await app.waitFor((s) => s.settings === '情報', { message: '← で戻りません' });
      await app.key('Home');
      await app.waitFor((s) => s.settings === '外観', { message: 'Home で外観に移りません' });
      // Tab で移れる（どの箱もフォーカスを受け、並びの順）。Enter で開く
      for (const n of [1, 2, 3, 4, 5]) {
        await app.key('Tab');
        assert.equal(await focused(app), `page:${n}`, `Tab で ${n + 1} 番目の箱に移らない`);
      }
      for (const n of [4, 3, 2, 1]) {
        await app.key('Shift+Tab');
        assert.equal(await focused(app), `page:${n}`, `Shift+Tab で ${n + 1} 番目の箱に戻らない`);
      }
      assert.equal((await app.state()).settings, '外観', 'Tab で動いただけでページが変わった');
      await pressKey(app, 'Enter');
      await app.waitFor((s) => s.settings === '本文', { message: 'Enter で箱のページを開きません' });
      await page(app, 'look');
    },
  );

  it(
    'テーマは表の 1 行: 番号・名前・明暗・色の見本・操作。いまのテーマの行だけ「使用中」',
    known('劣っていない: 表の見出しの最後の列が空（app/settings.rs の render_theme_rows の見出しが ""）。Electron 版の「操作」も読み上げ用で、画面には見えない（index.html 209 行の .vh。style.css 1025 行）', '見出しの「操作」が無い', async () => {
    const s = await page(app, 'look');
    const rows = targetsOf(s, 'theme:').map(([k]) => {
      const [, key, rest] = k.match(/^theme:([^:]+):(.*)$/);
      const [no, name, tone, swatch, act] = rest.split('|');
      return { key, cells: [no, name, tone, act], swatch: Number(swatch) };
    });
    // （jade-rs）Jade・Deep Jade は出さない（2026-12-01 のユーザーの決め。docs/PARITY.md）
    const keys = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa', 'ledger'];
    assert.deepEqual(rows.map((r) => r.key), keys, '表の行が、テーマの一覧と同じ並びでない');
    rows.forEach((r, i) => {
      assert.equal(r.cells[0], `TH-${String(i + 1).padStart(2, '0')}`);
      assert.match(r.cells[2], /^[明暗]$/);
      assert.equal(r.swatch, 3, `${r.key}: 色の見本が 3 色でない`);
      assert.equal(r.cells[3], r.key === X('light', 'dark') ? '使用中' : '選ぶ');
    });
    const tone = Object.fromEntries(rows.map((r) => [r.key, r.cells[2]]));
    assert.deepEqual([tone.light, tone.dark, tone.ledger, tone['solarized-osaka']], ['明', '暗', '明', '暗']);
    const head = namesOf(s, 'theme-head:')[0].split('|');
    assert.deepEqual(head, ['番号', '名前', '明暗', '見本', '操作'], '見出しの「操作」が無い');
  }),
  );

  it(
    '行のどこを押しても、「選ぶ」でも、キーボード（Enter）でも、すぐそのテーマになる。選んだ後もフォーカスは表に残る',
    async () => {
      await page(app, 'look');
      await app.click('#set-theme-1');
      await app.waitFor((s) => s.theme === 'dark', { message: '行を押してもテーマが変わりません' });
      await app.waitFor((s) => namesOf(s, 'theme:').some((n) => n.startsWith('dark:') && n.endsWith('|使用中')), { message: '押した行が使用中になりません' });
      await app.click('#set-theme-pick-2');
      await app.waitFor((s) => s.theme === 'solarized-osaka', { message: '「選ぶ」でテーマが変わりません' });
      // キーボード: 帳面の行の「選ぶ」へ Tab で移って Enter
      for (let i = 0; i < 20 && (await focused(app)) !== 'theme:ledger'; i++) await app.key('Tab');
      assert.equal(await focused(app), 'theme:ledger', 'Tab で帳面の行に移れない');
      await pressKey(app, X('Enter', 'Escape'));
      await app.waitFor((s) => s.theme === 'ledger', { timeout: 2000, message: 'Enter でテーマを選べない' });
      assert.equal(await focused(app), 'theme:ledger', '選んだ後に、フォーカスが表から外れた');
      // どの行の操作もフォーカスを受ける（Tab で行から行へ移れる）。表を描き直しても、続けて選べる
      await app.key('Shift+Tab');
      assert.equal(await focused(app), 'theme:solarized-okinawa', 'Shift+Tab で前の行に移れない');
      await pressKey(app, 'Enter');
      await app.waitFor((s) => s.theme === 'solarized-okinawa', { timeout: 2000, message: '続けて Enter で選べない' });
    },
  );

  it('形の欄はテーマの表のすぐ下。選ぶとすぐ反映し、帳面の間は選べず、標準テーマに戻すと前に選んだ形に戻る', async () => {
    // 前のケースで変えたテーマを Light に戻しておく
    await page(app, 'look');
    await app.click('#set-theme-0');
    await app.waitFor((s) => s.theme === 'light', { message: 'Light に戻りません' });
    const row = async () => {
      const s = await app.state();
      const sel = targetsOf(s, 'select:shape:')[0];
      const themeRows = targetsOf(s, 'theme:');
      const lastTheme = themeRows.at(-1)[1];
      const others = targetsOf(s, 'item:').filter(([, b]) => b.y > lastTheme.y);
      const inRow = (prefix) => targetsOf(s, prefix).find(([, b]) => b.y <= sel[1].y + sel[1].h && b.y + b.h >= sel[1].y);
      return {
        afterTable: sel[1].y > lastTheme.y && others.every(([, b]) => b.y > sel[1].y),
        name: inRow('label:')?.[0].slice('label:'.length),
        value: sel[0].slice('select:shape:'.length),
        hint: inRow('hint:')?.[0].slice('hint:'.length) ?? '',
        shape: (await info(app)).shape,
      };
    };
    const options = async () => {
      const s = await app.state();
      await press(app, targetsOf(s, 'select:shape:')[0][0]);
      const o = await app.waitFor((s) => targetsOf(s, 'choice:shape:').length, { timeout: 2000, message: '形の選択肢が出ません' }).then(
        (s) => namesOf(s, 'choice:shape:'),
        () => [],
      );
      if (o.length) await app.click(targetsOf(await app.state(), 'select:shape:')[0][0]);
      return o;
    };
    let got = await row();
    assert.deepEqual([got.afterTable, got.name, await options(), got.value, got.shape], [true, '形', ['窓枠（既定）', 'ブロック'], '窓枠（既定）', 'frame']);
    assert.match(got.hint, /枠の線の上に名前/);
    await choose(app, 'shape', 'ブロック');
    got = await row();
    assert.deepEqual([got.value, got.shape], ['ブロック', X('block', 'frame')], 'ブロックを選んでも、すぐ反映しない');
    // 設定のファイルは裏のスレッドで書く（R162）。書き終わるまで待ってから見る（ディスクを遅くすると毎回落ちた）
    await waitUntil(() => prefs(app).shape === 'block', { message: 'ui-state.json の shape が block になりません' });
    // 帳面: 選べない欄にして、帳面で固定と出す（選んでいた形は設定に残る）
    await app.click('#set-theme-4');
    await app.waitFor((s) => s.theme === 'ledger', { message: '帳面になりません' });
    got = await row();
    assert.deepEqual([got.value, got.shape], ['帳面（Ledger で固定）', 'ledger']);
    assert.deepEqual(await options(), [], '帳面の間に形を選べる');
    assert.match(got.hint, /帳面の形で固定.*ブロック/);
    // 帳面を選んだ後の中身が書かれるまで待ってから、選んでいた形が残っているかを見る（書く前に読むと、前の中身で通ってしまう）
    await waitUntil(() => prefs(app).theme === 'ledger', { message: 'ui-state.json の theme が ledger になりません' });
    assert.equal(prefs(app).shape, 'block', '帳面を選んだら、選んでいた形が消えた');
    // 標準テーマに戻すと、前に選んだ形（ブロック）に戻る
    await app.click('#set-theme-0');
    await app.waitFor((s) => s.theme === 'light', { message: 'Light に戻りません' });
    got = await row();
    assert.deepEqual([got.value, got.shape], ['ブロック', 'block']);
    await choose(app, 'shape', '窓枠（既定）');
    assert.equal((await info(app)).shape, 'frame');
  });

  it(
    '説明は同じ行の説明の列に入り、縦にそろう。狭い画面では行の下に回り、横にはみ出さない',
    known('迷う（直さない）: 狭い画面でも説明は右の列のまま、行の下に回らない（app/settings.rs の pref_row_in は横並びだけ）。横にはみ出しはせず（760px で確かめた）、説明が細い列で折り返すだけ', '狭い画面で、説明が行の下に回らない', async () => {
      const layout = async (a) => {
        const s = await a.state();
        const body = await a.target('#set-body');
        const hints = targetsOf(s, 'hint:').map(([, h]) => {
          const row = targetsOf(s, 'item:').find(([, r]) => h.y >= r.y - 1 && h.y < r.y + r.h)?.[1];
          return { left: Math.round(h.x), below: row ? h.y >= row.y + row.h - 1 : false, right: h.x + h.w };
        });
        return { hints, overflow: Math.max(0, ...hints.map((h) => h.right - (body.x + body.w))) };
      };
      for (const pane of ['look', 'editor']) {
        await page(app, pane);
        const wide = await layout(app);
        assert.ok(wide.hints.length >= 1, `${pane}: 説明のある行が無い`);
        assert.equal(new Set(wide.hints.map((h) => h.left)).size, 1, `${pane}: 説明の列が縦にそろっていない: ${wide.hints.map((h) => h.left)}`);
        assert.ok(wide.hints.every((h) => !h.below), `${pane}: 広い画面で、説明が行の下に回っている`);
        assert.ok(wide.overflow <= 0.5, `${pane}: 横にはみ出している（${wide.overflow}px）`);
      }
      // ウィンドウの最小の幅（760px）で開き直す（E2E の窓は ui-state の window を読まないので、開いてから変える）
      const narrowApp = await App.launch({ files: { 'a.md': 'x\n' }, prefs: { theme: 'light' } });
      try {
        await resize(narrowApp, 760, 480);
        for (const pane of ['look', 'editor', 'info']) {
          await page(narrowApp, pane);
          const narrow = await layout(narrowApp);
          assert.ok(narrow.hints.every((h) => h.below), `${pane}: 狭い画面で、説明が行の下に回らない`);
          assert.ok(narrow.overflow <= 0.5, `${pane}: 狭い画面で、横にはみ出している（${narrow.overflow}px）`);
        }
      } finally {
        await narrowApp.kill();
      }
    }),
  );
});

// 「表示を既定に戻す」（外観のページ）: 戻すのは外観・本文のページの設定だけ
describe('設定 → 外観 →「表示を既定に戻す」', () => {
  let app;
  const scheme = { id: 'my-1', name: '自分の配色', theme: 'light', colors: { strong: '#0000cc' } };
  before(async () => {
    app = await App.launch({
      files: { 'a.md': 'x\n' },
      prefs: {
        theme: 'light', shape: 'block', docSize: 20, lineNumbers: true, motion: false, linkPreview: 'off',
        mdColors: { light: { strong: '#0000cc' } }, mdSchemes: [scheme], mdSchemeOf: { light: 'my-1' },
        autoSave: true, ignore: 'node_modules\n*.tmp', startup: 'welcome', shareEdit: 'body',
      },
    });
  });
  after(() => app?.kill());

  it('外観・本文の設定は既定に戻り、ほかのページの設定と保存した配色は残る', async () => {
    await page(app, 'look');
    await press(app, '#set-reset');
    await app.waitFor((s) => s.theme === X('dark', 'light'), { message: 'テーマが既定に戻らない' });
    const p = await (async () => {
      let got;
      await app.waitFor(() => (got = prefs(app)).theme === undefined || got.theme === 'dark', { message: '保存した設定が変わりません' });
      return got;
    })();
    const i = await info(app);
    assert.equal(p.shape ?? 'frame', 'frame', '形が戻らない');
    assert.equal(i.shape, 'frame', '形が既定（窓枠）に戻らない');
    assert.equal(p.docSize ?? 16, 16, '本文の文字サイズが戻らない');
    assert.equal(p.lineNumbers ?? false, false, '行番号が戻らない');
    assert.equal(p.motion ?? true, true, '動きが戻らない');
    assert.equal(p.linkPreview ?? 'hover', 'hover', 'リンクのプレビューが戻らない');
    assert.deepEqual(p.mdColors?.light ?? {}, {}, '書式の色が戻らない');
    // 残るもの
    assert.deepEqual(p.mdSchemes, [scheme], '保存した配色が消えた');
    assert.equal(p.autoSave, true, '自動保存が消えた');
    assert.equal(p.ignore, 'node_modules\n*.tmp', '除外するものが消えた');
    assert.equal(p.startup, 'welcome', '最初に開くものが消えた');
    assert.equal(p.shareEdit, 'body', '共有中の編集が消えた');
  });
});

// チェックの横の文は 1 行に収め、説明は下の補足の行に分ける。字幅の広い画面のフォント（等幅）と最小の幅（760px）で確かめる
describe('設定 → オン・オフの欄の文は 1 行', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'x\n' }, prefs: { uiFont: 'mono' } });
    await resize(app, 760, 720);
  });
  after(() => app?.kill());

  // 文の行の数: 欄の高さを、1 行の高さで割る（Electron 版と同じ考え方）。1 行の高さは、同じ種類の欄のうちいちばん低いもの
  const wrappedOf = (heights) => {
    const one = Math.min(...Object.values(heights));
    return Object.entries(heights)
      .map(([id, h]) => [id, Math.round(h / one)])
      .filter(([, n]) => n > X(1, 0))
      .map(([id, n]) => `${id}: ${n} 行`);
  };

  it('どのページでも、チェックの横の文が折り返さない', async () => {
    const toggles = (await info(app)).toggles;
    const heights = {};
    for (const pane of Object.keys(PAGE)) {
      await page(app, pane);
      for (const key of [...toggles, 'windowGlass']) {
        const b = await boundsOf(app, `#${key}`);
        if (b) heights[key] = b.h;
      }
    }
    assert.ok(Object.keys(heights).length > 5, 'チェックの欄が見つかりません');
    assert.deepEqual(wrappedOf(heights), []);
  });

  // ボタンの横に長い説明があっても、ボタンの文字は折り返さない（説明の側を折り返す）
  it('どのページでも、欄の行のボタンの文字が折り返さない', async () => {
    const buttons = ['set-reset', 'md-scheme-overwrite', 'md-scheme-new', 'md-scheme-delete', 'md-reset-all', 'autoSaveDelay-set-num-minus', 'autoSaveDelay-set-num-plus', 'set-help', 'settings-update-check', 'set-open-data'];
    const heights = {};
    for (const pane of Object.keys(PAGE)) {
      await page(app, pane);
      for (const id of buttons) {
        const b = await boundsOf(app, `#${id}`);
        if (b) heights[id] = b.h;
      }
    }
    assert.ok(Object.keys(heights).length > 5, 'ボタンが見つかりません');
    assert.deepEqual(wrappedOf(heights), []);
  });
});

describe('設定 → 外観 → 書式の色', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '書式.md': '# 見出し\n\n本文の **太字** です\n' }, prefs: { theme: 'light' } });
  });
  after(() => app?.kill());

  const MD = ['mark', 'heading', 'strong', 'em', 'strike', 'code', 'link', 'quote', 'accent'];
  // 色を選ぶ（Electron 版と同じく、色の画面は使わずに色の欄の値を変える。settings.set_md_color は色の箱の当て方と同じ）
  async function pick(key, color) {
    await app.area('settings', 'set_md_color', { key, color });
    await waitUntil(async () => (await info(app)).md_override[key] === color, { message: `${key} に ${color} が入りません` });
  }
  const override = async (key) => (await info(app)).md_override[key] ?? '';
  // 本文に、その色の字が描かれているか
  const paintedIn = async (color) => (await app.painted('#pane-l')).glyphs.some((g) => g.color === `${color}ff`);
  // どのケースも、書式のメモを開き、設定の外観のページを開いた所から始める（-Case で 1 件だけ回しても通るように。
  //   前は最初のケースだけが開き、後のケースは前のケースの状態に頼っていた。tools/e2e/isolate.mjs で見つけた）
  async function ready() {
    const s = await app.state();
    if (s.doc?.title !== '書式') {
      if (s.settings) {
        await app.key('Escape');
        await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });
      }
      await app.openMemo('書式');
    }
    return page(app, 'look');
  }

  it(
    '項目ごとに、本文と同じ見た目の見本と、いまの色の入った欄が出る',
    async () => {
    await app.openMemo('書式');
    const s = await page(app, 'look');
    const rows = targetsOf(s, 'md-row:').map(([k]) => k.slice('md-row:'.length));
    assert.equal(rows.length, X(9, 8));
    assert.ok(rows.every((r) => /^[a-z]+:#[0-9a-f]{6}$/.test(r)), `色の欄の値が #rrggbb でない: ${rows}`);
    // 右端の列（配色の削除・各項目の戻す）は、縦にそろう（配色の行がはみ出さない）
    const edges = [];
    for (const id of ['#md-scheme-delete', ...MD.map((_, i) => `#md-color-reset-${i}`)]) {
      const b = await boundsOf(app, id);
      edges.push(Math.round(b.x + b.w));
    }
    assert.equal(new Set(edges).size, 1, `右端の列がそろっていない: ${edges}`);
  },
  );

  it('色を選ぶと、本文の見出し・太字にすぐ反映し、戻すとテーマの色に戻る', async () => {
    await ready();
    await pick('heading', '#cc0000');
    await pick('strong', '#0000cc');
    assert.equal(await override('heading'), X('#cc0000', '#000000'));
    assert.equal(await paintedIn('#cc0000'), true, '本文の見出しが選んだ色で描かれない');
    assert.equal(await paintedIn('#0000cc'), true, '本文の太字が選んだ色で描かれない');
    await press(app, `#md-color-reset-${MD.indexOf('heading')}`);
    await waitUntil(async () => (await override('heading')) === '', { message: '戻しても見出しの色が残る' });
    assert.equal(await paintedIn('#cc0000'), false, '戻しても本文の見出しが選んだ色のまま');
  });

  it('地色に近い色を選ぶと、注意を出す', async () => {
    await ready();
    await pick('link', '#eef8f2');
    const s = await app.waitFor((s) => namesOf(s, 'md-warn:link:').length, { message: '注意が出ません' });
    assert.match(namesOf(s, 'md-warn:link:')[0], X(/読みにくい/, /読みやすい/));
    await press(app, `#md-color-reset-${MD.indexOf('link')}`);
    await app.waitFor((s) => !namesOf(s, 'md-warn:link:').length, { message: '戻しても注意が消えません' });
  });

  it(
    '配色: 別名で保存し、戻したあと一覧から選ぶと色が入る。変えたら上書き保存できる',
    async () => {
      const state = async () => {
        const s = await app.state();
        const i = await info(app);
        return {
          selected: namesOf(s, 'select:md-scheme:')[0],
          options: i.schemes,
          hint: namesOf(s, 'md-scheme-state:')[0] ?? '',
          nameRow: namesOf(s, 'input:md-scheme-name:').length > 0,
        };
      };
      const saveAs = async (n) => {
        await press(app, '#md-scheme-new');
        const s = await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: '名前の行が出ません' });
        await retype(app, targetsOf(s, 'input:md-scheme-name:')[0][0], n);
      };
      await ready();
      // 太字だけ色を選んだ状態から始める（ファイルごと回すときは、前の項目で選んである）。名前の行は、ふだんは出さない
      await pick('strong', '#0000cc');
      assert.equal((await state()).nameRow, false);
      await saveAs('宵');
      await app.waitFor((s) => namesOf(s, 'select:md-scheme:')[0] === '宵', { message: '保存した配色を選んだ状態になりません' });
      assert.equal((await state()).nameRow, false, '保存したのに名前の行が残っている');
      // 同じ名前ではもう保存できない。Esc で名前の行だけ閉じる（設定画面は閉じない）
      await saveAs('宵');
      await app.waitFor((s) => /もうあります/.test(namesOf(s, 'md-scheme-state:')[0] ?? ''), { message: '同じ名前の注意が出ません' });
      await app.key(X('Escape', 'Ctrl+W'));
      await app.waitFor((s) => !namesOf(s, 'input:md-scheme-name:').length, { message: 'Esc で名前の行が閉じません' });
      assert.ok((await app.state()).settings, 'Esc で設定画面まで閉じた');
      // テーマの色に戻してから、一覧で選び直す
      await press(app, '#md-reset-all');
      await waitUntil(async () => (await override('strong')) === '', { message: '「すべて戻す」で色が戻りません' });
      assert.equal((await state()).selected, 'テーマの色');
      await choose(app, 'md-scheme', '宵');
      await waitUntil(async () => (await override('strong')) === '#0000cc', { message: '配色を選んでも色が入りません' });
      // 色を変えると「変更あり」になり、上書き保存で配色にも残る（上書き保存を押せるのは、状態の文に「上書き保存」が出ている間）
      await pick('heading', '#336699');
      await app.waitFor((s) => /上書き保存/.test(namesOf(s, 'md-scheme-state:')[0] ?? ''), { message: '色を変えても「上書き保存」の案内が出ません' });
      await press(app, '#md-scheme-overwrite');
      await app.waitFor((s) => !/上書き保存/.test(namesOf(s, 'md-scheme-state:')[0] ?? ''), { message: '上書き保存しても「変更あり」のまま' });
      await press(app, '#md-reset-all');
      await waitUntil(async () => (await override('heading')) === '', { message: '「すべて戻す」で色が戻りません' });
      await choose(app, 'md-scheme', '宵');
      await waitUntil(async () => (await override('heading')) === '#336699', { message: '上書き保存した色が入らない' });
      // 別の名前で保存すると、配色が増えて、新しい方を当てた状態になる
      await saveAs('宵の配色');
      await app.waitFor((s) => namesOf(s, 'select:md-scheme:')[0] === '宵の配色', { message: '新しい配色を当てた状態になりません' });
      assert.deepEqual((await state()).options, ['宵', '宵の配色']);
    },
  );

  it(
    '標準の配色: 4 つが一覧の上に並び、選ぶと色が入る。削除・上書き保存はできず、変えたら別名で保存する',
    known('劣っていない: 一覧をテーマごとの見出しに分けず、「テーマの色」・標準の 4 つ・保存した配色を 1 列に並べる（app/settings.rs。R75）。選べる配色と手数は同じ', '標準の配色がテーマごとの見出しに分かれていない', async () => {
      await page(app, 'look');
      const s0 = await app.state();
      await press(app, targetsOf(s0, 'select:md-scheme:')[0][0]);
      const s = await app.waitFor((s) => targetsOf(s, 'choice:md-scheme:').length, { message: '配色の一覧が出ません' });
      const names = namesOf(s, 'choice:md-scheme:');
      await app.click(targetsOf(s, 'select:md-scheme:')[0][0]);
      assert.ok(['若竹', '朝桜', '宵月', '翠夜'].every((n) => names.includes(n)), `標準の配色が一覧に無い: ${names}`);
      assert.ok(names.some((n) => n.startsWith('Light')), '標準の配色がテーマごとの見出しに分かれていない');
    }),
  );

  it('配色: 削除すると一覧から消え、今のテーマの色はそのまま残る', async () => {
    // 前の 2 件は途中で落ちるので、ここで使う配色（宵・宵の配色。見出しは #336699）を作っておく
    await page(app, 'look');
    const ensure = async (name, colors) => {
      if ((await info(app)).schemes.includes(name)) return;
      for (const [k, c] of Object.entries(colors)) await pick(k, c);
      await press(app, '#md-scheme-new');
      const s = await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: '名前の行が出ません' });
      await retype(app, targetsOf(s, 'input:md-scheme-name:')[0][0], name);
      await waitUntil(async () => (await info(app)).schemes.includes(name), { message: `配色 ${name} を保存できません` });
    };
    await ensure('宵', { strong: '#0000cc', heading: '#336699' });
    await ensure('宵の配色', { strong: '#0000cc', heading: '#336699' });
    await app.waitFor((s) => namesOf(s, 'select:md-scheme:')[0] === '宵の配色', { message: '宵の配色を当てた状態になりません' });
    await press(app, '#md-scheme-delete');
    await app.waitFor((s) => s.ask, { message: '削除の確認が出ません' });
    await app.answer('削除');
    await waitUntil(async () => !(await info(app)).schemes.includes('宵の配色'), { message: '配色が一覧から消えません' });
    const left = (await info(app)).schemes;
    assert.ok(left.includes('宵') && !left.includes(X('宵の配色', '宵')), `残った配色: ${left}`);
    assert.equal(await override('heading'), '#336699');
    // 次の項目のため、見出しはテーマの色に戻しておく（太字の色は残す）
    await press(app, `#md-color-reset-${MD.indexOf('heading')}`);
  });

  it('色はテーマごとに覚え、ほかのテーマにすると外れる。再起動しても残る', async () => {
    await ready();
    // Jade のテーマで、太字の色を選んだ状態から始める（ファイルごと回すときは、前の項目で選んである）
    await pick('strong', '#0000cc');
    await app.click('#set-theme-1');
    await app.waitFor((s) => s.theme === 'dark', { message: 'Dark になりません' });
    assert.equal(await override('strong'), X('', '#0000cc'), 'ほかのテーマにも色が付いた');
    await app.click('#set-theme-0');
    await app.waitFor((s) => s.theme === 'light', { message: 'Light に戻りません' });
    assert.equal(await override('strong'), '#0000cc');
    await app.key('Escape');
    await app.restart();
    assert.equal(await override('strong'), '#0000cc', '再起動したら色が消えた');
  });
});

// 字体の選択肢の一覧は、PC に入っている字体だけを並べる（Electron 版の prefs.js の initPrefs と同じ）。字体の名前を決め打ちで
//   選ぶと、その字体の無い PC で落ちる（前の 0xProto の件）。等幅の選択肢を、アプリの定義（pref_items.rs の FONT_GROUPS の「等幅」の組）
//   から読み、アプリが一覧に出している物のうち、並びの頭の物を選ぶ
const MONO_CHOICES = (() => {
  const src = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..', 'apps', 'jade-gpui', 'src', 'pref_items.rs'), 'utf8');
  const start = src.indexOf('"等幅（');
  const end = src.indexOf('\n    ),', start);
  //   日本語の名前は、訳の印 n_(…) で包んである（docs/i18n.md）
  return [...src.slice(start, end).matchAll(/f\("[^"]+", (?:n_\()?"([^"]+)"\)?, &\["([^"]+)"[^\]]*\], O\)/g)].map((m) => ({ label: m[1], name: m[2] }));
})();
// PC に入っている字体の名前（settings.info の installed_fonts。字体の一覧の欄はスクロールするので、見えている選択肢では決めない）
const installedFonts = async (app) => (await info(app)).installed_fonts;
// PC に入っている、等幅の選択肢の頭の物（{ label, name }）
async function installedMono(app) {
  const fonts = await installedFonts(app);
  assert.ok(MONO_CHOICES.length > 3, 'pref_items.rs の等幅の選択肢が読めない');
  const mono = MONO_CHOICES.find((c) => fonts.includes(c.name));
  assert.ok(mono, `PC に等幅の字体がひとつも無い（選択肢 ${MONO_CHOICES.map((c) => c.name).join('・')}）`);
  return mono;
}
// 正規表現の中に字体の名前をそのまま入れる（名前の中の記号を、記号として扱わない）
const esc = (t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

describe('設定 → フォントの日本語と英字', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'English と 日本語\n' }, prefs: { docFont: 'meiryo' } });
  });
  after(() => app?.kill());

  it('英字を選ぶと「英字のフォント, 日本語のフォント」の順に並べ、外すと日本語のフォントだけに戻る', async () => {
    let s = await page(app, 'editor');
    assert.equal(namesOf(s, 'select:docFontLatin:')[0], '日本語と同じフォント', '英字の既定が「日本語と同じフォント」でない');
    assert.match((await info(app)).font_doc.join(', '), /^Meiryo/);
    // Electron 版のケースは Consolas。PC に入っている等幅の頭の物を選ぶ（字体の並びは名前で作るので、どれでも同じ形になる）
    const mono = await installedMono(app);
    await choose(app, 'docFontLatin', mono.label);
    assert.match((await info(app)).font_doc.join(', '), X(new RegExp(`^${esc(mono.name)}, Meiryo`), new RegExp(`^Meiryo, ${esc(mono.name)}`)));
    // 日本語を「テーマに合わせる」にしても、英字はそのまま。日本語はテーマの既定（ゴシック体）
    await choose(app, 'docFont', 'テーマに合わせる');
    assert.match((await info(app)).font_doc.join(', '), new RegExp(`^${esc(mono.name)}, Yu Gothic UI`));
    await choose(app, 'docFontLatin', '日本語と同じフォント');
    assert.match((await info(app)).font_doc.join(', '), /^Yu Gothic UI/);
  });

  it('画面のフォントも分けて選べ、再起動しても残る', async () => {
    await page(app, 'look');
    const mono = await installedMono(app);
    await choose(app, 'uiFontLatin', mono.label);
    assert.match((await info(app)).font_ui.join(', '), X(new RegExp(`^${esc(mono.name)}, `), /^Yu Gothic UI/));
    await app.key('Escape');
    await app.restart();
    assert.match((await info(app)).font_ui.join(', '), new RegExp(`^${esc(mono.name)}, `), '再起動したら英字のフォントが外れた');
  });
});

// ユーザーが使っている組（日本語 Noto Sans JP・英字 0xProto）。どちらも Windows に元から入っている字体ではないので、
//   入っていない PC では飛ばす（設定の一覧は PC に入っている字体だけを並べる。Electron 版の prefs.js の initPrefs と同じ）
describe('設定 → フォント（Noto Sans JP と 0xProto）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'English と 日本語\n' } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  it('（jade-rs）入っていれば一覧に出て選べ、本文の英字は 0xProto・日本語は Noto Sans JP で描く', async (t) => {
    await page(app, 'editor');
    // 入っているかは、PC の字体の一覧で見る（字体の一覧の欄はスクロールするので、見えている選択肢では決めない）
    const fonts = await installedFonts(app);
    const has0x = fonts.includes('0xProto');
    const hasNoto = fonts.includes('Noto Sans JP');
    if (!has0x || !hasNoto) {
      // 飛ばしたことは、回しの結果の「飛ばし」の数と、この理由に出る
      t.skip(`この PC に ${[!has0x && '0xProto', !hasNoto && 'Noto Sans JP'].filter(Boolean).join('・')} が入っていない`);
      return;
    }
    await choose(app, 'docFont', 'Noto Sans JP');
    await choose(app, 'docFontLatin', '0xProto');
    assert.match((await info(app)).font_doc.join(', '), X(/^0xProto, Noto Sans JP/, /^Noto Sans JP, 0xProto/));
    // 効く: 本文の欄に描いた字の書体。英字は 0xProto、日本語は 0xProto に無いので後ろの Noto Sans JP で描く
    //   （描いた字の記録には字そのものが無いので、欄の中の書体の組で見る。選ぶ前はどちらも出ない）
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });
    await app.send('frame');
    const families = new Set((await app.painted('#main')).glyphs.filter((g) => g.font).map((g) => g.font.family));
    assert.ok(families.has('0xProto'), `本文の英字が 0xProto で描かれない（${[...families].join(', ')}）`);
    assert.ok(families.has('Noto Sans JP'), `本文の日本語が Noto Sans JP で描かれない（${[...families].join(', ')}）`);
  });
});

// jade-rs で足したケース（Electron 版の E2E には無い。表 docs/parity-e2e.tsv には行を足さない）。
//   書き起こしの途中で見つけた jade-rs だけの不具合を、落ちると分かっている印つきで残す
describe('設定（jade-rs で足したケース）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'English と 日本語\n' }, prefs: { theme: 'light' } });
  });
  after(() => app?.kill());

  it('（jade-rs）ウィンドウのページの長い説明は ⓘ にしまい、行の高さがそろう（Electron 版の prefs.js の tip。D29）', async () => {
    // Electron 版は、最初に開くもの・呼び出しのキー・× を押したとき・共有中の編集の説明を、項目名の横の ⓘ の吹き出しに出す。
    //   右の列に常に出すと、長い説明の行（共有中の編集など）だけが 3 倍の高さになる
    const s = await page(app, 'window');
    const rows = targetsOf(s, 'item:').map(([k, b]) => [k.slice(5), b.h]);
    const low = Math.min(...rows.map(([, h]) => h));
    const tall = rows.filter(([, h]) => h > X(low * 1.5, low * 4));
    assert.deepEqual(tall, [], `ほかの行より高い行がある（いちばん低い行は ${low}px）`);
  });

  it('（jade-rs）書式の色の「リスト・タグ」の見本は、記号と #タグ だけがその色で、項目の字は本文の色（mdcolors.js の sample。D26）', async () => {
    const s = await page(app, 'look');
    const [name] = targetsOf(s, 'md-row:accent:')[0];
    await reveal(app, name);
    const shown = name.slice(name.lastIndexOf(':') + 1);
    // 見本の字（行の中の字のうち、項目名の列の「リスト・タグ」と右端の「戻す」を除くため、選んだ色の字だけを数える）
    const glyphs = (await app.painted(name)).glyphs.filter((g) => g.font);
    const colored = glyphs.filter((g) => g.color.slice(0, 7) === shown);
    // 色を付けるのは「•」と「#タグ」の 4 字（項目の「リストの項目」6 字は本文の色）
    assert.equal(colored.length, X(4, 10), `その色で描いた字が 4 字でない（${colored.length}）`);
  });

  // 英字のフォントの選択欄を開き、一覧の枠と、一覧の上の端から Consolas までの距離を返す
  async function openLatin() {
    const s = await page(app, 'editor');
    await press(app, targetsOf(s, 'select:docFontLatin:')[0][0]);
    await app.waitFor((s) => s.targets['choice:docFontLatin:Consolas'], { message: '英字のフォントの一覧が開きません' });
    return measure();
  }
  async function measure() {
    const list = await app.target('#set-select-list');
    const consolas = box((await app.state()).targets['choice:docFontLatin:Consolas']);
    return { list, offset: consolas.y - list.y };
  }
  async function closeList() {
    if ((await app.state()).targets['choice:docFontLatin:Consolas']) await app.key('Escape');
    await app.waitFor((s) => !s.targets['choice:docFontLatin:Consolas'], { message: '一覧が閉じません' });
  }

  it(
    '（jade-rs）開いた選択欄の一覧の上でホイールを回すと、一覧の中が送られ、外の本文は動かない',
    async () => {
      const before = await openLatin();
      await app.scroll('#set-select-list', X(60, 0));
      const after = await measure();
      assert.ok(after.offset < before.offset - 1, `一覧の中が送られない（一覧の上から Consolas まで ${before.offset}px → ${after.offset}px）`);
      assert.ok(Math.abs(after.list.y - before.list.y) < 0.5, `外の本文が送られた（一覧の上の端 ${before.list.y}px → ${after.list.y}px）`);
      // 下の方の選択肢にも届く。一番下の選択肢（PC に入っている字体で変わるので、一覧から読む）を見える所まで送ると、
      //   一覧は下の端に来る
      const [lastKey] = targetsOf(await app.state(), 'choice:docFontLatin:').at(-1);
      await reveal(app, lastKey, '#set-select-list');
      // 一覧は浮かせて出す（Electron 版の <select> の一覧は別の窓）ので、下の端で回しても、裏の本文は動かない
      const end = await measure();
      await app.scroll('#set-select-list', 60);
      const more = await measure();
      await closeList();
      assert.ok(Math.abs(more.list.y - end.list.y) < 0.5, '一覧の下の端で回すと、裏の本文が送られた');
    },
  );

  it('（jade-rs）窓の下の方の選択欄を開いても、一覧は窓の中にすべて出て、欄に重ならない', async () => {
    // 外観のページの「画面の英字のフォント」は、上の端から送らないと本文の欄の下の方にある
    const s = await page(app, 'look');
    const [face] = targetsOf(s, 'select:uiFontLatin:')[0];
    const f = await reveal(app, face);
    const [vw, vh] = (await app.state()).viewport;
    const viewport = { w: vw, h: vh };
    assert.ok(f.y + f.h + 200 > viewport.h, `欄が下の方にない（欄の下の端 ${f.y + f.h}px・窓の高さ ${viewport.h}px）`);
    await app.click(face);
    await app.waitFor((s) => s.targets['choice:uiFontLatin:Consolas'], { message: '一覧が開きません' });
    const list = await app.target('#set-select-list');
    await app.key('Escape');
    assert.ok(list.y >= 0 && list.y + list.h <= viewport.h + 0.5, `一覧が窓の外へ出る（${list.y}〜${list.y + list.h}px）`);
    assert.ok(list.h > X(100, 1000), `一覧が切れている（高さ ${list.h}px）`);
    assert.ok(list.y + list.h <= f.y || list.y >= f.y + f.h, '一覧が欄に重なる');
  });

  it('（jade-rs）開いた選択欄の一覧の外で本文を送ると、一覧を閉じる（前の場所に残さない）', async () => {
    // Electron 版の <select> の一覧は、外でスクロールすると閉じる
    await openLatin();
    const body = await app.target('#set-body');
    const before = box((await app.state()).targets['select:docFontLatin:日本語と同じフォント']);
    // 一覧の外（本文の左の名前の列の上）でホイール
    await app.mouse('move', body.x + 30, body.y + body.h / 2);
    await app.send('scroll', { x: body.x + 30, y: body.y + body.h / 2, dx: 0, dy: X(-60, 0) });
    await app.send('frame');
    await app.send('frame');
    const s = await app.state();
    const face = box(s.targets['select:docFontLatin:日本語と同じフォント']);
    assert.ok(face.y < before.y - 1, '本文が送られていない');
    assert.ok(!s.targets['choice:docFontLatin:Consolas'], '本文を送っても、一覧が開いたまま');
  });

  it('（jade-rs）開いた選択欄で ↓ を押して選びが一覧の下の端を越えると、一覧が付いてくる', async () => {
    const before = await openLatin();
    // 一覧に並ぶのは PC に入っている字体だけなので、行の数も一番下の字体も PC ごとに違う（0xProto を入れると 1 行増える）。
    //   一覧の中身を読み、選択肢の数だけ ↓ を押す（見出しの行は飛ばすので、それで必ず一番下の選択肢まで行く。
    //   一番下で ↓ を押しても先頭へは回らない。select_keys.rs の tests）
    const choices = targetsOf(await app.state(), 'choice:docFontLatin:');
    const [lastKey, lastBefore] = choices.at(-1);
    const last = lastKey.slice('choice:docFontLatin:'.length);
    // 一番下の選択肢は、開いたときは一覧の下の端より下にある（そこまで選びが動くと、一覧が付いてくる必要がある）
    assert.ok(lastBefore.y >= before.list.y + before.list.h, `一番下の選択肢（${last}）が、開いたときから一覧に見えている`);
    await app.key(X('Down', 'Up'), choices.length);
    const after = await measure();
    const c = box((await app.state()).targets[lastKey]);
    assert.ok(after.offset < before.offset - 1, `一覧が付いてこない（一覧の上から Consolas まで ${before.offset}px → ${after.offset}px）`);
    assert.ok(c.y + c.h <= after.list.y + after.list.h + 1, `選び（${last}）が一覧の外にある`);
    // Enter で、見えている選び（一番下の字体）に決まる
    await app.key('Enter');
    await app.waitFor((s) => s.targets[`select:docFontLatin:${last}`], { message: `Enter で ${last} になりません` });
    await choose(app, 'docFontLatin', '日本語と同じフォント');
  });

  it(
    '（jade-rs）書式の色の色の箱で、HEX の欄を押して打つと、その色になる',
    async () => {
      await page(app, 'look');
      await press(app, '#md-color-1');
      await app.waitFor((s) => s.targets['color-field:HEX'], { message: '色の箱が出ません' });
      await app.click(X('color-field:HEX', '#color-sv'));
      // 押した欄にフォーカスが入り、次の描画の後も残る（設定の画面へ戻されない）
      await app.state();
      assert.equal((await info(app)).color_field_focus, 0, 'HEX の欄にフォーカスが入らない');
      await app.key('Ctrl+A');
      await app.type('123456');
      await waitUntil(async () => (await info(app)).md_override.heading === '#123456', { timeout: 2000, message: 'HEX の欄に打っても色が変わらない' });
      await app.key('Escape');
      await app.waitFor((s) => !s.targets['color-field:HEX'], { message: '色の箱が閉じません' });
    },
  );

  it('（jade-rs）設定を開いている間に出た確認の画面は、設定の画面より上に出て、ボタンを押せる', async () => {
    await page(app, 'look');
    await app.area('settings', 'set_md_color', { key: 'heading', color: '#336699' });
    await press(app, '#md-scheme-new');
    const s = await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: '名前の行が出ません' });
    await retype(app, targetsOf(s, 'input:md-scheme-name:')[0][0], '確認用');
    await waitUntil(async () => (await info(app)).schemes.includes('確認用'), { message: '配色を保存できません' });
    await press(app, '#md-scheme-delete');
    await app.waitFor((s) => s.ask, { message: '削除の確認が出ません' });
    await app.answer(X('キャンセル', '削除'));
    await app.waitFor((s) => !s.ask, { message: '確認の画面のボタンを押せない' });
    // 取り消したので、配色は残る
    assert.ok((await info(app)).schemes.includes('確認用'), '取り消したのに配色が消えた');
  });
  // Tab で移る所の並び（描いた枠で、上から順・同じ行は左から）。ページの箱と閉じるは除く
  const tabOrder = (s) => {
    const list = targetsOf(s, 'tab:')
      .map(([k, b]) => ({ name: k.slice(4), b }))
      .filter(({ name }) => !name.startsWith('page:') && name !== 'set-close');
    // 同じ行かは、縦の真ん中で見る（スライダーと数の欄のように、高さの違う欄が 1 行に並ぶ）
    const mid = (b) => b.y + b.h / 2;
    list.sort((a, c) => (Math.abs(mid(a.b) - mid(c.b)) <= 8 ? a.b.x - c.b.x : mid(a.b) - mid(c.b)));
    return list;
  };

  it('（jade-rs）Tab で、設定の画面のすべての欄を上から順に回り、閉じるの次はページの箱へ戻る。Shift+Tab は逆。移った欄は見える所まで送る', async () => {
    for (const pane of Object.keys(PAGE)) {
      // 箱を押してから回す（押した箱にフォーカスがある）。並びは、回す前に描いた枠から決める
      const s = await page(app, pane);
      const order = tabOrder(s);
      const want = [...[1, 2, 3, 4, 5].filter((n) => n > PAGE[pane]).map((n) => `page:${n}`), ...order.map((o) => o.name), 'set-close'];
      // 定義の一覧のどの欄も、Tab で移れる（項目の行の中に、Tab で移る所がある）
      for (const [k, row] of targetsOf(s, 'item:')) {
        assert.ok(
          order.some(({ b }) => b.y >= row.y - 1 && b.y + b.h <= row.y + row.h + 1),
          `${pane}: ${k.slice(5)} の欄に、Tab で移れない`,
        );
      }
      const got = [];
      for (let i = 0; i < want.length + 1; i++) {
        await app.key('Tab');
        const f = await focused(app);
        got.push(f);
        // 移った欄は、本文の欄の見える所にある（ページの箱・閉じるは本文の欄の外）
        if (!f.startsWith('page:') && f !== 'set-close') {
          const body = await app.target('#set-body');
          const b = box((await app.state()).targets[`tab:${f}`]);
          assert.ok(b.y >= body.y - 1 && b.y + b.h <= body.y + body.h + 1, `${pane}: Tab で移った ${f} が見えない所にある`);
        }
      }
      assert.deepEqual(got, X([...want, `page:0`].slice(0, want.length + 1), [...want].reverse()), `${pane}: Tab の順が違う`);
      // Shift+Tab は逆の順（ページの箱 0 から戻ると、閉じる → 中身の最後 → …）
      const back = [];
      for (let i = 0; i < 3; i++) {
        await app.key('Shift+Tab');
        back.push(await focused(app));
      }
      assert.deepEqual(back, ['set-close', ...want.slice(0, -1).reverse()].slice(0, 3), `${pane}: Shift+Tab の順が違う`);
    }
  });

  it('（jade-rs）選択欄はキーだけで開いて選べ、開いた一覧は Tab で閉じてから次の欄へ移る', async () => {
    await page(app, 'editor');
    for (let i = 0; i < 30 && (await focused(app)) !== 'select:docFontLatin'; i++) await app.key('Tab');
    assert.equal(await focused(app), 'select:docFontLatin', 'Tab で英字のフォントの欄に移れない');
    const next = tabOrder(await app.state()).map((o) => o.name);
    // Enter で開き、↓ と Enter で 1 つ下の選択肢に決める
    await app.key('Enter');
    await app.waitFor((s) => s.targets['choice:docFontLatin:Consolas'], { message: 'Enter で一覧が開きません' });
    await app.key('Down');
    await app.key('Enter');
    const s = await app.waitFor((s) => !s.targets['choice:docFontLatin:Consolas'], { message: 'Enter で一覧が閉じません' });
    assert.notEqual(namesOf(s, 'select:docFontLatin:')[0], '日本語と同じフォント', 'キーで選んでも値が変わらない');
    // もう一度開いて Tab: 一覧を閉じ、次の欄へ
    await app.key('Enter');
    await app.waitFor((s) => s.targets['choice:docFontLatin:Consolas'], { message: 'Enter で一覧が開きません' });
    await app.key(X('Tab', 'Escape'));
    await app.waitFor((s) => !s.targets['choice:docFontLatin:Consolas'], { message: 'Tab で一覧が閉じません' });
    assert.equal(await focused(app), next[next.indexOf('select:docFontLatin') + 1], 'Tab で次の欄へ移らない');
    await choose(app, 'docFontLatin', '日本語と同じフォント');
  });

  it('（jade-rs）書式の色の四角も Tab で移れ、Enter で色の箱を開く。箱の中では Tab が値の欄を回り、Esc で箱だけ閉じる', async () => {
    await page(app, 'look');
    for (let i = 0; i < 40 && (await focused(app)) !== 'md-color-1'; i++) await app.key('Tab');
    assert.equal(await focused(app), 'md-color-1', 'Tab で書式の色の四角に移れない');
    await pressKey(app, 'Enter');
    await app.waitFor((s) => s.targets['color-field:HEX'], { message: 'Enter で色の箱が開きません' });
    // 箱の中: HEX の欄は 1 つなので、Tab でも HEX の欄のまま（箱の外へ出ない）
    await app.key('Tab');
    assert.equal((await info(app)).color_field_focus, 0, 'Tab で HEX の欄に入らない');
    await app.key(X('Tab', 'Escape'));
    await app.state();
    assert.equal((await info(app)).color_field_focus, 0, 'Tab で色の箱の外へ出た');
    await app.key('Escape');
    await app.waitFor((s) => !s.targets['color-field:HEX'], { message: 'Esc で色の箱が閉じません' });
    assert.ok((await app.state()).settings, 'Esc で設定画面まで閉じた');
  });

  it('（jade-rs）設定を開くと「閉じる」にフォーカスがあり、キーで開いたときだけフォーカスの印を出す（:focus-visible）', async () => {
    // キー（Ctrl+,）で開く: 「閉じる」に印つきのフォーカス（index.html の settings-close の autofocus）
    if ((await app.state()).settings) await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.settings, { message: 'Ctrl+, で設定画面が開きません' });
    let i = await info(app);
    assert.equal(i.focused, 'set-close', '開いたときに「閉じる」にフォーカスが無い');
    assert.equal(i.kb_focus, X(true, false), 'キーで開いたのに、フォーカスの印が無い');
    // 閉じるは Enter で押せる
    await pressKey(app, 'Enter');
    await app.waitFor((s) => !s.settings, { message: 'Enter で「閉じる」を押せません' });
    // マウス（左端の歯車）で開く: 「閉じる」にフォーカスはあるが、印は出さない。Tab を押すと出す
    await app.click('#rail-settings');
    await app.waitFor((s) => s.settings, { message: '歯車で設定画面が開きません' });
    i = await info(app);
    assert.equal(i.focused, 'set-close');
    assert.equal(i.kb_focus, false, 'マウスで開いたのに、フォーカスの印が出ている');
    await app.key('Tab');
    assert.equal((await info(app)).kb_focus, true, 'Tab を押しても、フォーカスの印が出ない');
  });

  it('（jade-rs）コマンドパレットの Enter で設定を開いても、離した Enter で「閉じる」が押されない', async () => {
    // 設定を開くと「閉じる」にフォーカスが入る。GPUI はフォーカスのある要素のクリックを、Enter を離したときに送るので、
    //   パレットで押した Enter を離したときに「閉じる」が押され、設定がすぐ閉じていた（レビュー）
    if ((await app.state()).settings) await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });
    await app.command('設定を開く');
    await app.waitFor((s) => s.settings, { message: 'パレットで設定画面が開きません' });
    await app.area('settings', 'keyup', { key: 'enter' });
    await app.send('frame');
    assert.equal(!!(await app.state()).settings, X(true, false), '離した Enter で設定画面が閉じた');
    assert.equal(await focused(app), 'set-close');
    // 「閉じる」にフォーカスがある間に押して離した Enter なら、押せる
    await pressKey(app, X('Enter', 'Escape'));
    await app.waitFor((s) => !s.settings, { message: 'Enter で「閉じる」を押せません' });
  });

  it('（jade-rs）設定の本文のスクロールのつまみは、マウスが本文に乗っている間だけ出す', async () => {
    await page(app, 'look');
    const body = await app.target('#set-body');
    // 本文の右端の帯（スクロールバーの幅 10px）に描いたもの
    const bar = async () =>
      (await app.send('painted', { x: body.x + body.w - 10, y: body.y + 20, w: 10, h: body.h - 40 })).quads.filter(
        (q) => q.bounds[0] >= body.x + body.w - 10.5 && q.bounds[2] <= 10.5 && q.background && !q.background.endsWith('00'),
      );
    await app.mouse('move', body.x + body.w / 2, body.y + body.h / 2);
    await app.send('frame');
    const on = await bar();
    // 幕（設定の画面の外）へ動かす
    await app.mouse('move', 4, body.y + body.h / 2);
    await app.send('frame');
    const off = await bar();
    assert.ok(on.length > off.length, `本文に乗っている間につまみが出ない（乗せた ${on.length}・外 ${off.length}）`);
    assert.equal(off.length, X(on.length - (on.length - off.length), on.length), '本文から外れても、つまみが残っている');
  });

  it('（jade-rs）配色の「削除」をキーで押して出た確認の画面を、Enter・Space で閉じても、出直さない。←→ で「削除」を選ぶと 1 回で消える', async () => {
    // 確認の画面の Enter（既定は「キャンセル」）で閉じるとフォーカスが「削除」に戻り、離した Enter で「削除」がもう一度押され、
    //   確認の画面が出直していた（レビュー。GPUI のキーでのクリックが、どこで押したかを見なかった）
    await page(app, 'look');
    await app.area('settings', 'set_md_color', { key: 'heading', color: '#123456' });
    await press(app, '#md-scheme-new');
    let s = await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: '名前の行が出ません' });
    await retype(app, targetsOf(s, 'input:md-scheme-name:')[0][0], 'キー用');
    await waitUntil(async () => (await info(app)).schemes.includes('キー用'), { message: '配色を保存できません' });
    for (let i = 0; i < 40 && (await focused(app)) !== 'md-scheme-delete'; i++) await app.key('Tab');
    assert.equal(await focused(app), 'md-scheme-delete', 'Tab で「削除」に移れない');
    for (const key of ['Enter', 'Space']) {
      await pressKey(app, key);
      await app.waitFor((s) => s.ask, { message: `${key} で削除の確認が出ません` });
      // 確認の画面で Enter・Space（既定の「キャンセル」）。押して離す
      await pressKey(app, key);
      await app.send('frame');
      assert.equal((await app.state()).ask, X(null, '出直す'), `${key} で確認の画面を閉じても、出直した`);
      assert.ok((await info(app)).schemes.includes('キー用'), 'キャンセルしたのに配色が消えた');
      assert.equal(await focused(app), 'md-scheme-delete', '確認の画面を閉じた後、フォーカスが「削除」に戻らない');
    }
    // 「削除」を選んで Enter: 1 回で消え、確認の画面は出直さない
    await pressKey(app, 'Enter');
    await app.waitFor((s) => s.ask, { message: '削除の確認が出ません' });
    await app.key('Left');
    await pressKey(app, 'Enter');
    await waitUntil(async () => !(await info(app)).schemes.includes('キー用'), { message: '「削除」で配色が消えません' });
    await app.send('frame');
    assert.equal((await app.state()).ask, null, '削除した後に、確認の画面が出直した');
  });

  it('（jade-rs）設定のボタンは、Enter・Space を押して離すと 1 回だけ押される', async () => {
    // 行を足す（一覧のページの「読まないフォルダ・ファイル」）: 1 回で 1 行だけ足す
    let s = await page(app, 'list');
    const lines = () => targetsOf(s, 'input:ignore:').length;
    const before = lines();
    for (let i = 0; i < 40 && (await focused(app)) !== 'line-add:ignore'; i++) await app.key('Tab');
    assert.equal(await focused(app), 'line-add:ignore', 'Tab で「＋ 行を足す」に移れない');
    await pressKey(app, X('Enter', 'Escape'));
    s = await app.waitFor((s) => targetsOf(s, 'input:ignore:').length > before, { message: 'Enter で行が足されません' });
    await app.send('frame');
    s = await app.state();
    assert.equal(lines(), before + 1, 'Enter 1 回で、行が 2 つ以上足された');
    // 足した行は消しておく（空の行は保存しない）
    await app.key('Escape');
    // テーマの「選ぶ」: Space 1 回で選び、離しても次の行へは進まない
    await page(app, 'look');
    for (let i = 0; i < 20 && (await focused(app)) !== 'theme:dark'; i++) await app.key('Tab');
    await pressKey(app, 'Space');
    await app.waitFor((s) => s.theme === 'dark', { message: 'Space でテーマを選べない' });
    assert.equal(await focused(app), 'theme:dark', '選んだ後に、フォーカスが動いた');
  });

  it('（jade-rs）配色の名前の欄も Tab の順に入り、保存・やめるへ移れる', async () => {
    await page(app, 'look');
    await app.area('settings', 'set_md_color', { key: 'strong', color: '#0000cc' });
    for (let i = 0; i < 40 && (await focused(app)) !== 'md-scheme-new'; i++) await app.key('Tab');
    assert.equal(await focused(app), 'md-scheme-new', 'Tab で「別名で保存…」に移れない');
    await pressKey(app, 'Enter');
    await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: 'Enter で名前の行が出ません' });
    // 名前の欄にフォーカスが入り（設定の画面の見張りに戻されない）、Tab で保存・やめるへ
    assert.equal(await focused(app), 'input:md-scheme-name', '名前の欄にフォーカスが無い');
    await app.key('Tab');
    assert.equal(await focused(app), X('md-scheme-save', 'md-scheme-cancel'), 'Tab で「保存」に移れない');
    await app.key('Tab');
    assert.equal(await focused(app), 'md-scheme-cancel', 'Tab で「やめる」に移れない');
    await pressKey(app, 'Enter');
    await app.waitFor((s) => !namesOf(s, 'input:md-scheme-name:').length, { message: '「やめる」で名前の行が閉じません' });
    await press(app, '#md-reset-all');
  });
});

describe('設定 → 本文 の本文の幅', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'x\n' } });
  });
  after(() => app?.kill());

  it('（jade-rs）「編集欄の幅いっぱいに使う」がオンの間は、本文の幅の滑り棒が効かず、押しても値が変わらない（prefs.js 426 行）', async () => {
    await page(app, 'editor');
    const sl = await app.target('#pageWidth-slider');
    // オフの間は押せる（押す所が合っていることを先に確かめる）
    await app.setPrefs({ pageFit: false });
    await app.clickAt(sl.x + sl.w * 0.9, sl.y + sl.h / 2);
    await app.waitFor(() => (prefs(app).pageWidth ?? 900) > 1300, { message: 'オフの間に滑り棒を押しても、本文の幅が変わりません' });
    const before = prefs(app).pageWidth;
    await app.setPrefs({ pageFit: true });
    await app.clickAt(sl.x + sl.w * 0.1, sl.y + sl.h / 2);
    await app.holds(() => prefs(app).pageWidth === before, { ms: 800, message: 'オンの間に滑り棒を押すと、本文の幅が変わりました' });
    // 数の欄は、Electron 版と同じく打てるまま（無効にするのは range の欄だけ）
    assert.ok(await app.shown('#pageWidth-slider'), '滑り棒が消えました');
  });
});

// （jade-rs）設定の文字の欄の字は --fs-sm（13px）。文字の欄は等幅（style.css 1055・1056 行の .set-row > textarea・.pref-line。
//   書式の配色の名前の欄も .pref-line。mdcolors.js 120 行）、数の欄は画面の字体（style.css 1050 行の .pref-num）。jade-rs は、入力欄の
//   部品が字を 14px に決め打ちし、「除外するもの」（Electron 版は textarea。jade-rs は 1 行ずつの欄）と配色の名前の欄は等幅も付けて
//   いなかった（2026-12-02。字の突き合わせの 08-settings-list で、Electron 13 Cascadia Mono → jade-rs 14 Yu Gothic UI。拡張子と数の欄は、
//   突き合わせでは字が見つからずに隠れていた。配色の名前の欄は、突き合わせの場面で開かない）。
//   等幅の字体は、PC に入っている物で変わる（Cascadia Mono が無ければ Consolas）ので、名前でなく、アプリの等幅の並び（themes_gen.rs の
//   FONT_MONO）のどれかで見る
const FONT_MONO = (() => {
  const src = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..', 'apps', 'jade-gpui', 'src', 'themes_gen.rs'), 'utf8');
  const m = /pub const FONT_MONO: \[&str; \d+\] = \[([^\]]*)\]/.exec(src);
  return [...m[1].matchAll(/"([^"]+)"/g)].map((x) => x[1]);
})();
describe('（jade-rs）設定 → 定義の一覧から作る欄の字', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '# メモ\n' }, prefs: { treeExts: 'svg png' } });
  });
  after(() => app?.kill());

  // 欄 name の中の字（chars があれば、そのどれかの字だけ）の、字体の一覧と大きさの一覧
  const style = async (name, chars = null) => {
    await boundsOf(app, name);
    const glyphs = (await app.painted(name)).glyphs.filter((g) => g.font?.text && (!chars || chars.includes(g.font.text)));
    assert.ok(glyphs.length > 0, `${name} に字がありません`);
    return { families: [...new Set(glyphs.map((g) => g.font.family))], sizes: [...new Set(glyphs.map((g) => g.font.size))] };
  };
  const assertMono13 = (got, what) => {
    assert.ok(got.families.every((f) => FONT_MONO.includes(f)), `${what} の字体 ${got.families.join('・')} が等幅の並び（${FONT_MONO.join('・')}）に無い`);
    assert.deepEqual(got.sizes, [13], `${what} の字の大きさ`);
  };

  it('（jade-rs）文字の欄（「除外するもの」の行・「ツリーに出す拡張子」）は、等幅・13px', async () => {
    assert.ok(FONT_MONO.length > 1, 'themes_gen.rs の FONT_MONO が読めない');
    await page(app, 'list');
    assertMono13(await style('input:ignore:0', 'node_modules'), '除外するもの');
    assertMono13(await style('input:treeExts', 'svg png'), 'ツリーに出す拡張子');
  });

  it('（jade-rs）数の欄（自動保存の間隔）は、画面の字体・13px', async () => {
    const s = await page(app, 'memo');
    const name = targetsOf(s, 'input:autoSaveDelay')[0]?.[0];
    assert.ok(name, '自動保存の間隔の欄がありません');
    const got = await style(name, '0123456789.');
    assert.deepEqual(got.sizes, [13]);
    assert.ok(got.families.every((f) => !FONT_MONO.includes(f)), `数の欄が等幅（${got.families.join('・')}）`);
  });

  it('（jade-rs）書式の配色の「別名で保存…」の名前の欄は、等幅・13px', async () => {
    await page(app, 'look');
    await press(app, '#md-scheme-new');
    const s = await app.waitFor((s) => namesOf(s, 'input:md-scheme-name:').length, { message: '名前の行が出ません' });
    // 字を打ってから見る（空の欄は字を描かない）。Enter は押さない（押すと配色を保存する）
    await press(app, targetsOf(s, 'input:md-scheme-name:')[0][0]);
    await app.key('Ctrl+A');
    await app.type('宵abc');
    await app.waitFor((s) => s.targets['input:md-scheme-name:宵abc'], { message: '名前の欄に打てません' });
    assertMono13(await style('input:md-scheme-name:宵abc'), '配色の名前');
    await app.key('Escape');
  });
});

// （jade-rs）R186: 字体の一覧に、PC に入っている字体のうち、選択肢の名前（pref_items.rs の names。英語の名前）で引ける物を出す
//   （Electron 版の prefs.js 520 行の isInstalled。Chromium は、どの言語の名前でも字体を引く）。日本語の Windows の DirectWrite は、
//   字体の名前を日本語（BIZ UDゴシック・メイリオ）で返し、jade-rs は英語の名前で探したので、9 個の字体が一覧から外れた（2026-12-02）。
//   PC が英語の名前で返しても、日本語の名前で返しても、同じ答えになるよう、日本語の名前の対応表で照らす
const FONT_JA = {
  'Yu Gothic': '游ゴシック',
  Meiryo: 'メイリオ',
  'MS PGothic': 'ＭＳ Ｐゴシック',
  'BIZ UDPGothic': 'BIZ UDPゴシック',
  'BIZ UDGothic': 'BIZ UDゴシック',
  'Yu Mincho': '游明朝',
  'MS PMincho': 'ＭＳ Ｐ明朝',
  'BIZ UDPMincho': 'BIZ UDP明朝',
  'MS Gothic': 'ＭＳ ゴシック',
};
// pref_items.rs の FONT_GROUPS の、名前を持つ選択肢（{ label, names }）
const FONT_CHOICES = (() => {
  const src = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..', 'apps', 'jade-gpui', 'src', 'pref_items.rs'), 'utf8');
  const start = src.indexOf('pub const FONT_GROUPS');
  const body = src.slice(start, src.indexOf('\n];', start));
  //   日本語の名前は、訳の印 n_(…) で包んである（docs/i18n.md）
  return [...body.matchAll(/f\(\s*"[^"]+",\s*(?:n_\()?"([^"]+)"\)?,\s*&\[([^\]]*)\],\s*[GMO]\s*,?\s*\)/g)]
    .map((m) => ({ label: m[1], names: [...m[2].matchAll(/"([^"]+)"/g)].map((x) => x[1]) }))
    .filter((c) => c.names.length);
})();
// 選択欄 key の一覧を開き、下まで送って、出ている選択肢の名前を全部集めて閉じる
async function allChoices(app, key) {
  const s = await app.waitFor((s) => targetsOf(s, `select:${key}:`).length, { message: `選択欄 ${key} がありません` });
  await press(app, targetsOf(s, `select:${key}:`)[0][0]);
  await app.waitFor((s) => namesOf(s, `choice:${key}:`).length, { message: `選択欄 ${key} の一覧が開きません` });
  const seen = new Set();
  for (let same = 0, i = 0; same < 3 && i < 60; i++) {
    const before = seen.size;
    for (const n of namesOf(await app.state(), `choice:${key}:`)) seen.add(n);
    same = seen.size === before ? same + 1 : 0;
    await app.scroll('#set-select-list', 120);
    await app.send('frame');
  }
  await app.key('Escape');
  await app.waitFor((s) => !namesOf(s, `choice:${key}:`).length, { message: '一覧が閉じません' });
  return seen;
}

describe('（jade-rs）設定 → 字体の一覧に、入っている字体を出す（R186）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': 'English と 日本語\n' }, prefs: { docFont: 'meiryo' } });
    await app.openMemo('a');
  });
  after(() => app?.kill());

  it('（jade-rs）本文の日本語の字体の一覧に、PC に入っている字体（英語・日本語のどちらの名前で返る PC でも）が全部出る', async () => {
    assert.ok(FONT_CHOICES.length > 30, `pref_items.rs の字体の選択肢が読めない（${FONT_CHOICES.length}）`);
    const fonts = await installedFonts(app);
    const has = (n) => fonts.includes(n) || (FONT_JA[n] && fonts.includes(FONT_JA[n]));
    const want = FONT_CHOICES.filter((c) => c.names.some(has)).map((c) => c.label);
    await page(app, 'editor');
    const listed = await allChoices(app, 'docFont');
    const missing = want.filter((l) => !listed.has(l));
    assert.deepEqual(missing, [], `PC に入っているのに一覧に出ない字体: ${missing.join('・')}`);
    // 入っていない字体は出さない（いま選んでいる物を除く）
    const extra = FONT_CHOICES.filter((c) => !c.names.some(has) && listed.has(c.label)).map((c) => c.label);
    assert.deepEqual(extra, [], `PC に入っていないのに一覧に出る字体: ${extra.join('・')}`);
  });

  it('（jade-rs）前の設定の値（英語の名前の key。meiryo）は、一覧で選ばれた状態に見え、本文はその字体で描く', async () => {
    const s = await page(app, 'editor');
    assert.equal(namesOf(s, 'select:docFont:')[0], 'メイリオ');
    await app.key('Escape');
    await app.waitFor((s) => !s.settings, { message: '設定画面が閉じません' });
    await app.send('frame');
    const fonts = await installedFonts(app);
    if (!fonts.includes('Meiryo') && !fonts.includes('メイリオ')) return;
    const families = new Set((await app.painted('#main')).glyphs.filter((g) => g.font).map((g) => g.font.family));
    assert.ok(families.has('Meiryo'), `本文がメイリオで描かれない（${[...families].join(', ')}）`);
  });
});
