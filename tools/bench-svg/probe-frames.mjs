// 表示しないウィンドウで、描画のコマがどれだけ起きるかを確かめる（bench-electron.mjs の測り方を決めるための下調べ）。
//   rAF の回数（2 秒）と、撮影 1 回の時間を、そのまま・画面の録画（Page.startScreencast）を回しながら、で比べる
//   node tools/bench-svg/probe-frames.mjs --jade C:\projects\Jade
import { createRequire } from 'node:module';
import { join } from 'node:path';

const args = process.argv.slice(2);
const jade = args[args.indexOf('--jade') + 1];
const { App } = createRequire(import.meta.url)(join(jade, 'test', 'e2e', 'lib.js'));
const app = await App.launch({ files: { '文字.md': '文字\n' }, prefs: { motion: true }, motion: true });
const raf = () => app.run(() => new Promise((res) => { let n = 0; const t0 = performance.now(); const f = () => { n++; if (performance.now() - t0 < 2000) requestAnimationFrame(f); else res(n); }; requestAnimationFrame(f); }));
const shot = async () => { const t = performance.now(); await app.cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 30 }); return Math.round(performance.now() - t); };
try {
  await app.cdp.send('Page.enable');
  console.log('そのまま: rAF/2s', await raf(), '撮影 ms', await shot(), await shot(), await shot());
  let frames = 0;
  app.cdp.listeners.push((m) => { if (m.method === 'Page.screencastFrame') { frames++; app.cdp.send('Page.screencastFrameAck', { sessionId: m.params.sessionId }); } });
  await app.cdp.send('Page.startScreencast', { format: 'jpeg', quality: 10, everyNthFrame: 1 });
  console.log('録画中: rAF/2s', await raf(), '撮影 ms', await shot(), await shot(), await shot(), '録画のコマ', frames);
  await app.cdp.send('Page.stopScreencast');
} finally {
  await app.close();
}
