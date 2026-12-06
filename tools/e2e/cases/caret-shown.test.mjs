// カーソルと入力候補の窓の見え方（R137・R138。親が実機の画面で見つけた 3 件。2026-12-02）
//   R137: 入力候補の窓を出したまま、編集欄の外（サイドバーの検索欄・一覧の行・タグの欄）を押すと、候補は閉じているのに、
//     窓が描き直されずに残った（次に何かを打つまで）。フォーカスが外れたときの知らせ（on_blur）は、描画の途中（フォーカスの段）に
//     呼ばれ、そこでの notify は次の描画を頼まなかった（vendor/gpui の window.rs の invalidate_view）。E2E の click は、押した後に
//     画面の全部を描き直させるので、この取りこぼしを隠していた。ここでは、実物のマウスと同じく描き直しを強いずに押す（refresh: false）
//   R138: 欄の一番下の行で、打った字で行が折り返したとき、折り返した後の段（カーソルのある段）が欄の下に隠れた（次の字を打つまで）。
//     カーソルを見せる処理が、打つ前の配置で「見えている」と決めていた（折り返しも、入力候補の窓も関係ない。「[[」の 2 つ目で
//     折り返すと、候補の窓と一緒に起きる）。また、高さの違う行がある本文の最後の行で打つと、画面が 1 行分上へ戻り、打っている行が
//     欄の下に隠れた（打った行は測り直しのため高さ 0 と数えられ、その分だけ上へ流していた。vendor/gpui の list.rs）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 見本（作り物）。高さの違う行（見出し・箇条書き・引用・表）がある
const SAMPLE = [
  '# 色の見本',
  '',
  '本文のリンク [例のページ](https://example.com) と [[別のメモ]] と #タグ です。',
  '',
  '- [ ] やること #進行',
  '- 箇条書きの中の https://example.com/path も押せます',
  '',
  '> 引用の中の [リンク](https://example.com) と #引用タグ',
  '',
  '| 列A | 列B |',
  '|---|---|',
  '| [表のリンク](https://example.com) | #表タグ |',
  '',
].join('\n');
const files = { '色の見本.md': SAMPLE, '別のメモ.md': '# 別のメモ\n\n本文です。\n' };

// カーソルが、カーソルの行の、欄の中で見えている所にあるか
async function caretShown(app) {
  const s = await app.state();
  const head = s.doc.selection[1];
  const line = s.doc.text.slice(0, head).split('\n').length - 1;
  const el = (await app.elements('ln-')).find((e) => e.id === `ln-${line}`);
  const pt = await app.point(head);
  const ok = !!(el?.visible && pt && pt.y >= el.visible[1] - 1 && pt.y + pt.h <= el.visible[1] + el.visible[3] + 1);
  return { ok, why: `行 ${line} の枠 ${JSON.stringify(el?.bounds)}・見えている所 ${JSON.stringify(el?.visible ?? null)}・カーソル ${JSON.stringify(pt)}` };
}
const settle = async (app) => {
  for (let i = 0; i < 3; i++) await app.send('frame');
};
// 1 字ずつ打つ（実物のキーと同じく、字ごとに描く）
const typeEach = async (app, text) => {
  for (const ch of text) await app.type(ch);
};

describe('（jade-rs）入力候補の窓は、編集欄の外を押したら、描き直されて消える（R137）', () => {
  const popups = async (app) => (await app.elements('complete-')).filter((e) => e.visible).length;
  // 実物のマウスと同じく、画面の全部を描き直させずに押す
  async function pressAt(app, target) {
    const t = await app.target(target);
    const [x, y] = [t.x + t.w / 2, t.y + t.h / 2];
    for (const kind of ['move', 'down', 'up']) await app.mouse(kind, x, y, { refresh: false });
  }
  for (const [name, target] of [
    ['サイドバーの検索欄', '#search-field'],
    ['一覧の別のメモの行', 'row:memo:vault/別のメモ.md'],
    ['タイトルの下のタグの欄', '#tag-add'],
  ]) {
    it(`（jade-rs）「[[」で候補を出し、${name}を押すと、候補の窓が消える`, () =>
      withApp({ files, prefs: { previewTabs: false } }, async (app) => {
        await app.openMemo('色の見本');
        await app.select(SAMPLE.length);
        await typeEach(app, '[[');
        await app.waitFor((s) => s.editing?.completion?.items.length > 0, { message: '候補が出ない' });
        await settle(app);
        assert.ok((await popups(app)) > 0, '前提: 候補の窓が描かれていない');
        await pressAt(app, target);
        await sleep(300);
        assert.equal(await popups(app), 0, `${name}を押した後も、候補の窓が描かれたまま`);
      }));
  }
});

