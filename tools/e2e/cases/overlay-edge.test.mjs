// （jade-rs）重ねた窓の縁に、後ろの字が透けない。窓枠のコマンドパレットは、入力欄と結果の箱のすき間をタイトルバーの色で塗るが、
//   倍率 125% では、すき間（論理 14px）が丸めで 13.6px になり、結果の箱（y が 52.8 などの端数）との間に 1 画素の継ぎ目が空いて、
//   後ろのタブの字が線のように透けた（親が実機で見つけた。2026-12-02）。継ぎ目は端数の倍率でだけ出るので、倍率を決めて開く
import assert from 'node:assert/strict';
import { describe, it, after, App, waitUntil } from '../lib.mjs';

const FILES = { '色の見本.md': '# 色の見本\n\n本文\n\n## 見出し\n', '別のメモ.md': '# 別のメモ\n' };

// すき間（入力欄の下から結果の箱の上の端まで）の、名前の札と角の丸みを除いた所に、濃い画素（後ろの字）があるか
async function darkInGap(app) {
  const box = await app.target('#quick-results');
  // すき間は、入力欄の下の端から結果の箱の上の端まで（形を角丸の 1 つにしてから、論理 14px より狭い。2026-12-21）。
  //   入力欄の下の線（フォーカスの線）を拾わないよう、入力欄の下の端から 1px 空ける
  const input = await app.target('#quick-input');
  const gap = box.y - (input.y + input.h) - 1;
  assert.ok(gap >= 2, `テストの前提: 入力欄と結果の箱のすき間が ${gap}px しかない`);
  // 左は名前の札（「結果 · N 件」）の分、右は角の丸みの分を除く
  const r = { x: box.x + 100, y: box.y - gap, w: box.w - 120, h: gap };
  const px = await app.pixels(r);
  const dark = [];
  for (let y = 0; y < px.h; y++) {
    for (let x = 0; x < px.w; x++) {
      const c = px.rawAt(x, y);
      const v = Math.min(parseInt(c.slice(1, 3), 16), parseInt(c.slice(3, 5), 16), parseInt(c.slice(5, 7), 16));
      if (v < 0xc0) dark.push(`(${x},${y})${c}`);
    }
  }
  return { dark, px };
}

describe('重ねた窓の縁', () => {
  const apps = [];
  after(() => apps.forEach((a) => a.kill()));

  for (const theme of ['light', 'dark']) {
    for (const scale of ['1.25', '1.5']) {
      it(`（jade-rs）窓枠のコマンドパレットの、結果の箱の上のすき間に後ろのタブの字が透けない（${theme}・倍率 ${scale}）`, async () => {
        const app = await App.launch({ files: FILES, prefs: { appearance: theme }, env: { JADE_E2E_SCALE: scale } });
        apps.push(app);
        await app.resize(1100, 760);
        // タブを 2 つにして、結果の箱の上の端の後ろに、タブの字が来るようにする
        await app.openMemo('別のメモ');
        await app.openMemo('色の見本');
        await app.key('Ctrl+Shift+P');
        await app.type('見出し');
        await waitUntil(async () => (await app.target('#quick-results'))?.h > 0, { timeout: 10000, message: '結果の箱が出ない' });
        const { dark, px } = await darkInGap(app);
        assert.equal(px.scale, Number(scale), '倍率が決めた値になっていません');
        if (theme === 'light') assert.deepEqual(dark.slice(0, 8), [], `すき間に濃い画素が ${dark.length} 個あります`);
        else {
          // Dark は字が明るいので、明るい画素を探す
          const bright = [];
          for (let y = 0; y < px.h; y++) {
            for (let x = 0; x < px.w; x++) {
              const c = px.rawAt(x, y);
              if (parseInt(c.slice(1, 3), 16) > 0x90) bright.push(`(${x},${y})${c}`);
            }
          }
          assert.deepEqual(bright.slice(0, 8), [], `すき間に明るい画素が ${bright.length} 個あります`);
        }
      });
    }
  }
});
