// 下絵のページ全体を、決めた幅で撮る（絵のまま。?still）。長いページは、決めた高さごとに分けて撮る。
// 使い方: node full.mjs <cdp.mjs> <出す所> <幅> <1 枚の高さ> <倍率> <名前…>
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [cdp, out, W, SEG, SCALE, ...names] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  for (const n of names) {
    const p = await b.page();
    await p.size(+W, 900, { dpr: 1 });
    await p.goto(`http://localhost:4173/design/${n}.html?still`, { wait: 1200 });
    await p.eval('document.fonts.ready.then(() => true)');
    // 遅れて読む絵（loading="lazy"）を、全部読ませる
    await p.eval(`(async () => { for (const i of document.images) { i.loading = 'eager'; } await Promise.all([...document.images].map((i) => i.complete ? 0 : new Promise((r) => { i.onload = i.onerror = r; }))); return true; })()`);
    await sleep(400);
    const h = await p.eval('document.documentElement.scrollHeight');
    const sw = await p.eval('document.documentElement.scrollWidth');
    let k = 0;
    for (let y = 0; y < h; y += +SEG) {
      k++;
      const hh = Math.min(+SEG, h - y);
      await Promise.race([p.shot(path.join(out, `${n}-${W}-p${k}.png`), { scale: +SCALE, clip: { x: 0, y, width: +W, height: hh } }), sleep(25000)]);
    }
    console.log(n, W, JSON.stringify({ sw, h, parts: k }));
    await p.close();
  }
} finally { await b.close(); }
