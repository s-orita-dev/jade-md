// （jade-rs）保存前のメモ（無題）のタブを、ドラッグでもう一方のペインへ運ぶ（2026-12-02 のユーザーの試し「無題2をドラッグドロップで
//   枠を切り替えるとバグる」。左に「無題 1・無題 2」、右に「無題 3・無題 1・無題 2」と、同じ無題が両方のペインに出て、両方にカーソルが出た）。
//   運ぶたびに、次の約束を見る:
//   ・同じ編集欄は、どちらか一方のペインのタブにだけある
//   ・ペインが出している本文は、そのペインのタブの中にある
//   ・運び終えたら、運んでいる札・落とす先の面・薄いタブが残らない（tools/e2e/tabstrip.mjs）
import assert from 'node:assert/strict';
import { describe, it, before, after, beforeEach, afterEach, App, X } from '../lib.mjs';
import { tabStripProblems } from '../tabstrip.mjs';

const center = (b) => (b ? [b.x + b.w / 2, b.y + b.h / 2] : null);

// 左右のペインの編集欄の約束の破れ（文の配列）
function paneProblems(s, label) {
  const out = [];
  const p = s.panes;
  const left = p.tabs ?? [];
  const right = p.other_tabs ?? [];
  const both = left.filter((id) => right.includes(id));
  if (both.length) out.push(`${label}: 同じ編集欄 ${both.join('・')} が両方のペインのタブにある（今 ${JSON.stringify(left)}・もう一方 ${JSON.stringify(right)}）`);
  for (const [name, list] of [['今', left], ['もう一方', right]]) {
    if (new Set(list).size !== list.length) out.push(`${label}: ${name}のペインに同じ編集欄のタブが 2 つある ${JSON.stringify(list)}`);
  }
  if (p.doc !== null && p.doc !== undefined && !left.includes(p.doc)) out.push(`${label}: 今のペインが出している本文 ${p.doc} が、そのペインのタブに無い ${JSON.stringify(left)}`);
  if (p.other_tabs && p.other_doc !== null && p.other_doc !== undefined && !right.includes(p.other_doc)) out.push(`${label}: もう一方のペインが出している本文 ${p.other_doc} が、そのペインのタブに無い ${JSON.stringify(right)}`);
  if (p.other_tabs && p.doc !== null && p.doc !== undefined && p.doc === p.other_doc) out.push(`${label}: 両方のペインが同じ本文 ${p.doc} を出している`);
  return out;
}

