// 実物の Jade の画面を開き、本文の 1 行ごと（.cm-content の子）の場所と、情報パネルなどの場所を出す。切り抜く場所を決めるのに使う。
// 使い方: node lines.mjs <cdp.mjs> <テーマ> <幅> <高さ> [メモの名前の一部] [panel]
import { pathToFileURL } from 'node:url';
const [cdp, theme, W, H, memo = '', panel = '', collapse = ''] = process.argv.slice(2);
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
try {
  const page = await b.page();
  await page.size(+W, +H, { dpr: 1.5 });
  await page.goto('http://localhost:4173/demo/app/index.html?theme=dark', { wait: 2500 });
  await page.eval(`import('./prefs.js').then((m) => { m.setPref('theme', ${JSON.stringify(theme)}); })`);
  await sleep(600);
  if (collapse) {
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
    await sleep(600);
  }
  if (memo) {
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
    await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
    await sleep(500);
    const focus = await page.eval(`(document.activeElement && document.activeElement.id) || ''`);
    if (focus !== 'cmd-input') throw new Error('Ctrl+P が効いていない: ' + focus);
    await page.cmd('Input.insertText', { text: memo });
    await sleep(700);
    await page.key('Enter', 'Enter', 13);
    await sleep(4500);
  }
  if (panel) { await page.eval(`import('./infopanel.js').then((m) => m.toggleInfoPanel && m.toggleInfoPanel())`); await sleep(800); }
  await page.eval(`document.activeElement && document.activeElement.blur()`);
  await sleep(300);
  const r = await page.eval(`(() => {
    const rc = (e) => { const b = e.getBoundingClientRect(); return [b.x, b.y, b.width, b.height].map((v) => Math.round(v * 10) / 10).join(','); };
    const out = [];
    const c = document.querySelector('.cm-content');
    out.push('content ' + rc(c) + '  title ' + (document.querySelector('.e-title') ? rc(document.querySelector('.e-title')) : '-'));
    [...c.children].forEach((e, i) => out.push(i + ' ' + e.tagName.toLowerCase() + '.' + String(e.className).replace(/\\s+/g, '.') + ' [' + rc(e) + '] ' + (e.innerText || '').replace(/\\s+/g, ' ').slice(0, 26)));
    for (const q of ['#editor', '.cm-scroller', '#infopanel', '#info-panel', '.info-panel', '#sidebar', '.e-head', '.e-meta', '.cm-table-view', '.cm-copy', '.cm-mermaid', '.katex-display', '#tabs', '#statusbar']) {
      const e = document.querySelector(q); if (e) out.push(q + ' [' + rc(e) + ']');
    }
    return out.join('\\n');
  })()`);
  console.log(r);
} finally { await b.close(); }
