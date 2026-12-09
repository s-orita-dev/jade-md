// 下絵を、決めた幅で開いて最初の 1 画面を撮る。使い方: node at.mjs <cdp.mjs> <出す所> <幅> <高さ> <名前…>
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [cdp, out, W, H, ...names] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  for (const n of names) {
    const p = await b.page();
    await p.size(+W, +H, { dpr: 1 });
    await p.goto(`http://localhost:4173/design/${n}.html?still`, { wait: 900 });
    await p.eval('document.fonts.ready.then(() => true)');
    await sleep(300);
    const m = await p.eval(`({ sw: document.documentElement.scrollWidth, h: document.documentElement.scrollHeight })`);
    await Promise.race([p.shot(path.join(out, `${n}-${W}.png`)), sleep(20000)]);
    console.log(n, W, JSON.stringify(m));
    await p.close();
  }
} finally { await b.close(); }
