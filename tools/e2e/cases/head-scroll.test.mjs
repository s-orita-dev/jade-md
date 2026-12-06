// 1 行目の中まで流していても、紙の頭（題とタグの欄）の高さの揺れで、上の端が 1 行目の頭へ戻らない（03fddcd0）。
//   1 行目の項目は紙の頭を含む。半分ほど流した所で頭を測るたびに高さが 1px ほど揺れ、set_head_height が 1 行目を splice
//   し直すと、GPUI の splice が上の端を項目の頭へ戻した。1 行目が長い段落のメモでは、ホイールで送っても数回ごとに 0 へ戻り、
//   1 行目を越えて下へ行けなかった（小さく送ると、1 回ごとに 0 へ戻って全く動かなかった。2026-12-04 のレビュー）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const PARA = '一行目の長い段落です。ホイールで送っても上の端が頭へ戻らないことを確かめるための、折り返す長さの文です。'.repeat(12);
const DOC = [PARA, '', ...Array.from({ length: 40 }, (_, i) => `行 ${i + 1} の本文`), ''].join('\n');

// 上の端（[項目, 項目の中の量]）を、前へ進んだかを比べられる 1 つの数にする（項目の中の量は 1 万 px より小さい）
const pos = ([ix, off]) => ix * 10000 + off;

describe('（jade-rs）1 行目の中まで流していても、紙の頭の高さの揺れで上の端が頭へ戻らない', () => {
  for (const step of [37.5, 3.3]) {
    it(`（jade-rs）1 行目が長い段落のメモを ${step}px ずつ 30 回送ると、上の端が前へ進み続ける`, () =>
      withApp({ files: { '長い頭のメモ.md': DOC } }, async (app) => {
        await app.resize(900, 700);
        await app.openMemo('長い頭のメモ');
        const [w, h] = (await app.state()).viewport;
        let prev = (await app.state()).editing.scroll;
        const seen = [prev];
        for (let i = 0; i < 30; i++) {
          await app.send('scroll', { x: w * 0.6, y: h * 0.5, dx: 0, dy: -step });
          await app.send('frame');
          const now = (await app.state()).editing.scroll;
          seen.push(now);
          assert.ok(pos(now) > pos(prev), `${i + 1} 回目で上の端が進まない・戻った（${JSON.stringify(prev)} → ${JSON.stringify(now)}。ここまで ${JSON.stringify(seen.map((s) => s.map((v) => Math.round(v * 10) / 10)))}）`);
          prev = now;
        }
      }));
  }
});
