// 実物の Jade の画面で、窓の高さを少しずつ変えて、本文・一覧・タグの欄の最後の行が、欄の下端で切れるかを調べる。
// 使い方: node hscan.mjs <cdp.mjs> <テーマ> <幅> <高さの初め> <終わり> <刻み>
import { pathToFileURL } from 'node:url';
const [cdp, theme, W, from, to, step] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  const page = await b.page();
  await page.size(+W, +from, { dpr: 1.5 });
  await page.goto('http://localhost:4173/demo/app/index.html?theme=dark', { wait: 2500 });
  await page.eval(`import('./prefs.js').then((m) => { m.setPref('theme', ${JSON.stringify(theme)}); })`);
  await sleep(900);
  await page.eval(`document.activeElement && document.activeElement.blur()`);
  for (let h = +from; h <= +to; h += +step) {
    await page.size(+W, h, { dpr: 1.5 });
    await sleep(450);
    const r = await page.eval(`(() => {
      const out = [];
      const boxes = [...document.querySelectorAll('#sidebar *')].filter((e) => { const o = getComputedStyle(e).overflowY; return (o === 'auto' || o === 'scroll') && e.clientHeight > 30; });
      // 本文は、.cm-content から上へたどって、最初にスクロールする箱
      let ed = document.querySelector('.cm-content'); while (ed && !/(auto|scroll)/.test(getComputedStyle(ed).overflowY)) ed = ed.parentElement; if (ed) boxes.push(ed);
      for (const c of boxes) {
        const cb = c.getBoundingClientRect();
        const rows = c.querySelector('.cm-content') ? [...c.querySelectorAll('.cm-content > *')] : [...c.querySelectorAll('li, [role="treeitem"], .row, .tag-row')];
        let cut = '';
        for (const e of rows) {
          const b = e.getBoundingClientRect();
          if (b.height < 4) continue;
          if (b.top < cb.bottom - 1 && b.bottom > cb.bottom + 1) { cut = (e.innerText || e.className || '').toString().trim().replace(/\s+/g, ' ').slice(0, 12) + ' 見える ' + Math.round(cb.bottom - b.top) + '/' + Math.round(b.height); break; }
        }
        out.push((c.id || c.className || c.tagName).toString().slice(0, 16) + ' 下端 ' + Math.round(cb.bottom) + (cut ? ' 切れる: ' + cut : ' ok'));
      }
      return out.join(' | ');
    })()`);
    console.log(h, r);
  }
} finally { await b.close(); }
