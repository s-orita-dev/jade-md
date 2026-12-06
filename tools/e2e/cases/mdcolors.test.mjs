// （jade-rs）書式の色と、記号を常に見せる設定（alwaysShowMarks）での見え方を Electron 版に合わせる。
//   書式の色を目印の色にして、描いた字の色・下線・地を見る（2026-11-30 に、親のセッションが両方の版を同じ見本で測った違い。
//   .audit/colors/md）。字の並びは、行（#ln-N）の中の字を左から順に読む
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';

// 書式の色の目印（Electron 版の測りと同じ）
const MARK = '#ff0000ff';
const EM = '#ff00ffff';
const TEXT = '#1f2122ff'; // Light の本文の字の色（--text。jade-rs で紙・石・墨の色へ半分寄せた値。overrides.css）
const MD = { mark: '#ff0000', heading: '#00aa00', strong: '#0000ff', em: '#ff00ff', strike: '#00aaaa', code: '#ff8800', link: '#8800ff', quote: '#005555', accent: '#888800' };

const MEMO = [
  '先頭', // 0
  '#タグ と', // 1
  '', // 2
  '```js', // 3
  'x', // 4
  '```', // 5
  '', // 6
  '| A | B |', // 7
  '|---|---|', // 8
  '| **太字** | x |', // 9
  '', // 10
  '***太字斜体***', // 11
  '', // 12
  '見て https://example.com/url', // 13
  '', // 14
  '前 #タグ 後', // 15
  '',
].join('\n');

describe('（jade-rs）書式の色と、記号を常に見せる設定の見え方', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '見本.md': MEMO },
      prefs: { theme: 'light', alwaysShowMarks: true, mdColors: { light: MD } },
    });
    await app.openMemo('見本');
  });
  after(() => app?.close());

  // 行の字（左から順）
  const glyphs = async (ix) => {
    const p = await app.painted(`#ln-${ix}`);
    // 透明な字（マウスを乗せると出るセルのコピーボタンなど）は数えない
    const shown = p.glyphs.filter((g) => g.font && !g.color.endsWith('00'));
    return { ...p, glyphs: shown.sort((a, b) => a.visible[0] - b.visible[0]) };
  };

  it('（jade-rs）タグは、記号を常に見せていても地の札を敷く（style.css 316 行の .cm-tag。強調色の 12%）', async () => {
    const { quads } = await glyphs(1);
    const pill = quads.find((q) => q.background && /^#[0-9a-f]{6}1[ef]$/.test(q.background));
    assert.ok(pill, `タグの札がありません: ${JSON.stringify(quads.map((q) => q.background))}`);
  });

  it('（jade-rs）コードブロックの囲みの行（```js）を、記号の色で見せる（Electron 版は記号を見せる行の囲みを隠さない）', async () => {
    const { glyphs: g } = await glyphs(3);
    assert.equal(g.length, 5, '「```js」の 5 字');
    assert.ok(g.every((x) => x.color === MARK), `記号の色でない字: ${g.map((x) => x.color)}`);
    // 太さは 400（Electron 版の .tok-mark。style.css 580 行）
    assert.ok(g.every((x) => x.font.weight === 400), `太さ: ${g.map((x) => x.font.weight)}`);
  });

  it('（jade-rs）表は、記号を常に見せていても表示の表のまま。セルの中の太字は字の色の 700（書式の色を当てない）', async () => {
    const { glyphs: g } = await glyphs(9);
    assert.equal(g.length, 3, `「太字」と「x」の 3 字だけ（** を出さない）: ${g.length}`);
    const strong = g.slice(0, 2);
    assert.ok(strong.every((x) => x.color === TEXT), `太字の色: ${strong.map((x) => x.color)}`);
    assert.ok(strong.every((x) => x.font.weight >= 700), `太字の太さ: ${strong.map((x) => x.font.weight)}`);
  });

  it('（jade-rs）***太字斜体*** は、記号がすべて記号の色、字は斜体の色・600・斜体', async () => {
    const { glyphs: g } = await glyphs(11);
    assert.equal(g.length, 10);
    const colors = g.map((x) => x.color);
    assert.deepEqual(colors, [MARK, MARK, MARK, EM, EM, EM, EM, MARK, MARK, MARK]);
    const body = g.slice(3, 7);
    assert.ok(body.every((x) => x.font.italic && x.font.weight === 600), JSON.stringify(body.map((x) => x.font)));
  });

  it('（jade-rs）記号を見せている行のタグの札は、前後の字に重ならない（札の左右の余白の分を空ける。style.css 316 行の padding 0 .45em）', async () => {
    const { glyphs: g, quads } = await glyphs(15);
    // 字は「前」「#」「タ」「グ」「後」の順
    assert.equal(g.length, 5);
    const pill = quads.find((q) => q.background && /^#[0-9a-f]{6}1[ef]$/.test(q.background));
    assert.ok(pill, 'タグの札がありません');
    const [px, , pw] = pill.visible;
    const before = g[0].visible[0] + g[0].visible[2];
    const after = g[4].visible[0];
    assert.ok(px >= before, `札（${px}〜）が「前」の字（〜${before}）にかかる`);
    assert.ok(px + pw <= after, `札（〜${px + pw}）が「後」の字（${after}〜）にかかる`);
  });

  it('（jade-rs）文の中にそのまま書いた URL は下線を引かない（style.css 597 行の .cm-url）', async () => {
    const { underlines } = await glyphs(13);
    assert.equal(underlines.length, 0, `下線: ${JSON.stringify(underlines)}`);
  });
});
