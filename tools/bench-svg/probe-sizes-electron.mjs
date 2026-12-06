// Electron 版 Jade で、大きさの書き方が違う SVG（viewBox だけ・width だけ・% の指定・大きさなし）を、本文・拡大表示・
// 画像のタブで開き、描いた大きさ（getBoundingClientRect）と naturalWidth・naturalHeight を測る（R88 の確かめ）。
//   起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js）。ウィンドウは表示しない。設定とメモは一時フォルダ。
//   Electron 版のフォルダは読むだけ。
//
//   node tools/bench-svg/probe-sizes-electron.mjs --jade C:\projects\Jade [--out 結果.json]
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { writeFileSync } from 'node:fs';

const args = process.argv.slice(2);
const opt = (name) => {
  const at = args.indexOf(name);
  return at < 0 ? null : args.splice(at, 2)[1];
};
const jade = opt('--jade');
if (!jade) throw new Error('--jade <Electron 版のフォルダ> がありません');
const outFile = opt('--out');
const { App, sleep } = createRequire(import.meta.url)(join(jade, 'test', 'e2e', 'lib.js'));

const NS = 'xmlns="http://www.w3.org/2000/svg"';
const rect = '<rect x="0" y="0" width="50" height="40" fill="#23876a"/>';
// 見本: 名前 → svg の頭の札の属性
export const SAMPLES = {
  'viewbox-wide': 'viewBox="0 0 1200 40"',
  'viewbox-square': 'viewBox="0 0 400 300"',
  'viewbox-tall': 'viewBox="0 0 100 400"',
  'viewbox-small': 'viewBox="0 0 60 30"',
  'width-only': 'width="500"',
  'height-only': 'height="200"',
  'width-vb': 'width="500" viewBox="0 0 1000 250"',
  'percent': 'width="100%" height="100%" viewBox="0 0 800 200"',
  'none': '',
};

const svg = (attrs) => `<svg ${NS} ${attrs}>${rect}</svg>\n`;

async function measure(app, sel) {
  return app.run((q) => {
    const i = document.querySelector(q);
    if (!i) return null;
    const b = i.getBoundingClientRect();
    return { w: Math.round(b.width * 10) / 10, h: Math.round(b.height * 10) / 10, nat: [i.naturalWidth, i.naturalHeight] };
  }, sel);
}

const out = {};
for (const [name, attrs] of Object.entries(SAMPLES)) {
  const app = await App.launch({
    files: { '図入り.md': `図\n\n![図](images/${name}.svg)\n`, [`図/${name}.svg`]: svg(attrs), [`images/${name}.svg`]: svg(attrs) },
    prefs: { treeExts: 'svg' },
  });
  const r = {};
  try {
    await app.openMemo('図入り');
    await app.waitFor(() => {
      const i = document.querySelector('.pane.active img.cm-image');
      return i && i.complete;
    }, { timeout: 20000, message: '本文の画像が出ません' });
    await sleep(500);
    r.body = await measure(app, '.pane.active img.cm-image');
    await app.run(() => document.querySelector('.pane.active .cm-image').dispatchEvent(new MouseEvent('dblclick', { bubbles: true })));
    await sleep(800);
    r.lightbox = await measure(app, '.lightbox .pz-img');
    r.lightboxScale = await app.run(() => document.querySelector('.lightbox .pz-scale')?.textContent ?? null);
    await app.key('Escape');
    await sleep(300);
    await app.click(`#list li.file[data-file="vault/図/${name}.svg"]`);
    await sleep(1000);
    r.tab = await measure(app, '.pane.active .fileview:not([hidden]) .pz-img');
    r.tabScale = await app.run(() => document.querySelector('.pane.active .fileview:not([hidden]) .pz-scale')?.textContent ?? null);
  } catch (e) {
    r.error = String(e.message ?? e);
  } finally {
    await app.close();
  }
  out[name] = r;
  console.log(name, JSON.stringify(r));
}
if (outFile) writeFileSync(outFile, JSON.stringify(out, null, 2));