describe('（jade-rs）欄の一番下の行で打っても、カーソルは欄の中に見えている（R138）', () => {
  // 一番下の行を、欄の幅ちょうどまで字で埋める（次の 1 字で折り返す）。埋めた字の数を返す
  async function fillLastLine(app) {
    const lineH = async () => {
      await settle(app);
      const s = await app.state();
      const n = s.doc.text.split('\n').length - 1;
      return (await app.elements('ln-')).find((e) => e.id === `ln-${n}`)?.bounds[3];
    };
    const h0 = await lineH();
    const chars = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん';
    for (let n = 0; n < 300; n++) {
      await app.type(chars[n % chars.length]);
      if ((await lineH()) > h0 * 1.5) {
        await app.key('Backspace');
        await lineH();
        return n;
      }
    }
    throw new Error('前提: 300 字打っても折り返さない');
  }

  // 埋めた行の残りを、「]」1 つ分だけにする（「[」は収まり、2 つ目の「[」で折り返す。親の実機の手順と同じ形）
  async function leaveOneBracket(app) {
    const lineH = async () => {
      await settle(app);
      const s = await app.state();
      const n = s.doc.text.split('\n').length - 1;
      return (await app.elements('ln-')).find((e) => e.id === `ln-${n}`)?.bounds[3];
    };
    const h0 = await lineH();
    for (let k = 0; k < 20; k++) {
      await app.type(']');
      if ((await lineH()) > h0 * 1.5) {
        await app.key('Backspace');
        await app.key('Backspace');
        await lineH();
        return;
      }
    }
    throw new Error('前提: 「]」で折り返さない');
  }

  for (const [name, wrap, oneLeft] of [['ふつうの字', 'x', false], ['入力候補の「[[」（2 字目で折り返す）', '[[', true]]) {
    it(`（jade-rs）一番下の行を${name}で折り返すと、折り返した後の段のカーソルが見える`, () =>
      withApp({ files, prefs: { previewTabs: false } }, async (app) => {
        await app.resize(1100, 760);
        await app.openMemo('色の見本');
        // 本文の後に空の行を足して、最後の行が欄の一番下に来るようにする
        await app.loadDoc(SAMPLE + '\n'.repeat(10));
        await app.key('Ctrl+End');
        await fillLastLine(app);
        if (oneLeft) await leaveOneBracket(app);
        const before = await caretShown(app);
        assert.ok(before.ok, `前提: 埋めた行のカーソルが見えていない（${before.why}）`);
        // 「[[」は 1 字目は収まり、2 字目で折り返すことがある。どちらの字で折り返しても、打ち終えた後にカーソルが見えること
        await typeEach(app, wrap);
        await settle(app);
        const after = await caretShown(app);
        assert.ok(after.ok, `折り返した後の段のカーソルが、欄の下に隠れた（${after.why}）`);
      }));
  }

  it('（jade-rs）高さの違う行がある本文の最後の行で打っても、画面が上へ戻らず、打っている行が見える', () =>
    withApp({ files, prefs: { previewTabs: false } }, async (app) => {
      await app.resize(1100, 760);
      await app.openMemo('色の見本');
      // 折り返す長い段落と、閉じていない「[[」の行を本文の後に足す（親の手順の後の本文と同じ形）
      const long = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんあいうえおかき'.repeat(2);
      await app.loadDoc(`${SAMPLE}\n\n\n\n\n\n\n\n\n${long}[[別のメモ[[`);
      await app.key('Ctrl+End');
      for (let i = 0; i < 12; i++) await app.key('Enter');
      await settle(app);
      const scroll0 = (await app.state()).editing.scroll;
      const before = await caretShown(app);
      assert.ok(before.ok, `前提: Enter の後のカーソルが見えていない（${before.why}）`);
      await typeEach(app, 'かきくけこ');
      await settle(app);
      const after = await caretShown(app);
      const scroll1 = (await app.state()).editing.scroll;
      assert.ok(after.ok, `打っている行が欄の下に隠れた（${after.why}・スクロール ${JSON.stringify(scroll0)} → ${JSON.stringify(scroll1)}）`);
    }));
});
