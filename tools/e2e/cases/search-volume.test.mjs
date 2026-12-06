// 検索の表示の「いつも成り立つこと」（tools/e2e/searchlist.mjs）を、量の多い所で確かめる。Electron 版の E2E には無いので、
//   ケースの名前の先頭は「（jade-rs）」。2.4.0 でユーザーが「検索の表示がバグってます。量が多いパターン」と指摘した。
//   本文の中の検索（Ctrl+F）で、描いた範囲（約 50 行）より遠い当たりへ移ると、件数は進むのに画面が流れず、当たりが
//   見えなかった（docs/regressions.md の R135）。同じ道の Ctrl+End も、最後の行が見えなかった。
//   サイドバーの検索の結果は、作り物の大きい Vault（tools/e2e/big-vault.mjs）で、検索の語・形・字の大きさ・幅を振り、
//   行の並び・字・件数・最後まで流せること・1 字ごとの止まりを見る。題・本文は作り物
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';
import { findProblems, searchListProblems } from '../searchlist.mjs';
import { bigVault } from '../big-vault.mjs';

const MANY = ['# 当たりの多いメモ', ...Array.from({ length: 600 }, (_, k) => `${k + 1} 行目の予定と予定と予定`)].join('\n');
const SPARSE = ['# 長いメモ', ...Array.from({ length: 2000 }, (_, k) => (k + 1 === 10 || k + 1 === 1500 ? `${k + 1} 行目に目印がある` : k + 1 === 1200 ? '1200 行目だけの遠い言葉' : `${k + 1} 行目のただの文`))].join('\n');

async function settle(app) {
  for (let i = 0; i < 4; i++) await app.send('frame');
}

