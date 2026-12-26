// （jade-rs）マウスのホイール 1 目盛りで動く量が、どの欄でも Chromium（Claude Desktop・Electron 版）と同じか。
//   Chromium は 1 行を 100/3px と読む（ui/events/blink/web_input_event_builders_win.cc の kScrollbarPixelsPerLine）。
//   Windows の「一度にスクロールする行数」が既定の 3 行なら 100px、「1 画面ずつ」なら見える所の 0.875 倍（cc/input/scroll_utils.h）。
//   前は、欄ごとに 1 行を 16px・20px・行の高さと読み、1 目盛りが 48〜85px とばらばらだった。
//   測った量は、環境変数 JADE_WHEEL_REPORT のファイルに 1 行ずつ足す
import assert from 'node:assert/strict';
import { appendFileSync } from 'node:fs';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const pad = (i) => String(i).padStart(3, '0');
// 「1 画面ずつ」の設定の値（WHEEL_PAGESCROLL）
const PAGE = 0xffffffff;
const LINE = 100 / 3;
const MANY = Object.fromEntries(Array.from({ length: 120 }, (_, i) => [`メモ${pad(i)}.md`, `# メモ${pad(i)}\n\n本文 ${i}\n`]));
const LONG = `# 長い\n\n${Array.from({ length: 200 }, (_, i) => `本文の行 ${pad(i)}`).join('\n\n')}\n`;

// 欄 name の中に描いた行の、文字 → 上の端。同じ文字の行が 2 つあれば、どちらが動いた先か分からないので外す
async function linesIn(app, name) {
  const b = await app.target(name);
  const p = await app.painted(name);
  // 欄を覆う不透明な地より下に描いた字は、隠れて見えない（履歴の画面の下の本文など）
  const covers = ([x, y, w, h]) => x <= b.x + 1 && y <= b.y + 1 && x + w >= b.x + b.w - 1 && y + h >= b.y + b.h - 1;
  const floor = Math.max(-1, ...p.quads.filter((q) => q.background?.endsWith('ff') && covers(q.bounds)).map((q) => q.order));
  const glyphs = p.glyphs
    .filter((g) => g.font?.text && g.order > floor && g.bounds[1] >= b.y && g.bounds[1] + g.bounds[3] <= b.y + b.h)
    .map((g) => ({ x: g.bounds[0], top: g.bounds[1], mid: g.bounds[1] + g.bounds[3] / 2, size: g.font.size, text: g.font.text }))
    .sort((a, c) => a.mid - c.mid);
  const rows = [];
  for (const g of glyphs) {
    const row = rows.at(-1);
    if (row && g.mid - row.mid < g.size * 0.5) row.glyphs.push(g);
    else rows.push({ glyphs: [g] });
    rows.at(-1).mid = g.mid;
  }
  const out = new Map();
  for (const { glyphs: gs } of rows) {
    const text = gs.sort((a, c) => a.x - c.x).map((g) => g.text).join('');
    out.set(text, out.has(text) ? null : Math.min(...gs.map((g) => g.top)));
  }
  return out;
}

// act の前後で、欄 name の中の行が上へ動いた量（px。両方に見えている行の中央の値）
async function movedUp(app, name, act) {
  const before = await linesIn(app, name);
  await act();
  await app.send('frame');
  const after = await linesIn(app, name);
  const d = [...before].filter(([k, y]) => y != null && after.get(k) != null).map(([k, y]) => y - after.get(k)).sort((a, b) => a - b);
  assert.ok(d.length >= 2, `${name}: 前後の両方に見えている行が足りない（${d.length} 行）`);
  return d[d.length >> 1];
}

// act の前後で、要素 id が上へ（axis が 0 なら左へ）動いた量（px）
async function movedEl(app, id, act, axis = 1) {
  const at = async () => {
    const e = await app.bounds(id);
    assert.ok(e, `${id} が画面に無い`);
    return e.bounds[axis];
  };
  await app.send('frame');
  const from = await at();
  await act();
  await app.send('frame');
  return from - (await at());
}

function check(name, got, want) {
  if (process.env.JADE_WHEEL_REPORT) appendFileSync(process.env.JADE_WHEEL_REPORT, `${name}\t${got.toFixed(1)}\t${want.toFixed(1)}\n`);
  // 字は画面の画素に合わせて描くので、1px までの差は同じと見る
  return Math.abs(got - want) <= 1 ? null : `${name}: ${got.toFixed(1)}px（期待 ${want.toFixed(1)}px）`;
}