for (const width of [1280, 760]) {
  describe(`（jade-rs）無題のタブをもう一方のペインへ運ぶ（幅 ${width}）`, () => {
    let app;
    before(async () => {
      app = await App.launch({ prefs: { theme: 'dark', shape: 'frame' }, uiState: { tabs: [], rightTabs: [], showPanel: false } });
      await app.resize(width, 800);
    });
    after(() => app?.kill());

    const settle = async () => {
      for (let i = 0; i < 2; i++) await app.send('frame');
    };
    const tabs = async () => {
      const s = await app.state();
      return (s.tabs?.length ?? 0) + (s.other_tabs?.length ?? 0);
    };
    // 新規メモを 1 つ足す（数が増えるまで待つ）
    const newMemo = async () => {
      const n = await tabs();
      await app.key('Ctrl+N');
      await app.waitFor((s) => (s.tabs?.length ?? 0) + (s.other_tabs?.length ?? 0) > n, { message: '新規メモのタブが増えない（前提）' });
    };
    const visible = async (id) => {
      const e = (await app.elements(id)).find((x) => x.id === id);
      return e?.visible && e.visible[2] > 4 ? { x: e.visible[0], y: e.visible[1], w: e.visible[2], h: e.visible[3] } : null;
    };
    // id のタブをつかんで、to の所で離す
    const drag = async (id, to) => {
      const from = await visible(id);
      if (!from) return false;
      const [x, y] = center(from);
      await app.mouse('move', x, y);
      await app.mouse('down', x, y);
      await app.mouse('move', x + 8, y + 4);
      await app.mouse('move', to[0], to[1]);
      await app.send('frame');
      await app.mouse('up', to[0], to[1]);
      await settle();
      return true;
    };
    const check = async (found, label) => {
      const s = await app.state();
      found.push(...paneProblems(s, label));
      for (const p of await tabStripProblems(app)) found.push(`${label}: ${p}`);
      if (s.drag) found.push(`${label}: 運ぶ途中のまま（state.drag）`);
    };

    it(`（jade-rs）幅 ${width}: 無題のタブを左右へ運んでも、同じ編集欄が両方のペインに入らず、出している本文はそのペインのタブにあり、運んだ跡が残らない`, async () => {
      const found = [];
      let moved = 0;
      // 無題を作って閉じて番号を飛ばす（1・2・3 を作り 2 を閉じ、4・5 を作る）
      await newMemo();
      await newMemo();
      await newMemo();
      await app.click('#tab-l-1');
      await app.key('Ctrl+W');
      await newMemo();
      await newMemo();
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
      await settle();
      await check(found, '分割した直後');
      // いろいろな運び方を 2 周する（左右のタブの数が変わっても、ある物を運ぶ）
      for (let round = 0; round < 2; round++) {
        const steps = [
          ['左の最初のタブ → 右のタブの上', 'tab-l-0', async () => center(await visible('tab-r-0'))],
          ['右の最初のタブ → 左の帯の空き', 'tab-r-0', async () => { const b = (await visible('tab-new-1')) ?? (await visible('tab-more-1')); return b ? [b.x + b.w + 12, b.y + b.h / 2] : null; }],
          ['左の最後のタブ → 右の本文', 'last-l', async () => center((await app.target('#pane-r')))],
          ['右の最後のタブ → 左の本文', 'last-r', async () => center((await app.target('#pane-l')))],
          ['左の選んでいないタブ → 右の帯の空き', 'tab-l-1', async () => { const b = (await visible('tab-new-0')) ?? (await visible('tab-more-0')); return b ? [b.x + b.w + 12, b.y + b.h / 2] : null; }],
        ];
        for (const [label, which, to] of steps) {
          const s = await app.state();
          if (!Array.isArray(s.other_tabs)) {
            // 片方のペインが空になって分割が閉じたら、分け直す
            await app.key('Ctrl+\\');
            await app.waitFor((x) => Array.isArray(x.other_tabs), { message: '分割になりません（前提）' });
            await settle();
          }
          let id = which;
          if (which.startsWith('last-')) {
            const side = which.slice(5);
            const els = (await app.elements(`tab-${side}-`)).filter((e) => new RegExp(`^tab-${side}-\\d+$`).test(e.id));
            id = els.length ? els.sort((a, b) => Number(b.id.split('-')[2]) - Number(a.id.split('-')[2]))[0].id : null;
          }
          const target = id && (await to());
          if (!id || !target) continue;
          if (await drag(id, target)) {
            moved++;
            await check(found, `${round + 1} 周目・${label}（${id}）`);
          }
        }
      }
      if (moved < 6) found.push(`運べたのが ${moved} 回だけ（前提）`);
      assert.deepEqual(found, X([], ['（破れ）']), found.join(' ／ '));
    });
  });
}

// タブを押した手が、描き直す前の古い画面に届き、操作中のペインが押したタブのペインと食い違ったとき（ペインの切り替えが「入れ替え」なので、
//   押しが 2 回届くと行って戻る）。そのまま押したタブの編集欄を activate_tab すると、保存前のメモ（一覧に無い）は今のペインのタブに足され、
//   同じ編集欄が両方のペインに入った（2026-12-02 のユーザーの試し「無題 4 が両方にある」）。activate_tab は、編集欄のあるペインへ移って開く
describe('（jade-rs）もう一方のペインの無題のタブを開く', () => {
  let app;
  before(async () => {
    app = await App.launch({ prefs: { theme: 'dark', shape: 'frame' }, uiState: { tabs: [], rightTabs: [], showPanel: false } });
  });
  after(() => app?.kill());

  it('（jade-rs）もう一方のペインの無題のタブを、ペインを替えずに開いても、今のペインのタブに増えず、そのペインへ移って開く', async () => {
    const found = [];
    for (let i = 0; i < 3; i++) {
      const n = (await app.state()).tabs.length;
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.tabs.length > n, { message: '新規メモのタブが増えない（前提）' });
    }
    await app.key('Ctrl+\\');
    await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
    const before = await app.state();
    const target = before.panes.other_tabs[0];
    await app.area('tabname', 'activate_other', { index: 0 });
    await app.send('frame');
    const s = await app.state();
    found.push(...paneProblems(s, 'もう一方の無題を開いた後'));
    if (s.panes.doc !== target) found.push(`開いた編集欄 ${target} を、操作中のペインが出していない（出しているのは ${s.panes.doc}）`);
    assert.deepEqual(found, X([], ['（破れ）']), found.join(' ／ '));
  });

});

