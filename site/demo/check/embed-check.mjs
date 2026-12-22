// 動く画面を、ホームページの図と同じ形（同じ origin の iframe。tabindex="-1"・aria-hidden で読み込み、起動したら見せる。
//   site/src/components/FigureGuide.tsx 297〜306 行）に入れて、外のページとの間の振る舞いを確かめる。どれかが外れれば、終了コード 1。
//   起動           … 外のページを 2500px までスクロールしてから、動く画面を読み込ませる。外にフォーカスが無い時と、外の欄にある時の 2 通り。
//                     起動した後も、外のページのフォーカスとスクロールの位置が変わらないこと
//   触る前の見た目 … 起動したまま（見る人が触る前。フォーカスは無い）の画面で、カーソルが Rust 版の記録の所に描かれ、点滅しないこと。
//                     本文のその所を押した後（本文にフォーカスがある。外に出して開いた画面と同じ状態で、look-check.mjs が Rust 版と
//                     比べる物）と、操作中のペインの枠の中が、画素まで同じ絵になること
//   触った後       … 本文を押す・検索欄を押す・外のページから Tab で入ると、フォーカスがそこへ入り、本文のカーソルは本文にフォーカスが
//                     ある時だけ描くこと（触る前の見た目が残らないこと）
//   読み直し       … 外のボタンにフォーカスを置き、2000px までスクロールしてから、jadeDemo.reset() で読み直す。また起動した後も、外のページの
//                     フォーカスとスクロールの位置が変わらないこと
//   外から動かす   … 触る前に jadeDemo.run(操作) を呼ぶと、フォーカスの場所とカーソルが Rust 版の記録と同じになること（ホームページの
//                     「試す」は、見る人の手なので、動く画面へフォーカスが移ってよい）
// きっかけ: 2026-12-08、ホームページの図 1 で、動く画面が起動した時に、外のページのフォーカスを取った（検索欄の autofocus と、本文への
//   フォーカス）。外にフォーカスが無い人は、図 1 までスクロールで戻された（2500 → 0）。外の部品にいた人も、フォーカスを取られ、スペースや矢印が
//   動く画面に入った（site/design/tools/livefocus.mjs が本番のページで測った）。look-check.mjs は、動く画面を外に出して開くので、
//   この振る舞いを見られなかった。
// 図の箱は、Rust 版の記録と同じ大きさで、縮めない（FigureGuide は transform: scale で縮めるが、縮めると、押す所を Rust 版の記録の
//   座標から直に決められない。フォーカスとスクロールの振る舞いは、縮めても変わらない）。画像は .audit/demo-rust-look/embed/<テーマ>/ に書く。
// 使い方: node site/demo/check/embed-check.mjs [--no-look] [テーマ,…] [操作,…]
//   --no-look: 見た目の層（look.css・look.js）を空にして配る（確かめが、見た目の層の無い画面で落ちることを見る。look-check.mjs と同じ）。
//   画像は .audit/demo-rust-look/embed-before/ に書く
import http from 'node:http';
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { demoEntries } from '../build.mjs';
import { TOL_RGB, caretMismatch, focusExpression, focusMismatch } from './parts.mjs';

const REPO = join(import.meta.dirname, '..', '..', '..');
// look-check.mjs と同じく、スクロールバーを隠さずに撮る（同じ絵と比べるため）
process.env.CDP_SCROLLBARS = '1';
const { launch, sleep } = await import(pathToFileURL(join(REPO, 'site', 'design', 'tools', 'cdp.mjs')).href);
const { readPng } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'ink.mjs')).href);
const record = JSON.parse(readFileSync(join(import.meta.dirname, 'rust-record.json'), 'utf8'));
const [W, H] = record.view;
const DPR = record.scale;
const args = process.argv.slice(2);
const noLook = args.includes('--no-look');
const [themeArg, opArg] = args.filter((a) => a !== '--no-look');
const themes = themeArg ? themeArg.split(',') : Object.keys(record.themes);
// 外から動かす操作: Rust 版の記録にフォーカスのある場面（初めの画面のほか）
const ops = opArg ? opArg.split(',') : Object.keys(record.focus[themes[0]]).filter((s) => s !== 'start');
const shots = join(REPO, '.audit', 'demo-rust-look', noLook ? 'embed-before' : 'embed');