describe('（jade-rs）本文の中の検索で、遠い当たりへ移る', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '当たりの多いメモ.md': MANY, '長いメモ.md': SPARSE } });
  });
  after(() => app?.kill());

  it('（jade-rs）当たりが 1,800 件のメモで「前へ」で最後の当たりへ回ると、その当たりが見える', async () => {
    await app.openMemo('当たりの多いメモ');
    await app.key('Ctrl+F');
    await app.type('予定');
    await app.waitFor((s) => s.editing?.find?.count === 1800, { message: '当たりが 1,800 件になりません（前提）' });
    await app.key('Shift+Enter');
    await settle(app);
    assert.equal((await app.state()).editing.find.current, 1799, '最後の当たりへ回りません（前提）');
    assert.deepEqual(await findProblems(app), X([], ['（破れ）']), '最後の当たりが見えない');
    await app.key('Enter');
    await settle(app);
    assert.deepEqual(await findProblems(app), X([], ['（破れ）']), '「次へ」で先頭へ回った当たりが見えない');
    await app.key('Escape');
  });

  it('（jade-rs）当たりがまばらな長いメモで、「次へ」で 1,490 行先の当たりへ移ると、その当たりが見える', async () => {
    await app.openMemo('長いメモ');
    await app.select(0);
    await app.key('Ctrl+F');
    await app.type('目印');
    await app.waitFor((s) => s.editing?.find?.count === 2, { message: '当たりが 2 件になりません（前提）' });
    await app.key('Enter');
    await settle(app);
    assert.equal((await app.state()).editing.find.current, 1, '2 つ目の当たりへ移りません（前提）');
    assert.deepEqual(await findProblems(app), X([], ['（破れ）']), '遠い当たりが見えない');
    await app.key('Escape');
  });

  it('（jade-rs）Ctrl+F で打った直後に、最初の当たりが遠くても、その当たりが見える', async () => {
    await app.openMemo('長いメモ');
    await app.select(0);
    await app.key('Ctrl+F');
    await app.type('遠い言葉');
    await app.waitFor((s) => s.editing?.find?.count === 1, { message: '当たりが 1 件になりません（前提）' });
    await settle(app);
    assert.deepEqual(await findProblems(app), X([], ['（破れ）']), '打った直後の遠い当たりが見えない');
    await app.key('Escape');
  });

  // Electron 版は、当たりへ移るたびに、当たりを上の端に出す（find.js 84 行の EditorView.scrollIntoView(pos, { y: 'start' })。
  //   CodeMirror の start は、当たりがすでに見えていても、その行を上の端へ流す）。下の端に出すと、当たりの後ろの文脈が見えない
  async function currentLineAtTop(label) {
    await settle(app);
    const s = await app.state();
    const line = s.doc.text.slice(0, s.doc.selection[1]).split('\n').length - 1;
    const rows = (await app.elements('ln-')).filter((e) => /^ln-\d+$/.test(e.id) && e.visible && e.visible[3] >= e.bounds[3] - 1).sort((a, b) => a.bounds[1] - b.bounds[1]);
    const cur = rows.find((e) => e.id === `ln-${line}`);
    return { label, line: line + 1, top: rows[0]?.id === `ln-${line}`, shown: !!cur };
  }

  it('（jade-rs）Ctrl+F の「次へ」で遠い当たりへ移ると、当たりの行が上の端に来る（Electron 版の y: start）', async () => {
    await app.openMemo('長いメモ');
    await app.select(0);
    await app.key('Ctrl+F');
    await app.type('目印');
    await app.waitFor((s) => s.editing?.find?.count === 2, { message: '当たりが 2 件になりません（前提）' });
    await app.key('Enter');
    const got = await currentLineAtTop('遠い当たり');
    assert.deepEqual(got, X({ label: '遠い当たり', line: 1501, top: true, shown: true }, { label: '（外した値）' }), '当たりの行が上の端に来ない');
    await app.key('Escape');
  });

  it('（jade-rs）Ctrl+F の「次へ」で、見えている近くの当たりへ移っても、当たりの行が上の端に来る（Electron 版の y: start）', async () => {
    await app.openMemo('当たりの多いメモ');
    await app.select(0);
    await app.key('Ctrl+F');
    await app.type('予定');
    await app.waitFor((s) => s.editing?.find?.count === 1800, { message: '当たりが 1,800 件になりません（前提）' });
    // 1 行に 3 つずつ当たるので、30 回で 11 行目（本文の 2 行目から数えて）の当たりへ
    for (let i = 0; i < 30; i++) await app.key('Enter');
    const got = await currentLineAtTop('近い当たり');
    assert.deepEqual(got, X({ label: '近い当たり', line: 12, top: true, shown: true }, { label: '（外した値）' }), '当たりの行が上の端に来ない');
    await app.key('Escape');
  });

  it('（jade-rs）長いメモで Ctrl+End を押すと、最後の行のカーソルが見える', async () => {
    await app.openMemo('長いメモ');
    await app.select(0);
    await app.key('Ctrl+End');
    await settle(app);
    const s = await app.state();
    assert.equal(s.doc.selection[1], s.doc.text.length, 'カーソルが末尾へ動きません（前提）');
    const pt = await app.point(s.doc.selection[1]);
    assert.ok(X(!!pt, !pt), 'Ctrl+End の後に、最後の行を描いていない（画面がそこまで流れていない）');
  });
});

// 見えている行（ln-番号）の、画面の上の端・下の端と、行 ix の枠
async function shownRows(app) {
  const rows = (await app.elements('ln-')).filter((e) => /^ln-\d+$/.test(e.id) && e.visible && e.visible[3] >= e.bounds[3] - 1).sort((a, b) => a.bounds[1] - b.bounds[1]);
  return rows;
}
async function caretShown(app) {
  for (let i = 0; i < 4; i++) await app.send('frame');
  const s = await app.state();
  const pt = await app.point(s.doc.selection[1]);
  const rows = await shownRows(app);
  if (!pt || !rows.length) return false;
  const top = rows[0].bounds[1];
  const bottom = rows.at(-1).bounds[1] + rows.at(-1).bounds[3];
  return pt.y >= top - 1 && pt.y + pt.h <= bottom + 1;
}

