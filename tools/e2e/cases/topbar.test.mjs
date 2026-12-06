// （jade-rs）一番上の段の持ち場の約束（tools/e2e/topbar.mjs）を、形とテーマ・ペインの数・サイドバーの開閉・窓の幅・閲覧専用・
//   字を打つ欄と上に出る物で振って確かめる。アプリバーを無くした形は、Electron 版とわざと違える（docs/PARITY.md）。
//   試作の窓で、右のペインの鍵・分割が窓のボタンの下に入る、をユーザーが見つけた（2026-12-02）。持ち場の決まりは app/titlebar.rs
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';
import { topRowProblems, topRowControlProblems } from '../topbar.mjs';

const FILES = {
  'ノート/サンプル.md': '# サンプル\n\n本文の段落。\n',
  'ノート/別のメモ.md': '# 別のメモ\n',
  '仕事/議事録.md': '# 議事録\n',
  '仕事/手順書.md': '# 手順書\n',
  '仕事/見積.md': '# 見積\n',
  'メモ.md': '# メモ\n',
};
const TABS = ['vault/ノート/サンプル.md', 'vault/ノート/別のメモ.md', 'vault/仕事/議事録.md', 'vault/仕事/手順書.md', 'vault/仕事/見積.md'];
const H = 800;
// 窓の幅は、下限（ui_state.rs の WINDOW_MIN 760）から 1920 まで 40px 刻み
const WIDTHS = [];
for (let w = 760; w <= 1920; w += 40) WIDTHS.push(w);
const CONFIGS = [['light', 'frame'], ['dark', 'frame'], ['light', 'block'], ['dark', 'block'], ['ledger', 'frame']];

