// 実物の Jade の画面（手元のサーバーの「動かせる画面」）を、下絵の絵と同じ条件で開き、部品の場所を出す。絵は書かない。
// 使い方: node apprects.mjs <cdp.mjs> <テーマ> <幅> <高さ> <畳む: 0|1> <メモの名前 | -> [セレクタか「text:文字」…]
import { pathToFileURL } from 'node:url';
const [cdp, theme, W, H, collapse, memo, ...qs] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  const page = await b.page();
  await page.size(+W, +H, { dpr: 1.5 });
  await page.goto('http://localhost:4173/demo/app/index.html?theme=dark', { wait: 2500 });
  await page.eval(`import('./prefs.js').then((m) => { m.setPref('theme', ${JSON.stringify(theme)}); })`);
  if (process.env.SIDE) await page.eval(`document.documentElement.style.setProperty('--side-w', '${+process.env.SIDE}px')`);
  if (collapse === '1') {
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
    await sleep(600);
  }
  if (memo && memo !== '-') {
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
    await sleep(500);
    await page.cmd('Input.insertText', { text: memo });
    await sleep(700);
    await page.key('Enter', 'Enter', 13);
    await sleep(4500);
  }
  await page.eval(`document.activeElement && document.activeElement.blur()`);
  await sleep(900);
  const out = await page.eval(`(() => {
    const fmt = (b) => [b.x, b.y, b.width, b.height].map((v) => Math.round(v * 10) / 10).join(',');
    const text = (t) => {
      const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n = w.nextNode(); n; n = w.nextNode()) {
        const i = n.nodeValue.indexOf(t);
        if (i < 0) continue;
        const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + t.length);
        const b = r.getBoundingClientRect();
        if (b.width > 0) return fmt(b);
      }
      return '-';
    };
    const qs = ${JSON.stringify(qs)};
    const res = qs.map((q) => {
      if (q.startsWith('text:')) return q + ' = ' + text(q.slice(5));
      if (q.startsWith('range:')) { const e = document.querySelector(q.slice(6)); if (!e) return q + ' = -'; const r = document.createRange(); r.selectNodeContents(e); return q + ' = ' + fmt(r.getBoundingClientRect()); }
      const e = document.querySelector(q);
      return q + ' = ' + (e ? fmt(e.getBoundingClientRect()) : '-');
    });
    if (!qs.length) {
      // 本文の中の、クラスの付いた部品を 1 つずつ出す（名前を調べる用）
      const seen = new Set();
      for (const e of document.querySelectorAll('.cm-content *, #titlebar *, #rail *, #sidebar > *, #sidebar > * > *')) {
        const c = (typeof e.className === 'string' ? e.className : '').split(/\\s+/).filter(Boolean).join('.');
        const k = e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (c ? '.' + c : '');
        if (seen.has(k) || seen.size > 140) continue;
        seen.add(k);
        const b = e.getBoundingClientRect();
        if (b.width > 0) res.push(k + ' = ' + fmt(b) + '  ' + JSON.stringify((e.innerText || '').trim().slice(0, 24)));
      }
    }
    return res.join('\\n');
  })()`);
  console.log(out);
} finally { await b.close(); }
