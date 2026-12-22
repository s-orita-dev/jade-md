// 体験版の自動の再生（FigureGuide.tsx）を確かめる。1 つでも外れれば、終了コード 1。
// 見る物（2026-12-12、ユーザーの指示「ユーザーがアプリを操作したら止まる感じで」で、体験版が台本どおりに自分で動くようにした時に足した）:
//   再生           … 開いて体験版が見えていると、誰も触らなくても動く。40 秒の間に、「試す」の 3 つのボタンが全部押した状態（aria-pressed）になり、
//                    本文に字が打たれる（動く画面の本文に「戻せるかの確かめ」が出る）
//   フォーカス     … 動いている間（40 秒）、外のページのフォーカスと送った量が、少しも変わらない（フォーカスが無い時と、外のリンクにある時）。
//                    終わりにスペースを押すと、外のページに届く（キーが動く画面に入らない）。DESIGN.md 4.1「自分からフォーカスを取らない」
//   触ると止まる   … 動いている途中に、動く画面を押す・Tab で入って矢印のキーを押す・ホイールを回すと、そこで止まる。止まった後 15 秒、
//                    動く画面は読み直さず、押した状態のボタンも出ず、中の画面も替わらない。「初めの画面に戻す」が出る
//   「試す」で止まる … 場面の途中に「試す」のボタンを押すと、自動の再生が止まり、押したボタンの操作をする（変数付きコピーで見る）。
//                    その後 15 秒、次の場面へ進まない
//   止める         … 再生の間に出る「再生を止める」を押すと止まり、15 秒、動かない
//   もう一度再生   … 止まった後、「初めの画面に戻す」を押すと「もう一度再生」になり、それを押すと、また動く
//   準備の前       … 動く画面の準備ができる前に「試す」を押し、操作が済んでから「初めの画面に戻す」を押すと、15 秒動かない。押す所は「再生する」
//   入って再生     … 初めの画面の間に Tab で動く画面に入って止めた後、「もう一度再生」を押すと、また動く
//   動きを減らす   … prefers-reduced-motion: reduce では、20 秒待っても動かない。押す所は「再生する」
//   画面の外       … 体験版が画面の外にある間は、20 秒待っても動かない。画面に戻すと動く
//   隠れたタブ     … タブが隠れている間（visibilityState が hidden）は、20 秒待っても動かない。戻すと動く
//   古い窓口       … 動く画面の窓口に play・halt が無い時（ブラウザーに残った古い control.js）、誤りを出さず、自動の再生をせず、押す所を隠したまま、
//                    「試す」は動く（2026-12-12、公開の後に本番で halt が無いという誤りが出た）
// 「動いた」は、動く画面の読み直し（iframe の load）・押した状態のボタン・本文に打たれた字のどれかで見る。
// 使い方: node autoplay.mjs <cdp.mjs> [名前（site。url.mjs）] [見る物の名前…（再生・フォーカス・押す・キー・ホイール・もう一度・試す・止める・準備の前・入って再生・減らす・外・隠れ・古い窓口。省くと全部）]
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, name = 'site', ...only] = process.argv.slice(2);
if (!cdp) { console.error('使い方: node autoplay.mjs <cdp.mjs> [名前] [見る物…]'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const want = (k) => !only.length || only.includes(k);

// 外のページと動く画面の様子。loads は、見始めてからの読み直しの数（印は __loads）
const STATE = `(() => {
  const f = document.querySelector('#screen iframe'), d = f && f.contentDocument, rs = document.querySelector('#reset');
  const a = document.activeElement;
  return {
    live: !!document.querySelector('#screen')?.classList.contains('is-live'),
    pressed: [...document.querySelectorAll('.try[aria-pressed="true"]')].map((e) => e.dataset.op).join(','),
    slot: rs && rs.checkVisibility({ visibilityProperty: true }) ? rs.innerText.trim() : '',
    loads: window.__loads || 0,
    typed: !!(d && d.body && d.body.textContent.includes('戻せるかの確かめ')),
    screen: d && d.body ? [d.body.className, (d.querySelector('.e-title') || {}).value, (d.querySelector('#search') || {}).value, d.querySelectorAll('dialog[open]').length, [...d.querySelectorAll('.pane.active .cm-line.cm-h2')].filter((l) => l.textContent.startsWith('## ')).length].join('|') : '',
    focus: !a || a === document.body ? 'body' : a.tagName === 'IFRAME' ? 'iframe' : a.tagName.toLowerCase() + (a.id ? '#' + a.id : '') + '「' + (a.textContent || '').trim().slice(0, 8) + '」',
    y: Math.round(scrollY),
  };
})()`;
const COUNT_LOADS = `(() => { const f = document.querySelector('#screen iframe'); if (f && !f.__counted) { f.__counted = true; window.__loads = 0; f.addEventListener('load', () => { window.__loads++; }); } return !!f; })()`;

const b = await launch();
let bad = 0;
let Y = 0; // 体験版が見える、送る量
const report = (ok, label, detail) => { if (!ok) bad++; console.log(`${ok ? 'ok  ' : 'NG  '}${label}${detail ? '  ' + detail : ''}`); };

// 開いて、動く画面が重なるまで待つ。opts.reduce で動きを減らす設定、opts.before(p) は、重なる前にする事（送る・隠す）、
// opts.init は、ページと動く画面のどの文書でも、初めに動かす式
async function open({ reduce = false, before = null, init = null } = {}) {
  const p = await b.page();
  await p.size(1440, 900, { dpr: 1 });
  if (reduce) await p.media({ 'prefers-reduced-motion': 'reduce' });
  if (init) await p.cmd('Page.addScriptToEvaluateOnNewDocument', { source: init });
  await p.goto(await pageUrl(name, { still: false }), { wait: 0, timeout: 20000 });
  for (let i = 0; i < 200 && !(await p.eval(COUNT_LOADS)); i++) await sleep(50);
  // 体験版は 2 つ目の節にある（最初の節は映像）。体験版の上の端が、窓の上から 340px に来る所まで送る
  Y = await p.eval(`Math.round(document.querySelector('#screen').getBoundingClientRect().top + scrollY - 340)`);
  await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
  if (before) await before(p);
  for (let i = 0; i < 150 && !(await p.eval(STATE)).live; i++) await sleep(200);
  return p;
}
// ms の間、200ms ごとに様子を取る
async function watch(p, ms) {
  const out = [];
  for (let t = 0; t < ms; t += 200) { out.push(await p.eval(STATE)); await sleep(200); }
  out.push(await p.eval(STATE));
  return out;
}
// 様子の並びの中で、動いた所（読み直し・押した状態・打った字・中の画面の替わり）を言葉で返す。無ければ ''
function moved(list) {
  const first = list[0];
  for (const s of list) {
    if (s.loads !== first.loads) return `読み直した（${first.loads} → ${s.loads}）`;
    if (s.pressed && s.pressed !== first.pressed) return `「${s.pressed}」が押した状態になった`;
    if (s.typed && !first.typed) return '本文に字が打たれた';
    if (s.screen !== first.screen) return `中の画面が替わった（${first.screen} → ${s.screen}）`;
  }
  return '';
}
// 動き出すまで待つ（ms まで）。動いた所の言葉を返す
async function until(p, ms) {
  const first = await p.eval(STATE);
  for (let t = 0; t < ms; t += 200) {
    const s = await p.eval(STATE);
    const m = moved([first, s]);
    if (m) return m;
    await sleep(200);
  }
  return '';
}
// 押した状態のボタンか、打った字が出る（場面の途中）まで待つ
async function midScene(p, ms = 25000) {
  for (let t = 0; t < ms; t += 200) { const s = await p.eval(STATE); if (s.pressed || s.typed) return s; await sleep(200); }
  return null;
}
// 止まった後、ms の間、動かないか
async function stays(p, label, ms = 15000) {
  const list = await watch(p, ms);
  const m = moved(list);
  const last = list.at(-1);
  report(!m && !last.pressed, label, m || (last.pressed ? `「${last.pressed}」が押した状態のまま` : `「${last.slot}」`));
  return last;
}

try {
  if (want('再生') || want('フォーカス')) {
    // 体験版が見える所まで少し送り、フォーカスは外のページに無い（body）。40 秒見る
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const list = await watch(p, 40000);
    const ops = new Set(list.flatMap((s) => (s.pressed ? [s.pressed] : [])));
    if (want('再生')) report(ops.size >= 3 && list.some((s) => s.typed), '再生', `押した状態になったボタン ${[...ops].join('・') || '無し'}、字を打った ${list.some((s) => s.typed)}、読み直し ${list.at(-1).loads} 回`);
    if (want('フォーカス')) {
      const off = list.find((s) => s.focus !== 'body' || s.y !== Y);
      // 字の出るキーは text を付けて送る。届いた先は、外のページの keydown で見る（送った量は、頭の無い Edge で長く置いた後に
      // スペースで送られないことが、自動の再生の無い形でもあったので、見ない。2026-12-12）
      await p.eval(`window.__keys = []; addEventListener('keydown', (e) => window.__keys.push(e.key), true)`);
      await p.cmd('Input.dispatchKeyEvent', { type: 'keyDown', key: ' ', code: 'Space', windowsVirtualKeyCode: 32, text: ' ' });
      await p.cmd('Input.dispatchKeyEvent', { type: 'keyUp', key: ' ', code: 'Space', windowsVirtualKeyCode: 32 });
      await sleep(800);
      const keys = await p.eval(`window.__keys.join(',')`);
      report(!off && keys === ' ', 'フォーカス（無い時）', off ? `${off.focus} y ${off.y} になった` : `40 秒 body・y ${Y} のまま。スペースは外のページに${keys === ' ' ? '届いた' : '届かない'}`);
    }
    await p.close();
  }
  if (want('フォーカス')) {
    // 外のリンク（上の帯の GitHub）にフォーカスを置いて、40 秒見る（設定の窓の場面まで。窓を開く showModal が、フォーカスを取りやすい）
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' }); document.querySelector('.ext a').focus({ preventScroll: true })`);
    const s0 = await p.eval(STATE);
    const list = await watch(p, 40000);
    const off = list.find((s) => s.focus !== s0.focus || s.y !== Y);
    report(!off && !!moved(list), 'フォーカス（外のリンク）', off ? `${s0.focus} から ${off.focus}・y ${off.y} になった` : `40 秒 ${s0.focus}・y ${Y} のまま（動いた: ${moved(list) || '動かない'}）`);
    await p.close();
  }
  // 触ると止まる（3 通り）
  for (const [key, label, touch] of [
    ['押す', '触ると止まる（押す）', async (p) => {
      const [x, y] = await p.eval(`(() => { const r = document.querySelector('#screen').getBoundingClientRect(); return [Math.round(r.left + r.width * 0.7), Math.round(Math.min(r.bottom, innerHeight) - 60)]; })()`);
      await p.cmd('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
      await p.cmd('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
    }],
    ['キー', '触ると止まる（Tab で入ってキー）', async (p) => {
      // 入手のボタンから Tab で、次の部品（動く画面）へ。動く画面に入るまで押す
      await p.eval(`document.querySelector('.first .btn').focus({ preventScroll: true })`);
      for (let i = 0; i < 4 && (await p.eval(STATE)).focus !== 'iframe'; i++) await p.key('Tab', 'Tab', 9);
      await p.key('ArrowDown', 'ArrowDown', 40);
    }],
    ['ホイール', '触ると止まる（ホイール）', async (p) => {
      const [x, y] = await p.eval(`(() => { const r = document.querySelector('#screen').getBoundingClientRect(); return [Math.round(r.left + r.width * 0.6), Math.round(Math.min(r.bottom, innerHeight) - 60)]; })()`);
      await p.cmd('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: 120 });
    }],
  ]) {
    if (!want(key)) continue;
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const mid = await midScene(p);
    if (!mid) { report(false, label, '25 秒待っても、場面の途中にならない'); await p.close(); continue; }
    await touch(p);
    await sleep(600);
    const s = await stays(p, label);
    if (s.slot !== '初めの画面に戻す') report(false, `${label}の後の押す所`, `「${s.slot}」（「初めの画面に戻す」のはず）`);
    // 止まった後に、もう一度再生できる（押すと止まった時だけ見る。1 回で十分）
    if (key === '押す' && want('もう一度')) {
      await p.eval(`document.querySelector('#reset').click()`);
      await sleep(2500);
      const r = await p.eval(STATE);
      if (r.slot !== 'もう一度再生') report(false, 'もう一度再生', `「初めの画面に戻す」の後の押す所が「${r.slot}」`);
      else {
        await p.eval(`document.querySelector('#reset').click()`);
        const m = await until(p, 15000);
        const r2 = await p.eval(STATE);
        report(!!m && r2.slot === '再生を止める', 'もう一度再生', m ? `${m}。押す所は「${r2.slot}」` : '15 秒たっても動かない');
      }
    }
    await p.close();
  }
  if (want('止める')) {
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const mid = await midScene(p);
    const s0 = await p.eval(STATE);
    if (!mid || s0.slot !== '再生を止める') report(false, '止める', `場面の途中で、押す所が「${s0.slot}」`);
    else {
      await p.eval(`document.querySelector('#reset').click()`);
      await sleep(600);
      const s = await stays(p, '止める');
      if (s.slot !== '初めの画面に戻す' && s.slot !== 'もう一度再生') report(false, '止めた後の押す所', `「${s.slot}」`);
    }
    await p.close();
  }
  if (want('試す')) {
    // 場面の途中で「試す」の「変数付きコピー」をマウスで押すと、自動の再生が止まり、その操作をする（押した状態は vars だけ）。
    // その後 15 秒、読み直さず、押した状態も替わらない（自動の再生の次の場面へ進まない）
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const mid = await midScene(p);
    if (!mid) report(false, '「試す」で止まる', '25 秒待っても、場面の途中にならない');
    else {
      await p.click('.try[data-op="vars"]');
      let s = null;
      for (let t = 0; t < 15000; t += 200) {
        s = await p.eval(STATE);
        if (s.pressed === 'vars' && s.screen.split('|')[3] === '1') break;
        await sleep(200);
      }
      const opened = s.pressed === 'vars' && s.screen.split('|')[3] === '1';
      const list = await watch(p, 15000);
      const m = moved(list);
      const last = list.at(-1);
      report(opened && !m && last.pressed === 'vars' && last.slot === '初めの画面に戻す', '「試す」で止まる',
        !opened ? `押して 15 秒たっても、変数付きコピーの窓が開かない（押した状態「${s.pressed}」）` : m ? `押した後に ${m}` : `押す所は「${last.slot}」・押した状態「${last.pressed}」`);
    }
    await p.close();
  }
  if (want('準備の前')) {
    // 動く画面の準備ができる前に「試す」の「図のあるメモを開く」を押し、準備の後にその操作が済んでから「初めの画面に戻す」を押す。
    // 戻した後 15 秒、自動の再生は始まらない（見る人がもう手を出した。2026-12-12 のレビューで、戻すと勝手に始まっていた）
    // 押した時に動く画面が重なっていたかは、押した瞬間にページの中で取る（押す前に取ると、押すまでの間に重なることがある）
    const p = await open({ before: async (q) => {
      await q.eval(`addEventListener('pointerdown', () => { window.__liveAtPress ??= document.querySelector('#screen').classList.contains('is-live'); }, true)`);
      await q.click('.try[data-op="diagram"]');
    } });
    const early = { live: await p.eval(`window.__liveAtPress`) };
    let s = await p.eval(STATE);
    for (let t = 0; t < 15000 && !(s.pressed === 'diagram' && s.slot === '初めの画面に戻す' && s.screen.includes('デプロイの流れ')); t += 200) { await sleep(200); s = await p.eval(STATE); }
    if (early.live) report(false, '準備の前に試す', '押した時に、もう動く画面が重なっていた（準備の前に押せていない）');
    else if (s.pressed !== 'diagram' || s.slot !== '初めの画面に戻す') report(false, '準備の前に試す', `準備の後に「図のあるメモを開く」の操作が済まない（押した状態「${s.pressed}」・押す所「${s.slot}」）`);
    else {
      const loads = s.loads;
      await sleep(1500); // 「試す」を押すと体験版の上の端まで送る。その動きの途中で押すと、ボタンの外を押す
      await p.click('#reset');
      for (let i = 0; i < 150 && !((s = await p.eval(STATE)).live && s.loads > loads); i++) await sleep(200);
      await sleep(1000);
      const last = await stays(p, '準備の前に試す → 戻す → 動かない');
      if (last.slot !== '再生する') report(false, '準備の前に試す → 戻した後の押す所', `「${last.slot}」（「再生する」のはず）`);
    }
    await p.close();
  }
  if (want('入って再生')) {
    // 初めの画面の間（台本の最初の場面は、何もしない 2 秒）に Tab で動く画面に入ると止まり、押す所が「もう一度再生」になる。
    // それを押すと、また動く（場面のボタンが押した状態になるか、本文に字が打たれる）。2026-12-12 のレビューで、押しても窓口の play が
    // 断られ（入った時に、動く画面の holdFocus が解けている）、何も動かずに押す所だけ替わっていた
    const p = await open();
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' }); document.querySelector('.first .btn').focus({ preventScroll: true })`);
    for (let i = 0; i < 4 && (await p.eval(STATE)).focus !== 'iframe'; i++) await p.key('Tab', 'Tab', 9);
    await sleep(600);
    const s = await p.eval(STATE);
    if (s.focus !== 'iframe' || s.slot !== 'もう一度再生' || s.pressed || s.typed) report(false, '入って止めた後のもう一度再生', `Tab の後に フォーカス ${s.focus}・押す所「${s.slot}」・押した状態「${s.pressed}」（初めの画面で止まっていない）`);
    else {
      await p.click('#reset');
      let r = null;
      for (let t = 0; t < 20000; t += 200) { r = await p.eval(STATE); if (r.pressed || r.typed) break; await sleep(200); }
      report(!!(r.pressed || r.typed) && r.slot === '再生を止める', '入って止めた後のもう一度再生', r.pressed || r.typed ? `動いた（押した状態「${r.pressed}」・字を打った ${r.typed}）。押す所は「${r.slot}」` : `20 秒たっても動かない。押す所は「${r.slot}」`);
    }
    await p.close();
  }
  if (want('減らす')) {
    const p = await open({ reduce: true });
    const list = await watch(p, 20000);
    const m = moved(list);
    report(!m && !list.at(-1).pressed && list.at(-1).slot === '再生する', '動きを減らす', m || `20 秒動かない。押す所は「${list.at(-1).slot}」`);
    await p.close();
  }
  if (want('外')) {
    const p = await open({ before: (q) => q.eval(`scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' })`) });
    const list = await watch(p, 20000);
    const m = moved(list);
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const back = await until(p, 15000);
    report(!m && !!back, '画面の外', m ? `外にあるのに ${m}` : back ? `20 秒動かず、戻すと ${back}` : '戻しても 15 秒動かない');
    await p.close();
  }
  if (want('隠れ')) {
    const hide = (h) => `(() => { Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => '${h ? 'hidden' : 'visible'}' });
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => ${h} }); document.dispatchEvent(new Event('visibilitychange')); })()`;
    const p = await open({ before: (q) => q.eval(hide(true)) });
    const list = await watch(p, 20000);
    const m = moved(list);
    await p.eval(hide(false));
    const back = await until(p, 15000);
    report(!m && !!back, '隠れたタブ', m ? `隠れているのに ${m}` : back ? `20 秒動かず、戻すと ${back}` : '戻しても 15 秒動かない');
    await p.close();
  }
  if (want('古い窓口')) {
    // 動く画面の窓口から play・halt を消す（公開の後に、ブラウザーに残った古い control.js を読んだ形。2026-12-12 に本番で起き、
    // halt が無いという誤りが出て、押す所は「再生を止める」なのに再生しなかった）。誤りを出さず、自動の再生をせず、押す所に字を出さず、
    // 「試す」は今までどおり動き、戻すと押す所はまた隠れる。動く画面をじかに押しても誤りが出ない
    const errors = [];
    const p = await open({
      init: `if (location.pathname.includes('/demo/')) document.addEventListener('DOMContentLoaded', () => { const d = window.jadeDemo; if (d) { delete d.play; delete d.halt; } });`,
      before: (q) => { q.on('Runtime.exceptionThrown', (e) => errors.push(e.exceptionDetails.exception?.description?.split('\n')[0] || e.exceptionDetails.text)); },
    });
    await p.eval(`scrollTo({ top: ${Y}, behavior: 'instant' })`);
    const list = await watch(p, 10000);
    const m = moved(list);
    const s0 = list.at(-1);
    const problems = [];
    if (!s0.live) problems.push('動く画面が重ならない');
    if (m) problems.push(`10 秒の間に ${m}`);
    if (s0.slot) problems.push(`押す所が「${s0.slot}」（隠れているはず）`);
    await p.click('.try[data-op="vars"]');
    let s = null;
    for (let t = 0; t < 15000; t += 200) { s = await p.eval(STATE); if (s.pressed === 'vars' && s.screen.split('|')[3] === '1') break; await sleep(200); }
    if (!(s.pressed === 'vars' && s.screen.split('|')[3] === '1')) problems.push(`「試す」の変数付きコピーで窓が開かない（押した状態「${s.pressed}」）`);
    else if (s.slot !== '初めの画面に戻す') problems.push(`「試す」の後の押す所が「${s.slot}」`);
    await p.click('#reset');
    for (let t = 0; t < 15000; t += 200) { s = await p.eval(STATE); if (s.live && !s.pressed && s.screen.split('|')[3] === '0') break; await sleep(200); }
    await sleep(1500);
    s = await p.eval(STATE);
    if (s.pressed || s.screen.split('|')[3] !== '0' || s.slot) problems.push(`戻した後に 押した状態「${s.pressed}」・開いた窓 ${s.screen.split('|')[3]}・押す所「${s.slot}」`);
    const [x, y] = await p.eval(`(() => { const r = document.querySelector('#screen').getBoundingClientRect(); return [Math.round(r.left + r.width * 0.7), Math.round(Math.min(r.bottom, innerHeight) - 60)]; })()`);
    await p.cmd('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await p.cmd('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
    await sleep(1000);
    if (errors.length) problems.push(`誤り ${errors.length} 個: ${[...new Set(errors)].slice(0, 3).join(' / ')}`);
    report(!problems.length, '古い窓口（play・halt が無い）', problems.join('。') || '誤り無し。自動の再生をせず、押す所は隠れたまま、「試す」で窓が開き、戻せた');
    await p.close();
  }
} finally { await b.close(); }
console.log(bad ? `自動の再生の確かめで落ちた: ${bad} 件` : '自動の再生は、見えている間だけ動き、触ると止まり、フォーカスとスクロールを取りません');
process.exit(bad ? 1 : 0);
