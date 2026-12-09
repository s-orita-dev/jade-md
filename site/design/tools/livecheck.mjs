// 下絵の中の実物の画面（live.js が読み込む iframe）を、幅ごとに測る。スクロールバーの出る条件（CDP_SCROLLBARS=1）で回す。
// 見る物: 箱と iframe の大きさ、中の窓の大きさ、一覧の幅、メモの名前が切れていないか、タグの行、表の大きさ。
// 使い方: CDP_SCROLLBARS=1 node livecheck.mjs <cdp.mjs> <名前（a・b・c・site。url.mjs）> <幅,高さ>…
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, name, ...sizes] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  for (const s of sizes) {
    const [W, H] = s.split(',').map(Number);
    const p = await b.page();
    await p.size(W, H, { dpr: 1 });
    // 実物の画面を読み込ませるため、動きを止めた形（?still）では開かない
    await p.goto(await pageUrl(name, { still: false }), { wait: 1500 });
    // 実物が重なるまで待つ（20 秒まで）。決めた長さ（6 秒）だけ待つと、幅を続けて回したとき、2 つ目のページで中の本文の欄が
    // まだ無く、測る式が落ちた（2026-12-08、本番のページ site を 1440・1280・1100 で回したとき）。狭くて重ねない幅は、待ちきって測る
    for (let i = 0; i < 40; i++) {
      const on = await p.eval(`[...document.querySelectorAll('[data-live]')].every((b) => { const f = b.querySelector('iframe'); return b.classList.contains('is-live') && f && f.contentDocument && f.contentDocument.querySelector('.cm-content'); })`);
      if (on) break;
      await sleep(500);
    }
    await sleep(500);
    const r = await p.eval(`[...document.querySelectorAll('[data-live]')].map((b) => {
      const f = b.querySelector('iframe'), d = f && f.contentDocument;
      if (!d) return { box: b.clientWidth + 'x' + b.clientHeight, live: false };
      const fr = f.getBoundingClientRect();
      const t = d.querySelector('.cm-table-view');
      const cut = [];
      for (const e of d.querySelectorAll('ul#list li *')) {
        if (e.children.length === 0 && getComputedStyle(e).textOverflow === 'ellipsis') {
          const rg = d.createRange(); rg.selectNodeContents(e);
          const need = rg.getBoundingClientRect().width, have = e.getBoundingClientRect().width;
          if (need > have - 0.5) cut.push((e.innerText || '').trim().slice(0, 12) + ' ' + need.toFixed(1) + '>' + have.toFixed(1));
        }
      }
      const l = d.querySelector('ul#list');
      return {
        box: b.clientWidth + 'x' + b.clientHeight,
        live: b.classList.contains('is-live'),
        frame: Math.round(fr.width) + 'x' + Math.round(fr.height),
        inner: f.contentWindow.innerWidth + 'x' + f.contentWindow.innerHeight,
        side: d.documentElement.style.getPropertyValue('--side-w') || '既定',
        cut,
        content: Math.round(d.querySelector('.cm-content').getBoundingClientRect().width),
        tags: [...d.querySelectorAll('.cm-content .cm-tag')].map((x) => Math.round(x.getBoundingClientRect().top)).join('/'),
        table: t ? Math.round(t.getBoundingClientRect().width) + 'x' + Math.round(t.getBoundingClientRect().height) : '-',
        listBar: l ? l.offsetWidth - l.clientWidth : '-',
      };
    })`);
    console.log(W + '×' + H, JSON.stringify(r));
    await p.close();
  }
} finally { await b.close(); }