describe('（jade-rs）カーソル・当たりを見せる位置', () => {
  let app;
  const TABLE = ['# 表のあるメモ', ...Array.from({ length: 300 }, (_, k) => `${k + 1} 行目の文`), '', '| 名前 | 値 |', '|---|---|', '| 目印のセル | 1 |', '| ほか | 2 |', '', ...Array.from({ length: 100 }, (_, k) => `後ろの ${k + 1} 行目`)].join('\n');
  before(async () => {
    app = await App.launch({ files: { '表のあるメモ.md': TABLE, '長いメモ.md': SPARSE } });
  });
  after(() => app?.kill());

  it('（jade-rs）Ctrl+F で表の中の当たりへ移ると、当たりの行が画面の真ん中あたりに来る（Electron 版の find.js の center）', async () => {
    await app.openMemo('表のあるメモ');
    await app.select(0);
    await app.key('Ctrl+F');
    await app.type('目印');
    await app.waitFor((s) => s.editing?.find?.count === 1, { message: '当たりが 1 件になりません（前提）' });
    await settle(app);
    const s = await app.state();
    const line = s.doc.text.slice(0, s.doc.selection[1]).split('\n').length - 1;
    const rows = await shownRows(app);
    const cur = rows.find((e) => e.id === `ln-${line}`);
    assert.ok(cur, '当たりの行が見えない');
    const mid = (rows[0].bounds[1] + rows.at(-1).bounds[1] + rows.at(-1).bounds[3]) / 2;
    const off = Math.abs(cur.bounds[1] + cur.bounds[3] / 2 - mid);
    assert.ok(off <= X(cur.bounds[3] * 1.5, -1), `当たりの行の真ん中が、画面の真ん中から ${off.toFixed(0)}px 離れている`);
    await app.key('Escape');
  });

  it('（jade-rs）最後の行で Enter を押し続けても、カーソルが画面の下に隠れない', async () => {
    await app.openMemo('長いメモ');
    await app.key('Ctrl+End');
    const hidden = [];
    for (let i = 0; i < 40; i++) {
      await app.key('Enter');
      if (!(await caretShown(app))) hidden.push(i + 1);
    }
    assert.deepEqual(hidden, X([], [0]), 'Enter の後にカーソルが見えない回がある');
    await app.key('Ctrl+Z');
  });

  it('（jade-rs）分割の開け閉め・窓の大きさを変えた直後に、カーソルを動かすと見える', async () => {
    await app.openMemo('長いメモ');
    const t = (await app.state()).doc.text;
    await app.select(t.indexOf('1200 行目'));
    const got = [];
    for (const [label, act] of [
      // 分割すると、操作中のペインが空の右のペインになるので、右でもう一度開いて、同じ所にカーソルを置く
      ['分割した後', async () => {
        await app.key('Ctrl+\\');
        await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
        if (!(await app.state()).doc) {
          await app.openMemo('長いメモ');
          await app.select(t.indexOf('1200 行目'));
        }
      }],
      ['窓を小さくした後', () => app.resize(900, 560)],
      ['窓を戻した後', () => app.resize(1280, 800)],
    ]) {
      await act();
      await app.key('ArrowDown');
      await app.key('ArrowDown');
      got.push([label, await caretShown(app)]);
    }
    assert.deepEqual(got, X([['分割した後', true], ['窓を小さくした後', true], ['窓を戻した後', true]], []), 'カーソルが見えない');
  });
});

