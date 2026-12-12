// 最初の節が、最初の 1 画面に収まるかを、画面の大きさごとに測る。1 つでも外れれば、終了コード 1。
// 見る物（2026-12-11 に、体験版を主役にした形へ組み替えた時に、見る物を替えた。前は、図 1 と「画面の見方」の一覧が 1 画面に入るかを見ていた）:
//   題・説明・入手のボタン … 下の端が、最初の 1 画面の中にある
//   「試す」の行           … 幅 801px 以上では、出ていて、下の端が最初の 1 画面の中にある（体験版の上に置く。下に置いた時は、
//                            高さ 720px で行を画面に入れると体験版の上の 4 割が画面の外に出た）
//   体験版の上の端         … 枠が 1128px の時は、ページの上から TOP（250px）以内（体験版の上に、文を積みすぎない）。枠が狭く、
//                            題・説明・入手を縦に積む時（幅 801〜1207px）は、NARROW_TOP（390px）以内。2026-12-11 に測った値は、
//                            幅 1207px で 304px（ボタン 1 行）、920〜1150px で 343px（ボタン 2 行）、901〜959px で 381px（題も 2 行）。
//                            余裕は 9px で、ボタンの行か題の行が 1 つ増える（37〜39px）と落ちる
//   題の行の数             … 枠が 1128px（幅 1208px 以上）のときは 1 行
//   体験版の倍率           … 枠が 1128px のときは等倍（枠の線の内側が 1128px）。線を内に取って 1126px になり、動く画面が 0.998 倍に縮んで
//                            字がにじんでいた（2026-12-11）
//   組み方と枠の幅       … 枠が 1128px より狭い時は、題・説明・入手を縦に積み（入手のボタンが説明の下）、体験版の枠の線が枠の幅から
//                          はみ出さない。枠が 1128px の時は、入手のボタンが説明の右にあり、枠の線を枠の幅の外へ 1px ずつ出す。
//                          組み方を窓の幅（@media）で切り替えていた時は、スクロールバーのある窓の幅 1208〜1223px で、枠が 1128px より
//                          狭いのに広い組み方になった（レビューの指摘。CDP_SCROLLBARS=1 で 1210・1220px を開くと落ちた）
//   押す前と後         … 幅 801px 以上では、「試す」の「情報パネル」を押す前と後で、「試す」の行の高さ・ボタンの行の数・体験版の上の端が
//                          変わらない（右の端のボタンは、出す前も場所を取っておき、字が替わっても幅が替わらない。DESIGN.md 4.1）。押す前の右の端の
//                          ボタンは、動く画面の無い形では見えず、フォーカスが入らず、読み上げの木にも出ない。--live では「再生を止める」
//                          （自動の再生の間）か「再生する」が見えている（2026-12-12、自動の再生を足した時）。押した後は「初めの画面に戻す」。hidden 属性に付けた display が Tailwind の preflight の
//                          [hidden] { display: none !important } に負け、幅 1040・1100px で押すと行が 2 行に折れ、体験版が 38px 下がった
//                          （2026-12-11、レビューの指摘）
//   体験版の説明         … 体験版の下の説明の文（.st）が、どの幅でも全部見えている。幅 800px 以下で、「幅の広い画面では、ブラウザー用の
//                          体験版を、この場で動かせます。」が display: none になっていた（動く画面を出さない狭い幅でこそ要る文。
//                          下絵 C の「左の一覧のボタンでも動きます」を狭い幅で隠していた指定が残っていた。2026-12-11、レビューの指摘）
// ほかに、体験版の大きさと倍率（等倍は 1128px）、「試す」の行の上の端と高さを出す。
// スクロールバーの出る窓で測るときは、CDP_SCROLLBARS=1 を付ける（cdp.mjs）。
// 使い方: node figfit.mjs <cdp.mjs> [--live] [名前（site。url.mjs）…] <幅,高さ>…
//   名前を省くと site。--live を付けると、動く画面が重なった形（?still なし）で測る（体験版の説明が、絵の時と動く画面の時で違う）
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const TOP = 250;
const NARROW_TOP = 390;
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
        screenTop: Math.round(rc(sc).top + scrollY),
        capHidden: [...document.querySelectorAll('#demo .cap .st')].filter((e) => !e.checkVisibility({ visibilityProperty: true })).map((e) => e.textContent.trim()),
        screen: Math.round(rc(sc).width) + 'x' + Math.round(rc(sc).height), scale: +(sc.clientWidth / 1128).toFixed(4) };
    })()`);
    const errs = [];
    for (const [k, v] of [['題', r.h1Bottom], ['説明', r.leadBottom], ['入手のボタン', r.btnBottom]]) if (v > r.fold) errs.push(`${k}の下の端 ${v} が 1 画面（${r.fold}）の外`);
    if (W > 800 && !r.tries) errs.push('「試す」の行が出ていない');
    if (r.tries && r.tries.bottom > r.fold) errs.push(`「試す」の行の下の端 ${r.tries.bottom} が 1 画面（${r.fold}）の外`);
    if (r.frame >= 1128 && r.screenTop > TOP) errs.push(`体験版の上の端 ${r.screenTop} が ${TOP}px より下`);
    if (r.frame < 1128 && r.tries && r.screenTop > NARROW_TOP) errs.push(`枠が ${r.frame}px で、体験版の上の端 ${r.screenTop} が ${NARROW_TOP}px より下`);
    if (r.frame >= 1128 && r.h1Lines !== 1) errs.push(`題が ${r.h1Lines} 行`);
    if (r.frame < 1128 && r.btnTop < r.leadBottom) errs.push(`枠が ${r.frame}px なのに、入手のボタンが説明の右にある（縦に積んでいない）`);
    if (r.frame >= 1128 && r.btnTop >= r.leadBottom) errs.push('枠が 1128px なのに、入手のボタンが説明の下にある');
    if (r.frame < 1128 && (r.screenW > r.frame || r.screenLeft < r.frameLeft)) errs.push(`枠が ${r.frame}px なのに、体験版の枠（左 ${r.screenLeft}・幅 ${r.screenW}）が枠からはみ出す`);
    if (r.frame >= 1128 && r.screenW !== r.frame + 2) errs.push(`枠が 1128px なのに、体験版の枠の幅が ${r.screenW}（線を外へ出すと 1130）`);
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
      await p.eval(`document.querySelector('.try[data-op="panel"]').click()`);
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
      if (before.screenTop !== after.screenTop) errs.push(`押すと体験版の上の端が動く（${before.screenTop}→${after.screenTop}）`);
    }
    if (errs.length) bad++;
    console.log(`${errs.length ? 'NG' : 'ok'} ${name}${live ? (on ? '（動く画面）' : '（動く画面が出ない）') : ''} ${s.replace(',', '×')} ${JSON.stringify(r)}${errs.length ? '  ' + errs.join('。') : ''}`);
    await p.close();
  }
} finally { await b.close(); }
process.exit(bad ? 1 : 0);
