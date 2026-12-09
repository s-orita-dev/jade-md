// C 案の図 1 が、最初の 1 画面に収まるかを、画面の大きさごとに測る。使い方: node figfit.mjs <cdp.mjs> [--live] [名前（c・site。url.mjs）…] <幅,高さ>…
// 名前を省くと c。--live を付けると、動く画面が重なった形（?still なし）で測る。図 1 の説明は、絵の時と動く画面の時で文が違う
// （2026-12-08、動く画面の時の説明に、Tab の抜け方の案内を足すため。?still の形だけでは、その説明を測れなかった）
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, ...rest] = process.argv.slice(2);
const live = rest.includes('--live');
const names = rest.filter((a) => !a.includes(',') && a !== '--live');
const sizes = rest.filter((a) => a.includes(','));
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  for (const name of names.length ? names : ['c']) for (const s of sizes) {
    const [W, H] = s.split(',').map(Number);
    const p = await b.page();
    await p.size(W, H, { dpr: 1 });
    await p.goto(await pageUrl(name, { still: !live }), { wait: 800 });
    // 動く画面が重なるまで待つ（20 秒まで）。重ならなければ、そう書いて測る
    let on = !live;
    for (let i = 0; i < 100 && !on; i++) { on = await p.eval(`!!document.querySelector('#screen.is-live')`); if (!on) await sleep(200); }
    await p.eval('document.fonts.ready.then(() => true)');
    await sleep(250);
    const r = await p.eval(`(() => {
      const q = (s) => document.querySelector(s), rc = (e) => e.getBoundingClientRect();
      const sc = rc(q('#screen')), cap = rc(q('#fig-a .cap')), say = rc(q('.say')), lead = q('.lead');
      const rows = [...document.querySelectorAll('.legend > li')].filter((e) => rc(e).bottom <= innerHeight).length;
      return { screen: Math.round(sc.width) + 'x' + Math.round(sc.height), screenBottom: Math.round(sc.bottom), capBottom: Math.round(cap.bottom), fold: innerHeight,
        fits: cap.bottom <= innerHeight ? 'ok' : (sc.bottom <= innerHeight ? '説明だけ切れる' : '図が切れる ' + Math.round(sc.bottom - innerHeight) + 'px'),
        left: Math.round(say.width), leadLines: Math.round(rc(lead).height / parseFloat(getComputedStyle(lead).lineHeight)), rowsInView: rows };
    })()`);
    console.log(name + (live ? (on ? '（動く画面）' : '（動く画面が出ない）') : ''), s.replace(',', '×'), JSON.stringify(r));
    await p.close();
  }
} finally { await b.close(); }
