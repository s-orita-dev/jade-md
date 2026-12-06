// サイドバーの検索の結果の字の色。Electron 版の E2E には無いので、ケースの名前の先頭は「（jade-rs）」。
//   Electron 版は、一致した語を <mark> で包む（list.js 155 行の highlight。メモの題と、一致した行の両方）。<mark> は
//   --mark-bg の地に --mark-text の字（style.css 36 行）で、選んだメモの行の中でもその色のまま。選んだメモの行のほかの字は、
//   選択の字の色を受け継ぐ（style.css 156・158 行の li.memo.sel・li.hit.sel .ht { color: inherit }。ブロックは shapes.css 490 行）。
//   2.0.0 では、一致した語の字の色を決めておらず（Jade で黄色の地にミント色の字）、選んだメモの場所の行が選択の地の上で
//   選んでいない行の色のまま（Light で濃い緑の地に濃い灰色）、読めなかった（目で見るレビューの D12・D47・D50・D52）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// テーマの --mark-text（themes.css 50・71・94・117・151 行）
const MARK_TEXT = { light: '#1f2328', dark: '#f6e3a1', 'solarized-osaka': '#ffd54d' };
const TERM = '引用';

describe('サイドバーの検索の結果の字の色', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'ノート/書き方.md': '# 書き方\n引用の中のコード\n- 引用の中のリスト\n',
        'ノート/引用の部品.md': '# 引用の部品\n引用の文\n',
      },
    });
    // 「書き方」を開いて、一覧で選んだ行にする
    await app.openMemo('書き方');
    // 検索の欄へは Ctrl+Shift+F で移る。一覧のメモを押して開くと、フォーカスは本文に入り（Electron 版と同じ。R114）、
    //   本文の中の Ctrl+K はリンクの挿入になる（Electron 版も同じ）
    await app.key('Ctrl+Shift+F');
    await app.type(TERM);
    await app.waitFor((s) => s.search === TERM && s.rows.length === 2, { message: '検索の結果が 2 つのメモになる' });
  });
  after(() => app?.kill());

  // 検索の結果のメモの塊（id が memo-<数>）ごとの字。選んだメモ（題が「書き方」）の塊が selected
  async function blocks() {
    const els = (await app.elements('memo-')).filter((e) => /^memo-\d+$/.test(e.id) && e.visible);
    const out = [];
    for (const e of els) {
      const glyphs = (await app.painted(`#${e.id}`)).glyphs.filter((g) => g.font?.text);
      out.push({ id: e.id, glyphs, selected: glyphs.some((g) => g.font.text === '書') });
    }
    return out;
  }
  const colorsOf = (glyphs, chars) => [...new Set(glyphs.filter((g) => chars.includes(g.font.text)).map((g) => g.color))];

  for (const theme of Object.keys(MARK_TEXT)) {
    for (const shape of ['block', 'frame']) {
      it(`（jade-rs）${theme}・${shape}: 一致した語（題と一致した行）は --mark-text の字。選んだメモの場所の行は、選択の字の色`, async () => {
        await app.setPrefs({ theme, shape });
        await app.waitFor((s) => s.theme === theme, { message: 'テーマが変わる' });
        const bs = await blocks();
        assert.equal(bs.length, 2, '検索の結果のメモの塊が 2 つ出ていない');
        const want = X(`${MARK_TEXT[theme]}ff`, '#000000ff');
        for (const b of bs) {
          const marks = colorsOf(b.glyphs, ['引', '用']);
          assert.ok(marks.length > 0, `${b.id}: 一致した語の字が描かれていない`);
          assert.deepEqual(marks, [want], `${b.id}（${b.selected ? '選んだ' : '選んでいない'}メモ）: 一致した語の字の色`);
        }
        // 上の「引」「用」には、題に一致がある「引用の部品」の題の字も入る（題の一致にも印が付くこと）
        const sel = bs.find((b) => b.selected);
        assert.ok(sel, '選んだメモ（書き方）の塊が無い');
        const title = colorsOf(sel.glyphs, ['書', '方']);
        const place = colorsOf(sel.glyphs, ['v', 'a', 'u', 'l', 't']);
        assert.equal(title.length, 1, `題の字の色が 1 つでない（${title}）`);
        assert.deepEqual(place, X(title, ['#000000ff']), '選んだメモの場所の行（vault/ノート）の字が、題（選択の字の色）と違う');
      });
    }
  }
});