describe('（jade-rs）一番上の段の持ち場', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: FILES,
      prefs: { theme: 'light', shape: 'frame' },
      uiState: { tabs: TABS, rightTabs: ['vault/メモ.md'], activeRight: false, showPanel: false },
    });
    await app.key('Ctrl+3');
  });
  after(() => app?.kill());

  // 帯の幅は配置が決まった後に測るので、2 コマ描いてから見る
  const settle = async () => {
    await app.send('frame');
    await app.send('frame');
  };

  it('（jade-rs）形とテーマ・ペインの数・サイドバーの開閉・窓の幅を振っても、部品が持ち場の外に出ず、ボタンが重ならない', async () => {
    const found = [];
    for (const panes of [2, 1]) {
      if (panes === 1) {
        await app.resize(1600, H);
        await settle();
        await app.click((await app.shown('#tab-close-pane-1')) ? '#tab-close-pane-1' : '#tab-close-pane-0');
        await app.waitFor((s) => !s.other_tabs, { message: '分割が閉じない（前提）' });
      }
      for (const [theme, shape] of CONFIGS) {
        await app.setPrefs({ theme, shape });
        for (const sidebar of [true, false]) {
          for (const w of WIDTHS) {
            await app.resize(w, H);
            await settle();
            found.push(...(await topRowProblems(app, `ペイン ${panes}・${theme}・${shape}・サイドバー${sidebar ? '開' : '閉'}・幅 ${w}`)));
          }
          await app.key('Ctrl+Shift+B');
          await settle();
        }
      }
    }
    await app.resize(1280, H);
    assert.deepEqual(found, X([], ['（破れ）']), '持ち場の約束が破れた');
  });

  it('（jade-rs）閲覧専用の間は、道具をたたむ幅でも鍵の印が見えている', async () => {
    const found = [];
    const s = await app.state();
    if (!Array.isArray(s.other_tabs)) {
      await app.key('Ctrl+\\');
      await app.waitFor((x) => Array.isArray(x.other_tabs), { message: '分割になりません（前提）' });
    }
    await app.key('Ctrl+Shift+E');
    await app.waitFor((x) => x.doc?.locked, { message: '閲覧専用にならない（前提）' });
    for (const w of WIDTHS.filter((w) => w <= 1240)) {
      await app.resize(w, H);
      await settle();
      found.push(...(await topRowProblems(app, `閲覧専用・幅 ${w}`)));
    }
    await app.key('Ctrl+Shift+E');
    await app.resize(1280, H);
    assert.deepEqual(found, X([], ['（破れ）']), '鍵の印が消えた');
  });

  // 狭い帯では ＋・鍵・分割を「…」1 つにたたむ（閲覧専用の間は鍵の印だけ残す）。「…」のメニューから同じことができる（app/panes.rs の top_row_folds）
  it('（jade-rs）狭い帯では ＋・鍵・分割を「…」にたたみ、「…」のメニューから閲覧専用と分割を閉じるができる。広げると戻る', async () => {
    await app.setPrefs({ theme: 'light', shape: 'frame' });
    if (!(await app.state()).sidebar?.shown) await app.key('Ctrl+Shift+B');
    if (!Array.isArray((await app.state()).other_tabs)) {
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    }
    // 右のペインを操作中にする（右のペインは窓の持ち場に接し、760px の分割では「…」にたたむ。左のペインは、タブ 1 枚が入る間は
    //   たたまない。2026-12-02 のユーザーの決め「もうちょっとギリギリまで」）
    if ((await app.state()).active_left) await app.click('#tab-r-0');
    await app.waitFor((s) => !s.active_left, { message: '右のペインに移れない（前提）' });
    // 760px の分割では、サイドバーを描く上で先に畳む（設定の開閉は変えない）。トグルを押すと、畳んだままでも開く
    const narrowWithSidebar = async () => {
      await app.resize(760, H);
      await settle();
      const s = await app.state();
      assert.deepEqual([s.sidebar.shown, s.sidebar.yielded, s.sidebar.drawn], [true, true, false], '760px の分割で、サイドバーを先に畳んでいない');
      await app.key('Ctrl+Shift+B');
      await app.waitFor((x) => x.sidebar.drawn, { message: '畳んでいる間に、トグルで開けない' });
      await settle();
    };
    await narrowWithSidebar();
    const shown = async (id) => !!(await app.elements(id)).find((e) => e.id === id && e.visible && e.visible[2] > 4);
    const narrow = { more: await shown('tab-more-0'), plus: await shown('tab-new-0'), lock: await shown('tab-lock-0'), split: await shown('tab-close-pane-0') };
    assert.deepEqual(narrow, { more: true, plus: false, lock: false, split: false }, '760px の右のペインで、たたんでいない');
    // 「…」 → 閲覧専用にする → 鍵の印が出る
    await app.click('#tab-more-0');
    await app.click('menu:閲覧専用にする');
    await app.waitFor((s) => s.doc?.locked, { message: '「…」のメニューで閲覧専用にならない' });
    await settle();
    assert.ok(await shown('tab-lock-mark-0'), '閲覧専用なのに、たたんだ帯に鍵の印が無い');
    await app.click('#tab-more-0');
    await app.click('menu:編集できるようにする');
    await app.waitFor((s) => !s.doc?.locked, { message: '「…」のメニューで編集できるようにならない' });
    // 広げると、＋・鍵・分割に戻る。サイドバーも、畳むのをやめて描く
    await app.resize(1600, H);
    await settle();
    assert.deepEqual(
      { more: await shown('tab-more-0'), plus: await shown('tab-new-0'), split: await shown('tab-close-pane-0'), side: (await app.state()).sidebar.drawn },
      { more: false, plus: true, split: true, side: true },
      '1600px で、たたんだまま',
    );
    // 狭めて「…」 → 分割を閉じる
    await narrowWithSidebar();
    await app.click('#tab-more-0');
    await app.click('menu:分割を閉じる');
    await app.waitFor((s) => !s.other_tabs, { message: '「…」のメニューで分割が閉じない' });
    await app.resize(1280, H);
  });

  // 畳んでいる間にトグルで開いて、もう一度トグルで閉じたら、閉じたことを設定に覚える（広げても出さない）。束 A のレビュー
  it('（jade-rs）狭い窓の分割で畳んだサイドバーを、トグルで開いて閉じると、閉じたことを覚え、広げても出さない', async () => {
    if (!(await app.state()).sidebar.shown) await app.key('Ctrl+Shift+B');
    if (!Array.isArray((await app.state()).other_tabs)) {
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    }
    await app.resize(760, H);
    await settle();
    await app.waitFor((s) => s.sidebar.shown && s.sidebar.yielded && !s.sidebar.drawn, { message: '760px の分割で、サイドバーを先に畳んでいない（前提）' });
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => s.sidebar.drawn, { message: '畳んでいる間に、トグルで開けない' });
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => !s.sidebar.drawn && !s.sidebar.shown, { message: 'トグルで閉じても、閉じた設定にならない' });
    await waitUntil(() => app.appFile('ui-state.json').showSidebar === false, { message: '閉じた状態が保存されない' });
    await app.resize(1600, H);
    await settle();
    assert.equal((await app.state()).sidebar.drawn, false, '閉じたのに、広げたらサイドバーが出た');
    await app.key('Ctrl+Shift+B');
    await app.waitFor((s) => s.sidebar.drawn, { message: 'サイドバーが開かない（後始末）' });
    await app.resize(1280, H);
    await settle();
    // 後始末: 分割を閉じる（次のケースは、分割していない 760px でサイドバーの検索を見る）
    await app.click((await app.shown('#tab-close-pane-1')) ? '#tab-close-pane-1' : '#tab-close-pane-0');
    await app.waitFor((s) => !s.other_tabs, { message: '分割が閉じない（後始末）' });
  });

  it('（jade-rs）パレット・サイドバーの検索・右クリックのメニュー・設定・確認の画面は、切れず、字を打つ欄は持ち場に重ならない', async () => {
    const found = [];
    for (const w of [760, 1000, 1600]) {
      await app.resize(w, H);
      await settle();
      await app.key('Ctrl+P');
      await app.waitFor((s) => s.quick !== null && s.focus === 'quick', { message: 'パレットが開いて、入力欄にフォーカスが入る' });
      await app.type('メモ');
      await settle();
      found.push(...(await topRowProblems(app, `パレット・幅 ${w}`)));
      await app.key('Escape');
      await app.click('#search-field');
      await app.type('メモ');
      await settle();
      found.push(...(await topRowProblems(app, `サイドバーの検索・幅 ${w}`)));
      await app.key('Escape');
      const tab = await app.target('#tab-l-0');
      await app.clickAt(tab.x + 10, tab.y + tab.h / 2, { button: 'right' });
      await settle();
      found.push(...(await topRowProblems(app, `タブの右クリックのメニュー・幅 ${w}`)));
      await app.key('Escape');
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings, { message: '設定が開く' });
      await settle();
      found.push(...(await topRowProblems(app, `設定・幅 ${w}`)));
      await app.key('Escape');
      await app.waitFor((s) => !s.settings, { message: '設定が閉じる' });
    }
    // 確認の画面: 打って未保存にしたタブを閉じる
    await app.resize(760, H);
    await settle();
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.focus === 'editor', { message: '新規メモの本文にフォーカスが入らない（前提）' });
    await app.type('あ');
    await app.waitFor((s) => s.doc?.dirty, { message: '未保存にならない（前提）' });
    await app.key('Ctrl+W');
    await app.waitFor((s) => s.ask, { message: '確認の画面が出ない（前提）' });
    await settle();
    found.push(...(await topRowProblems(app, '確認の画面・幅 760')));
    await app.key('Escape');
    await app.resize(1280, H);
    assert.deepEqual(found, X([], ['（破れ）']), '上に出る物・字を打つ欄が隠れた');
  });
});

