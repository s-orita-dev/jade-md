// 下絵を広い幅で開いて、実物の画面（live.js が重ねる iframe）が出てから、読み直さずに幅を狭めて、また広げる。
// 狭い幅では絵に戻り、広げると実物に戻ることを確かめる。1 つでも違えば、終了コード 1。
// きっかけ: 選ぶページ（mockups.html）で「1440px を縮めて」から「375px」に替えると、狭い画面の組み方の上に、
// 縮んだ実物の画面が重なったまま残った（幅 300px ほどの窓ごとの画面で、字が読めない）。ほかの検査は、どれも幅ごとに開き直していて、
// 開いたまま幅を変える道を通っていなかった（2026-12-08）。
// 使い方: node liveresize.mjs <cdp.mjs> <名前（a・b・c・site。url.mjs）…>
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, ...names] = process.argv.slice(2);
if (!cdp || !names.length) { console.error('使い方: node liveresize.mjs <cdp.mjs> <名前…>'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);

// 箱ごとに、実物が出ているか（is-live の印と、iframe の見え方）を出す
const probe = `[...document.querySelectorAll('[data-live]')].map((b) => {
  const f = b.querySelector('iframe');
  return { w: b.clientWidth, live: b.classList.contains('is-live'), frame: !!f, shown: !!f && getComputedStyle(f).opacity === '1' };
})`;

const b = await launch();
let bad = 0;
try {
  for (const n of names) {
    const p = await b.page();
    await p.size(1440, 900, { dpr: 1 });
    await p.goto(await pageUrl(n, { still: false }), { wait: 1500 });
    // 実物が出るまで待つ（読み込みと、テーマの切り替えで数秒かかる）
    let wide = [];
    for (let i = 0; i < 40; i++) { wide = await p.eval(probe); if (wide.length && wide.every((x) => x.live)) break; await sleep(500); }
    await p.size(375, 812, { dpr: 1 });
    await sleep(800);
    const narrow = await p.eval(probe);
    await p.size(1440, 900, { dpr: 1 });
    await sleep(800);
    const back = await p.eval(probe);
    await p.close();
    const errs = [];
    if (!wide.length) errs.push('実物の画面の箱が無い');
    if (!wide.every((x) => x.live && x.shown)) errs.push('幅 1440px で、実物が出ていない');
    if (!narrow.every((x) => !x.live && !x.shown)) errs.push('幅 375px に狭めても、実物が重なったまま');
    if (!back.every((x) => x.live && x.shown)) errs.push('幅 1440px に戻しても、実物が戻らない');
    if (errs.length) bad++;
    console.log((errs.length ? 'NG ' : 'ok ') + n + '  1440: ' + JSON.stringify(wide) + '  375: ' + JSON.stringify(narrow) + '  1440: ' + JSON.stringify(back) + (errs.length ? '  ' + errs.join('。') : ''));
  }
} finally { await b.close(); }
process.exit(bad ? 1 : 0);
