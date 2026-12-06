// タブの帯の「いつも成り立つこと」（tools/e2e/tabstrip.mjs）を、振り方の表で確かめる。Electron 版の E2E には無いので、
//   ケースの名前の先頭は「（jade-rs）」。
//   2.4.0 で、ユーザーの画面（Dark・ブロック・左右に分割）のタブの帯で、選んだタブの閉じるボタンが塗りの外に出る・
//   同じ所に題と閉じるボタンが 2 つ描かれる、が見つかった。別のフォルダに同じ名前のメモがあり、タブにフォルダ名の見分け
//   （style.css 356 行 .tab .dir）が付くと、タブの幅が中身より小さく計られていた（docs/regressions.md の R121）。
//   形・字の大きさ・窓の幅・分割の比・サイドバーとパネル・タブの数と印・運ぶ操作を振り、毎回、帯の約束を見る。
//   題は作り物（同じ名前・長い・半角・絵文字・異体字）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';
import { tabStripProblems } from '../tabstrip.mjs';

const center = (b) => [b.x + b.w / 2, b.y + b.h / 2];
// 振った組ごとの破れを集める（最後にまとめて比べ、どの組で破れたかを全部出す）
async function collect(app, found, label) {
  for (let i = 0; i < 2; i++) await app.send('frame');
  for (const p of await tabStripProblems(app)) found.push(`${label}: ${p}`);
}
// 分割の仕切りを、本文の場所の幅の ratio の所まで運ぶ（仕切りを動かす）
async function moveDivider(app, ratio) {
  const [x, y] = center(await app.target('#pane-divider'));
  const main = await app.target('#main');
  const tx = main.x + main.w * ratio;
  await app.mouse('move', x, y);
  await app.mouse('down', x, y);
  await app.mouse('move', x + (tx > x ? 4 : -4), y);
  await app.mouse('move', tx, y);
  await app.mouse('up', tx, y);
}

const TWINS = {
  '週の予定.md': '# 週の予定\n',
  '仕事/メモ.md': '# 仕事のメモ\n',
  'メモ.md': '# メモ\n',
  '家/買い物.md': '# 買い物\n',
  '📝 下書き.md': '# 下書き\n',
  '仕事/週の予定.md': '# 仕事の週の予定\n',
};

