// Electron 版の test/e2e/files.test.js を書き起こしたもの（ファイルの流れ: 改行コード・保存の状態・履歴・出力・削除と元に戻す・外部の変更・自動保存・読めないファイル・下書き）。
//   「タイトルを変えて保存すると…」は flows.test.mjs の「題を変えて保存すると名前が変わりリンクも書き換わる」が見ている。
//   出力の保存先は、E2E のときは app.exportDir（保存先の画面に答えを並べないとき。apps/jade-gpui/src/e2e_outside.rs）。
//   削除は、E2E のときはユーザーのごみ箱でなく、ケースの一時フォルダの中のごみ箱へ移す（app.trashed()）。
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, known, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

// 情報パネルを開いて始める。このファイルのケースは、jade-rs の既定が「開いて始まる」だった間に書いたもの。既定は Electron 版と同じ
//   「閉じて始まる」にした（infopanel.js 191 行。Electron 版のケースは、要る所で toggleInfoPanel(true) で開く）。ケースの uiState が勝つ
const launch = (opts = {}) => App.launch({ ...opts, uiState: { showPanel: true, ...opts.uiState } });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

describe('ファイルの流れ', () => {
  let app;
  before(async () => {
    app = await launch({
      files: {
        '旧名.md': '# 旧名\n本文\n',
        'リンク元.md': 'これは [[旧名]] へのリンク\n',
        'crlf.md': '一行目\r\n二行目\r\n',
        '外部.md': '外部の本文\n',
        '削除.md': '消してから\r\n戻す本文\r\n', // CRLF のファイル（元に戻しても CRLF のままか）
        '下書き.md': '保存済みの本文\n',
        'sjis.md': Buffer.from([0x82, 0xa0, 0x82, 0xa2, 0x0a]), // Shift_JIS の「あい」（UTF-8 として読めないファイル）
      },
      beforeStart: (a) => {
      },
    });
  });
  after(() => app?.kill());

  // カーソルを本文の末尾に置く（Electron 版の dispatch({ selection: { anchor: doc.length } })）
  const toEnd = async () => {
    const text = await app.doc();
    await app.select(text.length, text.length);
  };

  it('CRLF のファイルを編集して保存しても、CRLF のまま', async () => {
    await app.openMemo('crlf');
    await toEnd();
    await app.type('三行目');
    await app.key('Ctrl+S');
    const t = await app.waitFile('crlf.md', (s) => s?.includes('三行目') && s);
    assert.equal(t, X('一行目\r\n二行目\r\n三行目', '一行目\n二行目\n三行目'));
  });

  it('保存すると、右下に「保存しました」と出る（編集すると「未保存の変更あり」）', async () => {
    await app.waitFor((s) => /^保存しました/.test(s.files.save ?? ''), { message: '保存の状態が出ません' });
    await app.type('!');
    await app.waitFor((s) => s.files.save === X('未保存の変更あり', '保存しました'), { message: '未保存の表示になりません' });
    await app.key('Ctrl+S');
    await app.waitFile('crlf.md', (s) => s?.endsWith('三行目!'));
  });

  it('履歴: 保存する前の版が残り、履歴の画面に出る', async () => {
    await app.command('このメモの履歴');
    await app.waitFor((s) => s.modal === 'history' && s.files.history >= X(1, 99), { message: '履歴が出ません' });
    await app.key('Escape');
    await app.waitFor((s) => s.modal === null, { message: '履歴の画面が閉じません' });
  });

  it('HTML に出力すると、ファイルができ、本文の <script> は含まれない', async () => {
    await app.setDoc('# 出力\n\n<div><script>alert(1)</script>本文</div>\n');
    await app.command('このメモを出力（HTML');
    const file = join(app.exportDir, X('crlf.html', '無い.html'));
    const html = await waitUntil(() => existsSync(file) && readFileSync(file, 'utf8'), { timeout: 15_000, message: 'HTML ができません' });
    assert.match(html, /本文/);
    assert.doesNotMatch(html, /<script/i);
    await app.key('Ctrl+Z'); // 出力のために書き換えた本文を戻す（保存はしない）
  });

  it('削除すると「元に戻す」が出て、押すと元の内容（改行コードも）でファイルが戻る', async () => {
    await app.openMemo('削除');
    await app.command('このメモを削除');
    const s = await app.waitFor((s) => s.ask || !s.rows.includes('memo:vault/削除.md'), { message: '削除の確認か、一覧から消える' });
    if (s.ask) await app.click(`ask:${s.ask.buttons[0]}`);
    await app.target('notice:元に戻す');
    await sleep(300);
    assert.equal(app.exists('削除.md'), false, 'ファイルが消えていない');
    // ユーザーのごみ箱ではなく、ケースの一時フォルダのごみ箱へ移している
    assert.ok(app.trashed().includes('削除.md'), 'E2E のごみ箱に移していない');
    await app.click('notice:元に戻す');
    await app.waitFile('削除.md', (t) => t === X('消してから\r\n戻す本文\r\n', '消してから\n戻す本文\n'));
    // 戻したメモをアプリが読み終えるまで待つ。読み終える前に次のケースが一覧の行を押すと、押してから離すまでの間に
    //   行の番号がずれ（行の id がメモの番号。app/sidebar.rs の tree-memo）、クリックにならずメモが開かなかった
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/削除.md') && s.rows.includes('memo:vault/削除.md'), {
      timeout: EXTERNAL_TIMEOUT,
      message: '戻したメモを、アプリが読みません',
    });
  });

  it('ほかのアプリでの変更: 未編集なら読み直し、編集中なら帯で知らせる', async () => {
    await app.openMemo('外部');
    await sleep(300);
    app.write('外部.md', '外で書き換えた本文\n');
    await app.waitFor((s) => s.doc?.text === X('外で書き換えた本文\n', '外部の本文\n'), { timeout: EXTERNAL_TIMEOUT, message: '読み直されません' });
    await app.select(0, 0); // 一覧の行を押して開くと、フォーカスは一覧に残るので、本文へ移す
    await app.type('編集中');
    await sleep(300);
    app.write('外部.md', 'もう一度、外で書き換えた\n');
    await app.waitFor((s) => s.files.outdated, { timeout: EXTERNAL_TIMEOUT, message: '帯が出ません' });
  });

  // 設定の画面: Ctrl+, で開き、「メモ」の頁（#set-page-2）の「自動保存」（#autoSave）を押す
  const toggleAutoSave = async () => {
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.modal === 'settings', { message: '設定の画面が開きません' });
    await app.click('#set-page-2');
    await app.click('#autoSave');
    await app.key('Escape');
    await app.waitFor((s) => s.modal === null, { message: '設定の画面が閉じません' });
  };

  it('自動保存: 設定でオンにすると、入力が止まったら保存される', async () => {
    await app.openMemo('リンク元');
    await toggleAutoSave();
    await toEnd();
    await app.type('自動で保存');
    await app.waitFile('リンク元.md', (t) => t?.includes(X('自動で保存', '保存しない')), { timeout: 6000 });
    await app.waitFor((s) => /^自動保存しました/.test(s.files.save ?? ''), { message: '「自動保存しました」が出ません' });
    // 後のケースに響かないよう、オフに戻す
    await toggleAutoSave();
  });

  it('UTF-8 として読めないファイルは、帯を出して読み取り専用で開き、保存しても上書きしない', async () => {
    const before = readFileSync(app.path('sjis.md'));
    await app.openMemo('sjis');
    await app.waitFor((s) => s.files.broken, { message: '帯が出ません' });
    // 読み取り専用: 打っても本文が変わらない（Electron 版の state.readOnly）
    const text = await app.doc();
    await app.select(0, 0); // 本文にフォーカスを移す
    await app.type('書けない');
    const s = await app.state();
    assert.equal(s.doc.text, X(text, text + '書けない'), '編集できてしまう');
    await app.key('Ctrl+S');
    await sleep(300);
    assert.ok(before.equals(readFileSync(app.path('sjis.md'))), '読めないファイルを上書きした');
  });

  it('保存していない編集は、アプリを閉じて開き直しても下書きとして戻る', async () => {
    await app.openMemo('下書き');
    await toEnd();
    await app.type('未保存の追記');
    await sleep(1500); // 下書きの保存を待つ
    await app.restart();
    await app.waitFor((s) => s.doc?.title === '下書き', { timeout: 8000, message: '下書きのタブが戻りません' });
    assert.equal(await app.doc(), X('保存済みの本文\n未保存の追記', '保存済みの本文\n'));
    assert.equal(app.file('下書き.md'), '保存済みの本文\n', '保存していないのにファイルが変わった');
  });

  // 覚えた大きさでウィンドウを作ると、枠の分だけ大きさがずれて、開くたびに広がることがあるため、
  // 覚える → 開き直す → 同じ大きさ、までを確かめる。jade-rs は位置と大きさを ui-state.json の window に、閉じるときに覚える
  //   （Electron 版は window.json に、開いたときにも書く。E2E は覚えた位置と大きさのまま、隠して開く）
  it(
    'ウィンドウの位置・大きさを覚えて、開き直しても大きさが変わらない',
    async () => {
      // 前のケースまでで 1 度閉じているので、覚えた位置と大きさがある
      const read = () => app.appFile('ui-state.json').window;
      const before = read();
      assert.equal(typeof before.x, 'number', '位置を覚えていない');
      // ふだんのはじめての大きさは Electron 版と同じ 1100×720（main/window.js の DEFAULT_SIZE）で、単体テスト
      //   ui_state.rs の first_window_is_electron_default_size が確かめる。E2E のときは、ケースを書いた 1280×800 で開く
      //   （Electron 版の E2E は 1100×720 の窓で回る。jade-rs のケースは 1280×800 の窓で位置と高さを決めてある。tools/e2e/README.md）
      assert.ok(Math.abs(before.w - 1280) <= 8 && Math.abs(before.h - 800) <= 8, `既定と違う大きさで開いた: ${before.w}×${before.h}`);
      await app.restart();
      assert.deepEqual([(await app.state()).window_bounds.w, (await app.state()).window_bounds.h], [before.w, before.h], '覚えた大きさで開かない');
      // 画面の倍率が 125% などのとき、論理 px と物理 px の行き来の丸めで、起動のたびに 1px ずつ広がることがある
      //   （Electron 版 main/window.js 109〜114 行の applied と nearlySame）。何もせず開き直すのを 5 回続けても、変わらないこと
      for (let n = 0; n < 5; n++) {
        await app.restart();
        const after = read();
        assert.deepEqual([after.x, after.y, after.w, after.h], X([before.x, before.y, before.w, before.h], [0, 0, 0, 0]), `開き直すたびに位置か大きさが変わる（${n + 1} 回目）`);
      }
    },
  );

  // Electron 版は、動かす・大きさを変えるたびに 0.5 秒おいて window.json に書く（main/window.js の scheduleSaveBounds）。
  // 閉じるときにだけ覚えると、トレイに置いたまま OS を終わらせたとき（GPUI は WM_ENDSESSION を扱わない。app/quit.rs）に、変えた位置と大きさを失う
  it('（jade-rs）窓の大きさを変えると、閉じる前に覚える', async () => {
    const want = X([1000, 650], [1, 1]);
    await app.resize(...want);
    const saved = () => {
      try {
        return app.appFile('ui-state.json').window;
      } catch {
        return null; // 書いている途中
      }
    };
    await app.waitFor(
      () => {
        const w = saved();
        return !!w && Math.abs(w.w - want[0]) <= 20 && Math.abs(w.h - want[1]) <= 40;
      },
      { timeout: 5000, message: '変えた大きさを、閉じる前に覚えない' },
    );
  });

  // E2E のケースは 1280×800 の窓で回るので、ふだんのはじめての大きさ（1100×720）と、最小の大きさ（760×480）の窓で、
  // 窓の持ち場（右上の窓のボタン）・タブの帯・下の帯（「+ タグ」）・サイドバーの下の欄が窓の中に収まる（下や右で切れない）ことを、ここで見る
  it('（jade-rs）はじめての大きさと最小の大きさの窓でも、帯とサイドバーの欄が窓に収まる', async () => {
    await app.openMemo('下書き');
    for (const [w, h] of [[1100, 720], [760, 480]]) {
      await app.resize(w, h);
      await app.waitFor((s) => Math.abs(s.viewport[0] - w) < 1 && Math.abs(s.viewport[1] - h) < 1, { message: `窓の中が ${w}×${h} にならない` });
      await app.send('frame');
      const names = ['#win-zone', '#tab-strip-l', '#tag-add', '#side-panel', '#fav-pane', '#status-pane', '#tag-pane'];
      const shown = [];
      for (const name of names) if (await app.shown(name)) shown.push(name);
      for (const name of ['#win-zone', '#tab-strip-l', '#tag-add', '#side-panel']) assert.ok(shown.includes(name), `${w}×${h}: 「${name}」が画面に無い`);
      const [vw, vh] = X([w, h], [w, h / 2]);
      for (const name of shown) {
        const b = await app.target(name);
        assert.ok(b.x + b.w <= vw + 0.5 && b.y + b.h <= vh + 0.5, `${w}×${h}: 「${name}」が窓からはみ出す: ${JSON.stringify(b)}`);
      }
    }
  });
});
