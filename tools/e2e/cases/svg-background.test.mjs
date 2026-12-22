// jade-rs だけのケース（R101）: 一番外の svg に CSS の地（style の background）を持つ SVG は、その地を描く。
//   Electron 版（Chromium）は、img の SVG でも root の CSS の地を描く（tools/bench-svg/probe-bg-electron.mjs で測った。
//   本文・拡大表示・画像のタブのどれも。地の無い SVG は、本文では本文の地が透け、拡大表示・画像のタブは白い地）。
//   resvg は CSS の地を描かないので、PlantUML の図（style="…background:#FFFFFF;"）が暗いテーマで地が透け、黒い線と字が
//   地に埋もれて読めなかった。確かめは、暗いテーマで、図の角（中身の無い所）の画素の色を見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X, waitUntil } from '../lib.mjs';

const svg = (style) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="150" viewBox="0 0 300 150"${style ? ` style="${style}"` : ''}><rect x="125" y="55" width="50" height="40" fill="#ff0000"/></svg>\n`;

describe('（jade-rs）SVG の一番外の地', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '地あり.md': '図\n\n![図](images/white.svg)\n',
        '地なし.md': '図\n\n![図](images/none.svg)\n',
        'images/white.svg': svg('width:300px;height:150px;background:#FFFFFF;'),
        'images/none.svg': svg(''),
        // SVG の中の <style> が rect の fill を決める図（敷いた地の色が負けないか）
        '中の style.md': '図\n\n![図](images/css.svg)\n',
        'images/css.svg': svg('background:#FFFFFF').replace('>', '><style>rect{fill:#000000}</style>'),
        // ! important（空白あり）・大文字の !IMPORTANT
        '重要.md': '図\n\n![図](images/imp.svg)\n\n![図](images/imp2.svg)\n',
        'images/imp.svg': svg('background:#FFFFFF ! important'),
        'images/imp2.svg': svg('background-color:#FFFFFF!IMPORTANT'),
        '図/yellow.svg': svg('background: rgb(255, 255, 0)'),
        // 拡大表示は、地の無い図にも白い地を敷く（R51）ので、白くない地（黄）で見分ける
        '黄.md': '図\n\n![図](images/yellow.svg)\n',
        'images/yellow.svg': svg('background: #ffff00'),
      },
      prefs: { appearance: 'dark', treeExts: 'svg' },
    });
  });
  after(() => app?.kill());

  // 枠 target の中で、最後に描いた（一番上の）画像の左上から 6px の所の色（#rrggbb）。画像が描かれるまで待つ。
  //   behind: 下に重なって枠に入る画像の枠（拡大表示の枠には、下の本文の画像も入る）。これは数えず、その上の画像を待つ
  //   （数えると、拡大表示の図が出る前に本文の図を読み、幕の下の色 #2e2e00 で落ちた）
  async function cornerColor(target, behind = []) {
    const same = (a, b) => a.every((v, i) => Math.abs(v - b[i]) < 0.5);
    const box = await waitUntil(async () => {
      const p = await app.painted(target);
      const img = p.images
        .filter(({ bounds }) => bounds[2] > 20 && bounds[3] > 20 && !behind.some((b) => same(b, bounds)))
        .at(-1);
      return img?.bounds ?? null;
    }, { message: `「${target}」に画像が描かれません` });
    const [x, y] = box;
    // 画素にし終えるまでは枠だけなので、色が本文の地から変わるか、しばらく待つ
    await new Promise((r) => setTimeout(r, 600));
    const p = await app.pixels({ x: x + 6, y: y + 6, w: 1, h: 1 });
    return p.at(0.5, 0.5).slice(0, 7);
  }

  it('（jade-rs）本文: style の地（#FFFFFF）を持つ図は、暗いテーマでも白い地で描く', async () => {
    await app.openMemo('地あり');
    assert.equal(await cornerColor('#pane-l'), X('#ffffff', '#000000'), '図の地が描かれず、本文の暗い地が透けています');
  });

  it('（jade-rs）本文: 地を持たない図は、本文の地が透ける（Electron 版と同じ。白くしない）', async () => {
    await app.openMemo('地なし');
    assert.notEqual(await cornerColor('#pane-l'), X('#ffffff', 'x'), '地を持たない図に、白い地を敷いています');
  });

  it('（jade-rs）本文: SVG の中の <style> が rect の色を決めていても、地は root の style の色（#FFFFFF）で描く', async () => {
    await app.openMemo('中の style');
    assert.equal(await cornerColor('#pane-l'), X('#ffffff', '#000000'), '図の中の <style> が、敷いた地の色を上書きしています');
  });

  it('（jade-rs）本文: 「! important」（空白あり）・大文字の「!IMPORTANT」の付いた地も描く', async () => {
    await app.openMemo('重要');
    const figures = async () => (await app.painted('#pane-l')).images.filter(({ bounds: [, , w, h] }) => w > 20 && h > 20);
    await waitUntil(async () => (await figures()).length >= 2, { message: '2 つの図が描かれません' });
    // 画素にし終えるまで待つ
    await new Promise((r) => setTimeout(r, 600));
    for (const { bounds: [x, y] } of (await figures()).slice(0, 2)) {
      const p = await app.pixels({ x: x + 6, y: y + 6, w: 1, h: 1 });
      assert.equal(p.at(0.5, 0.5).slice(0, 7), X('#ffffff', '#000000'));
    }
  });

  it('（jade-rs）拡大表示: style の地（#ffff00）を持つ図は、その地で描く（白い地で隠さない）', async () => {
    await app.openMemo('黄');
    const doc = await app.doc();
    // 本文の図が描かれるのを待ってから、その枠を覚える（拡大表示の枠に、下に重なって入る）
    const body = await waitUntil(async () => {
      const shown = (await app.painted('#pane-l')).images.filter(({ bounds: [, , w, h] }) => w > 20 && h > 20);
      return shown.length ? shown.map(({ bounds }) => bounds) : null;
    }, { message: '本文の図が描かれません' });
    try {
      // 拡大表示の図が出るのを遅らせる（混んだときと同じ形。main の E2E で、拡大表示の図がまだ出ていない間に、下の本文の図を
      //   拡大表示の図と取り違え、幕（#000000d1）の下の黄 #2e2e00 を読んで、まれに落ちた。2026-12-01）。try の中で入れ、
      //   どこで落ちても finally で戻す（戻さないと、同じファイルの後のケースも遅いまま）
      await app.area('image-paint', 'slow_svg_renders', { ms: 1500 });
      await app.click(`#image-${Buffer.byteLength(doc.slice(0, doc.indexOf('![')))}`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
      assert.equal(await cornerColor('#lightbox-stage', body), X('#ffff00', '#ffffff'));
    } finally {
      await app.area('image-paint', 'slow_svg_renders', { ms: 0 });
      // 落ちても、次のケースのために閉じる
      await app.key('Escape');
      await app.waitFor((s) => !s.viewer.view, { message: '拡大表示が閉じません' });
    }
  });

  it('（jade-rs）画像のタブ: style の地（rgb(255, 255, 0)）を持つ図は、その地で描く（白い地で隠さない）', async () => {
    await app.waitFor((s) => s.viewer.files?.includes('vault/図/yellow.svg'), { message: '一覧に yellow.svg が出ません' });
    await app.click('row:file:vault/図/yellow.svg');
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    assert.equal(await cornerColor('#image-tab-stage'), X('#ffff00', '#ffffff'));
  });
});