// 「…」にたたむ境（2026-12-02 の親の頼み）。ユーザーの試し（ブロック・分割・右のペインにタブ 1 枚・ペインの幅 510px ほど）で、
//   タブの右に 170px ほど空いているのに「…」になった。足りないときは 3 段で縮む: タブの並び（選んだタブ 1 枚まで）→ 掴み代（56→16px）→
//   「…」にたたむ（app/panes.rs の top_row_folds・top_row_bar）
describe('（jade-rs）「…」にたたむ境', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: FILES,
      prefs: { theme: 'dark', shape: 'block' },
      uiState: { tabs: TABS.slice(0, 2), rightTabs: ['vault/メモ.md'], activeRight: false, showPanel: false },
    });
    if (!Array.isArray((await app.state()).other_tabs)) throw new Error('分割で始まらない（前提）');
  });
  after(() => app?.kill());

  const settle = async () => {
    await app.send('frame');
    await app.send('frame');
  };
  const shown = async (id) => !!(await app.elements(id)).find((e) => e.id === id && e.visible && e.visible[2] > 4);
  // 右のペインの選んだタブが、欠けずに見えているか
  const tabWhole = async () => {
    const t = (await app.elements('tab-r-0')).find((e) => e.id === 'tab-r-0');
    return !!t?.visible && t.visible[2] >= t.bounds[2] - 1;
  };

  it('（jade-rs）ブロック・窓 1100px・分割で、右のペインにタブ 1 枚なら、鍵と分割が見えていて、選んだタブが欠けない', async () => {
    await app.resize(1100, H);
    await settle();
    const got = { more: await shown('tab-more-0'), lock: await shown('tab-lock-0'), split: await shown('tab-close-pane-0'), tab: await tabWhole() };
    assert.deepEqual(got, X({ more: false, lock: true, split: true, tab: true }, { more: '（破れ）' }), '窓 1100px の分割の右のペインで「…」にたたんだ');
    assert.deepEqual(await topRowProblems(app, '幅 1100'), [], '持ち場の約束が破れた');
  });

  it('（jade-rs）窓を 10px ずつ狭めると、たたむ直前までタブは欠けず鍵と分割が見え、たたんだ後は戻らない。境で描き直しが続かない', async () => {
    const found = [];
    let folded = false;
    let yielded = null;
    for (let w = 1280; w >= 760; w -= 10) {
      await app.resize(w, H);
      await settle();
      const s = await app.state();
      // サイドバーを先に畳んだら、ペインが広がるので、たたむ・たたまないを数え直す
      if (s.sidebar.yielded !== yielded) {
        yielded = s.sidebar.yielded;
        folded = false;
      }
      const more = await shown('tab-more-0');
      if (!more) {
        if (folded) found.push(`幅 ${w}: 狭めたのに「…」から戻った`);
        if (!(await shown('tab-lock-0')) || !(await shown('tab-close-pane-0'))) found.push(`幅 ${w}: たたんでいないのに、鍵か分割が見えない`);
        if (!(await tabWhole())) found.push(`幅 ${w}: たたんでいないのに、選んだタブが欠けている`);
      }
      folded = folded || more;
      found.push(...(await topRowProblems(app, `幅 ${w}`)));
      // 何もしないで 300ms 待つ間に、描き直しが続かない（たたむ・たたまないを 1 コマごとに行き来すると、描き続ける）
      const f0 = (await app.state()).frames;
      await new Promise((r) => setTimeout(r, 300));
      const f1 = (await app.state()).frames;
      if (f1 - f0 > 6) found.push(`幅 ${w}: 何もしない 300ms に ${f1 - f0} 回描いた`);
    }
    await app.resize(1280, H);
    assert.deepEqual(found, X([], ['（破れ）']), 'たたむ境の約束が破れた');
  });

  // 広げる向き（2026-12-02 の親の頼み。ユーザーの試しの「幅が戻らない」の候補）: 狭い所で畳んだ「…」と縮んだタブの並びが、
  //   窓を広げると元に戻る。帯の幅・並びの幅は前のコマで測るので、1 コマ遅れても戻ることを、2 コマ描いてから見る
  it('（jade-rs）窓を 760px から 10px ずつ広げると、一度「…」から戻ったらたたみ直さず、戻った後はタブが欠けず鍵と分割が見える。1280px では「…」が無い', async () => {
    const found = [];
    let unfolded = false;
    let yielded = null;
    await app.resize(760, H);
    await settle();
    for (let w = 760; w <= 1280; w += 10) {
      await app.resize(w, H);
      await settle();
      const s = await app.state();
      if (s.sidebar.yielded !== yielded) {
        yielded = s.sidebar.yielded;
        unfolded = false;
      }
      const more = await shown('tab-more-0');
      if (more && unfolded) found.push(`幅 ${w}: 広げたのに「…」にたたみ直した`);
      if (!more) {
        unfolded = true;
        if (!(await shown('tab-lock-0')) || !(await shown('tab-close-pane-0'))) found.push(`幅 ${w}: たたんでいないのに、鍵か分割が見えない`);
        if (!(await tabWhole())) found.push(`幅 ${w}: たたんでいないのに、選んだタブが欠けている`);
      }
      found.push(...(await topRowProblems(app, `広げる・幅 ${w}`)));
    }
    if (await shown('tab-more-0')) found.push('1280px まで広げても「…」のまま');
    // 一気に広げる（760 → 1280。前のコマで測った狭い幅が残っていても、描き直しのうちに戻る）
    await app.resize(760, H);
    await settle();
    await app.resize(1280, H);
    await settle();
    if (await shown('tab-more-0')) found.push('760 から 1280 へ一気に広げても「…」のまま');
    if (!(await tabWhole())) found.push('760 から 1280 へ一気に広げても、選んだタブが欠けている');
    assert.deepEqual(found, X([], ['（破れ）']), '広げたときに、たたむ境の約束が破れた');
  });
});