describe('（jade-rs）タブの帯の約束', () => {
  let app;
  before(async () => {
    // 切り抜きの形: 左右に分割し、左の帯にタブ 4 つ（2 つ目と 3 つ目が同じ名前）、右に 1 つ。Dark・ブロック
    app = await App.launch({
      files: TWINS,
      prefs: { theme: 'dark', shape: 'block' },
      uiState: { tabs: ['vault/週の予定.md', 'vault/仕事/メモ.md', 'vault/メモ.md', 'vault/家/買い物.md'], rightTabs: ['vault/📝 下書き.md'], activeRight: false, showPanel: true },
    });
    // 2 つ目のタブを選ぶ（名前の字の所を押す。真ん中は閉じるボタンに重なることがある）
    const t = await app.target('#tab-l-1');
    await app.clickAt(t.x + 10, t.y + t.h / 2);
    await app.waitFor((s) => s.doc?.file === 'vault/仕事/メモ.md', { message: '2 つ目のタブを選べません' });
  });
  after(() => app?.kill());

  it('（jade-rs）形・字の大きさ・窓の幅・分割の比を振っても、タブが重ならず、題と閉じるボタンが自分のタブの中にある', async () => {
    const found = [];
    for (const [theme, shape] of [['dark', 'block'], ['light', 'frame'], ['ledger', 'frame']]) {
      for (const uiSize of [13, 17]) {
        await app.setPrefs({ theme, shape, uiSize });
        for (const w of [1280, 640]) {
          await app.resize(w, 800);
          for (const ratio of [0.5, 0.3]) {
            await moveDivider(app, ratio);
            await collect(app, found, `${theme}・${shape}・字 ${uiSize}・幅 ${w}・比 ${ratio}`);
          }
        }
      }
    }
    await app.setPrefs({ theme: 'dark', shape: 'block', uiSize: 13 });
    await app.resize(1280, 800);
    // サイドバー・情報パネルを閉じて開く
    for (const key of ['Ctrl+Shift+B', 'Ctrl+Shift+O', 'Ctrl+Shift+B', 'Ctrl+Shift+O']) {
      await app.key(key);
      await collect(app, found, `${key} の後`);
    }
    // 選ぶタブの位置
    for (let i = 0; i < 4; i++) {
      const t = await app.target(`#tab-l-${i}`).catch(() => null);
      if (!t) continue;
      await app.clickAt(t.x + 10, t.y + t.h / 2);
      await collect(app, found, `タブ ${i} を選んだ後`);
    }
    assert.deepEqual(found, X([], ['（破れ）']), 'タブの帯の約束が破れた');
  });

  it('（jade-rs）タブを運んで離す・やめる、どこへ運んでも、運ぶ途中のまま残らず、帯の約束が破れない', async () => {
    const found = [];
    // 仕切りを半分ずつに戻す（狭いペインでは、帯の右のタブが隠れて押せない）
    await app.click('#pane-divider', { clicks: 2 });
    // 左の帯で見えている、いちばん右のタブ
    const lastShown = async () => {
      const v = (await app.elements('tab-l-')).filter((e) => /^tab-l-\d+$/.test(e.id) && e.visible && e.visible[2] > 20).sort((a, b) => b.visible[0] - a.visible[0])[0];
      return [v.visible[0] + v.visible[2] / 2, v.visible[1] + v.visible[3] / 2];
    };
    const ways = [
      ['同じ帯の別のタブの上', lastShown],
      ['もう一方のペインのタブの上', async () => center(await app.target('#tab-r-0'))],
      ['「+」の上', async () => center(await app.target('#tab-new-1'))],
      ['帯の空き', async () => { const b = await app.target('#tab-new-1'); return [b.x + b.w + 40, b.y + b.h / 2]; }],
      ['本文の上', async () => { const m = await app.target('#main'); return [m.x + m.w * 0.25, m.y + m.h / 2]; }],
    ];
    for (const end of ['離す', '速く離す', 'ウィンドウの外で離す', 'Esc', '前面でなくなる']) {
      for (const [where, at] of ways) {
        const s = await app.state();
        // 分割が閉じたら、開き直す（もう一方のペインへ運ぶ道を残す）
        if (!Array.isArray(s.other_tabs)) {
          await app.key('Ctrl+\\');
          await app.waitFor((x) => Array.isArray(x.other_tabs), { message: '分割になりません（前提）' });
        }
        // 最初のタブをつかむので、帯を先頭へ戻しておく。選んだタブは、帯の幅が変わったときにも見える所へ流し直すので（R185）、
        //   前の振り方で幅が変わった後は、最初のタブが帯の外にあることがある
        await app.scroll('#tab-strip-l', -100000);
        await app.send('frame');
        const from = await app.target('#tab-l-0');
        const [x, y] = [from.x + 10, from.y + from.h / 2];
        const [tx, ty] = await at();
        await app.mouse('move', x, y);
        await app.mouse('down', x, y);
        if (end !== '速く離す') {
          await app.mouse('move', x + 8, y + 4);
          await app.mouse('move', tx, ty);
          await app.send('frame');
        } else await app.mouse('move', tx, ty);
        if (end === 'Esc') await app.key('Escape');
        if (end === '前面でなくなる') {
          await app.activate(false);
          await app.activate(true);
        }
        const [ux, uy] = end === 'ウィンドウの外で離す' ? [-40, -40] : [tx, ty];
        if (end === '前面でなくなる') {
          // 離したことは届かない。確かめた後に離しておく（次の運びの押す操作を、続きにしないため）
          await collect(app, found, `${where}へ運んで${end}`);
          if ((await app.state()).drag) found.push(`${where}へ運んで${end}: 運ぶ途中のまま（state.drag）`);
          await app.mouse('up', ux, uy);
          continue;
        }
        await app.mouse('up', ux, uy);
        await collect(app, found, `${where}へ運んで${end}`);
        if ((await app.state()).drag) found.push(`${where}へ運んで${end}: 運ぶ途中のまま（state.drag）`);
      }
    }
    assert.deepEqual(found, X([], ['（破れ）']), 'タブを運んだ後に、帯の約束が破れた');
  });

  // 上のケースは帯を先頭へ戻してから最初のタブをつかむので、流した帯の途中からつかむ組をここで見る（R185 のレビュー）
  it('（jade-rs）流した帯の途中のタブをつかんで運んでも、運ぶ途中のまま残らず、帯の約束が破れない', async () => {
    const found = [];
    // 左の帯があふれる幅にして（窓を 1000px に狭め、仕切りを半分に）、左の帯を最後まで流す
    await app.resize(1000, 800);
    await moveDivider(app, 0.5);
    // 前のケースの運びで、左の帯のタブが減っていることがある（1 枚まで減ることもある。運ぶ先は帯の並びと「…」にたたむかで変わる）。
    //   左のペインに新規メモを開いて 5 枚にし、帯をあふれさせる（開いているメモを Ctrl+P で開くと、そのタブのあるペインへ移る）
    await app.click('#tab-l-0');
    await app.waitFor((s) => s.active_left, { message: '左のペインに移れない（前提）' });
    for (let i = 0; i < 5 && (await app.state()).tabs.length < 5; i++) {
      const n = (await app.state()).tabs.length;
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.tabs.length > n, { message: '新規メモのタブが増えない（前提）' });
    }
    await app.waitFor((s) => s.active_left && s.tabs.length >= 5, { message: '左のペインにタブが増えない（前提）' });
    for (const [where, to] of [
      // 帯が狭く ＋・鍵・分割を「…」にたたんでいれば（app/panes.rs の top_row_folds）、「…」の手前の空き
      ['帯の空き', async () => {
        if (await app.shown('#tab-more-1')) { const m = await app.target('#tab-more-1'); return [m.x - 8, m.y + m.h / 2]; }
        const b = await app.target('#tab-new-1');
        return [b.x + b.w + 20, b.y + b.h / 2];
      }],
      ['もう一方のペインのタブの上', async () => center(await app.target('#tab-r-0'))],
    ]) {
      const s = await app.state();
      if (!Array.isArray(s.other_tabs)) {
        await app.key('Ctrl+\\');
        await app.waitFor((x) => Array.isArray(x.other_tabs), { message: '分割になりません（前提）' });
      }
      await app.scroll('#tab-strip-l', 100000);
      await app.send('frame');
      // 欠けずに見えている、いちばん左のタブ（流したので、最初のタブではない）
      const shown = (await app.elements('tab-l-'))
        .filter((e) => /^tab-l-\d+$/.test(e.id) && e.visible && e.visible[2] >= e.bounds[2] - 1)
        .sort((a, b) => a.visible[0] - b.visible[0]);
      assert.ok(shown.length && shown[0].id !== 'tab-l-0', `前提: 左の帯が流れていない（${shown.map((e) => e.id).join(',')}）`);
      const [x, y] = [shown[0].visible[0] + 10, shown[0].visible[1] + shown[0].visible[3] / 2];
      const [tx, ty] = await to();
      await app.mouse('move', x, y);
      await app.mouse('down', x, y);
      await app.mouse('move', x + 8, y + 4);
      await app.mouse('move', tx, ty);
      await app.send('frame');
      await app.mouse('up', tx, ty);
      await collect(app, found, `流した帯の ${shown[0].id} を${where}へ運んで離す`);
      if ((await app.state()).drag) found.push(`${where}: 運ぶ途中のまま（state.drag）`);
    }
    await app.resize(1280, 800);
    await app.click('#pane-divider', { clicks: 2 });
    assert.deepEqual(found, X([], ['（破れ）']), '流した帯から運んだ後に、帯の約束が破れた');
  });

  it('（jade-rs）同じメモを両方のペインで開いても、帯の約束が破れない', async () => {
    const found = [];
    // 前のケースの運びで、ペインごとのタブの数は変わる（帯の並び・幅によって、つかむタブが変わる）。操作中のペインに「買い物」と
    //   ほかのメモを 1 つ開いてから分けて、右のペインへ移る（タブが 1 つだけだと、Ctrl+\ はそのタブを移して分割を閉じる）
    await app.quickOpen('買い物', 'vault/家/買い物.md');
    await app.quickOpen('週の予定', 'vault/週の予定.md');
    // 右のペインへ移って、左で開いているメモを Ctrl+P で開く
    await app.key('Ctrl+\\');
    await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    await app.quickOpen('買い物', 'vault/家/買い物.md');
    await collect(app, found, '同じメモを右で開いた後');
    assert.deepEqual(found, X([], ['（破れ）']), '帯の約束が破れた');
  });
});