// 縦に送る欄を、手前へ 1 目盛り回して測る
const notch = async (app, label, name) => check(label, await movedUp(app, name, () => app.wheel(name, 1, { lines: 3 })), 100);
const ok = (...r) => assert.deepEqual(r.filter(Boolean), [], '1 目盛りの量が違う');

describe('（jade-rs）ホイール 1 目盛りの量', () => {
  it('（jade-rs）サイドバー・Ctrl+P・設定・ヘルプ', () =>
    withApp({ files: MANY }, async (app) => {
      await app.waitFor((s) => s.ready);
      const r = [await notch(app, 'サイドバーの一覧', '#list-box')];
      await app.key('Ctrl+P');
      r.push(check('Ctrl+P の一覧', await movedEl(app, '#quick-3', () => app.wheel('#quick-list', 1, { lines: 3 })), 100));
      await app.key('Escape');
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
      r.push(await notch(app, '設定', '#set-body'));
      await app.key('Escape');
      await app.key('F1');
      await app.waitFor((s) => s.doc?.file === 'ヘルプ', { message: 'ヘルプが開きません' });
      r.push(await notch(app, 'ヘルプ', '#pane-l'));
      ok(...r);
    }));

  it('（jade-rs）本文と情報パネル。行数の設定（1 行・10 行・1 画面ずつ）と、タッチパッドの細かい量', () => {
    const heads = `# 見出し\n\n${Array.from({ length: 80 }, (_, i) => `## 見出し ${pad(i)}\n\n本文 ${pad(i)}`).join('\n\n')}\n`;
    return withApp({ files: { '長い.md': LONG, '見出し.md': heads }, uiState: { showPanel: true } }, async (app) => {
      await app.quickOpen('見出し');
      const r = [await notch(app, '情報パネル', '#side-panel')];
      const panel = await app.target('#side-panel');
      r.push(check('情報パネル（1 画面ずつの設定）', await movedUp(app, '#side-panel', () => app.wheel('#side-panel', 1, { lines: PAGE })), 0.875 * panel.h));
      await app.quickOpen('長い');
      const px = async () => (await app.state()).editing.scroll_px;
      const body = async (label, want, act) => {
        const from = await px();
        await act();
        await app.send('frame');
        r.push(check(label, (await px()) - from, want));
      };
      const [top, bottom] = (await app.state()).editing.viewport_y;
      await body('本文', 100, () => app.wheel('#pane-l', 1, { lines: 3 }));
      await body('本文（1 行の設定）', LINE, () => app.wheel('#pane-l', 1, { lines: 1 }));
      await body('本文（10 行の設定）', 10 * LINE, () => app.wheel('#pane-l', 1, { lines: 10 }));
      await body('本文（1 画面ずつの設定）', 0.875 * (bottom - top), () => app.wheel('#pane-l', 1, { lines: PAGE }));
      await body('本文（1/3 目盛り）', LINE, () => app.wheel('#pane-l', 1 / 3, { lines: 3 }));
      await body('本文（タッチパッドの 7px）', 7, () => app.scroll('#pane-l', 7));
      ok(...r);
    });
  });

  it('（jade-rs）履歴の版の一覧と、違いの欄', () =>
    withApp({ files: { '版.md': '# 版\n\n0\n' } }, async (app) => {
      await app.quickOpen('版');
      for (let n = 1; n <= 30; n++) {
        await app.setDoc(`# 版\n\n${Array.from({ length: 60 }, (_, k) => `版${n} の行 ${pad(k)}`).join('\n')}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { message: `版 ${n} の保存が済まない` });
      }
      await app.command('このメモの履歴');
      await app.waitFor((s) => s.modal === 'history' && s.files.history >= 20, { message: '履歴に版が並ばない' });
      ok(
        check('履歴の版の一覧', await movedEl(app, '#hist-2', () => app.wheel('#hist-list', 1, { lines: 3 })), 100),
        await notch(app, '履歴の違いの欄', '#hist-diff'),
      );
    }));

  it('（jade-rs）横に送る所（タブの帯・折り返さない本文・表・記号のままの表）', () => {
    const cols = Array.from({ length: 30 }, (_, i) => `列${i + 1}`);
    const table = `# 表\n\n| ${cols.join(' | ')} |\n|${cols.map(() => '---').join('|')}|\n| ${cols.map((c) => c + 'の値').join(' | ')} |\n\n下の行\n`;
    return withApp({ files: { ...MANY, '表.md': table, '横.md': `# 横\n\n${'abcdefghij '.repeat(80)}\n` } }, async (app) => {
      await app.waitFor((s) => s.ready);
      const r = [];
      const slide = async (label, x, act, want = 100) => {
        const from = await x();
        await act();
        await app.send('frame');
        r.push(check(label, from - (await x()), want));
      };
      await app.quickOpen('表');
      await app.select(table.length - 2);
      const cell = async () => (await app.elements('jade-table-row')).find((e) => /jade-table-cell-5$/.test(e.id)) ?? (await app.elements('jade-table-cell')).find((e) => /-5$/.test(e.id));
      await waitUntil(cell, { message: '表が出ない' });
      const at = await app.target('#jade-table-row-2');
      const shift = (lines = 3) => app.wheelAt(at.x + 200, at.y + at.h / 2, 1, { mods: 'Shift', lines });
      await slide('表（Shift+ホイール）', async () => (await cell()).bounds[0], () => shift());
      // カーソルを表に入れると、記号のままの表になる
      const src = table.indexOf('列2') + 1;
      await app.select(src);
      await waitUntil(async () => (await app.elements('table-hbar')).some((e) => e.visible), { message: '記号のままの表にならない' });
      const line = await app.target('#ln-2');
      await slide('記号のままの表（Shift+ホイール）', async () => (await app.point(src + 60)).x, () => app.wheelAt(line.x + 200, line.y + line.h / 2, 1, { mods: 'Shift', lines: 3 }));
      await app.setPrefs({ lineWrap: false });
      await app.quickOpen('横');
      const row = await app.target('#ln-2');
      const px = async () => -(await app.state()).editing.hscroll.px;
      await slide('折り返さない本文（Shift+ホイール）', px, () => app.wheelAt(row.x + 200, row.y + row.h / 2, 1, { mods: 'Shift', lines: 3 }));
      // Shift+ホイールの量も「行数」の設定で決まる（Chromium は縦の量を作ってから横に読み替える。「文字数」の設定は横のホイールだけ）
      await slide('折り返さない本文（Shift、1 行の設定）', px, () => app.wheelAt(row.x + 200, row.y + row.h / 2, 1, { mods: 'Shift', lines: 1 }), LINE);
      await app.setPrefs({ previewTabs: false });
      for (let i = 0; i < 16; i++) await app.area('core', 'open', { file: `vault/メモ${pad(i)}.md` });
      await app.waitFor((s) => s.tabs.length >= 16, { message: 'タブが並ばない' });
      const strip = await app.target('#tab-strip-l');
      const tabs = (n, lines) => () => app.wheelAt(strip.x + strip.w / 2, strip.y + strip.h / 2, n, { lines });
      await tabs(-60, 3)();
      r.push(check('タブの帯', await movedEl(app, '#tab-l-1', tabs(1, 3), 0), 100));
      ok(...r);
    });
  });

  it('（jade-rs）画像のタブ（ホイールだけなら縦に送る）', () =>
    withApp({ files: { 'a.md': '# a\n', '図.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="4000"><rect width="400" height="4000" fill="red"/></svg>' }, prefs: { treeExts: 'svg' } }, async (app) => {
      await app.waitFor((s) => s.ready);
      await app.area('core', 'open', { file: 'vault/図.svg' });
      await app.waitFor((s) => s.viewer.view, { message: '画像のタブが開かない' });
      await app.key('1');
      const v = (await app.waitFor((s) => s.viewer.view.scale === 1, { message: '100% にならない' })).viewer.view;
      const y = async () => (await app.state()).viewer.view.y;
      // 100% にした直後は図の真ん中が見える
      const from = await y();
      await app.wheel('#image-tab-stage', 1, { lines: 3 });
      const mid = await y();
      await app.wheel('#image-tab-stage', 1, { lines: PAGE });
      ok(check('画像のタブ', from - mid, 100), check('画像のタブ（1 画面ずつの設定）', mid - (await y()), 0.875 * v.stage_h));
    }));
});