// 窓枠の形の段（2026-12-02 のユーザーの決め「窓枠のファイル名や＋アイコン、鍵枠、の諸々の位置、上にそろえてください。ブロック型と
//   統一して」）と、タブが無いときの＋の位置（同じ日「＋アイコンの位置おかしくない？普通ここでは」。帳面のホームで、＋が段の左の端から
//   140px ほど離れた）。窓枠でも、タブ・＋・鍵・分割は窓の一番上の段（目次と同じ高さの真ん中）に並び、本文の枠の上の線はその下を通る。
//   ＋は、タブが無ければ最初のタブが始まる所に置く
{
  const opaqueTop = (q) => !!q.border_color && parseInt(q.border_color.slice(7, 9), 16) > 0 && q.border_widths[0] > 0;
  const mid = (b) => b.y + b.h / 2;
  describe('（jade-rs）窓枠の段と＋の位置', () => {
    let app;
    before(async () => {
      app = await App.launch({
        files: FILES,
        prefs: { theme: 'light', shape: 'frame' },
        uiState: { tabs: [], rightTabs: [], showPanel: false },
      });
    });
    after(() => app?.kill());
    const settle = async () => {
      await app.send('frame');
      await app.send('frame');
    };
    const box = async (id) => {
      const e = (await app.elements(id)).find((x) => x.id === id && x.visible && x.visible[2] > 4);
      return e ? { x: e.visible[0], y: e.visible[1], w: e.visible[2], h: e.visible[3] } : null;
    };

    it('（jade-rs）窓枠の形で、タブ・＋・鍵・分割を閉じるの縦の真ん中は目次と同じで、本文の枠の上の線はタブの下を通る（分割の左右とも）', async () => {
      const found = [];
      await app.resize(1280, H);
      await app.key('Ctrl+N');
      await app.key('Ctrl+N');
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
      await settle();
      const info = await box('tb-info');
      for (const id of ['tab-l-0', 'tab-new-1', 'tab-lock-1', 'tab-close-pane-1', 'tab-r-0', 'tab-new-0', 'tab-lock-0', 'tab-close-pane-0']) {
        const b = await box(id);
        if (!b) found.push(`${id} が見えない`);
        else if (Math.abs(mid(b) - mid(info)) > 1) found.push(`${id} の縦の真ん中 ${mid(b)} が、目次の ${mid(info)} と違う`);
      }
      for (const [pane, tab] of [['pane-l', 'tab-l-0'], ['pane-r', 'tab-r-0']]) {
        const p = (await app.elements(pane)).find((e) => e.id === pane);
        const t = await box(tab);
        const [x, y, w] = p.bounds;
        const { quads } = await app.send('painted', { x, y, w, h: 80 });
        const ys = quads.filter((q) => opaqueTop(q) && q.bounds[2] > w * 0.5).map((q) => q.bounds[1]);
        const line = ys.length ? Math.min(...ys) : null;
        if (line === null || !t || line < t.y + t.h) found.push(`${pane} の枠の上の線 y ${line} が、タブの下の端 ${t && t.y + t.h} より下に無い`);
      }
      // 後始末: 分割を閉じ、タブを閉じる
      await app.click('#tab-close-pane-0');
      await app.waitFor((s) => !s.other_tabs, { message: '分割が閉じない（後始末）' });
      while ((await app.state()).tabs.length) await app.key('Ctrl+W');
      assert.deepEqual(found, X([], ['（破れ）']), '窓枠の段がブロックの形にそろっていない');
    });

    it('（jade-rs）どの形でも、サイドバーの開閉どちらでも、タブが無いときの＋の左の端は、タブ 1 枚のときの最初のタブの左の端と同じ', async () => {
      const found = [];
      await app.resize(1280, H);
      for (const [theme, shape] of [['light', 'frame'], ['dark', 'block'], ['ledger', 'frame']]) {
        await app.setPrefs({ theme, shape });
        for (const sidebar of [true, false]) {
          if ((await app.state()).sidebar.drawn !== sidebar) {
            await app.key('Ctrl+Shift+B');
            await app.waitFor((s) => s.sidebar.drawn === sidebar, { message: 'サイドバーの開閉（前提）' });
          }
          await settle();
          const plus = await box('tab-new-1');
          await app.key('Ctrl+N');
          await app.waitFor((s) => s.tabs.length === 1, { message: '新規メモのタブが開かない（前提）' });
          await settle();
          const first = await box('tab-l-0');
          if (!plus || !first || Math.abs(plus.x - first.x) > 1) found.push(`${theme}・${shape}・サイドバー${sidebar ? '開' : '閉'}: タブが無いときの＋の左 ${plus?.x} が、最初のタブの左 ${first?.x} と違う`);
          await app.key('Ctrl+W');
          await app.waitFor((s) => s.tabs.length === 0, { message: 'タブが閉じない（後始末）' });
        }
      }
      assert.deepEqual(found, X([], ['（破れ）']), 'タブが無いときの＋が、段の左の端に無い');
    });
  });
}

