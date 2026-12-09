// 参考サイトを 1440×900 で開き、最初の 1 画面と、ページ全体の縮小（幅 576px）を撮り、文字・色・寸法を測る。
// 使い方: node site/design/tools/refs.mjs <一覧.json> <出す先のフォルダー> [--full] [--sheet]
//   一覧.json は [{ "id": "01-inkdrop", "url": "https://www.inkdrop.app/" }, …]
//   --full  ページ全体の縮小（<id>-full.png）も撮る
//   --sheet 最初の 1 画面を並べた一覧（sheet.png）を作る
// 測った値は <出す先>/measure.json に書く。押す・同意する操作は 1 つもしない（開いて、送って、撮るだけ）。
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { launch } from './cdp.mjs';

const [listFile, outDir, ...flags] = process.argv.slice(2);
if (!listFile || !outDir) {
  console.error('使い方: node refs.mjs <一覧.json> <出す先> [--full] [--sheet]');
  process.exit(2);
}
const FULL = flags.includes('--full');
const SHEET = flags.includes('--sheet');
const sites = JSON.parse(fs.readFileSync(listFile, 'utf8'));
fs.mkdirSync(outDir, { recursive: true });

// ページの中で動かす計測。見えている要素だけを数える
const MEASURE = `(() => {
  const px = (v) => Math.round(parseFloat(v) * 10) / 10;
  const vis = (e) => { const b = e.getBoundingClientRect(), s = getComputedStyle(e); return b.width > 0 && b.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && +s.opacity > 0.05; };
  const first = (f) => f.split(',')[0].replace(/"/g, '').trim();
  const info = (e) => {
    if (!e) return null;
    const s = getComputedStyle(e), b = e.getBoundingClientRect();
    return { text: (e.innerText || '').trim().replace(/\\s+/g, ' ').slice(0, 80), font: first(s.fontFamily), size: px(s.fontSize), lh: s.lineHeight === 'normal' ? 'normal' : px(s.lineHeight), weight: s.fontWeight, ls: s.letterSpacing === 'normal' ? 0 : px(s.letterSpacing), color: s.color, align: s.textAlign, style: s.fontStyle, x: Math.round(b.x), y: Math.round(b.y + scrollY), w: Math.round(b.width), h: Math.round(b.height) };
  };
  const h1 = [...document.querySelectorAll('h1')].find(vis);
  const h2s = [...document.querySelectorAll('h2')].filter(vis).slice(0, 5).map(info);
  const ps = [...document.querySelectorAll('p')].filter(vis).filter((p) => (p.innerText || '').length > 40);
  const lead = ps.find((p) => p.getBoundingClientRect().top + scrollY < 1200) || ps[0];
  const btns = [...document.querySelectorAll('a,button')].filter(vis).filter((e) => {
    const b = e.getBoundingClientRect();
    if (b.top + scrollY > 1200 || b.height < 24 || b.height > 80 || b.width > 420) return false;
    const s = getComputedStyle(e);
    return s.backgroundColor !== 'rgba(0, 0, 0, 0)' || parseFloat(s.borderTopWidth) > 0;
  }).slice(0, 5).map((e) => {
    const s = getComputedStyle(e), b = e.getBoundingClientRect();
    return { text: (e.innerText || '').trim().replace(/\\s+/g, ' ').slice(0, 30), bg: s.backgroundColor, color: s.color, radius: s.borderTopLeftRadius, h: Math.round(b.height), w: Math.round(b.width), size: px(s.fontSize), weight: s.fontWeight, border: parseFloat(s.borderTopWidth) > 0 ? s.borderTopWidth + ' ' + s.borderTopColor : '', shadow: s.boxShadow === 'none' ? '' : s.boxShadow.slice(0, 70), x: Math.round(b.x), y: Math.round(b.y + scrollY) };
  });
  let gradients = 0, shadows = 0, blurs = 0;
  const fonts = {}, sizes = {}, colors = {}, bgs = {}, radii = {};
  for (const e of document.querySelectorAll('body *')) {
    if (!vis(e)) continue;
    const s = getComputedStyle(e);
    if (s.backgroundImage.includes('gradient')) gradients++;
    if (s.boxShadow !== 'none') shadows++;
    if ((s.backdropFilter && s.backdropFilter !== 'none') || s.filter.includes('blur')) blurs++;
    const own = [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent.trim()).join('').length;
    if (own > 1) {
      fonts[first(s.fontFamily)] = (fonts[first(s.fontFamily)] || 0) + own;
      sizes[px(s.fontSize)] = (sizes[px(s.fontSize)] || 0) + own;
      colors[s.color] = (colors[s.color] || 0) + own;
    }
    if (s.backgroundColor !== 'rgba(0, 0, 0, 0)') { const b = e.getBoundingClientRect(); bgs[s.backgroundColor] = (bgs[s.backgroundColor] || 0) + Math.round((b.width * b.height) / 1000); }
    const r = s.borderTopLeftRadius;
    if (r !== '0px' && (s.backgroundColor !== 'rgba(0, 0, 0, 0)' || parseFloat(s.borderTopWidth) > 0)) radii[r] = (radii[r] || 0) + 1;
  }
  const top = (o, n) => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => k + ' (' + v + ')');
  const bs = getComputedStyle(document.body);
  const media = [...document.querySelectorAll('img,video,canvas,iframe,svg')].filter(vis).map((e) => { const b = e.getBoundingClientRect(); return { tag: e.tagName.toLowerCase(), x: Math.round(b.x), y: Math.round(b.y + scrollY), w: Math.round(b.width), h: Math.round(b.height) }; }).filter((m) => m.y < 1400 && m.w > 300).sort((a, b) => b.w * b.h - a.w * a.h).slice(0, 3);
  const bar = document.querySelector('header, nav');
  return {
    title: document.title.slice(0, 90), lang: document.documentElement.lang, docH: document.documentElement.scrollHeight,
    body: { font: bs.fontFamily.slice(0, 110), size: px(bs.fontSize), lh: bs.lineHeight, color: bs.color, bg: bs.backgroundColor }, htmlBg: getComputedStyle(document.documentElement).backgroundColor,
    h1: info(h1), h2s, lead: info(lead), btns, bar: bar ? { h: Math.round(bar.getBoundingClientRect().height), position: getComputedStyle(bar).position } : null, media,
    fonts: top(fonts, 5), sizes: top(sizes, 8), colors: top(colors, 6), bgs: top(bgs, 6), radii: top(radii, 5), gradients, shadows, blurs,
    loaded: [...new Set([...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family.replace(/"/g, '')))].slice(0, 10),
  };
})()`;