// 外のページ: 左上に図の箱、下の方に外のボタンと欄。縦に長くして、図の外までスクロールできるようにする。外の窓は、図の箱と外のページの
//   スクロールバーが並ぶ幅にする
const OUTER = `<!doctype html><html lang="ja"><meta charset="utf-8"><title>外のページ</title>
<style>
  body { margin: 0; height: 6000px; font: 16px sans-serif; }
  #screen { position: absolute; left: 0; top: 0; width: ${W}px; height: ${H}px; }
  #screen iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; opacity: 0; pointer-events: none; }
  #screen.is-live iframe { opacity: 1; pointer-events: auto; }
  #outer-button { position: absolute; left: 20px; top: 2100px; }
  #outer-input { position: absolute; left: 20px; top: 2600px; }
</style>
<div id="screen"><iframe id="f" tabindex="-1" aria-hidden="true" title="動く画面"></iframe></div>
<button id="outer-button">初めの画面に戻す</button><input id="outer-input" aria-label="外のページの欄">
<script>
  const frame = document.getElementById('f');
  // 動く画面を読み込ませ（src。無ければ jadeDemo.reset() で読み直す）、起動（jadeDemo.ready）まで待って見せる。FigureGuide と同じく、
  //   ready の後に図を出し、tabindex を 0 にして、aria-hidden を外す
  async function boot(src) {
    const loaded = new Promise((r) => frame.addEventListener('load', r, { once: true }));
    if (src) frame.src = src;
    else frame.contentWindow.jadeDemo.reset();
    await loaded;
    if (!frame.contentWindow.jadeDemo) throw new Error('動く画面に窓口（jadeDemo）が無い');
    await frame.contentWindow.jadeDemo.ready;
    document.getElementById('screen').classList.add('is-live');
    frame.tabIndex = 0;
    frame.removeAttribute('aria-hidden');
  }
  // 外のページのフォーカスの場所（iframe なら iframe）と、スクロールの位置
  function outer() {
    const a = document.activeElement;
    return { focus: !a || a === document.body ? 'body' : a.tagName === 'IFRAME' ? 'iframe' : '#' + a.id, y: Math.round(scrollY) };
  }
</script>
</html>`;

// 動く画面の中を測る式。動く画面は CSP（default-src 'self'）で eval を止めているので、外のページで評価し、式の中の document・
//   window・getSelection・getComputedStyle を、中の物に差し替える（同じ origin なので、外から中を読める）
const inFrame = (expr) => `(() => {
  const w = document.getElementById('f').contentWindow;
  return ((document, window, getSelection, getComputedStyle) => ${expr})(w.document, w, () => w.getSelection(), (e) => w.getComputedStyle(e));
})()`;
// 本文のカーソルを、描いている時だけ測る（選択の位置では代えない。描いていなければ、見る人にはカーソルが見えない）。あわせて、
//   中のフォーカスの場所（本文・body・ほか）と、点滅。box は、描いているカーソルの枠（左・上・幅・高さ）
const caretExpression = `(() => {
  const layer = document.querySelector('.pane.active .cm-cursorLayer');
  const cur = layer?.querySelector('.cm-cursor');
  const b = cur && getComputedStyle(cur).display !== 'none' ? cur.getBoundingClientRect() : null;
  const a = document.activeElement;
  return {
    inner: a?.closest?.('.pane.active .cm-content') ? 'body-editor' : !a || a === document.body ? 'none' : a.id ? '#' + a.id : a.tagName.toLowerCase(),
    hasFocus: document.hasFocus(),
    caret: b && b.height ? [b.left, b.top, b.height] : null,
    box: b && b.height ? [b.left, b.top, b.width, b.height] : null,
    drawn: !!(b && b.height),
    blinks: !!layer?.getAnimations().some((m) => m.effect?.getComputedTiming().iterations === Infinity),
  };
})()`;
// カーソルの上の端と下の端の帯（論理ピクセルの枠。端の上下 1px、カーソルの左右 1px まで）。画素の比べから外す（pixelDiff の skip）
const caretEnds = (box) => (box ? [box[1], box[1] + box[3]].map((y) => [box[0] - 1, y - 1, box[2] + 2, 2]) : []);

