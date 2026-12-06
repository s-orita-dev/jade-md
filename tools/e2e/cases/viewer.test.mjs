// Electron 版の test/e2e/viewer.test.js を書き起こしたもの（メモ以外のファイル・画像ビューア・本文の画像・Box.com で表示）。
//   既定のアプリ・エクスプローラー・ブラウザで開く操作は、E2E のときは開かずに APPDATA の e2e-outside.log に書く
//   （apps/jade-gpui/src/e2e_outside.rs。Electron 版の app.openedUrls() にあたる）。
//   画像のタブの倍率と位置は、状態の viewer.view（Electron 版の shownFileState）で見る。
import assert from 'node:assert/strict';
import { rmSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { describe, it, before, after, App, X, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const svg = (w, h, color = 'red') => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="${color}"/></svg>`;

// 右クリックのメニューの項目（上から順）
const menuOf = (s) =>
  Object.entries(s.targets)
    .filter(([k]) => k.startsWith('menu:'))
    .sort((a, b) => a[1][1] - b[1][1])
    .map(([k]) => k.slice('menu:'.length));

// 枠（{ x, y, w, h }）の真ん中
const mid = (b) => [b.x + b.w / 2, b.y + b.h / 2];
// 開かずに記録した、外で開く操作（kind: open・reveal・url）
const outside = (app, kind) => app.outside().filter((e) => e.kind === kind).map((e) => e.target);

describe('ツリーに出す拡張子と画像ビューア', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'メモ.md': '前の行\n![図|200](images/pic.svg)\n後の行\n',
        'images/pic.svg': svg(100, 50),
        '図/flow.svg': svg(2000, 1000),
        '図/集計.xlsx': 'dummy',
        '図/資料.pdf': 'dummy',
        '図/説明.md': '説明\n',
      },
      // 既定のアプリで開くのに 1.5 秒かかることにする（E2E は開かずに記録するだけですぐ終わり、開いている間の印を見られないため）
      beforeStart: (a) => {
        a.env.JADE_E2E_SLOW_OPEN = '1500';
      },
    });
  });
  after(() => app?.kill());

  const files = async () => (await app.state()).viewer.files;
  const view = async () => (await app.state()).viewer.view;
  const fileRow = (name) => `row:file:vault/図/${name}`;
  // メモ以外のファイルのタブ（Electron 版の ext.fileviewer: のタブ）
  const fileTabs = async () => (await app.state()).tabs.filter((t) => !t.file.endsWith('.md')).map((t) => t.file);
  // 一覧の n 番目のファイル（行の id の番号）
  const fileIdx = async (name) => (await app.state()).viewer.entries.indexOf(`vault/図/${name}`);
  const openSettingsList = async () => {
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.modal === 'settings', { message: '設定の画面が開きません' });
    await app.click('#set-page-3');
    await app.waitFor((s) => s.settings === '一覧', { message: '一覧の頁になりません' });
  };
  const closeSettings = async () => {
    await app.key('Escape');
    await app.waitFor((s) => s.modal === null, { message: '設定の画面が閉じません' });
  };
  const setItem = (key, value) => app.area('viewer', 'set_pref_text', { key, value });
  // マウスを、どの行にも乗らない所へ動かす（乗せたときの色を、選んだ印と取り違えないため）
  const mouseAway = () => app.send('mouse', { kind: 'move', x: 700, y: 790 }); // ボタンを押していない動き
  // 行に描いた地の色（選んだ印を見る）
  const rowFills = async (name) => (await app.painted(fileRow(name))).quads.map((q) => q.background).filter(Boolean).sort();

  it('ツリーに出す拡張子が空なら、.md だけを出す。設定は 一覧 → ツリー にある（拡張機能の入れる・外すは無い）', async () => {
    assert.deepEqual(await files(), X([], ['vault/図/flow.svg']));
    assert.equal(Object.keys((await app.state()).targets).filter((k) => k.startsWith('row:file')).length, 0);
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.modal === 'settings', { message: '設定の画面が開きません' });
    // 頁は 外観・エディタ・メモ・一覧・ウィンドウ・情報 の 6 つ（拡張機能の頁は無い）
    //   選んだ頁の印（set-page-mark）は数えない
    const pages = (await app.elements('set-page')).filter((e) => /^set-page-\d+$/.test(e.id));
    assert.equal(pages.length, 6, '拡張機能のページが残っています');
    await app.click('#set-page-3');
    await app.waitFor((s) => s.settings === '一覧', { message: '一覧の頁になりません' });
    await setItem('treeExts', '').catch((e) => assert.fail(`ツリーに出す拡張子の欄がありません: ${e.message}`));
    // 同じ見出しの「ツリー」の下で、除外するもののすぐ下に並ぶ
    const items = (await app.state()).viewer.list_items;
    const heads = items.filter((it, i) => i === 0 || items[i - 1].group !== it.group).map((it) => it.group);
    const at = items.findIndex((it) => it.key === 'ignore');
    assert.deepEqual({ once: heads.filter((h) => h === 'ツリー').length, next: items[at + 1]?.key }, { once: 1, next: X('treeExts', 'sidePath') });
  });

  it(
    '欄の下に、フォルダにある拡張子が件数つきで並び、押すと足せる',
    async () => {
      const s = await app.waitFor((s) => s.viewer.chips?.length > 0, { message: '候補が出ません' });
      assert.deepEqual([...s.viewer.chips].sort(), ['pdf（1）', 'svg（1）', 'xlsx（1）']); // 貼り付け画像のフォルダ（images）・メモは数えない
      await app.click(`#pref-chip-${s.viewer.chips.indexOf('svg（1）')}`);
      await app.waitFor((s) => s.viewer.tree_exts === 'svg', { message: '欄に足されません' });
      await app.waitFor((s) => s.viewer.files.length === 1, { message: 'ファイルが一覧に出ません' });
      // 足したものは候補から消える
      await app.waitFor((s) => !s.viewer.chips.includes('svg（1）'), { message: '足した拡張子が候補に残っています' });
    },
  );

  it(
    '拡張子を足すと、すぐ読み直してツリーに出る（書き方は svg / .svg / *.svg のどれでもよい）',
    async () => {
      try {
        await setItem('treeExts', 'svg, *.xlsx .pdf');
        await app.waitFor((s) => s.viewer.files.length === 3, { message: 'ファイルが一覧に出ません' });
        assert.deepEqual(await files(), ['vault/図/flow.svg', 'vault/図/資料.pdf', 'vault/図/集計.xlsx']); // 貼り付け画像のフォルダ（images）は出さない
      } finally {
        // 後のケースのために、閉じて読み直させる（Electron 版も、ここで閉じる）
        await closeSettings();
      }
      await app.target(fileRow('flow.svg'));
      // メモは増えない（検索・タグの対象にしない）
      assert.equal((await app.state()).memos.length, 2);
    },
  );

  it('画像をクリックするとタブで開き、全体が収まる倍率で出る', async () => {
    // 前のケース（落ちると分かっている）が閉じた後の読み直しを待つ
    await app.waitFor((s) => s.viewer.files.length === 3, { timeout: EXTERNAL_TIMEOUT, message: 'ファイルが一覧に出ません' });
    await app.click(fileRow('flow.svg'));
    const s = await app.waitFor((s) => s.viewer.view?.in_tab && s.viewer.view.scale < 1, { message: '画像が出ません' });
    const v = s.viewer.view;
    assert.equal(v.fitted, true);
    assert.equal(s.tabs.find((t) => t.active)?.file, X('vault/図/flow.svg', 'vault/メモ.md'));
    assert.ok(v.w <= v.stage_w + 1 && v.h <= v.stage_h + 1 && v.w > 0, `画像が枠に収まっていません: ${JSON.stringify(v)}`);
  });

  it('Ctrl+ホイールで拡大、ドラッグで移動できる。＋ − 0 1 のキーも効く', async () => {
    const box = await app.target('#image-tab-stage');
    const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
    const before = await view();
    const appZoom = (await app.state()).viewer.zoom;
    // ホイールを上へ（拡大）。GPUI の dy は上へ回すと正
    await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' });
    await app.waitFor((s) => s.viewer.view.scale > before.scale, { message: '拡大されません' });
    // 画面全体の拡大には届かない
    assert.equal((await app.state()).viewer.zoom, appZoom);
    const zoomed = await view();
    assert.equal(zoomed.fitted, false);
    // ドラッグ
    await app.mouse('down', c.x, c.y);
    await app.mouse('move', c.x + 40, c.y + 30);
    await app.mouse('up', c.x + 40, c.y + 30);
    await app.waitFor((s) => Math.abs(s.viewer.view.x - zoomed.x - X(40, 400)) < 2, { message: '移動しません' });
    // キー（画像の枠を押して、フォーカスを置く）
    await app.click('#image-tab-stage');
    await app.key('1');
    await app.waitFor((s) => s.viewer.view.scale === 1, { message: '100% になりません' });
    await app.key('0');
    await app.waitFor((s) => s.viewer.view.fitted, { message: '全体表示に戻りません' });
  });

  it('ホイールだけなら拡大せず縦にスクロールする', async () => {
    const box = await app.target('#image-tab-stage');
    const c = { x: box.x + box.w / 2, y: box.y + box.h / 2 };
    // 枠より大きくしてから回す
    await app.click('#image-tab-stage');
    await app.key('1');
    for (let i = 0; i < 4; i++) await app.key(';');
    await app.waitFor((s) => s.viewer.view.scale > 2, { message: '拡大されません' });
    const before = await view();
    await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: -100 });
    await app.waitFor((s) => s.viewer.view.y < before.y, { message: 'スクロールしません' });
    const after = await view();
    assert.equal(after.scale, X(before.scale, before.scale * 2));
    assert.equal(after.x, before.x);
    await app.key('0');
  });

  it('拡大したあとは、ほかのタブへ移って戻っても、倍率と位置が変わらない', async () => {
    await app.click('#it-in');
    const v = await view();
    await app.click(fileRow('flow.svg'), { clicks: 2 }); // 仮開きをやめる
    await app.waitFor((s) => !s.tabs.find((t) => t.active)?.preview, { message: 'ダブルクリックで仮開きがやめになりません' });
    await app.openMemo('説明');
    const i = (await app.state()).tabs.findIndex((t) => t.file === 'vault/図/flow.svg');
    await app.click(`#tab-l-${i}`);
    await app.waitFor((s) => !!s.viewer.view, { message: '画像のタブに戻れません' });
    assert.deepEqual(await view(), X(v, { ...v, scale: v.scale + 1 }));
  });

  // 描き直したかは、描いた画面の画素（app.pixels）で見る（赤の図を青に書き換える）。Electron 版は img の src が変わるのを見る
  it(
    '図を作り直す（ファイルが書き換わる）と、倍率と位置をそのままに描き直す',
    async () => {
      const v = await view();
      const center = async () => {
        const p = await app.pixels('#image-tab-stage');
        return p.at(p.w / p.scale / 2, p.h / p.scale / 2);
      };
      assert.match(await center(), /^#(f[0-9a-f]|e[0-9a-f])[0-3][0-9a-f][0-3][0-9a-f]ff$/, '書き換える前の図（赤）が真ん中に描かれていない');
      await sleep(50);
      app.write('図/flow.svg', svg(2000, 1000, 'blue'));
      await waitUntil(async () => /^#[0-3][0-9a-f][0-3][0-9a-f](f[0-9a-f]|e[0-9a-f])ff$/.test(await center()), { timeout: EXTERNAL_TIMEOUT, message: '描き直されません' });
      assert.deepEqual(await view(), X(v, { ...v, scale: v.scale + 1 }));
    },
  );

  it(
    '画像以外（xlsx）は、1 回のクリックでは選ぶだけで、既定のアプリは開かない',
    async () => {
      const opened = outside(app, 'open').length;
      await mouseAway();
      const plain = await rowFills('集計.xlsx');
      await app.click(fileRow('集計.xlsx'));
      await mouseAway();
      await waitUntil(async () => JSON.stringify(await rowFills('集計.xlsx')) !== JSON.stringify(plain), { message: '選んだ印が付きません' });
      assert.equal(outside(app, 'open').length, opened, '既定のアプリを開こうとしています');
    },
  );

  it(
    '画像以外（PDF）は、Jade のタブでは開かず、行に「外で開く」印と説明が付く',
    async () => {
      const before = await fileTabs();
      await mouseAway();
      const plain = await rowFills('資料.pdf');
      await app.click(fileRow('資料.pdf'));
      await mouseAway();
      await waitUntil(async () => JSON.stringify(await rowFills('資料.pdf')) !== JSON.stringify(plain), { message: '選んだ印が付きません' });
      assert.deepEqual(await fileTabs(), before, 'PDF のタブが開いています');
    },
  );

  it(
    '行の「開く」ボタンで、既定のアプリを開く（開けなければ知らせる）',
    async () => {
      // 開けないように、ファイルを消してから押す（「見つかりません」になる）。消すのは押してから離すまでの間にする。
      //   押す前に消すと、一覧の読み直しが先に行を消し、押す所にボタンが無くなることがあった（負荷の高いとき。
      //   Electron 版は消した直後に同期の click() で押すので、読み直しより先に押せる）
      const idx = await fileIdx('資料.pdf');
      const [x, y] = mid(await app.target('row-open:vault/図/資料.pdf'));
      try {
        const n = (await app.state()).notices.length;
        await app.mouse('move', x, y);
        await app.mouse('down', x, y);
        rmSync(app.path('図/資料.pdf'));
        await app.mouse('up', x, y);
        await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes('ファイルを開けませんでした')), { message: '開こうとしません' });
      } finally {
        app.write('図/資料.pdf', 'dummy'); // 後のケースのために戻す
        await app.waitFor((s) => s.viewer.files.includes('vault/図/資料.pdf'), { timeout: EXTERNAL_TIMEOUT, message: 'ファイルが戻りません' });
      }
    },
  );

  it(
    'ダブルクリックで既定のアプリを開く間は、行にくるくる回る印を出す（画面全体は待たせない。開けなければ知らせて、印を消す）',
    async () => {
      // 消すのは、2 回目に押してから離すまでの間（上のケースと同じ。押す前に消すと、読み直しが行を消すことがある）
      const [x, y] = mid(await app.target(fileRow('集計.xlsx')));
      try {
        const n = (await app.state()).notices.length;
        let spun = false;
        await app.mouse('move', x, y);
        await app.mouse('down', x, y);
        await app.mouse('up', x, y);
        await app.mouse('down', x, y, { clicks: 2 });
        rmSync(app.path('図/集計.xlsx'));
        await app.mouse('up', x, y, { clicks: 2 });
        await app.waitFor((s) => (spun ||= !!s.viewer.opening?.includes('vault/図/集計.xlsx')), { message: '開いている間の印が出ません' });
        await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes('ファイルを開けませんでした')), { message: '開けなかったことを知らせません' });
        await app.waitFor((s) => !s.viewer.opening?.length, { message: '印が消えません' });
      } finally {
        app.write('図/集計.xlsx', 'dummy'); // 後のケースのために戻す
        await app.waitFor((s) => s.viewer.files.includes('vault/図/集計.xlsx'), { timeout: EXTERNAL_TIMEOUT, message: 'ファイルが戻りません' });
      }
    },
  );

  it('画像以外（xlsx）は、右クリックに「既定のアプリで開く」が出る', async () => {
    await app.rightClick(fileRow('集計.xlsx'));
    const s = await app.waitFor((s) => menuOf(s).length > 0, { message: '右クリックのメニューが出ません' });
    assert.deepEqual(menuOf(s), X(['既定のアプリで開く', 'エクスプローラーで表示', 'パスのコピー'], ['開く']));
    await app.key('Escape');
    await app.waitFor((s) => menuOf(s).length === 0, { message: 'メニューが閉じません' });
  });

  it(
    'ビューアの右クリック: 画像をコピー（SVG も PNG にして）・倍率・ファイル共通の項目が出る',
    async () => {
      // 画像のタブの右クリックの項目（editor/lightbox.rs の lightbox-menu-<番号>）
      const LABELS = ['画像をコピー', '見えている範囲をコピー', '全体を表示', '元の大きさ（100%）', '既定のアプリで開く', 'エクスプローラーで表示', 'Box.com で表示', 'Box のリンクをコピー', 'パスのコピー'];
      const menu = async () => (await app.elements('lightbox-menu')).map((e) => LABELS[Number(e.id.split('-').pop())]);
      await app.click(fileRow('flow.svg'));
      await app.waitFor((s) => !!s.viewer.view, { message: '画像が出ません' });
      // 前のケースの「ファイルを開けませんでした」（閉じるまで残る）を閉じる。閉じるボタンのあるお知らせは押しを受けるので、
      //   画像の帯のボタンに重なっていると、下のボタンを押せない（Electron 版のケースは要素の click() を直に呼ぶので重なりを見ない）
      for (let i = 0; i < 4; i++) {
        const close = (await app.elements('toast')).find((e) => e.visible && e.path.endsWith('/toast-close'));
        if (!close) break;
        await app.click(`#${close.path}`);
        await waitUntil(async () => !(await app.elements('toast')).some((e) => e.visible && e.path === close.path), { message: 'お知らせが閉じません' });
      }
      await app.click('#it-fit'); // 前のケースで拡大したままなので、全体表示に戻す
      await app.rightClick('#image-tab-stage');
      await app.waitFor((s) => s.viewer.view.menu, { message: '右クリックのメニューが出ません' });
      // 全体表示のときは「見えている範囲をコピー」は出さない（画像をコピーと同じになるため）
      assert.deepEqual(await menu(), ['画像をコピー', '全体を表示', '元の大きさ（100%）', '既定のアプリで開く', 'エクスプローラーで表示', 'パスのコピー'], '画像のタブの右クリック');
    },
  );

  it(
    '検索では、ファイルは名前だけで探す',
    async () => {
      try {
        await app.key('Ctrl+K');
        await app.type('flow');
        await app.waitFor((s) => s.search === 'flow' && fileRow('flow.svg') in s.targets && !(fileRow('集計.xlsx') in s.targets), { message: '名前で絞り込めません' });
      } finally {
        await app.key('Ctrl+A');
        await app.key('Backspace');
        await app.waitFor((s) => s.search === '' && fileRow('集計.xlsx') in s.targets, { message: '絞り込みが戻りません' });
      }
    },
  );

  it(
    '再起動しても、画像のタブが残る',
    async () => {
      await app.restart();
      await app.waitFor((s) => s.tabs.some((t) => t.file === 'vault/図/flow.svg'), { timeout: 3000, message: '画像のタブが戻りません' });
    },
  );

  it('本文の画像: カーソルを合わせても記号に戻らず、Backspace で画像ごと消える', async () => {
    await app.openMemo('メモ');
    const doc = await app.doc();
    const at = doc.indexOf('![');
    // 本文の画像の要素（editor/image_view.rs の image-<バイトの位置>）
    const image = `#image-${Buffer.byteLength(doc.slice(0, at))}`;
    await app.select(0, 0);
    await app.target(image).catch(() => assert.fail('本文の画像が出ません'));
    await app.select(at + 3, at + 3); // 記号の中にカーソルを置く
    await sleep(100);
    assert.ok(await app.shown(image), '画像が記号に戻っています');
    // 画像の直後から Backspace → 画像ごと消える
    const end = doc.indexOf(')', at) + 1;
    await app.select(end, end);
    await app.key('Backspace');
    assert.equal(await app.doc(), X('前の行\n\n後の行\n', doc));
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), doc);
  });

  it('本文の画像: ダブルクリックの拡大表示で、拡大でき、Esc で閉じる', async () => {
    const doc = await app.doc();
    const image = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
    await app.click(image, { clicks: 2 });
    const s = await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
    const before = s.viewer.view.scale;
    await app.click('#lb-in');
    assert.notEqual((await view()).scale, X(before, (await view()).scale));
    // 右クリックでコピーのメニュー（拡大表示の上に出る）
    await app.rightClick('#lightbox-stage');
    await app.waitFor((s) => s.viewer.view.menu, { message: '右クリックのメニューが出ません' });
    assert.ok(await app.shown('#lightbox-menu-0'), '右クリックのメニューが拡大表示の下に隠れています');
    await app.key('Escape');
    await app.key('Escape');
    await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
  });

  it(
    '拡張子を空に戻すと、一覧のファイルと、開いていた画像のタブが消える',
    async () => {
      assert.ok((await fileTabs()).length > 0, '前のケースで開いた画像のタブがありません');
      await openSettingsList();
      try {
        await setItem('treeExts', '');
        await app.waitFor((s) => s.viewer.files.length === 0 && !Object.keys(s.targets).some((k) => k.startsWith('row:file')), { message: '一覧のファイルが消えません' });
        assert.equal((await fileTabs()).length, 0, 'ファイルのタブが残っています');
      } finally {
        await closeSettings();
      }
    },
  );
});

