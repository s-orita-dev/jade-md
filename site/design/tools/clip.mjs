// 下絵の中の 1 つの部品だけを、拡大して撮る（絵のまま。?still）。
// 使い方: node clip.mjs <cdp.mjs> <出す png> <名前> <幅> <高さ> <セレクタ> <倍率> [上下左右の余白 px] [下から何 px だけ撮るか]
import { pathToFileURL } from 'node:url';
const [cdp, out, name, W, H, q, scale, pad = '0', tail = '0'] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  const p = await b.page();
  await p.size(+W, +H, { dpr: 1 });
  await p.goto(`http://localhost:4173/design/${name}.html?still`, { wait: 1200 });
  await p.eval('document.fonts.ready.then(() => true)');
  await p.eval(`(async () => { for (const i of document.images) { i.loading = 'eager'; } await Promise.all([...document.images].map((i) => i.complete ? 0 : new Promise((r) => { i.onload = i.onerror = r; }))); return true; })()`);
  await sleep(400);
  const r = await p.eval(`(() => { const e = document.querySelector(${JSON.stringify(q)}); if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.x + scrollX, y: b.y + scrollY, w: b.width, h: b.height }; })()`);
  if (!r) throw new Error('見つからない: ' + q);
  const P = +pad, T = +tail;
  const clip = { x: Math.max(0, r.x - P), y: (T ? r.y + r.h - T : r.y) - P, width: r.w + P * 2, height: (T ? T : r.h) + P * 2 };
  await Promise.race([p.shot(out, { scale: +scale, clip }), sleep(25000)]);
  console.log(JSON.stringify(r), '→', out);
} finally { await b.close(); }
