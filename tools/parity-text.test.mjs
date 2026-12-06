// 字の突き合わせ（tools/parity-text/compare.mjs）の合わせ方と、既知の違いの表（docs/parity-text.tsv）を確かめる。
// アプリは起動しない。使い方: node --test tools/parity-text.test.mjs（関門の「道具のテスト」が回す）
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs, { readFileSync } from 'node:fs';
import os from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { applyTable, boxDiffs, compareScenes, parseOffsets, offsetProblems, offsetRowsUsed, OFFSET_COLUMNS, hiddenByMissing, matchBox, matchText, missingProblems, parseMissing, parseTable, scaleProblems, TABLE_COLUMNS, textDiffs, glyphStyle, visibleGlyphs, boxByText, knownRow, positionRange, stateCounts, stateProblems } from './parity-text/compare.mjs';
import { outDir, ownsOutDir, removeOutDirOnExit } from './parity-text/out-dir.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

// GPUI の字を 1 つ作る（x から 14px ずつ並べる）
const glyph = (text, x, y, { color = '#d7d9deff', size = 14, weight = 400, family = 'Yu Gothic UI', order = 10, italic = false } = {}) => ({
  order,
  bounds: [x, y, 12, 14],
  visible: [x, y, 12, 14],
  color,
  font: { text, size, weight, family, italic },
});
const word = (s, x, y, opts) => [...s].map((ch, i) => glyph(ch, x + i * 14, y, opts));
const item = (text, x, y, w, more = {}) => ({ x, y, w, h: 20, text, kind: 'text', color: [215, 217, 222, 1], weight: 400, size: 14, italic: false, family: 'Yu Gothic UI', where: 'div > span', ...more });

test('文字で合わせる: 隣の箱の字を拾わない（細い字「・」の箱は、その「・」だけを取る）', () => {
  // 「太字・斜体」が 1 行に並び、Electron 版の箱は「・」だけ
  const glyphs = [...word('太字', 100, 100, { weight: 700 }), glyph('・', 128, 100), ...word('斜体', 142, 100, { italic: true })];
  const m = matchText(item('・', 128, 97, 14), glyphs);
  assert.equal(m.how, 'text');
  assert.deepEqual(m.glyphs.map((g) => g.font.text), ['・']);
  // 場所だけで合わせると、隣の太字・斜体も拾う（文字で合わせる前の不具合）
  assert.equal(glyphStyle(m.glyphs).weight, 400);
});

test('文字で合わせる: 同じ文字が近くに 2 つあれば、箱の左端に近い方を取る', () => {
  const glyphs = [...word('メモ', 100, 100, { color: '#111111ff' }), ...word('メモ', 300, 100, { color: '#222222ff' })];
  const m = matchText(item('メモ', 296, 97, 28), glyphs);
  assert.equal(m.glyphs[0].bounds[0], 300);
});

// アプリバーを無くした形（R195）では、タブの名前と、その下の場所の行のメモの名前が、同じ字で近くに並ぶ。Electron 版のタブの箱の
//   近くにあるのは場所の行の方なので、文字と位置だけで当てると、場所の行の字と比べた（2026-12-02）。役の分かる箱は、役の字で当てる
test('文字で合わせる: 同じ文字が 2 か所にあるとき、役（タブ・場所の行）の分かる箱は、同じ役の字で当てる', () => {
  const tab = word('サンプル', 300, 20, { color: '#111111ff' }).map((g) => ({ ...g, role: 'tab' }));
  const path = word('サンプル', 300, 55, { color: '#222222ff' }).map((g) => ({ ...g, role: 'path' }));
  const glyphs = [...tab, ...path];
  // Electron 版のタブの箱は y 47（場所の行の字の方が近い）
  assert.equal(matchText(item('サンプル', 300, 47, 56, { where: 'div.topbar > div.tabbar > div.tab.on > span.name' }), glyphs).glyphs[0].role, 'tab');
  // Electron 版のパンくずのメモ名は、場所の行の字で当てる
  assert.equal(matchText(item('サンプル', 300, 12, 56, { where: 'div#cmd > button#cmd-crumb > span.cur' }), glyphs).glyphs[0].role, 'path');
  // 役の分からない箱は、前のとおり近い方
  assert.equal(matchText(item('サンプル', 300, 50, 56), glyphs).glyphs[0].role, 'path');
});

test('文字で合わせる: 字が切れて「…」になる所は、頭の 6 割が合えばよい。それより短ければ合わない', () => {
  const glyphs = [...word('とても長いメモ', 100, 100), glyph('…', 198, 100)];
  assert.ok(matchText(item('とても長いメモの題', 100, 97, 120), glyphs), '頭の 7 字（9 字の 6 割以上）が合うのに、合わなかった');
  assert.equal(matchText(item('とてもとてもとても長いメモの題', 100, 97, 200), glyphs), null, '頭の 3 字しか合わないのに、合った');
});

test('文字で合わせる: 字の大きさの半分までの高さのずれは同じ行（「。」は、字の枠の真ん中が下にずれる）', () => {
  const glyphs = [...word('本文の段落', 100, 100, { size: 16 }), { ...glyph('。', 170, 106, { size: 16 }), bounds: [170, 106, 6, 6] }];
  const m = matchText(item('本文の段落。', 100, 97, 84), glyphs);
  assert.equal(m.glyphs.length, 6);
});

test('文字で合わせる: 近くに無ければ、上下 160px まで広げて探す（両方の版で、並びの位置がずれる所）', () => {
  const glyphs = word('列1', 100, 220);
  assert.ok(matchText(item('列1', 100, 97, 28), glyphs));
  assert.equal(matchText(item('列1', 100, 97, 28), word('列1', 100, 300)), null);
});

test('文字で合わせる: 遠くで合わせるのは、遠くの候補が 1 つだけのとき（2 つあれば、どちらが相手か分からない）', () => {
  // 箱「設定」の相手が近くに無く、遠くに太字の「設定」が 2 つある（レビュー。違う物を相手にして、太さの違いにしていた）
  const glyphs = [...word('設定', 100, 230, { weight: 700 }), ...word('設定', 100, 250, { weight: 700 })];
  assert.equal(matchText(item('設定', 100, 97, 28), glyphs), null);
});