// 一番上の段の「つかんで動かす所」:タブ・＋・鍵・「…」・窓のボタンの上のほかは、上の端・余白・ボタンの間も、全部つかめる
//   （束 A のレビュー。窓枠の形の、ペインの並びの上の 4px・帯の左右の余白・窓のボタンの間がつかめなかった。最大化の間は OS の
//   上の縁の帯が効かないので、上の端をつかんで下ろせない恐れがあった）。右のペインにタブを 12 枚開いて、帯があふれる振り方も見る。
//   一番上の段の並びは最大化で変わらない（変わるのは最大化のボタンの絵だけ）。窓を出さない E2E は最大化できない（起動で頼んでも
//   window_bounds の maximized は false のまま）ので、最大化の間の OS の縁は、実機の画面で確かめる
const MANY = {};
for (let i = 1; i <= 14; i++) MANY[`ノート/メモ${String(i).padStart(2, '0')}.md`] = `# メモ${i}\n`;
const MANY_TABS = Object.keys(MANY).map((f) => `vault/${f}`);
{
  describe('（jade-rs）一番上の段のつかむ所', () => {
    let app;
    before(async () => {
      app = await App.launch({
        files: MANY,
        prefs: { theme: 'light', shape: 'frame' },
        uiState: { tabs: MANY_TABS.slice(0, 2), rightTabs: MANY_TABS.slice(2), activeRight: false, showPanel: false },
      });
    });
    after(() => app?.kill());

    it('（jade-rs）形・分割・サイドバーの開閉を振っても、押せる物と窓のボタンのほかは、一番上の段の全部がつかめる', async () => {
      const found = [];
      await app.resize(1280, H);
      for (const [theme, shape] of [['light', 'frame'], ['dark', 'block'], ['ledger', 'frame']]) {
        await app.setPrefs({ theme, shape });
        for (const split of [true, false]) {
          if (!split && Array.isArray((await app.state()).other_tabs)) {
            await app.click((await app.shown('#tab-close-pane-1')) ? '#tab-close-pane-1' : '#tab-close-pane-0');
            await app.waitFor((s) => !s.other_tabs, { message: '分割が閉じない（前提）' });
          }
          for (const sidebar of [true, false]) {
            if ((await app.state()).sidebar.drawn !== sidebar) {
              await app.key('Ctrl+Shift+B');
              await app.waitFor((x) => x.sidebar.drawn === sidebar, { message: 'サイドバーの開閉（前提）' });
            }
            await app.send('frame');
            await app.send('frame');
            found.push(...(await topRowControlProblems(app, `${theme}・${shape}・${split ? '分割' : '1 つ'}・サイドバー${sidebar ? '開' : '閉'}`)));
          }
        }
        // 次の形のために分割に戻し、右のペインにタブを 11 枚開く
        await app.key('Ctrl+\\');
        await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
        for (const f of MANY_TABS.slice(2, 13)) await app.quickOpen(f.replace(/^vault\/ノート\/|\.md$/g, ''), f);
      }
      assert.deepEqual(found, X([], ['（破れ）']), 'つかむ所の約束が破れた');
    });
  });
}