describe('（jade-rs）タブの数と印', () => {
  let app;
  const files = { ...TWINS };
  const names = [];
  for (let i = 1; i <= 24; i++) {
    const n = ['短', 'とても長い題のメモでタブの最大の幅を超えてしまうくらいの長さがある題', 'ｶﾀｶﾅのﾒﾓ', 'a-very-long-ascii-title-beyond-the-max-width', '𠮷野家のメモ', '👨‍👩‍👧 家族の予定'][i % 6];
    names.push(`束/${n}${i}.md`);
    files[names.at(-1)] = `# ${i}\n`;
  }
  const all = [...Object.keys(TWINS), ...names].map((f) => `vault/${f}`);
  before(async () => {
    app = await App.launch({
      files,
      prefs: { theme: 'dark', shape: 'block' },
      uiState: { tabs: all, pinned: [all[1], all[8]], locked: [all[2]], showPanel: false },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）タブが 30 から 1 まで減る間、ピン留め・閲覧専用・未保存・仮開きの印があっても、帯の約束が破れない', async () => {
    const found = [];
    await collect(app, found, `タブ ${all.length}`);
    // 未保存の印（先頭のタブを選んで本文に打つ）と、仮開き（一覧から開く）。開いたタブ・選んだタブへ帯が流れるので（R161）、最初のタブを見える所へ戻してから
    await app.scroll('#tab-strip-l', -100000);
    await app.send('frame');
    const t = await app.target('#tab-l-0');
    await app.clickAt(t.x + 10, t.y + t.h / 2);
    // ピン留めのタブは先頭に並ぶので、先頭はピン留めのタブ（どれでも、閲覧専用でなければよい）
    await app.waitFor((s) => s.doc && !s.doc.locked, { message: '先頭のタブを選べません（前提）' });
    await app.select(0);
    await app.key('Ctrl+End');
    await app.type('あ');
    await app.waitFor((s) => s.doc?.dirty, { message: '未保存になりません（前提）' });
    await collect(app, found, '未保存の印');
    for (const shape of ['frame', 'block']) {
      await app.setPrefs({ shape });
      for (const w of [1280, 520]) {
        await app.resize(w, 800);
        await collect(app, found, `${shape}・幅 ${w}・タブ ${all.length}`);
      }
    }
    await app.resize(1280, 800);
    // 選んでいるタブを閉じていく（未保存は破棄する）
    for (let n = (await app.state()).tabs.length; n > 1; n--) {
      await app.key('Ctrl+W');
      const s = await app.waitFor((x) => x.ask || x.tabs.length < n, { message: 'タブが閉じません' });
      if (s.ask) {
        await app.click(s.ask.buttons.includes('破棄して閉じる') ? 'ask:破棄して閉じる' : `ask:${s.ask.buttons[0]}`);
        await app.waitFor((x) => !x.ask && x.tabs.length < n, { message: '確認の画面が閉じません' });
      }
      if ([24, 12, 5, 2].includes(n)) await collect(app, found, `タブ ${n - 1}`);
    }
    await app.openMemo('買い物', 'vault/家/買い物.md'); // 一覧の上の方に出る行（下の方は隠れて押せない）
    await collect(app, found, '仮開き');
    assert.deepEqual(found, X([], ['（破れ）']), 'タブの帯の約束が破れた');
  });
});

// ブロックの、操作中のペインの選んだタブは強調色の塗りで、鍵とフォルダ名の見分けの色を字の色にそろえる
//   （shapes.css 561 行の .pane.active .tab.on :is(.lock, .dir) { color: inherit }）。jade-rs は見分けをいつも薄い灰色にしていた
describe('（jade-rs）ブロックの選んだタブの見分け', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: TWINS, prefs: { theme: 'dark', shape: 'block' }, uiState: { tabs: ['vault/仕事/メモ.md', 'vault/メモ.md'], showPanel: false } });
    const t = await app.target('#tab-l-0');
    await app.clickAt(t.x + 20, t.y + t.h / 2);
    await app.waitFor((s) => s.doc?.file === 'vault/仕事/メモ.md', { message: '見分けの付くタブを選べません（前提）' });
  });
  after(() => app?.kill());

  it('（jade-rs）操作中のペインの選んだタブでは、見分けのフォルダ名も題と同じ字の色', async () => {
    const g = (await app.painted('#tab-l-0')).glyphs.filter((x) => x.font && x.visible);
    const size = Math.max(...g.map((x) => x.font.size));
    const title = [...new Set(g.filter((x) => x.font.size === size).map((x) => x.color))];
    const hint = [...new Set(g.filter((x) => x.font.size < size).map((x) => x.color))];
    assert.ok(hint.length, '見分けの字がありません（前提）');
    assert.deepEqual(hint, X(title, ['#00000000']), '見分けのフォルダ名の色が、題の色と違う');
  });
});
