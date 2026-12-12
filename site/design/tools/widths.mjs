// 中間の幅で、横にはみ出さないかを見る。畳んだ節（<details>）のあるページは、全部開いた形（?open。名前の後に「（開く）」）でも見る。使い方: node widths.mjs <cdp.mjs の場所> <出す場所> <名前（a・b・c・site。url.mjs）…>
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [cdp, out, ...names] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const { pageUrl } = await import(new URL('./url.mjs', import.meta.url).href);
const browser = await launch();
try {
  for (const name of names) for (const open of [false, true]) {
    const row = [];
    for (const [w, h] of [[768, 1024], [1024, 768], [1100, 800], [1280, 720], [1366, 768], [1920, 1080]]) {
      const page = await browser.page();
      await page.size(w, h, { dpr: 1 });
      await page.goto(await pageUrl(name, { open }), { wait: 700 });
      // 開いた形は、畳んだ節のあるページだけ
      if (open && !(await page.eval('!!document.querySelector("details")'))) { await page.close(); break; }
      await page.eval('document.fonts.ready.then(() => true)');
      await sleep(300);
      const r = await page.eval(`(() => { const d = document.documentElement; const btn = document.querySelector('.btn'); const b = btn ? btn.getBoundingClientRect() : null; return { sw: d.scrollWidth, cw: d.clientWidth, h: d.scrollHeight, btnBottom: b ? Math.round(b.bottom) : -1 }; })()`);
      row.push(`${w}×${h}: ${r.sw > r.cw + 1 ? 'はみ出し ' + r.sw : 'ok'} 高さ ${r.h} 入手の下端 ${r.btnBottom}${r.btnBottom > h ? '（1 画面目の外）' : ''}`);
      if (w === 1100 || w === 1366) await page.shot(path.join(out, `${name}${open ? '-open' : ''}-${w}.png`));
      await page.close();
    }
    if (row.length) console.log(name + (open ? '（開く）' : '') + '\n  ' + row.join('\n  '));
  }
} finally { await browser.close(); }