describe('（jade-rs）サイドバーの検索の結果（量が多いとき）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: bigVault(3000), prefs: { theme: 'dark', shape: 'block' } });
  });
  after(() => app?.kill());

  async function search(q) {
    await app.key('Ctrl+Shift+F');
    await app.key('Ctrl+A');
    await app.area('search', 'set', { q });
    await app.waitFor((s) => s.search === q, { message: `検索の欄が「${q}」になりません` });
    await settle(app);
  }

  it('（jade-rs）3,000 件のメモで、検索の語・形・字の大きさ・幅を振っても、結果の行が隙間も重なりも無く並び、字が行に収まり、件数が合う', async () => {
    const found = [];
    const look = async (label) => {
      await settle(app);
      for (const p of await searchListProblems(app)) found.push(`${label}: ${p}`);
    };
    const queries = ['予定', 'の', '予定の', '当たりの多い', '予定の終わり', 'a.b*c(d)', '📝', '/予.定/', 'とても長い題'];
    for (const [theme, shape] of [['dark', 'block'], ['light', 'frame'], ['ledger', 'frame']]) {
      await app.setPrefs({ theme, shape });
      for (const q of queries) {
        await search(q);
        await look(`${theme}・${shape}・「${q}」`);
      }
    }
    await search('予定');
    for (const uiSize of [17, 13]) {
      await app.setPrefs({ uiSize });
      await look(`結果を出したまま字 ${uiSize}`);
    }
    for (const w of [700, 1280]) {
      await app.resize(w, 800);
      await look(`窓の幅 ${w}`);
    }
    // 少し流しては見る
    for (let k = 0; k < 10; k++) {
      await app.wheel('#side-blank', 7);
      await look(`ホイール ${k + 1}`);
    }
    // 結果を押して開き、当たる行を足して保存する
    // 一覧の見える枠に全部入っている行を押す（流した後は、枠の外に隠れた行の名前の枠も残る）
    const vis = (await app.bounds('#side-blank')).visible;
    const row = Object.entries((await app.state()).targets).find(([n, b]) => n.startsWith('row:memo:') && b[1] >= vis[1] && b[1] + 20 <= vis[1] + vis[3]);
    await app.clickAt(row[1][0] + 40, row[1][1] + 10);
    // 開いて本文にフォーカスが来てから打つ（来る前に打つと、字が検索の欄へ入る）
    await app.waitFor((s) => s.doc && s.focus === 'editor', { message: '結果を押しても、メモが開いて本文にフォーカスが来ない（前提）' });
    await app.key('Ctrl+End');
    await app.type('\n追記の予定\n');
    await app.key('Ctrl+S');
    await app.waitFor((s) => s.doc && !s.doc.dirty, { message: '保存できません（前提）' });
    await look('開いて当たる行を足して保存した後');
    assert.deepEqual(found, X([], ['（破れ）']), '検索の結果の一覧の約束が破れた');
  });

  it('（jade-rs）3,000 件のメモで、検索の欄に 1 字打つごとの画面の止まりが 250ms 以下', async () => {
    await search('');
    await app.key('Ctrl+Shift+F');
    const stalls = [];
    for (const ch of ['予', '定', 'の']) {
      await app.stall();
      await app.type(ch);
      await settle(app);
      stalls.push(Math.round(await app.stall()));
    }
    assert.ok(stalls.every((ms) => ms <= X(250, 0)), `1 字ごとの止まり ${stalls.join('・')}ms`);
  });
});

describe('（jade-rs）サイドバーの検索の結果を最後まで流す', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: bigVault(300), prefs: { theme: 'dark', shape: 'block' } });
  });
  after(() => app?.kill());

  it('（jade-rs）300 件の結果を、ホイールで最後のメモまで流せ、途中も最後も約束が破れない', async () => {
    await app.key('Ctrl+Shift+F');
    await app.type('予定');
    await app.waitFor((s) => s.search === '予定');
    const last = (await app.state()).rows.filter((r) => r.startsWith('memo:')).at(-1);
    const found = [];
    let reached = false;
    for (let k = 0; k < 400 && !reached; k++) {
      await app.wheel('#side-blank', 10);
      const s = await app.state();
      reached = !!s.targets[`row:${last}`];
      if (k % 20 === 0 || reached) for (const p of await searchListProblems(app, s)) found.push(`${k + 1} 回目: ${p}`);
    }
    assert.ok(X(reached, !reached), '最後のメモまで流せない');
    assert.deepEqual(found, X([], ['（破れ）']), '流している間に、約束が破れた');
  });
});