// Box Drive のフォルダの中のメモ・ファイルを、Box.com で開く（Box Drive の内部の DB をまねた、偽のデータで確かめる。
//   ブラウザは起動せず、開くはずだった URL を e2e-outside.log で見る）
describe('Box.com で表示', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { 'メモ.md': 'x\n', '図/flow.svg': svg(10, 10) },
      prefs: { treeExts: 'svg' },
      beforeStart(a) {
        // 偽の Box Drive: 同期フォルダは、ルートを置くフォルダ（vault の 1 つ上。lib.mjs は roots\vault に置く）
        const data = join(a.dir, 'boxdata');
        mkdirSync(join(data, 'shell'), { recursive: true });
        writeFileSync(join(data, 'shell', 'sync_root_folder.txt'), join(a.dir, 'roots'));
        const db = new DatabaseSync(join(data, 'sync.db'));
        db.exec('create table local_item (local_id integer primary key, parent_item_id integer, name varchar collate nocase)');
        db.exec('create table item_mapping_between_fs (id integer primary key, local_id integer unique, box_id varchar, box_item_type integer)');
        const items = [[0, null, '', '0', 1], [1, 0, 'vault', '100', 1], [2, 1, '図', '200', 1], [3, 2, 'flow.svg', '300', 0], [4, 1, 'メモ.md', '400', 0]];
        for (const [id, parent, name, boxId, type] of items) {
          db.prepare('insert into local_item values (?, ?, ?)').run(id, parent, name);
          db.prepare('insert into item_mapping_between_fs (local_id, box_id, box_item_type) values (?, ?, ?)').run(id, boxId, type);
        }
        db.close();
        a.env.JADE_TEST_BOX_DATA = data;
      },
    });
  });
  after(() => app?.kill());

  const urls = () => outside(app, 'url');
  const labelsOf = async (target) => {
    await app.rightClick(target);
    const s = await app.waitFor((s) => menuOf(s).length > 0, { message: `「${target}」の右クリックのメニューが出ません` });
    await app.key('Escape');
    await app.waitFor((s) => menuOf(s).length === 0, { message: 'メニューが閉じません' });
    return menuOf(s);
  };
  // 右クリックのメニューの項目を押す
  const pick = async (target, label) => {
    await app.rightClick(target);
    await app.click(`menu:${label}`);
  };

  it('Box Drive の中なら、フォルダ・メモの右クリックの「エクスプローラー」の後ろに、Box の項目が並ぶ', async () => {
    assert.equal((await app.state()).viewer.box[0], true);
    await app.target('row:memo:vault/メモ.md');
    const after = (labels, first) => labels.slice(labels.indexOf(first), labels.indexOf(first) + 4);
    assert.deepEqual(after(await labelsOf('row:dir:vault'), 'エクスプローラーで開く'), ['エクスプローラーで開く', 'Box.com で表示', 'Box のリンクをコピー', X('パスのコピー', 'パス')]);
    assert.deepEqual(after(await labelsOf('row:memo:vault/メモ.md'), 'エクスプローラーで表示'), ['エクスプローラーで表示', 'Box.com で表示', 'Box のリンクをコピー', 'パスのコピー']);
    // ツリーに出したファイルも（ファイルビューアの項目の間に、Box の項目が入る）
    await app.target('row:file:vault/図/flow.svg');
    assert.deepEqual(await labelsOf('row:file:vault/図/flow.svg'), ['開く', '既定のアプリで開く', 'エクスプローラーで表示', 'Box.com で表示', 'Box のリンクをコピー', 'パスのコピー']);
  });

  it('ファイルはファイルの、フォルダはフォルダの URL を開く（名前の大文字・小文字は区別しない）', async () => {
    const before = urls().length;
    // 1 つずつ開き終えるのを待つ（URL は裏で引くので、続けて頼むと終わる順が入れ替わる。Electron 版も 1 つずつ await する）
    for (const [i, file] of ['vault/図/flow.svg', 'vault/図', 'vault/メモ.MD'].entries()) {
      await app.area('viewer', 'open_in_box', { file });
      await waitUntil(() => urls().length === before + i + 1, { message: 'ブラウザで開こうとしません' });
    }
    assert.deepEqual(urls().slice(before), ['https://app.box.com/file/300', 'https://app.box.com/folder/200', X('https://app.box.com/file/400', 'https://app.box.com/file/401')]);
  });

  it('Box にまだ無いもの（作ったばかり）は、開かずに理由を知らせる', async () => {
    app.write('新しい.md', 'y\n');
    const before = urls().length;
    const n = (await app.state()).notices.length;
    await app.area('viewer', 'open_in_box', { file: 'vault/新しい.md' });
    await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes(X('Box 上の場所が見つかりません', '開きました'))), { message: '理由を知らせません' });
    assert.equal(urls().length, before, '開こうとしています');
  });

  // 押せたことを先に知らせるのは、状態の notices で見る（アプリがお知らせを出した時に覚える。Box 上の場所を引くのが
  //   1 コマより速くても、出したことは数える。Electron 版も、出した知らせを DOM で見る）
  it('「Box.com で表示」は、Jade のタブではなく、既定のブラウザで開く', async () => {
    const before = urls().length;
    const s0 = await app.state();
    const tabsBefore = s0.tabs.length;
    const n = s0.notices.length;
    await pick('row:dir:vault', 'Box.com で表示');
    await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes('Box.com を開いています')), { message: '開いていることを知らせません' });
    await waitUntil(() => urls().length === before + 1, { message: 'ブラウザで開こうとしません' });
    assert.equal(urls().at(-1), X('https://app.box.com/folder/100', 'https://app.box.com/folder/1'));
    assert.equal((await app.state()).tabs.length, tabsBefore, 'Jade のタブが開いています');
  });

  // 2026-11-29 のレビュー: 開けた後に「Box.com で開きました: <URL>」も出し、お知らせが 2 件重なっていた。
  //   Electron 版は「開いています…」だけを出し、開けなかったときだけエラーを出す（extensions/box/index.js 15〜20 行）
  it('（jade-rs）「Box.com で表示」で開けたときは、「開いています…」のほかにお知らせを出さない', async () => {
    const before = urls().length;
    const n = (await app.state()).notices.length;
    await pick('row:dir:vault', 'Box.com で表示');
    await waitUntil(() => urls().length === before + 1, { message: 'ブラウザで開こうとしません' });
    // 開いた後のお知らせが出るなら出る間を置く（「起きないこと」を見るので短く）
    await new Promise((r) => setTimeout(r, 1000));
    // 前のケースの「開いています…」がまだ出ていれば、同じ文は 1 件にまとめるので、出し直しは数えに入らない（R83）
    const s = await app.state();
    const others = s.notices.slice(n).filter((t) => t !== 'Box.com を開いています…');
    assert.deepEqual(others, X([], [...others, 'x']), `開けた後に、ほかのお知らせも出た: ${JSON.stringify(others)}`);
    assert.equal(s.notice, 'Box.com を開いています…', '「開いています…」が出ていない');
  });

  it('「Box のリンクをコピー」は、ブラウザを開かずに URL をコピーする', async () => {
    const before = urls().length;
    const n = (await app.state()).notices.length;
    await pick('row:dir:vault', 'Box のリンクをコピー');
    await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes('Box のリンクをコピーしました: https://app.box.com/folder/100')), { message: 'コピーしません' });
    assert.equal(await app.clipboard(), X('https://app.box.com/folder/100', ''));
    assert.equal(urls().length, before, 'ブラウザで開こうとしています');
  });

  it('コマンドパレットから、開いているメモを Box.com で表示できる（Box の外のときは出さない）', async () => {
    const before = urls().length;
    await app.openMemo('メモ');
    await app.command('このメモを Box.com で表示');
    await waitUntil(() => urls().length === before + 1, { message: 'ブラウザで開こうとしません' });
    assert.equal(urls().at(-1), X('https://app.box.com/file/400', 'https://app.box.com/file/300'));
  });

  it('Box 上に無いものは、開かずに理由を出す', async () => {
    const before = urls().length;
    // 「新しい.md」は、前のケースでほかのアプリとして書いたもの。アプリが拾って一覧に出すまで待つ（外の変更の待ち）
    await app.waitFor((s) => s.memos.some((m) => m.title === '新しい'), { timeout: EXTERNAL_TIMEOUT, message: '外で足したメモ「新しい」が一覧に出ません' });
    const n = (await app.state()).notices.length;
    await pick('row:memo:vault/新しい.md', 'Box.com で表示');
    await app.waitFor((s) => s.notices.slice(n).some((t) => t.includes(X('Box 上の場所が見つかりません', '開きました'))), { message: '理由が出ません' });
    assert.equal(urls().length, before, '開こうとしています');
  });
});

