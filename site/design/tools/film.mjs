// 最初の節の映像（src/components/Film.astro）を確かめる: 見る人に合う 1 本だけを読んで動く・ボタンで止まって戻る・動きを減らす設定と ?still では
//   読まない・画面の外で止まる。使い方: node site/design/tools/film.mjs（先に node site/build.mjs。明暗は両方見る）
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'dist');
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.woff2': 'font/woff2', '.mp4': 'video/mp4', '.json': 'application/json' };
const server = http.createServer((q, r) => {
  let p = path.join(root, decodeURIComponent(new URL(q.url, 'http://x').pathname));
  if (fs.existsSync(p) && fs.statSync(p).isDirectory()) p = path.join(p, 'index.html');
  if (!fs.existsSync(p)) return r.writeHead(404).end();
  r.writeHead(200, { 'content-type': TYPES[path.extname(p)] ?? 'application/octet-stream' });
  fs.createReadStream(p).pipe(r);
}).listen(0);
await new Promise((r) => server.once('listening', r));
const url = `http://127.0.0.1:${server.address().port}/`;
const browser = await launch();
let bad = 0;
const ok = (name, pass, got) => { if (!pass) bad++; console.log(`${pass ? 'ok' : 'NG'}  ${name}  ${JSON.stringify(got)}`); };
const STATE = `(() => { const f = document.querySelector('#film'), v = f.querySelector('video'), b = f.querySelector('button'); return { src: v.getAttribute('src'), on: f.classList.contains('is-on'), paused: v.paused, t: v.currentTime, label: b.getAttribute('aria-label'), hidden: b.hidden }; })()`;
const waitFor = async (p, pred) => { let s; for (let i = 0; i < 40; i++) { s = await p.eval(STATE); if (pred(s)) return s; await sleep(200); } return s; };
try {
  for (const [at, base, STOP, PLAY] of [['', 'hero', '映像を止める', '映像を再生する'], ['en/', 'hero-en', 'Pause the video', 'Play the video']]) for (const scheme of ['light', 'dark']) for (const [w, h, tall] of [[1440, 1000, ''], [375, 812, 'tall-']]) {
    const p = await browser.page();
    await p.size(w, h, { mobile: w < 800, dpr: 1 });
    await p.media({ 'prefers-color-scheme': scheme });
    await p.goto(url + at, { wait: 500 });
    await p.eval(`document.querySelector('#film').scrollIntoView({ block: 'center', behavior: 'instant' })`);
    const name = `/${at} ${scheme} ${w}`;
    const s = await waitFor(p, (x) => x.on && x.t > 0.3);
    ok(`${name} 動く`, s.src === `/film/${base}-${tall}${scheme}.mp4` && s.on && !s.paused && s.t > 0.3, s);
    await p.eval(`document.querySelector('.film-btn').click()`);
    const stop = await waitFor(p, (x) => x.paused);
    ok(`${name} 止める`, stop.paused && stop.label === PLAY, stop);
    await p.eval(`scrollTo({ top: 1e6, behavior: 'instant' })`); await sleep(300);
    await p.eval(`document.querySelector('#film').scrollIntoView({ behavior: 'instant' })`); await sleep(500);
    const back = await p.eval(STATE);
    ok(`${name} 止めたら、戻っても動かない`, back.paused, back);
    await p.eval(`document.querySelector('.film-btn').click()`);
    const again = await waitFor(p, (x) => !x.paused);
    ok(`${name} また動かす`, !again.paused && again.label === STOP, again);
    await p.eval(`scrollTo({ top: 1e6, behavior: 'instant' })`);
    const out = await waitFor(p, (x) => x.paused);
    ok(`${name} 画面の外で止まる`, out.paused, out);
  }
  for (const [name, media, query] of [['動きを減らす', { 'prefers-reduced-motion': 'reduce' }, ''], ['?still', {}, '?still']]) {
    const p = await browser.page();
    await p.size(1440, 1000);
    await p.media(media);
    await p.goto(url + query, { wait: 1500 });
    const s = await p.eval(STATE);
    ok(`${name} 読まない`, s.src === null && !s.on, s);
  }
} finally {
  await browser.close();
  server.close();
}
process.exit(bad ? 1 : 0);