const browser = await launch();
const measures = {};
let failed = 0;
try {
  for (const { id, url } of sites) {
    const page = await browser.page();
    const started = Date.now();
    try {
      await page.size(1440, 900);
      const loaded = await page.goto(url, { wait: 3500, timeout: 40000 });
      await page.shot(path.join(outDir, `${id}.png`));
      if (FULL) {
        await page.scrollThrough();
        await page.shot(path.join(outDir, `${id}-full.png`), { full: true, maxHeight: 9000, scale: 0.4 });
      }
      measures[id] = { url, loaded, ...(await page.eval(MEASURE)) };
      console.log(`ok   ${id}  ${((Date.now() - started) / 1000).toFixed(1)}s  高さ ${measures[id].docH}px  ${loaded ? '' : '（load を待ち切れず）'}`);
    } catch (e) {
      failed++;
      console.log(`fail ${id}  ${e.message}`);
    } finally {
      await page.close().catch(() => {});
    }
  }
  fs.writeFileSync(path.join(outDir, 'measure.json'), JSON.stringify(measures, null, 1));

  if (SHEET) {
    const cells = sites.filter(({ id }) => fs.existsSync(path.join(outDir, `${id}.png`))).map(({ id, url }) => `<figure><img src="${id}.png"><figcaption>${id} — ${url.replace(/^https?:\/\//, '')}</figcaption></figure>`).join('');
    const html = `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#111;color:#eee;font:15px/1.4 "Segoe UI",sans-serif;display:grid;grid-template-columns:repeat(3,1fr);gap:10px;padding:10px}figure{margin:0}img{width:100%;display:block}figcaption{padding:3px 2px 6px}</style>${cells}`;
    const sheetHtml = path.join(outDir, 'sheet.html');
    fs.writeFileSync(sheetHtml, html);
    const page = await browser.page();
    await page.size(1440, 900);
    await page.goto(pathToFileURL(sheetHtml).href, { wait: 800 });
    await page.shot(path.join(outDir, 'sheet.png'), { full: true });
    await page.close();
  }
} finally {
  await browser.close();
}
process.exit(failed ? 1 : 0);