test('文字で合わせる: 1 字の箱は、左右のずれを狭く見る（40px 右の別の「1」を相手にしない）', () => {
  const glyphs = [glyph('1', 140, 100, { color: '#ff0000ff' })];
  assert.equal(matchText(item('1', 100, 97, 8), glyphs), null);
  assert.ok(matchText(item('1', 100, 97, 8), [glyph('1', 103, 100)]), '3px のずれの「1」と合わなかった');
});

test('文字で合わせる: 近くの字が文字を持たなければ、合わない（場所だけで合わせない）', () => {
  const glyphs = word('ab', 100, 100).map((g) => ({ ...g, font: { ...g.font, text: null } }));
  assert.equal(matchText(item('ab', 100, 97, 26), glyphs), null);
});

test('上に重なった不透明な四角の下の字は、見えていないので除く', () => {
  const glyphs = [glyph('下', 100, 100, { order: 5 }), glyph('上', 200, 100, { order: 30 })];
  const quads = [{ order: 20, background: '#202020ff', bounds: [90, 90, 200, 40], visible: [90, 90, 200, 40] }];
  assert.deepEqual(visibleGlyphs(glyphs, quads).map((g) => g.font.text), ['上']);
  // 半透明の四角は、下の字を隠さない
  assert.equal(visibleGlyphs(glyphs, [{ ...quads[0], background: '#20202080' }]).length, 2);
});

test('字の形の違い: 色・太さ・大きさ・斜体・字体を比べ、色は 1・不透明度は 0.02 まで同じとみなす', () => {
  const style = { color: '#d8d9deff', weight: 700, size: 16, italic: true, family: 'Cascadia Mono' };
  const d = textDiffs(item('x', 0, 0, 10), style);
  assert.deepEqual(d.map((x) => x.prop), ['太さ', '大きさ', '斜体', '字体']);
  assert.deepEqual(textDiffs(item('x', 0, 0, 10, { color: [215, 217, 222, 0.5] }), { ...style, weight: 400, size: 14, italic: false, family: 'Yu Gothic UI', color: '#d7d9de80' }), []);
});

test('箱: 四隅が 3px の中で合う四角の地と線を比べ、同じ枠に地が無ければ、真ん中に見えている下の地と比べる', () => {
  const box = { x: 10, y: 10, w: 100, h: 30, bg: [24, 25, 28, 1], border: [48, 50, 56, 1], where: 'div#a' };
  const parent = { order: 1, background: '#18191cff', border_widths: [0, 0, 0, 0], border_color: '#00000000', bounds: [0, 0, 500, 500], visible: [0, 0, 500, 500] };
  const own = { order: 5, background: null, border_widths: [1, 1, 1, 1], border_color: '#303238ff', bounds: [11, 11, 99, 29], visible: [11, 11, 99, 29] };
  const same = matchBox(box, [parent, own]);
  assert.deepEqual(same, [own]);
  assert.deepEqual(boxDiffs(box, same, [parent, own]), [], '下の地が同じ色なのに、違いにした');
  const red = { ...parent, background: '#ff0000ff' };
  assert.deepEqual(boxDiffs(box, same, [red, own]).map((d) => [d.prop, d.gpui]), [['地', '#ff0000（下の地）']]);
  assert.equal(matchBox({ ...box, x: 20 }, [own]).length, 0, '四隅が 3px より離れているのに、合った');
});

test('場面の比べ: 見つからない字は違いにせず、一覧に出す', () => {
  const E = { s: { texts: [item('ある', 100, 97, 28), item('無い', 400, 97, 28)], icons: [], boxes: [] } };
  const G = { s: { glyphs: word('ある', 100, 100, { color: '#000000ff' }), quads: [] } };
  const r = compareScenes(E, G);
  assert.deepEqual(r.diffs.map((d) => [d.subject, d.prop]), [['ある', '色']]);
  assert.deepEqual(r.missing.map((m) => m.subject), ['無い']);
});

const HEAD = '組\t場面\t種類\t対象\t項目\tElectron\tjade-rs\t状態\t担当\t理由\n';
const TABLE = HEAD + '*\t*\t字\tコード\t字体\tCascadia Mono\tYu Gothic UI\t直す\tclaude/post2-inline-code-font\t直している\nledger:frame\t05-*\t箱\tdiv#a*\t線\t#000000\tなし\t未判断\t\t帳面だけ\n';

test('表: 組・場面・対象・値の * と、場面・対象の前方一致の * で当て、表に無い違いを返す', () => {
  const rows = parseTable(TABLE);
  const diffs = [
    { scene: '03-memo', kind: '字', subject: 'コード', prop: '字体', electron: 'Cascadia Mono', gpui: 'Yu Gothic UI' },
    { scene: '05-settings', kind: '箱', subject: 'div#a > span', prop: '線', electron: '#000000', gpui: 'なし' },
    { scene: '05-settings', kind: '箱', subject: 'div#a > span', prop: '線', electron: '#000000', gpui: 'なし' },
    { scene: '03-memo', kind: '字', subject: 'コード', prop: '大きさ', electron: '14.08', gpui: '16' },
  ];
  const { unknown, used } = applyTable(diffs, 'ledger:frame', rows);
  assert.deepEqual(unknown.map((d) => d.prop), ['大きさ']);
  assert.deepEqual([...used].sort(), [2, 3]);
  // 組が違えば、帳面だけの行には当たらない
  assert.equal(applyTable(diffs.slice(1, 2), 'light:frame', rows).unknown.length, 1);
  // 値が違えば当たらない（Electron の字体が変わった）
  assert.equal(applyTable([{ ...diffs[0], electron: 'Consolas' }], 'light:frame', rows).unknown.length, 1);
});

