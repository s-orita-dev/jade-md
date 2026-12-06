// （jade-rs）狭い窓の分割でサイドバーを開いたときの崩れ（2026-12-02 のユーザーの試し「バグった」）。
//   手順: 分割 → 窓を一番小さく（サイドバーが先に畳まれる）→ 左上のトグルでサイドバーを開く → 窓を広げる。
//   どの段でも、描いた物が窓の中に収まり、窓のボタン（最小化・最大化・閉じる）と左上のトグルが窓の中にあることを見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

for (const motion of [false, true]) {
describe(`（jade-rs）狭い窓の分割でサイドバーを開く（動き${motion ? 'あり' : 'なし'}）`, () => {
  let app;
  before(async () => {
    app = await App.launch({ motion, prefs: { theme: 'dark', shape: 'frame' }, uiState: { tabs: [], rightTabs: [], showPanel: false } });
  });
  after(() => app?.kill());

  // 動きありのときは、動きが終わるまで待つ（サイドバーの開け閉めは 0.2 秒ほど）
  const settle = async () => {
    if (motion) await new Promise((r) => setTimeout(r, 600));
    for (let i = 0; i < 3; i++) await app.send('frame');
  };
  // 窓の外へ出た物（見えている枠でなく、置いた枠で見る）と、窓のボタン・トグルが窓の中にあるか
  const outside = async (label) => {
    const s = await app.state();
    const [vw, vh] = s.viewport;
    const els = await app.elements('');
    const out = [];
    for (const e of els) {
      const [x, y, w, h] = e.bounds;
      if (w <= 0 || h <= 0) continue;
      if (x + w > vw + 1 || y + h > vh + 1 || x < -1) out.push(`${label}: ${e.id} [${[x, y, w, h].map(Math.round).join(', ')}] が窓 ${vw}×${vh} の外へ出ている`);
    }
    for (const id of ['win-min', 'win-max', 'win-close', 'rail-sidebar']) {
      const e = els.find((x) => x.id === id);
      if (!e?.visible || e.visible[2] < e.bounds[2] - 1) out.push(`${label}: ${id} が窓の中に全部は見えていない`);
    }
    return out;
  };

  it('（jade-rs）分割 → 窓を一番小さく → トグルでサイドバーを開く → 広げる、のどの段でも、窓のボタンとトグルが窓の中にあり、描いた物がはみ出さない', async () => {
    const found = [];
    await app.key('Ctrl+N');
    await app.key('Ctrl+N');
    await app.key('Ctrl+\\');
    await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    await settle();
    found.push(...(await outside('分割・1280')));
    await app.resize(760, 480);
    await settle();
    const s1 = await app.state();
    if (!s1.sidebar.yielded) found.push('760px の分割で、サイドバーを先に畳んでいない（前提）');
    found.push(...(await outside('760・畳んだ')));
    await app.click('#rail-sidebar');
    await app.waitFor((s) => s.sidebar.drawn, { message: 'トグルでサイドバーが開かない（前提）' });
    await settle();
    found.push(...(await outside('760・トグルで開いた')));
    for (const [w, h] of [[1000, 720], [1280, 800], [1920, 1040], [760, 720], [1280, 800]]) {
      await app.resize(w, h);
      await settle();
      found.push(...(await outside(`${w}×${h}`)));
    }
    const s = await app.state();
    found.push(`（記録）左のタブ ${JSON.stringify(s.tabs.map((t) => t.file || '無題'))}・右のタブ ${JSON.stringify(s.other_tabs)}`);
    assert.deepEqual(found.filter((f) => !f.startsWith('（記録）')), X([], ['（破れ）']), found.join(' ／ '));
  });
});
}