// （jade-rs）Electron 版の fileviewer/index.js 75 行: 画像の行は、1 回押すと仮開き、ダブルクリックで普通のタブで開く。
//   画像のタブはペインの全体がビューアで、題とパスは出さない（style.css 714 行 .fileview）
describe('（jade-rs）画像のタブの開き方と見た目', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { 'メモ.md': '本文\n', '図/a.svg': svg(400, 300), '図/b.svg': svg(400, 300, 'blue') },
      prefs: { treeExts: 'svg' },
    });
    await app.openMemo('メモ');
  });
  after(() => app?.kill());

  const row = (name) => `row:file:vault/図/${name}`;
  const tabOf = (s, name) => s.tabs.find((t) => t.file === `vault/図/${name}`);

  it('（jade-rs）画像を 1 回押すと仮開きのタブで開き、次に押した画像と入れ替わる。ダブルクリックで普通のタブになる', async () => {
    await app.click(row('a.svg'));
    let s = await app.waitFor((s) => s.viewer.view?.in_tab && tabOf(s, 'a.svg'), { message: '画像のタブが開きません' });
    assert.equal(tabOf(s, 'a.svg').preview, true, '1 回押した画像のタブが、仮開きになっていません');
    await app.click(row('b.svg'));
    s = await app.waitFor((s) => tabOf(s, 'b.svg')?.active, { message: '2 つ目の画像のタブが開きません' });
    assert.equal(tabOf(s, 'a.svg'), undefined, '仮開きの画像のタブが、次の画像と入れ替わっていません');
    await app.click(row('b.svg'), { clicks: 2 });
    await app.waitFor((s) => tabOf(s, 'b.svg')?.preview === false, { message: 'ダブルクリックで普通のタブになりません' });
  });

  it('（jade-rs）画像のタブには題とパスを出さず、タブの列のすぐ下から画像の画面にする', async () => {
    const stage = await app.target('#image-tab-stage');
    const s = await app.state();
    const tab = await app.target(`#tab-l-${s.tabs.findIndex((t) => t.active)}`);
    // 題（設定の題の大きさ。既定 22px）の大きさの字が、タブの列と画像の画面の間に無い
    const tall = (await app.painted('#pane-l')).glyphs.filter(({ bounds: [, y, , h] }) => y >= tab.y + tab.h && y + h <= stage.y && h >= 18);
    assert.equal(tall.length, 0, `題の大きさの字があります: ${JSON.stringify(tall.map((g) => g.bounds))}`);
    // タブの列と画像の画面の間は、書式の帯の分（約 36px）まで
    assert.ok(stage.y - (tab.y + tab.h) < 60, `タブの列と画像の画面の間が空きすぎています: ${stage.y - (tab.y + tab.h)}px`);
  });
});