test('上書き（docs/theme-overrides.tsv）にある色の違いだけを、わざととして通す', () => {
  // Jade のすりガラスがオフの地を、jade-rs で #eff9f4 → #f4f8f6 に違えた（字の突き合わせはすりガラスをオフで回す）
  const overrides = [
    { theme: 'jade', glass: 'オフ', name: 'bg', electron: '#eff9f4', jadeRs: '#f4f8f6', reason: 'ミントを抜く' },
    { theme: 'jade', glass: 'オン', name: 'side-bg', electron: '#00543a@0.80', jadeRs: '#1f5e4b@0.80', reason: 'すりガラスだけ' },
  ];
  const bg = { scene: '03-memo', kind: '箱', subject: '.content', prop: '地', electron: '#eff9f4', gpui: '#f4f8f6' };
  assert.equal(applyTable([bg], 'jade:frame', [], overrides).unknown.length, 0);
  // 1 の差（字の突き合わせの色の許し）までは同じ色とみなす
  assert.equal(applyTable([{ ...bg, gpui: '#f5f8f6' }], 'jade:frame', [], overrides).unknown.length, 0);
  // 上書きの値と違う色になっていれば落とす（上書きが効いていない・巻き込んで違う色にした）
  assert.equal(applyTable([{ ...bg, gpui: '#ffffff' }], 'jade:frame', [], overrides).unknown.length, 1);
  // ほかのテーマ・すりガラスがオンの行・色でない項目には効かない
  assert.equal(applyTable([bg], 'light:frame', [], overrides).unknown.length, 1);
  assert.equal(applyTable([{ ...bg, electron: '#00543a@0.80', gpui: '#1f5e4b@0.80' }], 'jade:frame', [], overrides).unknown.length, 1);
  assert.equal(applyTable([{ ...bg, prop: '大きさ', electron: '14', gpui: '16' }], 'jade:frame', [], overrides).unknown.length, 1);
});

test('上書きした色を、両方で同じ不透明度で描いた違い（--sub を 70% で描いた字など）も、わざととして通す', () => {
  const overrides = [{ theme: 'dark', glass: 'オフ', name: 'sub', electron: '#8b8f98', jadeRs: '#b9bec6', reason: 'Slate' }];
  const d = { scene: '03-memo', kind: '字', subject: 'x', prop: '色', electron: '#8b8f98@0.70', gpui: '#b9bec6@0.70' };
  assert.equal(applyTable([d], 'dark:block', [], overrides).unknown.length, 0);
  assert.equal(applyTable([{ ...d, electron: '#8b8f98@0.00', gpui: '#b9bec6@0.00' }], 'dark:block', [], overrides).unknown.length, 0);
  // 不透明度が違えば通さない（上書きは色だけを変える。濃さまで変わったのは別の違い）
  assert.equal(applyTable([{ ...d, gpui: '#b9bec6@0.55' }], 'dark:block', [], overrides).unknown.length, 1);
  assert.equal(applyTable([{ ...d, gpui: '#b9bec6' }], 'dark:block', [], overrides).unknown.length, 1);
  // 色が上書きの値と違えば通さない
  assert.equal(applyTable([{ ...d, gpui: '#ffffff@0.70' }], 'dark:block', [], overrides).unknown.length, 1);
});

test('表: 見出しが違う・列が足りない・理由が無い行は、読む時点で落とす', () => {
  assert.throws(() => parseTable('組\t場面\n'), /見出し/);
  assert.throws(() => parseTable(TABLE + '*\t*\t字\tx\t色\n'), /列が 5 個/);
  assert.throws(() => parseTable(TABLE + '*\t*\t字\tx\t色\t#000000\t#111111\t未判断\t\t \n'), /理由がありません/);
});

test('表: 値（Electron・jade-rs）に * は書けない（その項目が、この先どの値に変わっても落ちなくなる。レビュー）', () => {
  assert.throws(() => parseTable(TABLE + '*\t*\t字\tx\t大きさ\t*\t16\t未判断\t\t理由\n'), /値に \* は書けません/);
  assert.throws(() => parseTable(TABLE + '*\t*\t字\tx\t大きさ\t14\t*\t未判断\t\t理由\n'), /値に \* は書けません/);
});

test('表: 状態は決まった語（未判断・直す・直した・劣っていない・迷う）だけ。担当（枝の名前）は空でもよい', () => {
  const rows = parseTable(TABLE);
  assert.deepEqual(rows.map((r) => [r.state, r.owner]), [['直す', 'claude/post2-inline-code-font'], ['未判断', '']]);
  assert.throws(() => parseTable(TABLE + '*\t*\t字\tx\t色\t#000000\t#111111\tそのうち\t\t理由\n'), /状態「そのうち」/);
});

// 見つからない物の表（docs/parity-text-missing.tsv）。見つからない字・アイコン・箱は違いにしないので、前は場面ごとの数の上限で
//   見ていた。上限に余裕があり、数だけなので、差のある字が見つからなくなっても（拡大率が変わって、設定の除外の欄の字が消えた）
//   黙って通った（2026-12-02）。見つからない物を名前（組・場面・種類・対象）と数で並べ、増えても減っても落とす
const MISSING = '組\t場面\t種類\t対象\t数\t理由\nlight:frame\t08-settings-list\t字\t例:svgpngpdfxlsx\t1\t\n*\t12-help\t字\t---\t2\t\n';

test('見つからない物: 表に無い物が見つからなくなったら落とす（差のある字が、黙って見つからなくなった）', () => {
  const rows = parseMissing(MISSING);
  const now = [
    { scene: '08-settings-list', kind: '字', subject: '例:svgpngpdfxlsx' },
    { scene: '08-settings-list', kind: '字', subject: 'node_modules' },
    { scene: '12-help', kind: '字', subject: '---' },
    { scene: '12-help', kind: '字', subject: '---' },
  ];
  const p = missingProblems('light:frame', now, rows);
  assert.equal(p.length, 1, JSON.stringify(p));
  assert.match(p[0], /08-settings-list.*字「node_modules」.*新しく見つからない/);
});