// 再起動の前後で、サイドバーが見えているか（2026-12-03 の無作為の操作の種 41・42 で、再起動の前後で「サイドバー: true → false」）。
//   狭い窓の分割では、サイドバーを描く上で先に畳む（side_yield）。トグル・検索で畳んだまま見せたこと（side_force）と、畳むかの境の
//   幅（前のコマで畳んでいたかで変わる。SPLIT_MAIN_HYST）は、再起動の後も同じでなければ、見えている物が変わる
describe('（jade-rs）狭い窓の分割のサイドバーは、再起動の前後で同じ', () => {
  const FILES = { 'メモ.md': '# メモ\n本文\n', '別.md': '# 別\n' };
  const launchSplit = async () => {
    const app = await App.launch({ files: FILES, prefs: { theme: 'light', shape: 'frame' }, uiState: { tabs: ['vault/メモ.md', 'vault/別.md'], rightTabs: [], showPanel: false } });
    await app.key('Ctrl+\\');
    await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    return app;
  };
  const settle = async (app) => {
    for (let i = 0; i < 3; i++) await app.send('frame');
  };
  const seen = async (app) => {
    const s = await app.state();
    return { drawn: s.sidebar.drawn, viewport: s.viewport };
  };

  for (const how of ['トグル', '検索']) {
    it(`（jade-rs）760px の分割で畳んだサイドバーを、${how}で出してから再起動しても、サイドバーが見えている`, async () => {
      const app = await launchSplit();
      try {
        await app.resize(760, 720);
        await settle(app);
        await app.waitFor((s) => s.sidebar.yielded && !s.sidebar.drawn, { message: '760px の分割で、サイドバーを先に畳んでいない（前提）' });
        if (how === 'トグル') await app.key('Ctrl+Shift+B');
        else await app.key('Ctrl+Shift+F');
        await app.waitFor((s) => s.sidebar.drawn, { message: `${how}でサイドバーが出ない（前提）` });
        await settle(app);
        const before = await seen(app);
        await app.restart();
        await settle(app);
        const after = await seen(app);
        assert.deepEqual(after.viewport, before.viewport, '再起動で窓の大きさが変わった（前提）');
        assert.equal(after.drawn, X(before.drawn, !before.drawn), `再起動の前後で、サイドバーが見えているかが違う（${before.drawn} → ${after.drawn}）`);
      } finally {
        await app.kill();
      }
    });
  }

  it('（jade-rs）畳むかの境の幅の中（畳んだまま広げた）で再起動しても、畳んだまま', async () => {
    const app = await launchSplit();
    try {
      await app.resize(760, 720);
      await settle(app);
      await app.waitFor((s) => s.sidebar.yielded && !s.sidebar.drawn, { message: '760px の分割で、サイドバーを先に畳んでいない（前提）' });
      // 境（本文の側 514px）より広く、戻す幅（+40px）より狭い所へ広げる。前のコマで畳んでいたので、畳んだまま
      await app.resize(820, 720);
      await settle(app);
      const before = await seen(app);
      assert.equal(before.drawn, false, '境の幅の中へ広げたら、畳むのをやめた（前提）');
      await app.restart();
      await settle(app);
      const after = await seen(app);
      assert.deepEqual(after.viewport, before.viewport, '再起動で窓の大きさが変わった（前提）');
      assert.equal(after.drawn, X(before.drawn, !before.drawn), `再起動の前後で、サイドバーが見えているかが違う（${before.drawn} → ${after.drawn}）`);
    } finally {
      await app.kill();
    }
  });

  // 分割を閉じたら、畳んだ・畳んだまま見せた印は持ち越さない（6df6a611 のレビュー。分割していない間も印が残り、次に分割したときに効いた）
  const closeSplit = async (app) => {
    await app.click((await app.shown('#tab-close-pane-0')) ? '#tab-close-pane-0' : (await app.shown('#tab-close-pane-1')) ? '#tab-close-pane-1' : '#tab-more-0');
    if (Array.isArray((await app.state()).other_tabs) && (await app.shown('menu:分割を閉じる'))) await app.click('menu:分割を閉じる');
    await app.waitFor((s) => !s.other_tabs, { message: '分割が閉じない（前提）' });
  };
  const resplit = async (app) => {
    await app.key('Ctrl+\\');
    await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    await settle(app);
  };

  it('（jade-rs）760px で畳んだまま 820px へ広げ、分割を閉じてもう一度分割すると、サイドバーが見えている（820px は畳む境より広い）', async () => {
    const app = await launchSplit();
    try {
      await app.resize(760, 720);
      await settle(app);
      await app.waitFor((s) => s.sidebar.yielded && !s.sidebar.drawn, { message: '760px の分割で、サイドバーを先に畳んでいない（前提）' });
      await app.resize(820, 720);
      await settle(app);
      await closeSplit(app);
      await settle(app);
      await resplit(app);
      const s = await app.state();
      assert.equal(s.sidebar.drawn, X(true, false), `分割し直した 820px で、サイドバーが隠れたまま（yielded ${s.sidebar.yielded}）`);
    } finally {
      await app.kill();
    }
  });

  it('（jade-rs）畳んだサイドバーをトグルで出し、分割を閉じて再起動し、760px でもう一度分割すると、畳む（トグルで出した印を持ち越さない）', async () => {
    const app = await launchSplit();
    try {
      await app.resize(760, 720);
      await settle(app);
      await app.waitFor((s) => s.sidebar.yielded && !s.sidebar.drawn, { message: '760px の分割で、サイドバーを先に畳んでいない（前提）' });
      await app.key('Ctrl+Shift+B');
      await app.waitFor((s) => s.sidebar.drawn, { message: 'トグルでサイドバーが出ない（前提）' });
      await closeSplit(app);
      await app.restart();
      await settle(app);
      await resplit(app);
      const s = await app.state();
      assert.equal(s.sidebar.drawn, X(false, true), `760px で分割し直したのに、サイドバーが出ている（yielded ${s.sidebar.yielded}）`);
    } finally {
      await app.kill();
    }
  });

  // 古い ui-state（sidebarYielded・sidebarForced の無いもの）で起動しても、分割とサイドバーがふつうに戻り、760px の分割では畳む
  it('（jade-rs）畳みの項目の無い古い ui-state で起動しても、分割とサイドバーが戻り、760px の分割では畳む', async () => {
    const app = await App.launch({
      files: FILES,
      prefs: { theme: 'light', shape: 'frame' },
      uiState: { tabs: ['vault/メモ.md'], rightTabs: ['vault/別.md'], showSidebar: true, showPanel: false },
    });
    try {
      await app.waitFor((s) => Array.isArray(s.other_tabs) && s.sidebar.drawn, { message: '古い ui-state で、分割とサイドバーが戻らない' });
      await app.resize(760, 720);
      await settle(app);
      await app.waitFor((s) => s.sidebar.yielded && !s.sidebar.drawn, { message: '古い ui-state で起動した 760px の分割で、サイドバーを畳まない' });
    } finally {
      await app.kill();
    }
  });
});