// 2 つの絵（同じ大きさ）の枠 rect（論理ピクセル）の中で、色の成分が TOL_RGB より離れた画素の数と、最初の 1 つの場所（論理ピクセル）。
//   まわり 8 画素のどれも違わない、1 画素だけの違いは数えない: 端数の位置にある線の端は、同じ所に同じ線を描いても、塗りの濃さが
//   10 ほど違うことがある（2026-12-08、触る前に描くカーソルと、本文を押した後のカーソルとで、要素の位置・大きさ・色は同じで、
//   上の端と下の端の 1 画素ずつが違った）。カーソルが無い・線の色が違う、のような違いは、縦か横に続くので数える。
//   skip（論理ピクセルの枠の一覧）の中の画素も数えない
function pixelDiff(a, b, rect, skip = []) {
  if (a.w !== b.w || a.h !== b.h) return { count: Infinity, first: `大きさが違う（${a.w}×${a.h} と ${b.w}×${b.h}）` };
  const [x0, y0] = [rect[0], rect[1]].map((v) => Math.max(0, Math.floor(v * DPR)));
  const [x1, y1] = [Math.min(a.w, Math.ceil((rect[0] + rect[2]) * DPR)), Math.min(a.h, Math.ceil((rect[1] + rect[3]) * DPR))];
  const holes = skip.map(([sx, sy, sw, sh]) => [Math.floor(sx * DPR), Math.floor(sy * DPR), Math.ceil((sx + sw) * DPR), Math.ceil((sy + sh) * DPR)]);
  const skipped = (x, y) => holes.some(([u0, v0, u1, v1]) => x >= u0 && x < u1 && y >= v0 && y < v1);
  const off = (x, y) => x >= x0 && x < x1 && y >= y0 && y < y1 && !skipped(x, y) && a.at(x, y).some((v, i) => Math.abs(v - b.at(x, y)[i]) > TOL_RGB);
  const near = (x, y) => [-1, 0, 1].some((dy) => [-1, 0, 1].some((dx) => (dx || dy) && off(x + dx, y + dy)));
  let count = 0;
  let first = null;
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      if (off(x, y) && near(x, y)) {
        count++;
        first ??= `x ${(x / DPR).toFixed(1)}・y ${(y / DPR).toFixed(1)}`;
      }
    }
  }
  return { count, first };
}