test('見つからない物: 表にあるのに見つかった物も落とす（表を直す。数が減った・無くなった）', () => {
  const rows = parseMissing(MISSING);
  const p = missingProblems('light:frame', [{ scene: '12-help', kind: '字', subject: '---' }], rows);
  assert.equal(p.length, 2, JSON.stringify(p));
  assert.ok(p.some((x) => /例:svgpngpdfxlsx.*見つかる/.test(x)));
  assert.ok(p.some((x) => /---.*2 のはずが 1/.test(x)));
});

test('見つからない物: ホームの日付・曜日の字は、日が変わっても同じ物として数える（表の「12月2日」と今日の「12月3日」）', () => {
  // ホームの画面は今日の日付を出す。表に日付の字そのものを書くと、日が変わるたびに「新しく見つからない」「見つかるようになった」で
  //   落ちた（2026-12-03。関門 ④ の dark:block も落ちる）
  const rows = parseMissing(['組\t場面\t種類\t対象\t数\t理由', 'dark:block\t02-quick-open\t字\t12月2日\t1\t', 'dark:block\t02-quick-open\t字\t水曜日\t1\t'].join('\n'));
  const now = [
    { scene: '02-quick-open', kind: '字', subject: '12月3日' },
    { scene: '02-quick-open', kind: '字', subject: '木曜日' },
  ];
  assert.deepEqual(missingProblems('dark:block', now, rows), []);
});

test('見つからない物: 組の * は、回した組のそれぞれに当てる', () => {
  const rows = parseMissing(MISSING);
  const help = [{ scene: '12-help', kind: '字', subject: '---' }, { scene: '12-help', kind: '字', subject: '---' }];
  assert.deepEqual(missingProblems('dark:block', help, rows), []);
  // light:frame だけの行は、ほかの組には当てない
  assert.deepEqual(missingProblems('dark:block', [...help, { scene: '08-settings-list', kind: '字', subject: '例:svgpngpdfxlsx' }], rows).length, 1);
});

test('見つからない物の表: 見出し・種類・数が違う行は、読む時点で落とす', () => {
  assert.throws(() => parseMissing('組\t場面\t字\tアイコン\t箱\t理由\n'), /見出し/);
  assert.throws(() => parseMissing('組\t場面\t種類\t対象\t数\t理由\n*\ts\t色\tx\t1\t\n'), /種類/);
  assert.throws(() => parseMissing('組\t場面\t種類\t対象\t数\t理由\n*\ts\t字\tx\t0\t\n'), /数/);
});

test('場面の比べ: 見つからない物（字・アイコン・箱）を、種類と対象の名前で返す', () => {
  const E = {
    s: {
      texts: [item('ある', 100, 97, 28), item('無い', 400, 97, 28)],
      icons: [{ x: 600, y: 100, w: 14, h: 14, color: [0, 0, 0, 1], where: 'div > button.x > svg' }],
      boxes: [{ x: 700, y: 100, w: 40, h: 20, bg: [1, 2, 3, 1], border: null, where: 'div > span.st' }],
    },
  };
  const G = { s: { glyphs: word('ある', 100, 100), quads: [] } };
  const r = compareScenes(E, G);
  assert.deepEqual(r.perScene.s, { texts: 2, textMissing: 1, icons: 1, iconMissing: 1, boxes: 1, boxMissing: 1 });
  assert.deepEqual(
    r.missing.map((m) => [m.scene, m.kind, m.subject]),
    [['s', '字', '無い'], ['s', 'アイコン', 'button.x > svg'], ['s', '箱', 'div > span.st']],
  );
});

// R195（アプリバーと左端の列を無くす）で、区域ごと（サイドバー・本文…）に全体が左・上へ動いた。位置で当てる物（アイコン・箱・1 字）は、
//   字で当たった物から測った区域のずれの分ずらして当てる（決め打ちの値は書かない）。当たった字が 3 個未満の区域はずらさない
const side = (text, x, y) => item(text, x, y, 28, { where: 'div#app > aside#sidebar > ul#list > li.memo > span.t' });
const quad = (x, y, w, h, background) => ({ order: 1, bounds: [x, y, w, h], visible: [x, y, w, h], background, border_widths: [0, 0, 0, 0], border_color: null });
test('場面の比べ: 区域のずれ（字で当たった物の中央値）の分ずらして、アイコン・箱・1 字を当てる。当たった字が 3 個未満ならずらさない', () => {
  const [dx, dy] = [-44, -16];
  const E = (n) => ({
    s: {
      texts: [...['仕事', '手順', '見積'].slice(0, n).map((t, i) => side(t, 100, 100 + i * 30)), side('進', 300, 200)],
      icons: [{ x: 80, y: 103, w: 14, h: 14, color: [1, 2, 3, 1], where: 'div#app > aside#sidebar > ul#list > li.memo > svg' }],
      boxes: [{ x: 200, y: 300, w: 40, h: 20, bg: [4, 5, 6, 1], border: null, where: 'div#app > aside#sidebar > div#list-pos' }],
    },
  });
  const G = (n) => ({
    s: {
      glyphs: [
        ...['仕事', '手順', '見積'].slice(0, n).flatMap((t, i) => word(t, 100 + dx, 103 + i * 30 + dy)),
        ...word('進', 300 + dx, 203 + dy),
        { order: 10, bounds: [80 + dx + 1, 103 + dy + 1, 12, 12], visible: [80 + dx + 1, 103 + dy + 1, 12, 12], color: '#010203ff', font: null },
      ],
      quads: [quad(200 + dx, 300 + dy, 40, 20, '#040506ff')],
    },
  });
  // ずらすのは、区域のずれの表（docs/parity-text-offsets.tsv）の幅に入っている区域だけ
  const table = parseOffsets(`${OFFSET_COLUMNS.join('\t')}\n*\t*\tside-list\tΔx -47〜-41・Δy -19〜-13\t理由\n`);
  const r = compareScenes(E(3), G(3), { config: 'light:frame', offsetRows: table });
  assert.deepEqual(r.missing, [], `ずらしても見つからない: ${JSON.stringify(r.missing)}`);
  assert.deepEqual(r.diffs, []);
  assert.deepEqual(r.offsets.s['side-list'].slice(0, 2), [dx, dy]);
  // 当たった字が 2 個の区域は、ずらさない（前のとおり見つからない物に落とす）
  const few = compareScenes(E(2), G(2), { config: 'light:frame', offsetRows: table });
  assert.deepEqual(few.missing.map((m) => m.kind).sort(), ['アイコン', '字', '箱']);
  // 表に無い区域は、ずらさない
  const none = compareScenes(E(3), G(3), { config: 'light:frame', offsetRows: [] });
  assert.deepEqual(none.missing.map((m) => m.kind).sort(), ['アイコン', '字', '箱']);
});