// 操作中でないペインのタブを押す（ケースごとに起動し直す。前のケースで二重になった編集欄を持ち越さない）
describe('（jade-rs）操作中でないペインの無題のタブを押す', () => {
  let app;
  // 無題 3 つで分割したアプリ
  beforeEach(async () => {
    app = await App.launch({ prefs: { theme: 'dark', shape: 'frame' }, uiState: { tabs: [], rightTabs: [], showPanel: false } });
    for (let i = 0; i < 3; i++) {
      const n = (await app.state()).tabs.length;
      await app.key('Ctrl+N');
      await app.waitFor((x) => x.tabs.length > n, { message: '新規メモのタブが増えない（前提）' });
    }
    await app.key('Ctrl+\\');
    await app.waitFor((x) => Array.isArray(x.other_tabs), { message: '分割になりません（前提）' });
  });
  afterEach(() => app?.kill());

  // タブの右クリックの「ピン留めする」は、右クリックしたタブのペインに効く（レビューの指摘: メニューの働きが今のペインのタブだけに効く。
  //   操作中でないペインのタブを右クリックすると、先にそのペインへ移るので、今のペインがそのタブのペインになる）
  it('（jade-rs）操作中でないペインのタブを右クリックして「ピン留めする」と、そのタブがピン留めになり、同じ編集欄は両方のペインに入らない', async () => {
    const found = [];
    if ((await app.state()).active_left) await app.click('#tab-r-0');
    await app.waitFor((x) => !x.active_left, { message: '右のペインに移れない（前提）' });
    const t = (await app.elements('tab-l-0')).find((e) => e.id === 'tab-l-0' && e.visible);
    const id = (await app.state()).panes.other_tabs[0];
    await app.mouse('down', t.visible[0] + t.visible[2] / 2, t.visible[1] + t.visible[3] / 2, { button: 'right' });
    await app.mouse('up', t.visible[0] + t.visible[2] / 2, t.visible[1] + t.visible[3] / 2, { button: 'right' });
    await app.click('menu:ピン留めする');
    await app.waitFor((x) => x.active_left, { message: '右クリックしたタブのペインに移っていない' });
    const s = await app.state();
    const ix = s.panes.tabs.indexOf(id);
    if (ix < 0 || !s.tabs[ix]?.pinned) found.push(`右クリックしたタブ ${id} がピン留めになっていない（${JSON.stringify(s.tabs)}）`);
    found.push(...paneProblems(s, 'ピン留めの後'));
    assert.deepEqual(found, X([], ['（破れ）']), found.join(' ／ '));
  });

  // 見張り（落ちるテストではない）: 操作中でないペインのタブを、描き直しを待たずに 2 回押す（ダブルクリックと同じ）。activate_tab の守り
  //   （3fe5e4c8）を戻した版では落ちたが、その守りの入った版（6cfb84de 以降）では、ペインの切り替えが届かなくても通るので、ペインの
  //   切り替えの不具合（6054a7e5 で直した）を、このケースは捕まえない。捕まえるのは右クリックのケース（上）
  it('（jade-rs）見張り: 操作中でないペインの無題のタブを、描き直しを待たずに 2 回押しても、同じ編集欄が両方のペインに入らない', async () => {
    const found = [];
    let s;
    // 右のペインを操作中にして、左のペイン（操作中でない）の最初のタブを押す
    if ((await app.state()).active_left) await app.click('#tab-r-0');
    await app.waitFor((x) => !x.active_left, { message: '右のペインに移れない（前提）' });
    for (let i = 0; i < 2; i++) await app.send('frame');
    const t = (await app.elements('tab-l-0')).find((e) => e.id === 'tab-l-0' && e.visible);
    const [x, y] = [t.visible[0] + t.visible[2] / 2, t.visible[1] + t.visible[3] / 2];
    for (let i = 0; i < 2; i++) {
      await app.mouse('down', x, y, { refresh: false });
      await app.mouse('up', x, y, { refresh: false });
    }
    for (let i = 0; i < 3; i++) await app.send('frame');
    s = await app.state();
    found.push(...paneProblems(s, '操作中でないペインのタブを 2 回押した後'));
    assert.deepEqual(found, X([], ['（破れ）']), found.join(' ／ '));
  });
});
