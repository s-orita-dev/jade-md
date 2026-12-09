// B 案の最初の 1 画面を、幅と高さごとに測る: 端末の中身が窓からはみ出していないか、2 つの窓の下端がそろうか、1 画面に収まるか。
// 使い方: node herocheck.mjs <cdp.mjs> [名前（既定は b。site は本番のページ。url.mjs）] <幅,高さ>…
import { pathToFileURL } from 'node:url';
const [cdp, ...sizes] = process.argv.slice(2);
const name = sizes[0] && !sizes[0].includes(',') ? sizes.shift() : 'b';
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const { pageUrl } = await import(new URL('./url.mjs', import.meta.url).href);
const b = await launch();
try {
  for (const s of sizes) {
    const [W, H] = s.split(',').map(Number);
    const p = await b.page();
    await p.size(W, H, { dpr: 1 });
    await p.goto(await pageUrl(name), { wait: 900 });
    await p.eval('document.fonts.ready.then(() => true)');
    await sleep(300);
    const r = await p.eval(`(() => {
      const q = (s) => document.querySelector(s), rc = (e) => e.getBoundingClientRect();
      const term = q('.t .term'), out = q('.t .tout'), app = q('.app'), img = q('.app img');
      const last = [...out.querySelectorAll('.ln')].filter((e) => e.offsetParent).pop();
      const head = [...document.querySelectorAll('.hn')].filter((e) => getComputedStyle(e).display !== 'none').map((e) => e.textContent).join('/');
      return {
        head,
        font: getComputedStyle(out).fontSize,
        term: Math.round(rc(term).width) + 'x' + Math.round(rc(term).height),
        termBottom: Math.round(rc(term).bottom),
        lastLineBottom: Math.round(rc(last).bottom),
        over: out.scrollHeight > out.clientHeight + 1 || rc(last).bottom > rc(term).bottom ? 'はみ出し' : 'ok',
        app: Math.round(rc(app).width) + 'x' + Math.round(rc(app).height),
        appBottom: Math.round(rc(app).bottom),
        img: (img.currentSrc || '').split('/').pop(),
        fold: innerHeight,
        btnBottom: Math.round(rc(q('.btn')).bottom),
        h1Lines: Math.round(rc(q('h1')).height / parseFloat(getComputedStyle(q('h1')).lineHeight)),
      };
    })()`);
    console.log(W + '×' + H, JSON.stringify(r));
    await p.close();
  }
} finally { await b.close(); }
