// 頭の無い Edge を CDP（DevTools の通信）で動かす、小さい道具。Playwright を入れずに、幅・高さ・倍率を決めて開き、
// ページの中で式を評価し、1 画面またはページの全体を PNG に撮る。参考サイトの撮影（refs.mjs）と、
// 下絵の確かめ（shots.mjs）が使う。公開する物には入らない（site/pages.mjs の一覧に無い）。
// スクロールバーは隠して撮る。CDP_SCROLLBARS=1 を付けると隠さない（実物の画面の中の幅を測るとき。ふつうのブラウザーでは、
// アプリの一覧の右に 12px のスクロールバーが出て、メモの名前の欄がその分狭い。隠したまま測ると、実物では名前が「…」で切れる）。
// Edge の場所は EDGE_PATH で変えられる。プロファイルは一時フォルダーに作り、終わりに消す（ユーザーの Edge には触らない）。
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const EDGE = process.env.EDGE_PATH || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const TIMEOUT = +process.env.CDP_TIMEOUT || 120000;
const TRACE = !!process.env.CDP_TRACE;
// ページは見る人の明暗に合わせる（2026-12-22）。PC の設定で結果が変わらないよう、いつも決めて開く。CDP_SCHEME=dark で暗い方を見る
const SCHEME = process.env.CDP_SCHEME || 'light';
// ブラウザーの言語。PC の設定で「英語版への案内」が出たり出なかったりしないよう、いつも決めて開く。CDP_LANG=en で英語の人として見る
const LANG = process.env.CDP_LANG || 'ja';
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function launch() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jade-site-cdp-'));
  const args = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`, '--no-first-run', '--no-default-browser-check', ...(process.env.CDP_SCROLLBARS ? [] : ['--hide-scrollbars']), '--mute-audio', `--lang=${LANG}`, `--accept-lang=${LANG}`,
    // Windows のアカウントでの自動のサインイン・同期・拡張機能の読み込みを止める。空のプロファイルでも、ユーザーの拡張機能が入り、
    // その案内のページや同期の確認が開いていた（2026-12-22）
    '--inprivate', '--disable-sync', '--disable-extensions', '--disable-features=msImplicitSignin',
    '--window-size=1440,900', 'about:blank'];
  const child = spawn(EDGE, args, { stdio: ['ignore', 'ignore', 'pipe'] });
  // 通信の住所は、Edge が stderr に出す行か、プロファイルの DevToolsActivePort（1 行目が番号、2 行目が道）から取る。
  // 起動した msedge.exe が、自分を別の処理として起こし直して、終了コード 0 で終わることがある（2026-12-12。stderr には何も出ず、
  // 「Edge が終わった（0）」で落ちていた。起こし直した方は動いていて、DevToolsActivePort を書く）
  const portFile = path.join(dir, 'DevToolsActivePort');
  const wsUrl = await new Promise((resolve, reject) => {
    let buf = '';
    let done = false;
    const finish = (fn, v) => { if (done) return; done = true; clearTimeout(timer); clearInterval(poll); fn(v); };
    const timer = setTimeout(() => finish(reject, new Error('Edge が 20 秒で起動しない: ' + buf.slice(-400))), 20000);
    const poll = setInterval(() => {
      try {
        const [port, wsPath] = fs.readFileSync(portFile, 'utf8').split(/\r?\n/);
        if (port && wsPath) finish(resolve, `ws://127.0.0.1:${port}${wsPath}`);
      } catch { /* まだ書かれていない */ }
    }, 100);
    child.stderr.on('data', (d) => {
      buf += d;
      const m = buf.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) finish(resolve, m[1]);
    });
    // 0 で終わった時は、起こし直した方が DevToolsActivePort を書くのを待つ（上の poll と timer）
    child.on('exit', (code) => { if (code !== 0) finish(reject, new Error(`Edge が終わった（${code}）: ${buf.slice(-400)}`)); });
  });
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = (e) => reject(new Error('CDP につながらない: ' + (e.message || e.type))); });
  // 道具が途中で落ちても、Edge を残さない（残ると、ページの題の窓が Alt+Tab に並ぶことがある）。起こし直した方の番号は、Edge に聞く
  let browserPid = null;
  let closed = false;
  process.on('exit', () => { if (!closed && browserPid) spawnSync('taskkill', ['/PID', String(browserPid), '/T', '/F'], { stdio: 'ignore' }); });
  let seq = 0;
  const pending = new Map();
  const listeners = new Set();
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const p = pending.get(msg.id);
      pending.delete(msg.id);
      clearTimeout(p.timer);
      if (TRACE && Date.now() - p.at >= 1000) console.error(`     [cdp] ${p.method} ${((Date.now() - p.at) / 1000).toFixed(1)} 秒`);
      if (msg.error) p.reject(new Error(`${p.method}: ${msg.error.message}${msg.error.data ? ' / ' + msg.error.data : ''}`));
      else p.resolve(msg.result);
    } else if (msg.method) for (const l of listeners) l(msg);
  };
  // 返事の来ない命令は、名前を出して落とす。黙って止まると、どの手で止まったかが分からない
  // （2026-12-08、shots.mjs がフォーカスの絵の手前で止まり、外の時間切れで切られるまで何も出なかった）。
  // CDP_TIMEOUT（ミリ秒）で待つ長さを変えられる。CDP_TRACE=1 で、1 秒以上掛かった命令を名前と秒で出す。
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++seq;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`${method}: ${TIMEOUT / 1000} 秒たっても返事が無い`));
    }, TIMEOUT);
    timer.unref();
    pending.set(id, { resolve, reject, method, timer, at: Date.now() });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });

  browserPid = (await send('SystemInfo.getProcessInfo')).processInfo.find((x) => x.type === 'browser')?.id ?? null;

  async function page() {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const cmd = (method, params) => send(method, params, sessionId);
    await cmd('Page.enable');
    await cmd('Runtime.enable');
    // ページを「前に出ていて、見えている」扱いにしておく。これが無いと、前のページを開いて閉じた後に開いたページが、
    // 数秒で「隠れたタブ」扱い（document.visibilityState が hidden）になり、描画が止まる。マウスの命令の返事が 5 秒ずつ遅れ、
    // 撮る命令が返らなくなる（2026-12-08、shots.mjs のホバーとフォーカスの絵。幅 375 でページ全体を撮ったページを 2 つ
    // 開いて閉じた後だと、7 回のうち 5 回で起きた。ページごとに窓を分けても、裏の絞りを切る起動の引数でも直らなかった）。
    // CDP_NO_FOCUS=1 で付けない（上の起き方を、もう一度確かめるとき）。
    if (!process.env.CDP_NO_FOCUS) await cmd('Emulation.setFocusEmulationEnabled', { enabled: true });
    await cmd('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: SCHEME }] });
    const once = (method, ms) => new Promise((resolve) => {
      const l = (msg) => { if (msg.sessionId === sessionId && msg.method === method) { clearTimeout(t); listeners.delete(l); resolve(true); } };
      const t = setTimeout(() => { listeners.delete(l); resolve(false); }, ms);
      listeners.add(l);
    });
    const self = {
      cmd,
      // 幅・高さ（CSS の px）と倍率。mobile は、タッチとモバイルの見え方（viewport の meta を読む）にする
      async size(width, height, { dpr = 1, mobile = false } = {}) {
        await cmd('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: dpr, mobile });
        await cmd('Emulation.setTouchEmulationEnabled', { enabled: mobile });
      },
      // 例: media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'reduce' })
      async media(features) {
        await cmd('Emulation.setEmulatedMedia', { features: Object.entries({ 'prefers-color-scheme': SCHEME, ...features }).map(([name, value]) => ({ name, value })) });
      },
      // 読み込みの終わり（load）を待ち、さらに wait ミリ秒待つ。load が timeout までに来なければ false を返す（撮るのは続けられる）
      async goto(url, { wait = 1500, timeout = 45000 } = {}) {
        const loaded = once('Page.loadEventFired', timeout);
        const r = await cmd('Page.navigate', { url });
        if (r.errorText) throw new Error(`${url}: ${r.errorText}`);
        const ok = await loaded;
        await sleep(wait);
        return ok;
      },
      async eval(expression) {
        const r = await cmd('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
        if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
        return r.result.value;
      },
      // 上から下まで少しずつ送って、画面に入ったときに出る物・後から読む画像を出しておく。終わりに上へ戻す
      async scrollThrough({ step = 600, pause = 150, max = 16000 } = {}) {
        await self.eval(`(async () => {
          const wait = (ms) => new Promise((r) => setTimeout(r, ms));
          for (let y = 0; y < Math.min(document.documentElement.scrollHeight, ${max}); y += ${step}) { scrollTo(0, y); await wait(${pause}); }
          scrollTo(0, 0); await wait(400);
        })()`);
      },
      // full: ページの全体（maxHeight で切る）。clip: { x, y, width, height }（ページの座標）。scale: 画像の倍率
      // inView: clip を、今見えている所の中だけで撮る。ページの外まで撮る指定（captureBeyondViewport）は、撮る間にスクロールを先頭へ戻すので、
      //   マウスの下の要素が替わって、ホバーが外れる（2026-12-08、本番のページの、下の方のリンクのホバーが撮れていなかった）
      async shot(file, { full = false, maxHeight = 0, scale = 1, clip = null, inView = false } = {}) {
        const params = { format: 'png' };
        if (clip) Object.assign(params, { captureBeyondViewport: !inView, clip: { ...clip, scale } });
        else {
          const m = await cmd('Page.getLayoutMetrics');
          const width = m.cssLayoutViewport.clientWidth;
          if (full) {
            let height = Math.ceil(m.cssContentSize.height);
            if (maxHeight && height > maxHeight) height = maxHeight;
            Object.assign(params, { captureBeyondViewport: true, clip: { x: 0, y: 0, width, height, scale } });
          } else if (scale !== 1) {
            Object.assign(params, { clip: { x: m.cssVisualViewport.pageX, y: m.cssVisualViewport.pageY, width, height: m.cssLayoutViewport.clientHeight, scale } });
          }
        }
        const { data } = await cmd('Page.captureScreenshot', params);
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.writeFileSync(file, Buffer.from(data, 'base64'));
        return file;
      },
      // 要素の真ん中にマウスを置く（ホバーの見た目を撮るため）。要素が無ければ落ちる
      async hover(selector) {
        const at = await self.eval(`(() => {
          const e = document.querySelector(${JSON.stringify(selector)});
          if (!e) return null;
          // ページが「なめらかに送る」設定でも、すぐに送る（送っている途中の場所を測ると、マウスが別の所に載る）
          e.scrollIntoView({ block: 'center', behavior: 'instant' });
          const b = e.getBoundingClientRect();
          return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
        })()`);
        if (!at) throw new Error('ホバーする要素が無い: ' + selector);
        await cmd('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y });
        await sleep(400);
        return at;
      },
      async click(selector) {
        const at = await self.hover(selector);
        await cmd('Input.dispatchMouseEvent', { type: 'mousePressed', x: at.x, y: at.y, button: 'left', clickCount: 1 });
        await cmd('Input.dispatchMouseEvent', { type: 'mouseReleased', x: at.x, y: at.y, button: 'left', clickCount: 1 });
        await sleep(300);
      },
      // ページの出来事（CDP のイベント。例: Fetch.requestPaused）を受ける。返した関数を呼ぶと、受けるのをやめる
      on(method, fn) {
        const l = (msg) => { if (msg.sessionId === sessionId && msg.method === method) fn(msg.params); };
        listeners.add(l);
        return () => listeners.delete(l);
      },
      // キーを 1 つ押す（Tab でフォーカスの線を出す、矢印で選ぶ、など）
      async key(key, code = key, vk = 0) {
        await cmd('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode: vk });
        await cmd('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: vk });
        await sleep(200);
      },
      async close() { await send('Target.closeTarget', { targetId }); },
    };
    return self;
  }

  async function close() {
    // 返事を 5 秒より長くは待たない（止まった Edge は、下の kill で終わらせる）
    try { await Promise.race([send('Browser.close'), sleep(5000)]); } catch { /* 先に終わっていてもよい */ }
    try { ws.close(); } catch { /* 同上 */ }
    await sleep(600);
    child.kill();
    // プロファイルは、Edge が手を離してから消す。消せなくても撮影の結果には関わらないので、名前だけ出す
    for (let i = 0; i < 5; i++) {
      try { fs.rmSync(dir, { recursive: true, force: true }); closed = true; return; } catch { await sleep(500); }
    }
    console.error('一時プロファイルを消せなかった: ' + dir);
  }
  return { page, close };
}