// 区域のずれを表で見張る（字の突き合わせの道具の追いレビューの大事 1）。区域ごと全部が動く不具合（サイドバーの欄が全部 20px 下がる）が
//   入ると、字で測ったずれも 20px 動き、ずらした所から見る箱は違いにならない。測ったずれを表の幅と比べ、出たら落とす
test('区域のずれの表: 表の幅を出た・表に無い区域が 3px を超えてずれた、を落とす。当たり 3 個未満の区域は見ない', () => {
  const rows = parseOffsets(`${OFFSET_COLUMNS.join('\t')}\n*\t*\tside-list\tΔx -47〜-41・Δy -18〜-12\tR195\nledger:frame\t01-home\tbody\tΔx -46〜-40・Δy -18〜-12\tR195\n`);
  const ok = { '01-home': { 'side-list': [-44, -15, 10], body: [1, 0, 20] } };
  assert.deepEqual(offsetProblems('light:frame', ok, rows), []);
  // サイドバーの欄が全部 20px 下がった（表の値から 20px ずらした見本）
  const down = { '01-home': { 'side-list': [-44, 5, 10] } };
  assert.equal(offsetProblems('light:frame', down, rows).length, 1);
  // 表に無い区域（本文）が 20px ずれた
  const body = { '01-home': { body: [-20, 0, 12] } };
  assert.equal(offsetProblems('light:frame', body, rows).length, 1);
  // 当たりが 2 個の区域は見ない
  assert.deepEqual(offsetProblems('light:frame', { '01-home': { body: [-20, 0, 2] } }, rows), []);
  // 組・場面の当て方は、違いの表と同じ（ledger:frame の 01-home だけの行）
  assert.deepEqual(offsetProblems('ledger:frame', { '01-home': { body: [-43, -15, 20] } }, rows), []);
  assert.equal(offsetProblems('dark:frame', { '01-home': { body: [-43, -15, 20] } }, rows).length, 1);
});

// 取り違えを減らす（追いレビューの大事 2）: 表の幅に入っている区域は、字・アイコンを最初からずらした所で当てる。
//   ずらさない所で先に当てると、もとの場所の近くに残った別の同じ字（1 字は左右 8px）に当たり、違う値と比べた
// 追いレビューの細かい 1: ずらした区域で、ずらした所に字・アイコンが無い（本当に消えた）とき、ずらさない 1 回目の遠い当たりへ戻ると、
//   別の所の同じ字（タブの名前と場所の行など）に当たって隠れる。1 回目へ戻るのは近く（上下 DY の中）の当たりだけ、アイコンは戻らない
test('場面の比べ: ずらした区域で、ずらした所に無い字は遠くの同じ字に戻らず、アイコンはもとの場所に戻らず、見つからない物にする', () => {
  const [dx, dy] = [-44, -16];
  const E = {
    s: {
      texts: [...['仕事', '手順', '見積'].map((t, i) => side(t, 100, 100 + i * 30)), side('消えた題', 300, 200)],
      icons: [{ x: 80, y: 103, w: 14, h: 14, color: [1, 2, 3, 1], where: 'div#app > aside#sidebar > ul#list > li.memo > svg' }],
      boxes: [],
    },
  };
  const G = {
    s: {
      glyphs: [
        ...['仕事', '手順', '見積'].flatMap((t, i) => word(t, 100 + dx, 103 + i * 30 + dy)),
        // ずらした所には無く、遠く（上下 80px）に同じ字だけがある
        ...word('消えた題', 300, 280),
        // アイコンは、もとの場所にだけ別の物がある
        { order: 10, bounds: [81, 104, 12, 12], visible: [81, 104, 12, 12], color: '#ff0000ff', font: null },
      ],
      quads: [],
    },
  };
  const table = parseOffsets(`${OFFSET_COLUMNS.join('\t')}\n*\t*\tside-list\tΔx -47〜-41・Δy -19〜-13\t理由\n`);
  const r = compareScenes(E, G, { config: 'light:frame', offsetRows: table });
  assert.deepEqual(r.diffs, [], `別の物と比べた: ${JSON.stringify(r.diffs)}`);
  assert.deepEqual(r.missing.map((m) => [m.kind, m.subject]).sort(), [['アイコン', 'li.memo > svg'], ['字', '消えた題']]);
});

// 追いレビューの細かい 2: 役（タブ・場所の行）の分かるアイコン（Electron 版のパンくずの未保存の点 #cmd-crumb の span.mark）は、同じ役の絵で
//   当てる。前のタイトルバーの所にタブの段の絵が来ても、そちらと比べない（場所の行の点が近くに無ければ、見つからない物）
test('場面の比べ: 役の分かるアイコンは同じ役の絵で当て、近くの別の役の絵と比べない', () => {
  const E = { s: { texts: [], icons: [{ x: 500, y: 10, w: 10, h: 10, color: [0x23, 0x87, 0x6a, 1], where: 'div#cmd > button#cmd-crumb > span.mark > svg' }], boxes: [] } };
  const tabIcon = { order: 10, bounds: [501, 11, 8, 8], visible: [501, 11, 8, 8], color: '#686e76ff', font: null, role: 'tab' };
  const pathDot = { order: 10, bounds: [200, 60, 8, 8], visible: [200, 60, 8, 8], color: '#23876aff', font: null, role: 'path' };
  const r = compareScenes(E, { s: { glyphs: [tabIcon, pathDot], quads: [] } });
  assert.deepEqual(r.diffs, [], `タブの絵と比べた: ${JSON.stringify(r.diffs)}`);
  assert.deepEqual(r.missing.map((m) => m.kind), ['アイコン']);
});

