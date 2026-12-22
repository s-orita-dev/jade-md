// 最初の節が、最初の 1 画面に収まるかを、画面の大きさごとに測る。1 つでも外れれば、終了コード 1。
// 見る物（2026-12-22 に、大きな文と大きな体験版だけの形へ組み替えた時に、見る物を替えた）:
//   題・説明・入手のボタン … 下の端が、最初の 1 画面の中にある
//   映像の上の端           … 枠が 1128px の時は、ページの上から TOP（520px）以内。どの幅でも、最初の 1 画面に映像の上が PEEK（180px）以上見える
//   題の行の数             … 枠が 1128px（幅 1208px 以上）のときは 2 行
//   体験版の倍率           … 枠が 1128px のときは等倍
//   「試す」の行           … 幅 801px 以上では、体験版の下に出ている。押す前と後で、行の高さ・ボタンの行の数・体験版の上の端が変わらない
//                          （右の端のボタンは、出す前も場所を取っておき、字が替わっても幅が替わらない）。押す前の右の端のボタンは、
//                          動く画面の無い形では見えず、フォーカスが入らず、読み上げの木にも出ない。--live では「再生を止める」か「再生する」が
//                          見えている。押した後は「初めの画面に戻す」
//   送り                   … 「試す」を画面の下の端に置いて押すと、体験版の上の端が画面の中に来る（低い画面で、押しても窓が見えないことがあった）
//   体験版の説明           … 体験版の下の説明の文（.st）が、どの幅でも全部見えている
// ほかに、体験版の大きさと倍率（等倍は 1128px）、「試す」の行の上の端と高さを出す。
// スクロールバーの出る窓で測るときは、CDP_SCROLLBARS=1 を付ける（cdp.mjs）。
// 使い方: node figfit.mjs <cdp.mjs> [--live] [名前（site。url.mjs）…] <幅,高さ>…
//   名前を省くと site。--live を付けると、動く画面が重なった形（?still なし）で測る（体験版の説明が、絵の時と動く画面の時で違う）
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const TOP = 520;
const PEEK = 180;
const [cdp, ...rest] = process.argv.slice(2);
const live = rest.includes('--live');
const names = rest.filter((a) => !a.includes(',') && a !== '--live');
const sizes = rest.filter((a) => a.includes(','));
if (!cdp || !sizes.length) { console.error('使い方: node figfit.mjs <cdp.mjs> [--live] [名前…] <幅,高さ>…'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const b = await launch();
let bad = 0;
try {
  for (const name of names.length ? names : ['site']) for (const s of sizes) {
    const [W, H] = s.split(',').map(Number);
    const p = await b.page();
    await p.size(W, H, { dpr: 1 });
    await p.goto(await pageUrl(name, { still: !live }), { wait: 800 });
    // 動く画面が重なるまで待つ（20 秒まで）。重ならなければ、そう書いて測る
    let on = !live;
    for (let i = 0; i < 100 && !on; i++) { on = await p.eval(`!!document.querySelector('#screen.is-live')`); if (!on) await sleep(200); }
    await p.eval('document.fonts.ready.then(() => true)');
    await sleep(250);
    const r = await p.eval(`(() => {
      const q = (s) => document.querySelector(s), rc = (e) => e.getBoundingClientRect();
      const h1 = q('.first h1'), lead = q('.first .lead'), btn = q('.first .btn'), sc = q('#screen'), tr = q('.tries');
      const lines = (e) => Math.round(rc(e).height / parseFloat(getComputedStyle(e).lineHeight));
      return { fold: innerHeight, frame: Math.round(rc(q('.frame')).width), h1Bottom: Math.round(rc(h1).bottom), h1Lines: lines(h1), leadBottom: Math.round(rc(lead).bottom),
        leadLines: lines(lead), btnTop: Math.round(rc(btn).top), btnBottom: Math.round(rc(btn).bottom),
        frameLeft: Math.round(rc(q('.frame')).left), screenLeft: Math.round(rc(sc).left), screenW: Math.round(rc(sc).width),
        tries: tr && tr.checkVisibility() ? { top: Math.round(rc(tr).top + scrollY), h: Math.round(rc(tr).height), bottom: Math.round(rc(tr).bottom) } : null,
        screenTop: Math.round(rc(sc).top + scrollY), filmTop: Math.round(rc(q('#film')).top + scrollY),
        capHidden: [...document.querySelectorAll('.cap .st')].filter((e) => !e.checkVisibility({ visibilityProperty: true })).map((e) => e.textContent.trim()),
        screen: Math.round(rc(sc).width) + 'x' + Math.round(rc(sc).height), scale: +(sc.clientWidth / 1128).toFixed(4) };
    })()`);
    const errs = [];
    for (const [k, v] of [['題', r.h1Bottom], ['説明', r.leadBottom], ['入手のボタン', r.btnBottom]]) if (v > r.fold) errs.push(`${k}の下の端 ${v} が 1 画面（${r.fold}）の外`);
    if (W > 800 && !r.tries) errs.push('「試す」の行が出ていない');
    if (r.tries && r.tries.top < r.screenTop) errs.push('「試す」の行が体験版の上にある');
    if (r.frame >= 1128 && r.filmTop > TOP) errs.push(`映像の上の端 ${r.filmTop} が ${TOP}px より下`);
    if (r.fold - r.filmTop < PEEK) errs.push(`最初の 1 画面に、映像が ${r.fold - r.filmTop}px しか見えない（${PEEK}px 以上）`);
    if (r.frame >= 1128 && r.h1Lines !== 2) errs.push(`題が ${r.h1Lines} 行`);
    if (r.screenW > r.frame || r.screenLeft < r.frameLeft) errs.push(`体験版の枠（左 ${r.screenLeft}・幅 ${r.screenW}）が枠からはみ出す`);
    if (r.frame >= 1128 && r.scale !== 1) errs.push(`体験版が等倍でない（${r.scale} 倍）`);
    for (const t of r.capHidden) errs.push(`体験版の説明の「${t}」が見えていない`);
    // 押す前と後で、「試す」の行と体験版が動かないか（幅 801px 以上。狭い幅では「試す」の行を出さない）
    if (r.tries) {
      const rows = `(() => { const rc = (e) => e.getBoundingClientRect(), rs = document.querySelector('#reset');
        return { h: Math.round(rc(document.querySelector('.tries')).height), rows: new Set([...document.querySelectorAll('.try')].map((e) => Math.round(rc(e).top))).size,
          screenTop: Math.round(rc(document.querySelector('#screen')).top + scrollY), resetSeen: rs.checkVisibility({ visibilityProperty: true }) ? rs.innerText.trim() : '' }; })()`;
      const before = await p.eval(rows);
      // 隠れている「初めの画面に戻す」に、フォーカスが入るか（入るなら Tab でも止まる）
      const focusable = await p.eval(`(() => { const rs = document.querySelector('#reset'), a = document.activeElement; rs.focus(); const f = document.activeElement === rs; rs.blur(); if (a && a.focus) a.focus(); return f; })()`);
      await p.cmd('Accessibility.enable');
      const { nodes } = await p.cmd('Accessibility.getFullAXTree');
      const inTree = nodes.some((n) => !n.ignored && /初めの画面に戻す|再生/.test(n.name?.value ?? '') && n.role?.value === 'button');
      await p.eval(`document.querySelector('.try[data-op="tag"]').click()`);
      await sleep(live ? 2500 : 800);
      const after = await p.eval(rows);
      r.press = { before, after, focusable, inTree };
      if (live && on) {
        if (!['再生を止める', '再生する'].includes(before.resetSeen)) errs.push(`押す前の右の端のボタンが「${before.resetSeen}」（「再生を止める」か「再生する」のはず）`);
      } else {
        if (before.resetSeen) errs.push(`押す前に右の端のボタン「${before.resetSeen}」が見えている`);
        if (focusable) errs.push('押す前の右の端のボタンに、フォーカスが入る');
        if (inTree) errs.push('押す前の右の端のボタンが、読み上げの木にある');
      }
      if (after.resetSeen !== '初めの画面に戻す') errs.push(`押した後の右の端のボタンが「${after.resetSeen}」（「初めの画面に戻す」のはず）`);
      if (before.h !== after.h || before.rows !== after.rows) errs.push(`押すと「試す」の行が替わる（高さ ${before.h}→${after.h}、${before.rows}→${after.rows} 行）`);
      // 「試す」を画面の下の端に置いて押すと、体験版の上の端が見える所まで送るか
      await p.eval(`(() => { const r = document.querySelector('.tries').getBoundingClientRect(); scrollTo({ top: scrollY + r.bottom - innerHeight, behavior: 'instant' }); })()`);
      await p.eval(`document.querySelector('.try[data-op="vars"]').click()`);
      await sleep(live ? 6500 : 1500);
      const top = await p.eval(`Math.round(document.querySelector('#screen').getBoundingClientRect().top)`);
      if (top < 0) errs.push(`「試す」を画面の下の端で押した後、体験版の上の端が画面の外（${top}）`);
      if (before.screenTop !== after.screenTop) errs.push(`押すと体験版の上の端が動く（${before.screenTop}→${after.screenTop}）`);
    }
    if (errs.length) bad++;
    console.log(`${errs.length ? 'NG' : 'ok'} ${name}${live ? (on ? '（動く画面）' : '（動く画面が出ない）') : ''} ${s.replace(',', '×')} ${JSON.stringify(r)}${errs.length ? '  ' + errs.join('。') : ''}`);
    await p.close();
  }
} finally { await b.close(); }
process.exit(bad ? 1 : 0);
