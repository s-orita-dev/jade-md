// 本文を全部組み直す所で、見ている所が飛ばない（R160）。外のアプリでの書き換えの取り込み（editor/mod.rs の apply_disk）・
//   字の大きさ（set_zoom）・字体の設定（remeasure）は、どれも一覧の全部の行の高さを捨て、スクロールを 0 行目へ戻していた
//   （R140 の元に戻すと同じ形）。CodeMirror と同じく、見ている所が動かないこと
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const lines = [];
for (let i = 0; i < 600; i++) {
  if (i % 50 === 0) lines.push(`## 見出し ${i}`);
  else if (i % 7 === 0) lines.push(`長い行 ${i} `.repeat(30));
  else lines.push(`行 ${i} の本文`);
}
const DOC = `${lines.join('\n')}\n`;

// 真ん中まで流す。一番上に見えている行を返す
async function middle(app) {
  await app.openMemo('長い');
  const [w, h] = (await app.state()).viewport;
  for (let i = 0; i < 6; i++) await app.wheelAt(w * 0.65, h * 0.5, 10);
  await app.send('frame');
  const top = (await app.state()).editing.scroll[0];
  assert.ok(top > 50, `真ん中まで流れない（一番上の行 ${top}）`);
  return top;
}
const topOf = async (app) => (await app.state()).editing.scroll[0];
function near(after, before, what) {
  assert.ok(Math.abs(after - before) <= 1, `${what}: 見ている所が飛んだ（一番上の行 ${before} → ${after}）`);
}

describe('本文を全部組み直しても、見ている所が飛ばない', () => {
  it('（jade-rs）ほかのアプリが、見ている所より下の行を書き換えて取り込んでも、一番上の行が変わらない', () =>
    withApp({ files: { '長い.md': DOC } }, async (app) => {
      const before = await middle(app);
      const changed = DOC.replace('行 500 の本文', '行 500 を外で書き換えた');
      app.write('長い.md', changed);
      await app.waitFor((s) => s.doc?.text === changed, { timeout: 10000, message: '書き換えを取り込む' });
      await app.send('frame');
      near(await topOf(app), before, '外での書き換え（下の行）');
    }));

  it('（jade-rs）ほかのアプリが、見ている行を書き換えて取り込んでも、一番上の行が変わらない', () =>
    withApp({ files: { '長い.md': DOC } }, async (app) => {
      const before = await middle(app);
      const s = await app.state();
      const shown = s.editing.lines.find((l) => /^行 \d+ の本文$/.test(l.text));
      const changed = DOC.replace(`${shown.text}\n`, `${shown.text}（外で足した）\n`);
      app.write('長い.md', changed);
      await app.waitFor((x) => x.doc?.text === changed, { timeout: 10000, message: '書き換えを取り込む' });
      await app.send('frame');
      near(await topOf(app), before, '外での書き換え（見ている行）');
    }));

  it('（jade-rs）字の大きさを変えても（拡大・縮小・元へ）、一番上の行が変わらない', () =>
    withApp({ files: { '長い.md': DOC } }, async (app) => {
      const before = await middle(app);
      for (const step of [2, -1, 0]) {
        await app.zoom(step);
        await app.send('frame');
        near(await topOf(app), before, `字の大きさ ${step}`);
      }
    }));

  it('（jade-rs）字体の設定を変えても、一番上の行が変わらない', () =>
    withApp({ files: { '長い.md': DOC } }, async (app) => {
      const before = await middle(app);
      await app.setPrefs({ docFont: 'meiryo' });
      await app.send('frame');
      await app.send('frame');
      near(await topOf(app), before, '字体の設定');
    }));

  // PR 1 で足した測り直し（set_locked）。記号の出る・出ないで、行の折り返しの段数が変わる
  //   （全部の行を長くすると、middle が真ん中まで流せないので、4 行に 1 行だけ長くする）
  it('（jade-rs）記号を常に見せる設定で、閲覧専用にしても、解除しても、一番上の行が変わらない', () => {
    const doc = DOC.replaceAll(/^行 (\d+) の本文$/gm, (line, i) => (i % 4 === 0 ? `行 ${i} の [本文](https://example.com/${'a'.repeat(200)})` : line));
    return withApp({ files: { '長い.md': doc }, prefs: { alwaysShowMarks: true } }, async (app) => {
      const before = await middle(app);
      for (const locked of [true, false]) {
        await app.click('#tab-lock-1');
        await app.waitFor((s) => s.doc?.locked === locked, { message: `閲覧専用が ${locked} になりません` });
        await app.send('frame');
        await app.send('frame');
        near(await topOf(app), before, `閲覧専用 ${locked}`);
      }
    });
  });
});