// 追いレビューの細かい 3: 区域のずれの表の、どの場面・区域にも使われなかった行（場面・区域が無くなった・当たりが 3 個未満になった）を見つける
test('区域のずれの表: 使われた行（当たりが 3 個以上の場面・区域に当たった行）の番号を返す', () => {
  const rows = parseOffsets(`${OFFSET_COLUMNS.join('\t')}\n*\t01-home\tside-list\tΔx -47〜-41・Δy -18〜-12\tR195\n*\t02-gone\tbody\tΔx -46〜-40・Δy -14〜-8\tR195\n*\t01-home\ttabs\tΔx -47〜-41・Δy -41〜-35\tR195\n`);
  const used = offsetRowsUsed('light:frame', { '01-home': { 'side-list': [-44, -15, 10], tabs: [-44, -38, 1] } }, rows);
  assert.deepEqual([...used], [2]);
});

test('場面の比べ: 表の幅に入っている区域は、字・アイコンを最初からずらした所で当て、もとの場所の近くの別の物に当たらない', () => {
  const [dx, dy] = [-44, -16];
  const E = {
    s: {
      texts: [...['仕事', '手順', '見積'].map((t, i) => side(t, 100, 100 + i * 30)), side('進', 300, 200)],
      icons: [{ x: 80, y: 103, w: 14, h: 14, color: [1, 2, 3, 1], where: 'div#app > aside#sidebar > ul#list > li.memo > svg' }],
      boxes: [],
    },
  };
  const G = {
    s: {
      glyphs: [
        ...['仕事', '手順', '見積'].flatMap((t, i) => word(t, 100 + dx, 103 + i * 30 + dy)),
        // もとの場所の近くに、別の色の「進」とアイコン（ずらさずに当てると、こちらと比べる）
        ...word('進', 302, 203, { color: '#ff0000ff' }),
        { order: 10, bounds: [81, 104, 12, 12], visible: [81, 104, 12, 12], color: '#ff0000ff', font: null },
        ...word('進', 300 + dx, 203 + dy),
        { order: 10, bounds: [80 + dx + 1, 103 + dy + 1, 12, 12], visible: [80 + dx + 1, 103 + dy + 1, 12, 12], color: '#010203ff', font: null },
      ],
      quads: [],
    },
  };
  const table = parseOffsets(`${OFFSET_COLUMNS.join('\t')}\n*\t*\tside-list\tΔx -47〜-41・Δy -19〜-13\t理由\n`);
  const r = compareScenes(E, G, { config: 'light:frame', offsetRows: table });
  assert.deepEqual(r.diffs, [], `取り違えた: ${JSON.stringify(r.diffs)}`);
});

test('違いの表: 当たらなかった行でも、その字がいま見つからないだけなら、直ったとはしない（見つからない物の表で見る）', () => {
  const rows = parseTable(`${TABLE_COLUMNS.join('\t')}\nlight:block\t12-help\t字\t---\t字体\tCascadia Mono\tYu Gothic UI\t直す\t\t理由\n`);
  const missing = { 'light:block': [{ scene: '12-help', kind: '字', subject: '---' }] };
  assert.equal(hiddenByMissing(rows[0], missing), true);
  assert.equal(hiddenByMissing(rows[0], { 'light:block': [] }), false);
  assert.equal(hiddenByMissing(rows[0], { 'dark:block': missing['light:block'] }), false);
});

test('本物の見つからない物の表（docs/parity-text-missing.tsv）が読める', () => {
  const rows = parseMissing(readFileSync(join(ROOT, 'docs', 'parity-text-missing.tsv'), 'utf8'));
  assert.ok(rows.length > 0);
});

test('本物の表（docs/parity-text.tsv）が読め、どの行にも理由がある', () => {
  const rows = parseTable(readFileSync(join(ROOT, 'docs', 'parity-text.tsv'), 'utf8'));
  assert.ok(rows.length > 0);
  for (const r of rows) assert.ok(['字', '飾り', 'アイコン', '箱'].includes(r.kind), `${r.line} 行目: 種類「${r.kind}」`);
});

// 拡大率（2026-12-02）: 画面の拡大率（125%・100%）で両方の版の字の位置の刻みが変わり、同じコミットで、字が見つかる・
//   見つからないが入れ替わって、表に無い違いが出たり消えたりした。両方の版を決めた拡大率で撮り、撮った拡大率を確かめる
test('拡大率: 両方の版のどの場面も、決めた拡大率で撮っていなければ落とす（撮った拡大率が無い古い書き出しも）', () => {
  const E = { a: { texts: [], scale: 1 }, b: { texts: [], scale: 1.25 } };
  const G = { a: { glyphs: [], quads: [], scale: 1 }, b: { glyphs: [], quads: [] } };
  assert.deepEqual(scaleProblems(E, G, 1), ['b: Electron 版の拡大率 1.25（1 で撮る）', 'b: jade-rs の拡大率 なし（1 で撮る）']);
  assert.deepEqual(scaleProblems({ a: E.a }, { a: G.a }, 1), []);
});

test('拡大率: jade-rs の側にだけある場面も見る（場面は両方の版の和。レビュー）', () => {
  const E = { a: { texts: [], scale: 1 } };
  const G = { a: { glyphs: [], quads: [], scale: 1 }, b: { glyphs: [], quads: [], scale: 1.25 } };
  assert.deepEqual(scaleProblems(E, G, 1), ['b: Electron 版の拡大率 なし（1 で撮る）', 'b: jade-rs の拡大率 1.25（1 で撮る）']);
});

test('透明度 0 のアイコン（乗せたときだけ出す表のコピーの印）は、見えていないので比べない（出る回と出ない回があった）', () => {
  const icon = (a) => ({ x: 100, y: 100, w: 14, h: 14, color: [31, 35, 40, a], where: 'td > button.cm-cellcopy > svg' });
  const E = { s: { texts: [], icons: [icon(0), icon(0.004)], boxes: [] } };
  const G = { s: { glyphs: [{ order: 1, bounds: [101, 101, 12, 12], visible: [101, 101, 12, 12], color: '#ffffffff' }], quads: [] } };
  const r = compareScenes(E, G);
  assert.deepEqual([r.counts.icons, r.diffs.length], [0, 0]);
});

