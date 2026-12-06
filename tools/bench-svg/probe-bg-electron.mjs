// Electron 版 Jade（既定の暗いテーマ）で、一番外の svg に CSS の地（background）を持つ SVG・持たない SVG を、本文・拡大表示・
// 画像のタブで開き、図の角（中身の無い所）の色を測る（R101 の確かめ）。
//   起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js）。ウィンドウは表示しない。設定とメモは一時フォルダ。
//   Electron 版のフォルダは読むだけ。色は CDP の Page.captureScreenshot で、角の 1 画素を撮って読む。
//
//   node tools/bench-svg/probe-bg-electron.mjs --jade C:\projects\Jade [--out 結果.json]
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { writeFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';

const args = process.argv.slice(2);
const opt = (name) => {
  const at = args.indexOf(name);
  return at < 0 ? null : args.splice(at, 2)[1];
};
const jade = opt('--jade');
if (!jade) throw new Error('--jade <Electron 版のフォルダ> がありません');
const outFile = opt('--out');
const { App, sleep } = createRequire(import.meta.url)(join(jade, 'test', 'e2e', 'lib.js'));

// 見本: 名前 → 一番外の svg に足す属性（中身は、真ん中に赤い四角だけ。角は中身の無い所）
export const SAMPLES = {
  'style-background-hex6': 'style="width:300px;height:150px;background:#FFFFFF;"',
  'style-background-hex3': 'style="background:#ff0"',
  'style-background-color-name': 'style="background-color: lightblue"',
  'style-background-rgb': 'style="background: rgb(0, 128, 0)"',
  'style-background-transparent': 'style="background: transparent"',
  none: '',
};
const svg = (attrs) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="150" viewBox="0 0 300 150" ${attrs}><rect x="125" y="55" width="50" height="40" fill="#ff0000"/></svg>\n`;

// 1×1 の PNG の画素（どのフィルターでも、1 画素なら値はそのまま）
function onePixel(png) {
  let at = 8;
  const idat = [];
  while (at < png.length) {
    const len = png.readUInt32BE(at);
    const type = png.toString('ascii', at + 4, at + 8);
    if (type === 'IDAT') idat.push(png.subarray(at + 8, at + 8 + len));
    at += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const [r, g, b] = raw.subarray(1, 4);
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

// 要素 sel の左上から (dx, dy) の所の色
async function colorAt(app, sel, dx = 6, dy = 6) {
  const b = await app.run((q) => {
    const el = document.querySelector(q);
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height };
  }, sel);
  if (!b || b.w < dx + 1 || b.h < dy + 1) return { error: `枠が小さい・無い: ${JSON.stringify(b)}` };
  const r = await app.cdp.send('Page.captureScreenshot', { format: 'png', clip: { x: b.x + dx, y: b.y + dy, width: 1, height: 1, scale: 1 } });
  return { color: onePixel(Buffer.from(r.data, 'base64')), box: [Math.round(b.w), Math.round(b.h)] };
}

const out = {};
for (const [name, attrs] of Object.entries(SAMPLES)) {
  const app = await App.launch({
    files: { '図入り.md': `図\n\n![図](images/${name}.svg)\n`, [`図/${name}.svg`]: svg(attrs), [`images/${name}.svg`]: svg(attrs) },
    prefs: { treeExts: 'svg' },
  });
  const r = {};
  // 隠したウィンドウは、画面の録画を回している間しか描画のコマが起きず、撮影が返らない（bench-electron.mjs の注）。
  //   録画を回し、撮った絵は受け取ったと返すだけにする
  await app.cdp.send('Page.enable');
  app.cdp.listeners.push((m) => {
    if (m.method === 'Page.screencastFrame') app.cdp.send('Page.screencastFrameAck', { sessionId: m.params.sessionId }).catch(() => {});
  });
  await app.cdp.send('Page.startScreencast', { format: 'jpeg', quality: 10, everyNthFrame: 1 });
  try {
    await app.openMemo('図入り');
    await app.waitFor(() => {
      const i = document.querySelector('.pane.active img.cm-image');
      return i && i.complete && i.naturalWidth > 0;
    }, { timeout: 20000, message: '本文の画像が出ません' });
    await sleep(500);
    r.body = await colorAt(app, '.pane.active img.cm-image');
    r.page = await app.run(() => getComputedStyle(document.querySelector('.pane.active .e-body') ?? document.body).backgroundColor);
    await app.run(() => document.querySelector('.pane.active .cm-image').dispatchEvent(new MouseEvent('dblclick', { bubbles: true })));
    await sleep(800);
    r.lightbox = await colorAt(app, '.lightbox .pz-img');
    await app.key('Escape');
    await sleep(300);
    await app.click(`#list li.file[data-file="vault/図/${name}.svg"]`);
    await sleep(1000);
    r.tab = await colorAt(app, '.pane.active .fileview:not([hidden]) .pz-img');
  } catch (e) {
    r.error = String(e.message ?? e);
  } finally {
    await app.close();
  }
  out[name] = r;
  console.log(name, JSON.stringify(r));
}
if (outFile) writeFileSync(outFile, JSON.stringify(out, null, 2));
