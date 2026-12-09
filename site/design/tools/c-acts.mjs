// C 案「図解」: 一覧のボタンを 1 つずつ押し、実物の画面がその操作をしたかを確かめる。押す前に「初めの画面に戻す」を通す。
// 使い方: node c-acts.mjs <cdp.mjs の場所> <画像を置くフォルダー> [名前（c・site。url.mjs）]
// 名前を省くと c。本番のページ（site）は、一覧の並びと絵の名前が C 案と違うので、下の PAGES で引き分ける。
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, out, name = 'c'] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
let bad = 0;
// 実物の画面の中を調べる式（ページのスクリプトと同じく、iframe の中の DOM を読む）
const STATE = `(() => {
  const box = document.querySelector('#screen'), f = box.querySelector('iframe'), d = f && f.contentDocument;
  const w = (q) => { const e = d && d.querySelector(q); return e ? Math.round(e.getBoundingClientRect().width) : 0; };
  return {
    live: box.classList.contains('is-live'), acted: document.querySelector('#fig-a').classList.contains('acted'),
    marks: getComputedStyle(document.querySelector('#fig-a .marks')).display, reset: !document.querySelector('#reset').hidden,
    scale: getComputedStyle(f).transform,
    h2: d && d.querySelector('.cm-h2') ? d.querySelector('.cm-h2').innerText : '', panel: w('#infopanel'), vars: !!(d && d.querySelector('#vars-dialog') && d.querySelector('#vars-dialog').open),
    title: d && d.querySelector('.e-title') ? d.querySelector('.e-title').value : '', mermaid: !!(d && d.querySelector('.cm-mermaid svg')),
    search: d && d.querySelector('#search') ? d.querySelector('#search').value : '', settings: !!(d && d.querySelector('#settings-dialog') && d.querySelector('#settings-dialog').open),
    cmd: d && d.querySelector('#cmd-input') && d.querySelector('#cmd-input').getBoundingClientRect().width > 0 ? d.querySelector('#cmd-input').value : null,
    sel: (document.querySelector('.legend .sel') || {}).dataset ? document.querySelector('.legend .sel').dataset.n : null,
  };
})()`;
// 操作ごとに、実物の画面がその場面になったか
const ACTS = {
  cursor: (s) => s.h2.startsWith('## '),
  panel: (s) => s.panel > 100,
  find: (s) => s.cmd === '手順',
  diagram: (s) => s.title === 'デプロイの流れ' && s.mermaid,
  tag: (s) => s.search === 'tag:infra',
  settings: (s) => s.settings,
  vars: (s) => s.vars,
};
// ページごとの、一覧の並び（番号 1〜7 の操作）と、実物を読み込まない画面で替わる絵。本番のページは、図の上から順に番号を
// 振り直した（4 が設定、5 が一覧。site/src/data/figure.tsx の PARTS）。本番の絵は Rust 版で撮った物（窓 1128px を拡大率 1.25 で撮って 1410px）
const PAGES = {
  c: { order: ['cursor', 'panel', 'find', 'diagram', 'tag', 'settings', 'vars'], still: { 3: /osaka-fig-find\.png$/, 7: /osaka-fig-vars\.png$/ }, first: /osaka-fig\.png$/, natural: 1695 },
  site: { order: ['cursor', 'panel', 'find', 'settings', 'diagram', 'tag', 'vars'], still: { 3: /\/shots\/fig-find\.png$/, 7: /\/shots\/fig-vars\.png$/ }, first: /\/shots\/fig\.png$/, natural: 1410 },
};
const page = PAGES[name];
if (!page) {
  console.error(`知らない名前: ${name}（${Object.keys(PAGES).join('・')}）`);
  process.exit(2);
}
const WANT = Object.fromEntries(page.order.map((op, i) => [i + 1, ACTS[op]]));
try {
  const p = await b.page();
  await p.size(1440, 900, { dpr: 1 });
  await p.goto(await pageUrl(name, { still: false }), { wait: 6000 });
  let s = await p.eval(STATE);
  console.log('初め', JSON.stringify(s));
  if (!s.live || s.acted || s.marks === 'none') { bad++; console.log('NG 初めの状態'); }
  for (let n = 1; n <= 7; n++) {
    await p.eval(`document.querySelector('.legend li[data-n="${n}"] .row').click()`);
    await p.eval(`document.querySelector('.legend li[data-n="${n}"] .try').click()`);
    // 2 つ目からは、初めの画面に戻してから動くので、読み直しを待つ
    await sleep(n === 1 ? 1500 : 6500);
    s = await p.eval(STATE);
    const ok = WANT[n](s) && s.acted && s.marks === 'none' && s.reset && String(s.sel) === String(n);
    if (!ok) bad++;
    console.log((ok ? 'ok  ' : 'NG  ') + n, JSON.stringify(s));
    // 撮るのは証拠のためだけ。頭の無い Edge は、図のあるメモで撮影が数分止まることがあるので、15 秒で見切る
    await Promise.race([p.shot(path.join(out, `${name}-act-${n}.png`), { scale: 0.5 }), sleep(15000)]);
  }
  await p.eval(`document.querySelector('#reset').click()`);
  await sleep(6000);
  s = await p.eval(STATE);
  const back = s.live && !s.acted && s.marks !== 'none' && !s.reset && s.title === 'DB のバックアップ手順' && !s.settings && s.cmd === null;
  if (!back) bad++;
  console.log((back ? 'ok  ' : 'NG  ') + '戻す', JSON.stringify(s));
  // 実物の画面をじかに押したら、印が消える。押す所は、図の枠の中の右上寄り（ページごとに図の場所が違うので、枠から決める）
  const [x, y] = await p.eval(`(() => { const r = document.querySelector('#screen').getBoundingClientRect(); return [Math.round(r.left + r.width * 0.7), Math.round(r.top + r.height * 0.3)]; })()`);
  await p.cmd('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  await p.cmd('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
  await sleep(500);
  s = await p.eval(STATE);
  const t = s.acted && s.marks === 'none' && s.reset;
  if (!t) bad++;
  console.log((t ? 'ok  ' : 'NG  ') + 'じかに押す', JSON.stringify({ acted: s.acted, marks: s.marks, reset: s.reset }));

  // 実物を読み込まない画面（?still）では、絵が替わる
  const q = await b.page();
  await q.size(1440, 900, { dpr: 1 });
  await q.goto(await pageUrl(name), { wait: 1500 });
  for (const n of [3, 7]) {
    await q.eval(`document.querySelector('.legend li[data-n="${n}"] .row').click()`);
    await q.eval(`document.querySelector('.legend li[data-n="${n}"] .try').click()`);
    await sleep(900);
    const r = await q.eval(`({ src: document.querySelector('#shot').getAttribute('src'), ok: document.querySelector('#shot').complete && document.querySelector('#shot').naturalWidth, marks: getComputedStyle(document.querySelector('#fig-a .marks')).display })`);
    const ok = page.still[n].test(r.src) && r.ok === page.natural && r.marks === 'none';
    if (!ok) bad++;
    console.log((ok ? 'ok  ' : 'NG  ') + '絵 ' + n, JSON.stringify(r));
    await q.shot(path.join(out, `${name}-still-${n}.png`), { scale: 0.5 });
  }
  await q.eval(`document.querySelector('#reset').click()`);
  await sleep(500);
  const r = await q.eval(`({ src: document.querySelector('#shot').getAttribute('src'), marks: getComputedStyle(document.querySelector('#fig-a .marks')).display })`);
  const ok = page.first.test(r.src) && r.marks !== 'none';
  if (!ok) bad++;
  console.log((ok ? 'ok  ' : 'NG  ') + '絵を戻す', JSON.stringify(r));
} finally { await b.close(); }
console.log(bad ? `落ちた: ${bad} 件` : '全部通った');
process.exit(bad ? 1 : 0);
