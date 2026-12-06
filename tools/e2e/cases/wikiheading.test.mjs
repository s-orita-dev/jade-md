// Electron 版の test/e2e/wikiheading.test.js を書き起こしたもの。[[メモ# の見出しの候補（editor/assist.rs・editor/complete.rs）
//   「[[メモ#」と打つと見出しが本文の順に出て、選ぶと [[メモ#見出し]] になり、そのリンクでその見出しへ移れる
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const DOC = '# 元\n\n最後の行\n';
const STEPS = '# 手順\n\n## 準備\n本文\n\n## 切り戻し\n戻す手順\n';

describe('[[メモ# の見出しの候補', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '元.md': DOC, '手順.md': STEPS } });
    await app.openMemo('元');
  });
  after(() => app?.kill());

  // 出ている補完の候補（Electron 版の .cm-tooltip-autocomplete li。areas/wikiheading.rs）
  const items = async () => (await app.state()).wikiheading?.completion ?? null;

  it('[[手順# と打つと、手順の見出しが本文の順に出て、選ぶと [[手順#切り戻し]] になる', async () => {
    await app.select(DOC.length, DOC.length);
    await app.type('[[手順#');
    await app.waitFor((s) => s.wikiheading?.completion?.includes('切り戻し'), { message: '見出しの候補が出ません' });
    // 候補の一覧が画面に出ていること（Electron 版はツールチップの要素を読む）
    await waitUntil(() => app.shown('#complete-list'), { message: '候補の一覧が画面に出ていません' });
    assert.deepEqual(await items(), X(['手順', '準備', '切り戻し'], ['切り戻し', '手順', '準備']), '見出しの並びが本文の順でない');
    await app.type('切');
    await app.waitFor((s) => s.wikiheading?.completion?.length === 1, { message: '「切」で絞り込めません' });
    await app.key('Enter');
    await app.waitFor((s) => s.doc?.text.endsWith('[[手順#切り戻し]]'), { message: '[[手順#切り戻し]] になりません' });
  });

  it('入れた [[手順#切り戻し]] のクリックで、手順の「切り戻し」の見出しへ移る', async () => {
    await app.select(0, 0); // リンクの行からカーソルを離す（記号を隠して、クリックで開ける表示にする）
    const text = await app.doc();
    // リンクの文字（「手順#切り戻し」）の真ん中を押す。本文の中のリンクは要素ではないので、文字の位置から点を求める
    const from = text.indexOf('[[手順#切り戻し]]') + 2;
    const to = from + '手順#切り戻し'.length;
    const a = await app.point(from);
    const b = await app.point(to);
    assert.ok(a && b && b.x > a.x, `リンクの文字の位置が分かりません: ${JSON.stringify([a, b])}`);
    await app.clickAt((a.x + b.x) / 2, a.y + a.h / 2);
    await app.waitFor((s) => s.doc?.title === X('手順', '元'), { message: '手順が開きません' });
    await app.waitFor(
      (s) => {
        const [, head] = s.doc.selection;
        const lines = s.doc.text.split('\n');
        // カーソルの行の文字（selection は UTF-16 の位置。本文に改行の外のサロゲートは無いので、文字列の添字と同じ）
        let at = 0;
        const line = lines.find((l) => (at += l.length + 1) > head);
        return line === '## 切り戻し';
      },
      { message: '「切り戻し」の見出しへ移りません' },
    );
  });
});