// 出力先（2026-12-02）: 既定の出力先が %TEMP% の 1 か所で、同じ時刻に別の作業ツリーが回すと、書き出しを取り合った
test('出力先: 指定が無ければ、回すたびに別の一時フォルダ。--reuse は --out を要る', () => {
  const tmp = fs.mkdtempSync(join(os.tmpdir(), 'pt-out-test-'));
  try {
    const a = outDir([], tmp);
    const b = outDir([], tmp);
    assert.notEqual(a, b);
    assert.ok(a.startsWith(tmp) && b.startsWith(tmp));
    assert.equal(outDir(['--out', 'pt-out-x'], tmp), 'pt-out-x');
    assert.throws(() => outDir(['--reuse'], tmp), /--out/);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

// 終わりに消す出力先（2026-12-06）: 消さないと、回すたびに 20 MB ほどが %TEMP% に積もった
test('出力先: 指定が無いときだけ、終わりに消す（--out・--keep は消さない）', () => {
  assert.equal(ownsOutDir([]), true);
  assert.equal(ownsOutDir(['--pairs', 'light:frame']), true);
  assert.equal(ownsOutDir(['--out', 'x']), false);
  assert.equal(ownsOutDir(['--keep']), false);
});

test('出力先: 終わりに消す物は、実際に process の終わりで消える（--out は残る）', () => {
  const tmp = fs.mkdtempSync(join(os.tmpdir(), 'pt-out-exit-'));
  try {
    const script = `import { outDir, removeOutDirOnExit } from ${JSON.stringify(new URL('./parity-text/out-dir.mjs', import.meta.url).href)};
const args = JSON.parse(process.argv[1]);
const d = outDir(args, process.argv[2]);
removeOutDirOnExit(args, d);
console.log(d);
process.exit(0);`;
    const run = (args) => spawnSync(process.execPath, ['--input-type=module', '-e', script, JSON.stringify(args), tmp], { encoding: 'utf8' }).stdout.trim();
    const owned = run([]);
    assert.ok(owned.startsWith(tmp));
    assert.equal(fs.existsSync(owned), false, '指定の無い出力先が残った');
    const mine = join(tmp, 'mine');
    fs.mkdirSync(mine);
    assert.equal(run(['--out', mine]), mine);
    assert.equal(fs.existsSync(mine), true, '--out の物を消した');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

// 箱の組み方（2026-12-02）: 箱を四隅の位置だけで組むと、行がずれたときに、別の札どうしを比べた（帳面の 15-notice で、Electron 版の
//   「保留」の札が jade-rs の「進行中」の札と組まれ、色の違いに見えた。R190）。中に字のある箱は、中の字が合った jade-rs の四角と
//   組み、位置は最後の手がかりにする。ずれていれば、色でなく「位置」の違いとして出す
test('箱: 中に字のある箱は、中の字で相手を決める。行がずれても別の札と組まず、「位置」の違いとして出す', () => {
  const badge = (y, text, bg) => ({ x: 94, y, w: 16, h: 16, bg, border: null, where: `div.status-row > span.st-${text}` });
  const etext = (y, text) => ({ ...item(text, 94, y, 16), h: 16 });
  // Electron 版: 「進」（緑）y 600・「留」（黄）y 626
  const E = { s: { texts: [etext(600, '進'), etext(626, '留')], icons: [], boxes: [badge(600, '進', [0, 121, 76, 1]), badge(626, '留', [242, 180, 0, 1])] } };
  // jade-rs: 1 行（26px）下にずれて、「進」y 626・「留」y 652
  const quad = (y, bg) => ({ order: 3, background: bg, border_widths: [0, 0, 0, 0], border_color: '#00000000', bounds: [94, y, 16, 16], visible: [94, y, 16, 16] });
  const G = { s: { glyphs: [glyph('進', 96, 627), glyph('留', 96, 653)], quads: [quad(626, '#00794cff'), quad(652, '#f2b400ff')] } };
  const r = compareScenes(E, G);
  assert.deepEqual(
    r.diffs.map((d) => [d.subject.split(' > ').pop(), d.prop, d.electron, d.gpui]),
    [
      ['span.st-進', '位置', 'ずれ無し', 'Δx 0・Δy 26'],
      ['span.st-留', '位置', 'ずれ無し', 'Δx 0・Δy 26'],
    ],
  );
  assert.equal(r.counts.boxMissing, 0);
});

test('箱: 中に字の無い箱は、前のとおり四隅の位置で組む', () => {
  const box = { x: 10, y: 10, w: 100, h: 30, bg: [24, 25, 28, 1], border: null, where: 'div#a' };
  const E = { s: { texts: [], icons: [], boxes: [box] } };
  const G = { s: { glyphs: [], quads: [{ order: 1, background: '#18191cff', border_widths: [0, 0, 0, 0], border_color: '#00000000', bounds: [40, 10, 100, 30], visible: [40, 10, 100, 30] }] } };
  const r = compareScenes(E, G);
  assert.deepEqual([r.counts.boxMissing, r.diffs.length], [1, 0]);
});

// 字体の比べ（2026-12-02）: Electron 版の書き出しは、CSS の字体の並びの頭の名前しか持たず、jade-rs は実際に描いた字体を持つ。
//   等幅の並び（Cascadia Mono, …, BIZ UDGothic）の中の日本語は、どちらの版も並びの中の日本語の字体で描くのに、「字体」の違いに
//   なった（コードブロックの「// コメント」）。英数字以外の字が、Electron 版の並びの中の字体で描かれていれば同じとみなす
test('字体: 英数字以外の字が、Electron 版の字体の並びの中の字体で描かれていれば、同じとみなす', () => {
  const mono = { family: 'Cascadia Mono', families: ['Cascadia Mono', 'Consolas', 'BIZ UDGothic', 'MS Gothic'] };
  const it = item('//コメント', 100, 97, 84, mono);
  const glyphs = [...word('//', 100, 100, { family: 'Cascadia Mono' }), ...word('コメント', 128, 100, { family: 'BIZ UDGothic' })];
  assert.deepEqual(textDiffs(it, glyphStyle(glyphs), glyphs), []);
  // 英数字が並びの頭でない字体なら、違い
  const latin = [...word('//', 100, 100, { family: 'BIZ UDGothic' }), ...word('コメント', 128, 100, { family: 'BIZ UDGothic' })];
  assert.deepEqual(textDiffs(it, glyphStyle(latin), latin).map((d) => d.prop), ['字体']);
  // 並びに無い字体なら、日本語でも違い
  const other = [...word('//', 100, 100, { family: 'Cascadia Mono' }), ...word('コメント', 128, 100, { family: 'Yu Gothic UI' })];
  assert.deepEqual(textDiffs(it, glyphStyle(other), other).map((d) => d.prop), ['字体']);
  // 並びの頭が日本語を持つ字体（BIZ UDPGothic）なら、並びの後ろの字体（Yu Gothic UI）で描いた日本語は違い（帳面の設定の「見本」）
  const biz = item('見本', 100, 97, 28, { family: 'BIZ UDPGothic', families: ['BIZ UDPGothic', 'Yu Gothic UI', 'Meiryo UI'] });
  const yu = word('見本', 100, 100, { family: 'Yu Gothic UI' });
  assert.deepEqual(textDiffs(biz, glyphStyle(yu), yu).map((d) => d.prop), ['字体']);
});

// 位置の違いの表の値（2026-12-02。合わせ方の直しの追いレビューの重要 1）: 値が完全に同じときだけ当たると、上の物が 1px 動くだけで、
//   位置の行がまとめて「表に無い違い」と「当たらない行」になり、関門が理由なく赤くなる。表の値は幅で持てる（Δx 8〜14・Δy 40〜46）
test('位置: 表の値は幅で持て、幅の中なら当たる。幅を出た・向きが変わった・別の箱は当たらない', () => {
  const rows = parseTable(`${TABLE_COLUMNS.join('\t')}\nlight:frame\ts\t箱\tdiv > button\t位置\tずれ無し\tΔx 8〜14・Δy 40〜46\t未判断\t\t理由\n`);
  const d = (gpui, subject = 'div > button') => ({ scene: 's', kind: '箱', subject, prop: '位置', electron: 'ずれ無し', gpui });
  assert.ok(knownRow(d('Δx 11・Δy 43'), 'light:frame', rows), '幅の真ん中');
  assert.ok(knownRow(d('Δx 12・Δy 44'), 'light:frame', rows), '上の物が 1px 動いた');
  assert.equal(knownRow(d('Δx 11・Δy 50'), 'light:frame', rows), undefined, '差が広がった');
  assert.equal(knownRow(d('Δx 11・Δy -43'), 'light:frame', rows), undefined, '向きが変わった');
  assert.equal(knownRow(d('Δx 11・Δy 43', 'div > span'), 'light:frame', rows), undefined, '別の箱');
});

test('位置: 表の行の下書きは、今の値の ±3px の幅', () => {
  assert.equal(positionRange('Δx 11・Δy -10'), 'Δx 8〜14・Δy -13〜-7');
});

// 状態ごとの数（追いレビューの細かい 2）: 未判断の行は当たれば通るので、増えても結果に出なかった。上限を持ち、超えたら落とす
test('表の状態: 状態ごとの行の数を数え、上限（parity-text-states.json）を超えたら落とす', () => {
  const rows = parseTable(`${TABLE_COLUMNS.join('\t')}\n*\ts\t字\ta\t色\t#000000\t#111111\t未判断\t\t理由\n*\ts\t字\tb\t色\t#000000\t#111111\t未判断\t\t理由\n*\ts\t字\tc\t色\t#000000\t#111111\t直す\t\t理由\n`);
  assert.deepEqual(stateCounts(rows), { 未判断: 2, 直す: 1 });
  assert.deepEqual(stateProblems(stateCounts(rows), { 未判断: 2 }), []);
  assert.match(stateProblems(stateCounts(rows), { 未判断: 1 })[0], /未判断.*2.*上限 1/);
});

// 同じ字の箱が近くに並ぶとき（追いレビューの細かい 3）: 行が 1 つずれると、字で組むと隣の行の箱と取り違える。
//   同じ字の候補が近くに 2 つ以上あれば、字では組まず、位置で組む（前のとおり）
test('箱: 同じ字の箱が近くに並ぶときは、字で組まない（取り違えるため）', () => {
  const btn = (y) => ({ x: 100, y, w: 40, h: 20, bg: [1, 2, 3, 1], border: null, where: 'li > button' });
  const t = (y) => ({ ...item('削除', 104, y + 2, 28), h: 16 });
  const quads = [600, 626, 652].map((y) => ({ order: 3, background: '#010203ff', border_widths: [0, 0, 0, 0], border_color: '#00000000', bounds: [100, y, 40, 20], visible: [100, y, 40, 20] }));
  const glyphs = [600, 626, 652].flatMap((y) => word('削除', 104, y + 3));
  assert.equal(boxByText(btn(626), [t(626)], glyphs, quads), null);
});

// 記号（追いレビューの細かい 5）: … — → などは、日本語の字としない（英字の字体で描くか、日本語の字体で描くかは、本当の差）
test('字体: 記号（→）は日本語の字としない。並びの頭の字体で描いていなければ違い', () => {
  const mono = { family: 'Cascadia Mono', families: ['Cascadia Mono', 'Consolas', 'BIZ UDGothic'] };
  const it = item('a→b', 100, 97, 42, mono);
  const g = [glyph('a', 100, 100, { family: 'Cascadia Mono' }), glyph('→', 114, 100, { family: 'BIZ UDGothic' }), glyph('b', 128, 100, { family: 'Cascadia Mono' })];
  assert.deepEqual(textDiffs(it, glyphStyle(g), g).map((d) => d.prop), ['字体']);
});
