// 撮った絵の、決めた点の色を出す。使い方: node px.mjs <cdp.mjs> <絵（design/ からの場所）> <倍率> <x,y>…（x・y は、撮った窓の CSS の px）
import { pathToFileURL } from 'node:url';
const [cdp, img, dpr, ...pts] = process.argv.slice(2);
const { launch } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  const p = await b.page();
  await p.size(800, 600, { dpr: 1 });
  await p.goto('http://localhost:4173/design/mockups.html', { wait: 500 });
  const expr = [
    '(async () => {',
    'const DPR = ' + Number(dpr) + ';',
    'const i = new Image(); i.src = ' + JSON.stringify('/design/' + img) + '; await i.decode();',
    'const c = document.createElement("canvas"); c.width = i.naturalWidth; c.height = i.naturalHeight;',
    'const g = c.getContext("2d"); g.drawImage(i, 0, 0);',
    'return ' + JSON.stringify(pts) + '.map((s) => { const [x, y] = s.split(",").map(Number); const d = g.getImageData(Math.round(x * DPR), Math.round(y * DPR), 1, 1).data; return s + " #" + [d[0], d[1], d[2]].map((v) => v.toString(16).padStart(2, "0")).join(""); });',
    '})()',
  ].join(' ');
  const r = await p.eval(expr);
  console.log(r.join('\n'));
} finally { await b.close(); }
