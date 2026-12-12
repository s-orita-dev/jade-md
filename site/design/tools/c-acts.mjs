// 本番のページの「試す」の行: 7 つのボタンを 1 つずつ押し、体験版の動く画面がその操作をしたかを確かめる。1 つでも外れれば、終了コード 1。
// 見る物（2026-12-11 に、番号の印と「画面の見方」の一覧を外し、体験版の上に「試す」の行を置いた形に合わせて書き直した。
// 前は、一覧の行を選んでから「試す」を押し、印が消えるかを見ていた。下絵 C（c）は、もう見ない）:
// 動く画面を重ねる形は、動きを減らす設定（prefers-reduced-motion: reduce）で開く。自動の再生（FigureGuide.tsx。2026-12-12）を始めず、
// 押した操作だけを見るため。自動の再生は autoplay.mjs が見る。右の端のボタン（#reset）は、字が状態で替わるので、字で見る:
//   初め     … 動く画面が重なり、どのボタンも押されておらず、右の端のボタンは「再生する」
//   押す     … 動く画面がその場面になり、押したボタンだけが aria-pressed="true" で、右の端のボタンが「初めの画面に戻す」になる
//              （2 つ目からは、初めの画面に戻してから動くので、読み直しを待つ）。押すボタンは data-op で選ぶ（並びが替わっても、操作と結果が合う）
//   戻す     … 「初めの画面に戻す」（マウスで押す）で、初めのメモに戻り、どのボタンも押されておらず、右の端のボタンが「再生する」（動きを減らす設定で、
//              自動の再生を一度も始めていないので。止めた後なら「もう一度再生」）になり、キーボードのフォーカスがそのボタンに残る（2026-12-11 までは、押したボタンが消えて、フォーカスが body に落ちていた。レビューの指摘）
//   じかに押す … ボタンを押した後に、動く画面をじかに押すと、「初めの画面に戻す」のままで、押したボタンの選んだ状態が消える
//              （じかに触った後も、押したボタンが押したままに見えていた。レビューの指摘）
//   準備の前 … 動く画面の準備ができる前に押すと、準備ができてから、動く画面がその操作をする（前は、絵だけ替わり、その上に
//              初めの画面のままの動く画面が重なった。レビューの指摘）
//   時間切れ … 動く画面の文書の読み込み（初めの読み込みと、戻しの読み直し）を CDP の Fetch で止めて押すと、押してから
//              LIMIT（16.5 秒）までに操作の後の絵に替わり、止めを外して準備ができた後も、押したボタンと見えている画面が合う。
//              前は、待ちが切れて絵に替わった後で準備ができると、初めの画面のままの動く画面が絵の上に重なり、戻しの読み直しの道筋では、
//              待ちを 2 回して絵に替わるまで 30 秒かかった（2026-12-11、レビューの指摘）
//   絵       … 動く画面を読み込まない形（?still）では、押すと絵が操作の後の絵に替わり、「初めの画面に戻す」で初めの絵に戻る
// 使い方: node c-acts.mjs <cdp.mjs の場所> <画像を置くフォルダー> [名前（site。url.mjs）]
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, out, name = 'site'] = process.argv.slice(2);
if (!cdp || !out) { console.error('使い方: node c-acts.mjs <cdp.mjs> <画像のフォルダー> [名前]'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
let bad = 0;
// 体験版とページの状態（ページのスクリプトと同じく、iframe の中の DOM を読む）
const STATE = `(() => {
  const box = document.querySelector('#screen'), f = box.querySelector('iframe'), d = f && f.contentDocument;
  const w = (q) => { const e = d && d.querySelector(q); return e ? Math.round(e.getBoundingClientRect().width) : 0; };
  return {
    live: box.classList.contains('is-live'), acted: document.querySelector('#demo').classList.contains('acted'),
    slot: document.querySelector('#reset').checkVisibility({ visibilityProperty: true }) ? document.querySelector('#reset').innerText.trim() : '',
    pressed: [...document.querySelectorAll('.try[aria-pressed="true"]')].map((e) => e.dataset.op).join(','),
    scale: f ? getComputedStyle(f).transform : '-',
    h2: d && d.querySelector('.cm-h2') ? d.querySelector('.cm-h2').innerText : '', panel: w('#infopanel'), vars: !!(d && d.querySelector('#vars-dialog') && d.querySelector('#vars-dialog').open),
    title: d && d.querySelector('.e-title') ? d.querySelector('.e-title').value : '', mermaid: !!(d && d.querySelector('.cm-mermaid svg')),
    search: d && d.querySelector('#search') ? d.querySelector('#search').value : '', settings: !!(d && d.querySelector('#settings-dialog') && d.querySelector('#settings-dialog').open),
    cmd: d && d.querySelector('#cmd-input') && d.querySelector('#cmd-input').getBoundingClientRect().width > 0 ? d.querySelector('#cmd-input').value : null,
  };
})()`;
// 操作ごとに、動く画面がその場面になったか
const ACTS = {
  cursor: (s) => s.h2.startsWith('## '),
  panel: (s) => s.panel > 100,
  find: (s) => s.cmd === '手順',
  diagram: (s) => s.title === 'デプロイの流れ' && s.mermaid,
  tag: (s) => s.search === 'tag:infra',
  settings: (s) => s.settings,
  vars: (s) => s.vars,
};
// 動く画面を読み込まない形で、押すと替わる絵（Rust 版で撮った物。窓 1128px を拡大率 1.25 で撮って 1410px）
const STILL = { find: /\/shots\/fig-find\.png$/, vars: /\/shots\/fig-vars\.png$/ };
const FIRST = /\/shots\/fig\.png$/;
const NATURAL = 1410;
// 押してから絵に替わるまでの上限（FigureGuide.tsx の RELOAD_LIMIT 15 秒に、描き替えと測る間合いの分を足す）
const LIMIT = 16500;
const press = (op) =>`document.querySelector('.try[data-op="${op}"]').click()`;
// 動く画面を重ねる形のページ（動きを減らす設定で、自動の再生を始めない）
async function livePage() {
  const p = await b.page();
  await p.size(1440, 900, { dpr: 1 });
  await p.media({ 'prefers-reduced-motion': 'reduce' });
  return p;
}
try {
  const p = await livePage();
  await p.goto(await pageUrl(name, { still: false }), { wait: 6000 });
  const ops = await p.eval(`[...document.querySelectorAll('.try[data-op]')].map((e) => e.dataset.op)`);
  let s = await p.eval(STATE);
  console.log('初め', JSON.stringify(s));
  if (ops.length !== 7 || ops.some((op) => !ACTS[op])) { bad++; console.log(`NG 「試す」のボタンが 7 つ・知っている操作でない: ${ops.join(',')}`); }
  if (!s.live || s.acted || s.slot !== '再生する' || s.pressed) { bad++; console.log('NG 初めの状態'); }
  for (const [i, op] of ops.entries()) {
    await p.eval(press(op));
    await sleep(i === 0 ? 1500 : 6500);
    s = await p.eval(STATE);
    const ok = !!ACTS[op] && ACTS[op](s) && s.acted && s.slot === '初めの画面に戻す' && s.pressed === op;
    if (!ok) bad++;
    console.log((ok ? 'ok  ' : 'NG  ') + op, JSON.stringify(s));
    // 撮るのは証拠のためだけ。頭の無い Edge は、図のあるメモで撮影が数分止まることがあるので、15 秒で見切る
    await Promise.race([p.shot(path.join(out, `${name}-act-${op}.png`), { scale: 0.5 }), sleep(15000)]);
  }
  await p.click('#reset');
  await sleep(6000);
  s = await p.eval(STATE);
  const focus = await p.eval(`(() => { const a = document.activeElement; return a && a.matches('.try') ? a.dataset.op : a ? a.tagName.toLowerCase() + (a.id ? '#' + a.id : '') : null; })()`);
  const back = s.live && !s.acted && s.slot === '再生する' && !s.pressed && s.title === 'DB のバックアップ手順' && !s.settings && s.cmd === null && focus === 'button#reset';
  if (!back) bad++;
  console.log((back ? 'ok  ' : 'NG  ') + '戻す', JSON.stringify({ ...s, focus }));
  // ボタンを押してから、動く画面をじかに押すと、「初めの画面に戻す」のままで、選んだ状態が消える。押す所は、枠の中の右上寄り
  await p.eval(press(ops[0]));
  await sleep(1500);
  const [x, y] = await p.eval(`(() => { const r = document.querySelector('#screen').getBoundingClientRect(); return [Math.round(r.left + r.width * 0.7), Math.round(r.top + r.height * 0.3)]; })()`);
  await p.cmd('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  await p.cmd('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
  await sleep(500);
  s = await p.eval(STATE);
  const t = s.acted && s.slot === '初めの画面に戻す' && !s.pressed;
  if (!t) bad++;
  console.log((t ? 'ok  ' : 'NG  ') + 'じかに押す', JSON.stringify({ acted: s.acted, slot: s.slot, pressed: s.pressed }));

  // 動く画面の準備ができる前に押す。動く画面の箱（iframe）ができて、まだ重なっていない間に押し、重なった後で、その操作の場面になったかを見る
  const r0 = await livePage();
  await r0.goto(await pageUrl(name, { still: false }), { wait: 0 });
  let early = null;
  for (let i = 0; i < 1500 && early === null; i++) {
    early = await r0.eval(`(() => { const box = document.querySelector('#screen'); if (!box || !box.querySelector('iframe')) return null;
      if (box.classList.contains('is-live')) return 'late'; ${press('find')}; return 'pressed'; })()`);
    if (early === null) await sleep(10);
  }
  let pre = null;
  for (let i = 0; i < 100; i++) { pre = await r0.eval(STATE); if (pre.live && ACTS.find(pre)) break; await sleep(200); }
  const img = await r0.eval(`document.querySelector('#shot').getAttribute('src')`);
  const e = early === 'pressed' && pre.live && ACTS.find(pre) && pre.pressed === 'find' && pre.slot === '初めの画面に戻す';
  if (!e) bad++;
  console.log((e ? 'ok  ' : 'NG  ') + `準備の前（${early === 'pressed' ? '準備の前に押せた' : early === 'late' ? '押す前に準備ができた' : '動く画面の箱ができない'}）`, JSON.stringify({ ...pre, img }));
  await r0.close();

  // 準備の待ちが時間切れになる 2 つの道筋。動く画面の文書（/demo/<印>/app/index.html。読み直しも）の読み込みを CDP の Fetch で止め、
  // 押してから絵に替わるまでが LIMIT を超えないか、止めを外して準備ができた後に、押したボタンと見えている画面が合うかを見る
  for (const how of ['初めの読み込み', '戻しの読み直し']) {
    const t = await livePage();
    const held = [];
    let holding = false;
    const off = t.on('Fetch.requestPaused', (ev) => {
      if (holding) held.push(ev.requestId);
      else void t.cmd('Fetch.continueRequest', { requestId: ev.requestId });
    });
    await t.cmd('Fetch.enable', { patterns: [{ urlPattern: '*/demo/*/app/index.html*', requestStage: 'Request' }] });
    holding = how === '初めの読み込み';
    await t.goto(await pageUrl(name, { still: false }), { wait: 0, timeout: 3000 });
    // 部品が組み上がる（動く画面の箱ができる）まで待つ。読み直しの道筋は、重なるまで待って 1 つ押し、触った後の形にしてから止める
    for (let i = 0; i < 300; i++) { if (await t.eval(`!!document.querySelector('#screen iframe')`)) break; await sleep(100); }
    if (how === '戻しの読み直し') {
      for (let i = 0; i < 200; i++) { if ((await t.eval(STATE)).live) break; await sleep(100); }
      await t.eval(press('cursor'));
      await sleep(1500);
      holding = true;
    }
    const t0 = Date.now();
    await t.eval(press('find'));
    let swapped = null;
    for (let i = 0; i < 200 && swapped === null; i++) {
      const src = await t.eval(`document.querySelector('#shot').getAttribute('src')`);
      if (STILL.find.test(src)) swapped = Date.now() - t0;
      else await sleep(200);
    }
    const quick = swapped !== null && swapped <= LIMIT;
    if (!quick) bad++;
    console.log((quick ? 'ok  ' : 'NG  ') + `時間切れ（${how}）: 押してから絵に替わるまで ${swapped === null ? '40 秒で替わらない' : (swapped / 1000).toFixed(1) + ' 秒'}（上限 ${LIMIT / 1000} 秒）`);
    // まだ読み込んでいる間に別のボタンを押すと、もう待たずに絵に替わる（待ちを重ねない）。替わるまで（20 秒まで）止めを外さない
    // （待っている間に外すと、待ちが準備で起きて、下の「食い違い」の確かめが、直す前の形でも通ってしまう）
    const t1 = Date.now();
    await t.eval(press('vars'));
    let again = null;
    for (let i = 0; i < 200 && again === null; i++) {
      if (STILL.vars.test(await t.eval(`document.querySelector('#shot').getAttribute('src')`))) again = Date.now() - t1;
      else await sleep(100);
    }
    const soon = again !== null && again <= 1500;
    if (!soon) bad++;
    console.log((soon ? 'ok  ' : 'NG  ') + `時間切れ（${how}）の後、読み込みの間に押す: 絵に替わるまで ${again === null ? '20 秒で替わらない': (again / 1000).toFixed(1) + ' 秒'}`);
    // 止めを外し、準備ができるのを待って、押したボタンと見えている画面が合うか（動く画面ならその場面、絵なら操作の後の絵）
    holding = false;
    for (const id of held.splice(0)) await t.cmd('Fetch.continueRequest', { requestId: id });
    let s2 = null;
    for (let i = 0; i < 60; i++) { s2 = await t.eval(STATE); if (s2.live && ACTS.vars(s2)) break; await sleep(200); }
    await sleep(3000);
    s2 = await t.eval(STATE);
    const img2 = await t.eval(`document.querySelector('#shot').getAttribute('src')`);
    const agree = s2.pressed === 'vars' && (s2.live ? ACTS.vars(s2) : STILL.vars.test(img2));
    if (!agree) bad++;
    console.log((agree ? 'ok  ' : 'NG  ') + `時間切れ（${how}）の後で準備ができた: ${s2.live ? '動く画面' : '絵'}`, JSON.stringify({ ...s2, img: img2 }));
    // 準備ができた後に別のボタンを押すと、動く画面がその操作をする（絵のままに留まらない）
    await t.eval(press('panel'));
    let s3 = null;
    for (let i = 0; i < 60; i++) { s3 = await t.eval(STATE); if (s3.live && ACTS.panel(s3)) break; await sleep(200); }
    const next = s3.live && ACTS.panel(s3) && s3.pressed === 'panel';
    if (!next) bad++;
    console.log((next ? 'ok  ' : 'NG  ') + `時間切れ（${how}）の後に押す`, JSON.stringify(s3));
    await t.cmd('Fetch.disable');
    off();
    await t.close();
  }

  // 動く画面を読み込まない形（?still）では、絵が替わる
  const q = await b.page();
  await q.size(1440, 900, { dpr: 1 });
  await q.goto(await pageUrl(name), { wait: 1500 });
  const shotState = `({ src: document.querySelector('#shot').getAttribute('src'), ok: document.querySelector('#shot').complete && document.querySelector('#shot').naturalWidth,
    pressed: [...document.querySelectorAll('.try[aria-pressed="true"]')].map((e) => e.dataset.op).join(',') })`;
  for (const op of Object.keys(STILL)) {
    await q.eval(press(op));
    await sleep(900);
    const r = await q.eval(shotState);
    const ok = STILL[op].test(r.src) && r.ok === NATURAL && r.pressed === op;
    if (!ok) bad++;
    console.log((ok ? 'ok  ' : 'NG  ') + '絵 ' + op, JSON.stringify(r));
    await q.shot(path.join(out, `${name}-still-${op}.png`), { scale: 0.5 });
  }
  await q.eval(`document.querySelector('#reset').click()`);
  await sleep(500);
  const r = await q.eval(shotState);
  const ok = FIRST.test(r.src) && !r.pressed;
  if (!ok) bad++;
  console.log((ok ? 'ok  ' : 'NG  ') + '絵を戻す', JSON.stringify(r));
} finally { await b.close(); }
console.log(bad ? `落ちた: ${bad} 件` : '全部通った');
process.exit(bad ? 1 : 0);