// 起動した直後の、分割の右のペインの選んだタブ（docs/ui-findings.md の 22）。右のペインのタブが帯からあふれていると、選んだタブが
//   帯の外に隠れたままだった（1 枚のペインでは見える。どの幅・どの形でも）。選んだタブへ帯を流すのは render_tabs（R161・R185）
for (const shape of ['frame', 'block']) {
  describe(`（jade-rs）起動した直後の右のペインの選んだタブ（${shape}）`, () => {
    let app;
    before(async () => {
      app = await App.launch({
        files: MANY,
        prefs: { theme: 'light', shape },
        uiState: { tabs: MANY_TABS.slice(0, 1), rightTabs: MANY_TABS.slice(1), activeRight: false, showPanel: false },
      });
    });
    after(() => app?.kill());

    it(`（jade-rs）${shape}: 起動した直後も、幅を変えた後も、右のペインの選んだタブが帯の見える所に欠けずに入っている`, async () => {
      const found = [];
      const check = async (label) => {
        await app.send('frame');
        await app.send('frame');
        const s = await app.state();
        const ix = s.other_active;
        if (ix === null || ix === undefined) {
          found.push(`${label}: 右のペインの選んだタブが無い（前提）`);
          return;
        }
        const strip = (await app.elements('tab-strip-r')).find((e) => e.id === 'tab-strip-r');
        const tab = (await app.elements(`tab-r-${ix}`)).find((e) => e.id === `tab-r-${ix}`);
        const whole = tab?.visible && strip?.visible && tab.visible[2] >= tab.bounds[2] - 1;
        if (!whole) found.push(`${label}: 右のペインの選んだタブ tab-r-${ix}（${s.other_tabs.length} 枚）が帯の見える所に欠けずに入っていない`);
      };
      await check('起動した直後');
      for (const w of [1600, 1000]) {
        await app.resize(w, H);
        await check(`幅 ${w}`);
      }
      assert.deepEqual(found, X([], ['（破れ）']), '右のペインの選んだタブが隠れた');
    });
  });
}
