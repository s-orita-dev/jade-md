// 中間の幅で、横にはみ出さないかを見る。使い方: node widths.mjs <cdp.mjs の場所> <出す場所> <名前（a・b・c・site。url.mjs）…>
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [cdp, out, ...names] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const { pageUrl } = await import(new URL('./url.mjs', import.meta.url).href);
const browser = await launch();
try {
  for (const name of names) {
    const row = [];
    for (const [w, h] of [[768, 1024], [1024, 768], [1100, 800], [1280, 720], [1366, 768], [1920, 1080]]) {
      const page = await browser.page();
      await page.size(w, h, { dpr: 1 });
      await page.goto(await pageUrl(name), { wait: 700 });
      await page.eval('document.fonts.ready.then(() => true)');
      await sleep(300);
      const r = await page.eval(`(() => { const d = document.documentElement; const btn = document.querySelector('.btn, .menu li a'); const b = btn ? btn.getBoundingClientRect() : null; return { sw: d.scrollWidth, cw: d.clientWidth, h: d.scrollHeight, btnBottom: b ? Math.round(b.bottom) : -1 }; })()`);
      row.push(`${w}×${h}: ${r.sw > r.cw + 1 ? 'はみ出し ' + r.sw : 'ok'} 高さ ${r.h} 入手の下端 ${r.btnBottom}${r.btnBottom > h ? '（1 画面目の外）' : ''}`);
      if (w === 1100 || w === 1366) await page.shot(path.join(out, `${name}-${w}.png`));
      await page.close();
    }
    console.log(name + '\n  ' + row.join('\n  '));
  }
} finally { await browser.close(); }
