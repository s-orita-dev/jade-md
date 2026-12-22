// Electron 版の test/e2e/statusbar.test.js を書き起こしたもの。下の状態の帯（設定 → 本文 → 表示「保存の状態・文字数を、下の帯に表示する」。既定はオフ）
//   ・オフのときは、これまでどおり右下に重ねて出す（帯にしない・編集できるかの札は出さない）
//   ・オンのときは、編集画面の下の帯になり、本文に重ならない。編集できるか・保存の状態・倍率（100% 以外）・文字数と行数を出す
//   ・分割表示・最小のウィンドウ（760×480）・共有モード・閲覧専用でも、帯の中に収まる
// Electron 版は .e-status とその中の要素の getBoundingClientRect・textContent を読む。jade-rs は、描画のコードで付けた id
//   （帯 e-status、項目 e-mode・e-save・e-zoom・e-count。右下の表示の保存の状態は save-status、倍率は zoom-badge）の前の描画での枠と、
//   状態の statusbar の段（項目の文字と、本文のスクロールする所の枠。areas/statusbar.rs）を読む。
//   描いた字は文字を持たないので、項目の文字の数と、その項目の枠の中に描いた字の数が合うことも見る（状態の文字が画面と食い違わないように）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, known } from '../lib.mjs';

describe('下の状態の帯', () => {
  let app;
  const TEXT = '# a\n\n本文の行\n';
  before(async () => {
    // Electron 版の既定は情報パネルを閉じている（infopanel.js の ui.infoOpen が無ければ閉じる）。jade-rs の既定は開いている
    //   （ui_state.rs の show_panel）ので、同じ並び（サイドバーとペインだけ）から始める
    app = await App.launch({ files: { 'ノート/a.md': TEXT, 'ノート/b.md': '# b\n' }, uiState: { showPanel: false } });
    await app.openMemo('a');
    // 仮開きをやめる（分割したときに、タブを残すため）。名前の「a」が短く、タブの真ん中は閉じるボタンなので、左の端を押す
    const t = await app.target('#tab-l-0');
    await app.clickAt(t.x + 6, t.y + t.h / 2);
    await app.waitFor((s) => s.tabs.length === 1 && !s.tabs[0].preview, { message: '仮開きが解けません' });
  });
  after(() => app?.kill());

  const setPref = (k, v) => app.setPrefs({ [k]: v });
  const box = (e) => {
    const [x, y, w, h] = e.bounds;
    return { left: x, top: y, right: x + w, bottom: y + h, w, h };
  };
  // 項目の枠の中に描いた字の数（字の真ん中が枠の中にあるもの）
  async function glyphsIn(e) {
    const [x, y, w, h] = e.bounds;
    const p = await app.send('painted', { x, y, w, h });
    return p.glyphs.filter((g) => {
      const cx = g.bounds[0] + g.bounds[2] / 2;
      const cy = g.bounds[1] + g.bounds[3] / 2;
      return cx >= x && cx <= x + w && cy >= y && cy <= y + h;
    });
  }
  // ペインごとの帯の様子（Electron 版の bars と同じ項目）。glyphs: 項目の文字の数と描いた字の数が合うことも見る
  async function bars({ glyphs = false } = {}) {
    await app.send('frame');
    const s = await app.state();
    const els = await app.elements('');
    // 分割中はペインが panes の中に入る（panes/pane-l）ので、終わりの部分で見る
    const of = (path) => els.filter((e) => e.path === path || e.path.endsWith(`/${path}`));
    const at = (path) => of(path).find((e) => e.visible);
    // 項目は、縮んで見えなくなっていても描いた要素として数える（Electron 版の「hidden でない・display が none でない」）
    const any = (path) => at(path) ?? of(path)[0];
    const out = [];
    for (const p of [...s.statusbar.panes].sort((a, b) => a.pane.localeCompare(b.pane))) {
      const pane = at(p.pane);
      const bar = at(`${p.pane}/e-status`);
      assert.ok(pane && bar, `${p.pane} の帯が描かれていません`);
      const item = (...ids) => ids.map((id) => any(`${p.pane}/e-status/${id}`)).find(Boolean) ?? null;
      const mode = item('e-mode');
      const save = item('e-save', 'save-status');
      const zoom = item('e-zoom', 'zoom-badge');
      const count = item('e-count');
      // 状態の文字があるのに描いていない（または、その逆）なら、状態が画面と食い違っている
      for (const [name, el, text] of [['札', mode, p.mode], ['保存の状態', save, p.save], ['倍率', zoom, p.zoom]]) {
        assert.equal(!!el, text != null, `${p.pane} の${name}: 状態（${text}）と描いた要素が食い違っています`);
      }
      if (glyphs) {
        for (const [name, el, text] of [['札', mode, p.mode], ['保存の状態', save, p.save], ['倍率', zoom, p.zoom], ['文字数', count, p.count]]) {
          if (!el || text == null) continue;
          const n = [...text.replace(/\s/g, '')].length;
          assert.equal((await glyphsIn(el)).length, n, `${p.pane} の${name}（${text}）の字の数が、描いた字の数と合いません`);
        }
      }
      const r = box(bar);
      const pr = box(pane);
      const [bx, by, bw, bh] = p.body;
      const items = [mode, save, zoom, count].filter(Boolean);
      out.push({
        // 帯（ペインの左右いっぱい）なら static、右下に重ねた小さな表示なら absolute（Electron 版の position）
        position: r.left - pr.left <= 32 && pr.right - r.right <= 32 ? 'static' : 'absolute',
        mode: mode ? p.mode : null,
        save: save ? p.save : null,
        zoom: zoom ? p.zoom : null,
        count: p.count,
        // 帯の下端がペインの下端に付き、本文（スクロールする所）の下端が帯の上端より上
        // 帯は紙の下の端に付く（紙は、ペインの下の端から 8px と縁の 1px 内側）
        atBottom: Math.abs(r.bottom - (pr.bottom - 9)) <= 1.5,
        noOverlap: by + bh <= r.top + 0.5,
        // 帯に出した項目が、帯の左右からはみ出していない（文字数・行数は切らずに見せる）
        inside: items.every((el) => box(el).left >= r.left - 0.5 && box(el).right <= r.right + 0.5),
        // 文字数・行数の字が、どれも切れずに描かれている（Electron 版の scrollWidth <= clientWidth）
        countWhole: count
          ? (await glyphsIn(count)).every((g) => g.visible[2] >= g.bounds[2] - 0.5 && g.visible[3] >= g.bounds[3] - 0.5) &&
            (await glyphsIn(count)).length === [...p.count.replace(/\s/g, '')].length
          : null,
        bodyLeft: bx,
        bodyWidth: bw,
      });
    }
    return out;
  }

  it('既定はオフで、右下に重ねて出す（帯にしない・編集できるかの札は出さない）', async () => {
    const [b] = await bars({ glyphs: true });
    assert.equal(b.position, X('absolute', 'static'));
    assert.equal(b.mode, null);
    assert.equal(b.save, null, '開いたまま、まだ編集していないのに保存の状態が出ている');
  });

  it('オンにすると、ペインの下の帯になり、編集できるか・保存の状態・文字数と行数を出す。倍率は 100% 以外のときだけ', async () => {
    await setPref('statusBar', true);
    let [b] = await bars({ glyphs: true });
    assert.deepEqual(
      { position: b.position, mode: b.mode, save: b.save, zoom: b.zoom, count: b.count, atBottom: b.atBottom, noOverlap: b.noOverlap, inside: b.inside },
      { position: 'static', mode: '編集', save: '保存済み', zoom: null, count: X('7 文字　4 行', '7 文字　3 行'), atBottom: true, noOverlap: true, inside: true },
    );
    // 編集すると未保存、倍率を変えると倍率が出る
    await app.setDoc(TEXT + 'x');
    await app.zoom(1); // Ctrl+; と同じ
    await app.waitFor((s) => s.statusbar.panes[0].zoom !== null, { message: '倍率が出ません' });
    [b] = await bars({ glyphs: true });
    assert.equal(b.save, '未保存の変更あり');
    assert.match(b.zoom, /^\d+%$/);
    assert.equal(b.inside, true);
    await app.zoom(0);
    await app.setDoc(TEXT);
  });

  it('閲覧専用では、左端の札が「閲覧専用」になり、保存の状態には添えない', async () => {
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.statusbar.panes[0].mode === '閲覧専用', { message: '閲覧専用の札になりません' });
    const [b] = await bars({ glyphs: true });
    assert.equal(b.mode, X('閲覧専用', '編集'));
    assert.equal(b.save.includes('閲覧専用'), false, `保存の状態にも「閲覧専用」が出ている（${b.save}）`);
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.statusbar.panes[0].mode === '編集', { message: '閲覧専用が解けません' });
  });

  it('分割表示・最小のウィンドウ（760×480）でも、どのペインでも帯の中に収まり、本文に重ならない', async () => {
    await app.command('画面を右に分割');
    await app.waitFor((s) => s.statusbar.split, { message: '分割されません' });
    if ((await app.state()).statusbar.panes.length < 2) await app.click('row:memo:vault/ノート/b.md');
    await app.waitFor((s) => s.statusbar.panes.length === 2, { message: '両方のペインにメモが出ません' });
    // ウィンドウの最小の大きさ（Electron 版の main/window.js の MIN_WIDTH・MIN_HEIGHT）。窓の中の大きさにする
    await app.resize(760, 480);
    await app.waitFor((s) => s.viewport.every((v, i) => Math.abs(v - [760, 480][i]) <= 1), { message: '窓が 760×480 になりません' });
    try {
      for (const theme of ['light', 'dark']) {
        await setPref('appearance', theme);
        await app.waitFor((s) => s.theme === `stone-${theme}`, { message: `${theme} にならない` });
        const got = await bars();
        assert.equal(got.length, X(2, 3), `${theme}: 帯が 2 つのペインに無い`);
        for (const [i, b] of got.entries()) {
          assert.deepEqual([b.atBottom, b.noOverlap, b.inside, b.countWhole], [true, true, true, true], `${theme}: ${i + 1} つ目のペインの帯（${JSON.stringify(b)}）`);
        }
      }
    } finally {
      await setPref('theme', 'dark');
      await app.resize(...app.viewport0);
      await app.waitFor((s) => s.viewport[0] > 1000, { message: '窓の大きさが戻りません' });
      // Electron 版は分割を閉じるのを確かめの後に置く。落ちたとき（-Break など）に続くケースが分割のまま始まらないよう、ここで閉じる
      await app.command('分割を閉じる');
      await app.waitFor((s) => !s.statusbar.split, { message: '分割が閉じません' });
    }
  });

  // 表（docs/parity-e2e.tsv）に行の無いケース。上のケースを、情報パネルを開いたまま（jade-rs の既定）で見る。
  //   情報パネルの分だけペインが狭くなっても、帯の項目が帯から切れない
  //   760×480 では、左端の列 44px・サイドバー 280px・情報パネル 200px（Electron 版と同じ）で、ペインの所は 236px になる。
  //   jade-rs は 2 つのペインを 114px ずつに縮め、帯（80px）から文字数・行数（84px ほど）がはみ出して右が切れる。
  //   Electron 版は .pane に min-width: 200px（style.css 319 行）があり、#main の overflow: hidden（style.css 274 行）で
  //   右のペインの 164px ほどが切れて隠れる（CSS から読んだもの。Electron 版で撮ってはいない）。帯を縮める決まりは、
  //   ブロックの形の行数を省くもの（shapes.css 600〜609 行。jade-rs にもある）だけで、窓枠・帳面は帯の overflow: hidden で切る。
  //   アプリバーを無くした形（2026-12-02）で、窓が狭くて分割しているときはサイドバーを描く上で先に畳むようにしたので
  //   （app/sidebar.rs の sidebar_yields）、2 つのペインが広がって帯が収まる。それまでは落ちると分かっている印（迷う・直さない）を付けていた
  it('（jade-rs）情報パネルを開いたまま、分割表示・最小のウィンドウ（760×480）にしても、どのペインでも帯の中に収まる', async () => {
    await app.click('#tb-info');
    await app.command('画面を右に分割');
    await app.waitFor((s) => s.statusbar.split, { message: '分割されません' });
    if ((await app.state()).statusbar.panes.length < 2) await app.click('row:memo:vault/ノート/b.md');
    await app.waitFor((s) => s.statusbar.panes.length === 2, { message: '両方のペインにメモが出ません' });
    // 窓の大きさは土台の resize（core）で変え、core の viewport で見る
    await app.resize(760, 480);
    await app.waitFor((s) => s.viewport.every((v, i) => Math.abs(v - [760, 480][i]) <= 1), { message: '窓が 760×480 になりません' });
    try {
      assert.ok(await app.shown('#side-panel'), '情報パネルが開いていません');
      // 前提: 狭い窓の分割なので、サイドバーを描く上で先に畳んでいる（このケースが通るのは、その分ペインが広がるから）
      assert.ok((await app.state()).sidebar?.yielded, '前提: 760×480 の分割で、サイドバーを先に畳んでいない');
      for (const theme of ['light', 'dark']) {
        await setPref('appearance', theme);
        await app.waitFor((s) => s.theme === `stone-${theme}`, { message: `${theme} にならない` });
        const got = await bars();
        assert.equal(got.length, X(2, 3), `${theme}: 帯が 2 つのペインに無い`);
        for (const [i, b] of got.entries()) {
          assert.deepEqual([b.atBottom, b.noOverlap, b.inside, b.countWhole], [true, true, true, true], `${theme}: ${i + 1} つ目のペインの帯（${JSON.stringify(b)}）`);
        }
      }
    } finally {
      await setPref('theme', 'dark');
      await app.resize(...app.viewport0);
      await app.waitFor((s) => s.viewport[0] > 1000, { message: '窓の大きさが戻りません' });
      await app.command('分割を閉じる');
      await app.waitFor((s) => !s.statusbar.split, { message: '分割が閉じません' });
      await app.click('#tb-info');
    }
  });

  it('共有モードでも、帯はペインの下に出る', async () => {
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    const got = await bars();
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
    assert.equal(got.length, 1);
    assert.deepEqual([got[0].position, got[0].atBottom, got[0].noOverlap, got[0].inside], X(['static', true, true, true], ['absolute', true, true, true]));
  });

  it('オフに戻すと、右下の表示に戻る（保存の状態は、まだ編集していなければ出さない）', async () => {
    await setPref('statusBar', false);
    const [b] = await bars();
    assert.equal(b.position, X('absolute', 'static'));
    assert.equal(b.mode, null);
  });
});
