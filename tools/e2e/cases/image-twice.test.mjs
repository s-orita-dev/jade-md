// jade-rs だけのケース: 同じ画像を、1 つの編集欄の中で違う幅で 2 回描く。
//   縮めて解く入れ物（editor/scaled_images.rs）は、パスごとに 1 つの項目を持つ。2026-11-30 の直し（ea8f0da）で、描く幅が
//   落ち着くまで待つようにした後、2 つの画像が互いの幅で待ちをやり直し続け、いつまでも画素にせず、描き直しを回し続けた
//   （レビューの指摘。3000×1500 の SVG を「|200」と幅なしで 2 回貼ると、6 秒たっても空のまま、3 秒で 49 コマ描き直した）。
//   確かめること: 決まった時間のうちに両方が描かれ、落ち着いた後は描き直しが続かない
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, X, waitUntil, FIXTURES } from '../lib.mjs';
import { png, withOrientation } from '../../bench-image-lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 縦の縞の SVG（地は白）
function stripes(w, h) {
  const bars = Array.from({ length: Math.ceil(w / 200) }, (_, i) => `<rect x="${i * 200}" y="0" width="100" height="${h}" fill="#23876a"/>`).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="#fff"/>${bars}</svg>`;
}

// 描いた画像のうち、幅が 20 より大きい物の数
const drawn = async (app) => (await app.painted('#pane-l')).images.filter(({ bounds: [, , w, h] }) => w > 20 && h > 20).length;

// 両方が描かれるまで待ち、落ち着いた（1.5 秒置いた）後の 2 秒の描き直しの回数
async function settledFrames(app) {
  await waitUntil(async () => (await drawn(app)) >= X(2, 3), { timeout: 5000, message: '2 つの画像が 5 秒のうちに描かれません' });
  await sleep(1500);
  const f0 = (await app.state()).frames;
  await sleep(2000);
  return (await app.state()).frames - f0;
}

describe('（jade-rs）同じ画像を違う幅で 2 回描く', () => {
  it('（jade-rs）同じ SVG を、幅の指定ありとなしで 2 回貼ったメモは、両方が出て、落ち着いた後は描き直さない', () =>
    withApp(
      { files: { '二回.md': '図\n\n![a|200](図/a.svg)\n\n![b](図/a.svg)\n', '図/a.svg': stripes(3000, 1500) } },
      async (app) => {
        await app.openMemo('二回');
        const frames = await settledFrames(app);
        assert.ok(frames <= X(3, -1), `落ち着いた後の 2 秒で ${frames} コマ描き直した`);
      },
    ));

  it('（jade-rs）同じ PNG を、幅の指定ありとなしで 2 回貼ったメモは、両方が出て、落ち着いた後は描き直さない', () =>
    withApp(
      { files: { '二回.md': '写真\n\n![a|200](images/a.png)\n\n![b](images/a.png)\n', 'images/a.png': png(1, 2000, 1000) } },
      async (app) => {
        await app.openMemo('二回');
        const frames = await settledFrames(app);
        assert.ok(frames <= X(3, -1), `落ち着いた後の 2 秒で ${frames} コマ描き直した`);
      },
    ));

  // 向きのある写真は、本文でも拡大表示でも、同じ入れ物で解く（拡大表示は元の幅で）
  it('（jade-rs）向きのある写真を、本文と拡大表示に同時に出しても、落ち着いた後は描き直さない', () =>
    withApp(
      {
        files: {
          '写真.md': '写真\n\n![縦](images/tall.jpg)\n',
          'images/tall.jpg': withOrientation(readFileSync(join(FIXTURES, 'images', 'wide-40x20.jpg')), 6),
        },
      },
      async (app) => {
        await app.openMemo('写真');
        const doc = await app.doc();
        await app.click(`#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`, { clicks: 2 });
        await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
        await sleep(1500);
        const f0 = (await app.state()).frames;
        await sleep(2000);
        const frames = (await app.state()).frames - f0;
        assert.ok(frames <= X(3, -1), `落ち着いた後の 2 秒で ${frames} コマ描き直した`);
      },
    ));
});

// 2026-11-30: 解き終える前から図の縦横比の枠を取るようにした（ecafd51）後、頭だけ読める壊れた画像の「画像を読めません」の字が、
//   図の大きさの空の枠（617×309）の中に出た（レビューの指摘）。前は字の高さ。読めなかったら、縦横比の枠を外す
describe('（jade-rs）壊れた画像', () => {
  it('（jade-rs）頭だけ読める壊れた PNG は、「画像を読めません」を字の高さで出す（図の大きさの空の枠にしない）', () =>
    withApp(
      {
        // PNG の頭（2000×1000）だけで、中身が無い
        files: { '壊れ.md': '写真\n\n![a](images/broken.png)\n\n後の行\n', 'images/broken.png': png(1, 2000, 1000).subarray(0, 200) },
      },
      async (app) => {
        await app.openMemo('壊れ');
        const doc = await app.doc();
        const image = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`;
        // 解こうとして読めなかったと決まるまで待つ
        await sleep(1500);
        const box = await app.target(image);
        assert.ok(box.h < X(60, 0), `壊れた画像の行の高さが ${box.h}px（字の高さのはず）`);
      },
    ));
});