// 動く画面と外のページを配る（127.0.0.1 の空いている番号）
const entries = demoEntries();
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.md': 'text/markdown', '.txt': 'text/plain' };
const server = http.createServer((req, res) => {
  const path = decodeURIComponent(req.url.split('?')[0]);
  if (path === '/outer.html') return res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(OUTER);
  const rel = path.replace(/^\/demo\//, '');
  const get = entries.get(rel);
  if (!get) return res.writeHead(404).end();
  const empty = noLook && (rel === 'look.css' || rel === 'look.js');
  res.writeHead(200, { 'content-type': (TYPES[rel.slice(rel.lastIndexOf('.'))] || 'application/octet-stream') + '; charset=utf-8', 'cache-control': 'no-store' });
  res.end(empty ? '' : get());
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}`;

let failed = 0;
let total = 0;
// 1 つの確かめ: 外れた理由の一覧（空なら合っている）を出す
function report(label, bad, note = '') {
  total++;
  if (bad.length) failed++;
  console.log(`${bad.length ? 'fail' : 'ok  '} ${label}${note ? `  ${note}` : ''}`);
  for (const line of bad) console.log(`  ${line}`);
}
// 外のページの状態が変わっていないか
const unchanged = (before, after) => [
  ...(after.focus !== before.focus ? [`外のページのフォーカスが ${before.focus} から ${after.focus} へ移った`] : []),
  ...(Math.abs(after.y - before.y) > 2 ? [`外のページが y ${before.y} から ${after.y} へスクロールした`] : []),
];
// 触った後: 本文のカーソルは、本文にフォーカスがある時だけ描く（描くなら Electron 版のまま、.cm-focused の時）
const wokeOff = (c) => (c.inner === 'body-editor') === !!c.caret ? [] : [`フォーカスが ${c.inner} にあるのに、本文のカーソルを${c.caret ? '描いている' : '描いていない'}`];

const browser = await launch();
// 新しい外のページを開く。終わったら閉じる。命令が返らない・落ちた時は、その組（label）を「合わない」として数え、次の組へ進む
//   （look-check.mjs の場面ごとと同じ。2026-12-08、外から動かす（図）で命令が 120 秒返らず、道具ごと止まって、その後の操作と
//   Dark・Light が回らなかった）
async function withOuter(theme, label, fn) {
  const page = await browser.page();
  try {
    await page.size(W + 40, H, { dpr: DPR });
    await page.goto(`${base}/outer.html`, { wait: 100 });
    await fn(page, `/demo/app/index.html?theme=${theme}`);
  } catch (e) {
    report(label, [`道具が落ちた: ${e.message}`]);
  } finally {
    await page.close();
  }
}
// 起動した後、遅れて動く物（フォーカスを移す時計など）を待つ
const AFTER_BOOT = 1000;
try {
  for (const theme of themes) {
    const dir = join(shots, theme);
    mkdirSync(dir, { recursive: true });
    const want = record.focus?.[theme];
    if (!want) throw new Error(`記録に ${theme} のフォーカスが無い（rust-record.mjs で取る）`);

    // 起動（外にフォーカスが無い・外の欄にある）。外にフォーカスが無い方は、続けて触る前の見た目と、触った後を見る
    for (const outerFocus of [false, true]) {
      const label = `${theme} 起動（${outerFocus ? '外の欄にフォーカス' : '外にフォーカスが無い'}）`;
      await withOuter(theme, label, async (page, src) => {
        if (outerFocus) await page.eval(`document.getElementById('outer-input').focus({ preventScroll: true })`);
        await page.eval(`scrollTo({ top: 2500, behavior: 'instant' })`);
        const before = await page.eval('outer()');
        await page.eval(`boot(${JSON.stringify(src)})`);
        await sleep(AFTER_BOOT);
        const after = await page.eval('outer()');
        report(label, unchanged(before, after), `外 ${before.focus}・y ${before.y} → ${after.focus}・y ${after.y}`);
        if (outerFocus) return;

        // 触る前の見た目: カーソルを Rust 版の記録の所に描き、点滅しない
        await page.eval(`scrollTo({ top: 0, behavior: 'instant' })`);
        await sleep(200);
        const idle = await page.eval(inFrame(caretExpression));
        const idleShot = join(dir, 'idle.png');
        await page.shot(idleShot, { clip: { x: 0, y: 0, width: W, height: H }, inView: true });
        const caretOff = caretMismatch(want.start, idle);

        // 触った後: 本文を押す → 検索欄を押す（押す所は、外のページの座標。図の箱は左上に縮めずに置いている）。押した後は、マウスを
        //   図の外へ出す（ホバーの見た目を残さない）
        const click = async (x, y) => {
          for (const type of ['mousePressed', 'mouseReleased']) await page.cmd('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
          await page.cmd('Input.dispatchMouseEvent', { type: 'mouseMoved', x: W + 20, y: 10 });
          await sleep(300);
          return page.eval(inFrame(caretExpression));
        };
        // 本文は、Rust 版の記録のカーソルの右 1px（本文の先頭の字の左半分）を押す。カーソルは押す前と同じ所に来る
        const [cx, cy, ch] = want.start.caret;
        const body = await click(cx + 1, cy + ch / 2);
        report(`${theme} 触った後（本文を押す）`, [...(body.inner !== 'body-editor' ? [`フォーカスが本文に入らない（${body.inner}）`] : []), ...wokeOff(body)]);
        // 触る前の絵は、本文を押した後（本文にフォーカスがある。外に出して開いた画面と同じ状態）の絵と、同じ iframe の中で比べる。
        //   比べるのは、フォーカスで見た目の変わる所（操作中のペインの枠。カーソル・選択・枠の線の色）。iframe の中と外とでは、
        //   比べない: 端数の位置にある線（上の段のアイコン・カーソルの端）の描き方が 1 画素ほど違う（位置と色は同じ。2026-12-08、
        //   直す前から 336 画素、カーソルの端で 2 画素違った）。
        //   カーソルの上の端と下の端の帯は、画素では比べず、カーソルの枠（位置と大きさ）が同じことで見る: カーソルを段の行の高さに
        //   置き直した（look.js）後は、同じ枠の線でも、端の濃さの違う画素が 2 つ並ぶ（2026-12-08、Solarized Osaka で、2 つの絵とも
        //   style は「top: 0px; height: 28.8px」、枠は [333.67, 173.98, 高さ 28.80] で、上と下の端に 2 画素ずつ、成分で 10 ほど違った）。
        //   帯は、2 つの絵のカーソルの両方から取る（触る前にカーソルが無い・別の所にある時は、カーソルの真ん中の画素が違うので、落ちる）
        const bodyShot = join(dir, 'body.png');
        await page.shot(bodyShot, { clip: { x: 0, y: 0, width: W, height: H }, inView: true });
        const pane = await page.eval(inFrame(`(() => { const b = document.querySelector('.pane.active').getBoundingClientRect(); return [b.left - 2, b.top - 2, b.width + 4, b.height + 4]; })()`));
        const diff = pixelDiff(readPng(idleShot), readPng(bodyShot), pane, [...caretEnds(idle.box), ...caretEnds(body.box)]);
        const boxOff = !idle.box || !body.box || idle.box.some((v, i) => Math.abs(v - body.box[i]) > 0.05);
        const boxText = (b) => (b ? `[${b.map((v) => v.toFixed(2)).join(', ')}]` : '無し');
        report(
          `${theme} 触る前の見た目`,
          [
            ...(caretOff ? [`カーソル: ${caretOff}`] : []),
            ...(boxOff ? [`カーソルの枠（左・上・幅・高さ）が、本文を押した後と違う（触る前 ${boxText(idle.box)}、押した後 ${boxText(body.box)}）`] : []),
            ...(diff.count ? [`操作中のペインの枠の中で、本文を押した後の絵と ${diff.count} 画素違う（最初は ${diff.first}。${idleShot} と ${bodyShot}）`] : []),
          ],
          `中のフォーカス ${idle.inner}・document.hasFocus() ${idle.hasFocus}`,
        );
        const at = await page.eval(inFrame(`(() => { const b = document.getElementById('demo-open-search').getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; })()`));
        const search = await click(...at);
        report(`${theme} 触った後（検索の行を押す）`, [...(search.inner !== '#cmd-input' ? [`フォーカスが検索の窓に入らない（${search.inner}）`] : []), ...wokeOff(search)]);
      });
    }

    // 触った後（外のページから Tab で入る）
    await withOuter(theme, `${theme} 触った後（外から Tab で入る）`, async (page, src) => {
      await page.eval(`boot(${JSON.stringify(src)})`);
      await sleep(AFTER_BOOT);
      await page.key('Tab', 'Tab', 9);
      await sleep(300);
      const after = await page.eval('outer()');
      const tab = await page.eval(inFrame(caretExpression));
      report(`${theme} 触った後（外から Tab で入る）`, [...(after.focus !== 'iframe' || tab.inner === 'none' ? [`Tab で動く画面に入らない（外 ${after.focus}・中 ${tab.inner}）`] : []), ...wokeOff(tab)], `中のフォーカス ${tab.inner}`);
    });

    // 読み直し: 外のボタンにフォーカスを置き、スクロールしてから読み直す
    await withOuter(theme, `${theme} 読み直し`, async (page, src) => {
      await page.eval(`boot(${JSON.stringify(src)})`);
      await sleep(AFTER_BOOT);
      await page.eval(`document.getElementById('outer-button').focus({ preventScroll: true }); scrollTo({ top: 2000, behavior: 'instant' })`);
      const before = await page.eval('outer()');
      await page.eval('boot()');
      await sleep(AFTER_BOOT);
      const after = await page.eval('outer()');
      report(`${theme} 読み直し`, unchanged(before, after), `外 ${before.focus}・y ${before.y} → ${after.focus}・y ${after.y}`);
    });

    // 外から動かす: 触る前に操作を 1 つ。フォーカスの場所とカーソルが Rust 版の記録と同じ
    for (const op of ops) {
      await withOuter(theme, `${theme} 外から動かす（${op}）`, async (page, src) => {
        await page.eval(`boot(${JSON.stringify(src)})`);
        await sleep(AFTER_BOOT);
        await page.eval(`document.getElementById('outer-button').focus({ preventScroll: true })`);
        await page.eval(`document.getElementById('f').contentWindow.jadeDemo.run(${JSON.stringify(op)})`);
        const have = await page.eval(inFrame(focusExpression));
        const off = want[op] ? focusMismatch(want[op], have) : `記録に ${theme} ${op} のフォーカスが無い`;
        report(`${theme} 外から動かす（${op}）`, off ? [off] : [], `フォーカス ${have.name}`);
      });
    }
  }
} finally {
  await browser.close();
  server.close();
}
console.log(`\n埋め込んだ動く画面の確かめ ${total} のうち ${failed} が合わない。画像: ${shots}`);
process.exit(failed ? 1 : 0);
