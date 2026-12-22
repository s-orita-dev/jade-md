// 「コマンドプロンプトと Jade」の節（src/components/CmdPair.tsx）を確かめる。1 つでも外れれば、終了コード 1。
// 見る物（2026-12-12、左のコマンドプロンプトで 1 行足すたびに、右の Jade がその行を見た目で出す節を足した時に足した）:
//   終わり       … 動きの無い形（?still）で、左に全部のコマンドと出る字（src/data/cmd.ts の台本どおり）が見え、右は最後の絵（cmd-3）だけが見える
//   減らす       … prefers-reduced-motion: reduce では、節を画面に入れて 3 秒たっても、初めから終わりの形のまま（字が隠れない・絵が替わらない）
//   動き         … 動かす形で、節を画面に入れる前は、左は初めのプロンプトだけ・右は初めの絵（cmd-0）。節を画面に入れると、
//                  途中で右の絵が cmd-1・cmd-2 と順に替わり、40 秒のうちに「終わり」と同じ形になる。
//                  替わる時は、その行の echo を打ち終えて Enter を押した後（左に、その echo の行が見えている）
//   高さ         … 動いている間、節の高さが変わらない（下の節が動かない）
//   低い・狭い   … 812×375（節の高さが画面の高さの 2 倍を超える）と 375×812 でも、節を画面に入れると、40 秒のうちに終わりの形になる
// 使い方: node cmdpair.mjs <cdp.mjs> [名前（site。url.mjs）] [見る物の名前…（終わり・減らす・動き・高さ・低い・狭い。省くと全部）]
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, name = 'site', ...only] = process.argv.slice(2);
if (!cdp) { console.error('使い方: node cmdpair.mjs <cdp.mjs> [名前] [見る物…]'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);
const want = (k) => !only.length || only.includes(k);

// 左の見えている字（隠した字は除く）、右の見えている絵の名前、節の高さ
const STATE = `(() => {
  const vis = (e) => e.checkVisibility({ visibilityProperty: true });
  const out = document.querySelector('.cmdpair .cmdout');
  const walk = (n) => n.nodeType === 3 ? (vis(n.parentElement) ? n.data : '') : n.classList && n.classList.contains('row') && !vis(n) ? '' : [...n.childNodes].map(walk).join('') + (n.classList && n.classList.contains('row') ? '\\n' : '');
  const shots = [...document.querySelectorAll('.cmdpair .cmdjade img')].filter(vis).map((i) => (i.currentSrc || i.src).replace(/.*\\//, '').replace(/(-light)?\\.png.*/, ''));
  return { text: out ? walk(out).replace(/[ \\u00a0]+\\n/g, '\\n').trimEnd() : '', shots: shots.join(','), h: Math.round(document.querySelector('#cmd').getBoundingClientRect().height) };
})()`;

const b = await launch();
let bad = 0;
const report = (ok, label, detail) => { if (!ok) bad++; console.log(`${ok ? 'ok  ' : 'NG  '}${label}${detail ? '  ' + detail : ''}`); };

async function open({ still = false, reduce = false, w = 1440, h = 900 } = {}) {
  const p = await b.page();
  await p.size(w, h, { dpr: 1 });
  if (reduce) await p.media({ 'prefers-reduced-motion': 'reduce' });
  await p.goto(await pageUrl(name, { still }), { wait: 2500 });
  return p;
}
const intoView = (p) => p.eval(`document.querySelector('#cmd').scrollIntoView({ block: 'center', behavior: 'instant' })`);

// 台本から、終わりの形の字を作る（ページの台本と別に書くと、台本の替わりに付いて行けないので、ページの HTML を初めの正しい形とはしない。
// 字は src/data/cmd.ts の書き方をここで写す: プロンプト・コマンド・出る行・空の行、最後にプロンプト）
const fs = await import('node:fs');
const [FILE, ARG, PAGE] = name === 'en' ? ['Work log.md', '"Work log.md"', 'Active code page: 65001'] : ['作業メモ.md', '作業メモ.md', '現在のコード ページ: 65001'];
const memo = fs.readFileSync(new URL(`../../shots-src/cmd/${FILE}`, import.meta.url), 'utf8').split(/\r?\n/).filter((l) => l !== '');
const P = 'D:\\Vault>';
const steps = [
  ['chcp 65001', [PAGE]],
  [`type ${ARG}`, [memo[0]]],
  ...memo.slice(1).map((l) => [`echo ${l}>> ${ARG}`, []]),
  [`type ${ARG}`, memo],
];
const END = [...steps.flatMap(([c, o]) => [P + c, ...o, '']), P].join('\n');
const last = (s) => s.text.split('\n').filter(Boolean).at(-1) || '';

try {
  let endH = 0;
  if (want('終わり')) {
    const p = await open({ still: true });
    await intoView(p);
    const s = await p.eval(STATE);
    endH = s.h;
    report(s.text === END && s.shots === 'cmd-3', '終わり', s.text === END ? `絵 ${s.shots || '無し'}` : `左の字が台本と違う:\n${s.text}\n--- 台本 ---\n${END}`);
    await p.close();
  }
  if (want('減らす')) {
    const p = await open({ reduce: true });
    await intoView(p);
    await sleep(3000);
    const s = await p.eval(STATE);
    report(s.text === END && s.shots === 'cmd-3', '動きを減らす', s.text === END ? `絵 ${s.shots || '無し'}` : `終わりの形でない（左の最後の行「${last(s)}」）`);
    await p.close();
  }
  if (want('動き') || want('高さ')) {
    const p = await open();
    const s0 = await p.eval(STATE);
    const before = s0.text === P && s0.shots === 'cmd-0';
    if (want('動き')) report(before, '動き（画面に入れる前）', before ? '' : `左「${s0.text.replace(/\n/g, '⏎')}」、絵 ${s0.shots}`);
    await intoView(p);
    const seen = [];
    const heights = new Set();
    let order = '';
    let s = s0;
    for (let t = 0; t < 40000; t += 100) {
      s = await p.eval(STATE);
      heights.add(s.h);
      if (seen.at(-1) !== s.shots) {
        seen.push(s.shots);
        // 絵が替わった時、左に見えている最後の行（その行を足した echo のはず）
        const n = +s.shots.replace('cmd-', '');
        if (n > 0 && !last(s).startsWith(`${P}echo ${memo[n]}>>`)) order += `cmd-${n} の時の左の最後の行「${last(s)}」。`;
      }
      if (s.text === END && s.shots === 'cmd-3') break;
      await sleep(100);
    }
    if (want('動き')) {
      const ok = s.text === END && seen.join(' ') === 'cmd-0 cmd-1 cmd-2 cmd-3' && !order;
      report(ok, '動き', `絵の順 ${seen.join(' → ')}。${order}${s.text === END ? '終わりの形になった' : `40 秒で終わらない（左の最後の行「${last(s)}」）`}`);
    }
    if (want('高さ')) report(heights.size === 1 && (!endH || heights.has(endH)), '高さ', `動く間の節の高さ ${[...heights].join('・')} px${endH ? `、終わりの形 ${endH} px` : ''}`);
    await p.close();
  }
  // 低い画面（横向きのスマホ。幅 980px 未満で窓が縦に積まれ、節の高さが画面の高さの 2 倍を超える）と、狭い画面（縦向きのスマホ）でも、
  // 節を画面に入れると動き出し、40 秒のうちに終わりの形になる（2026-12-12 のレビュー。節の半分が画面に入るのを待っていて、低い画面では
  // 動き出さず、字が隠れたまま・絵は cmd-0 のままだった）
  for (const [key, w, h] of [['低い', 812, 375], ['狭い', 375, 812]]) {
    if (!want(key)) continue;
    const p = await open({ w, h });
    await intoView(p);
    let s = await p.eval(STATE);
    for (let t = 0; t < 40000 && !(s.text === END && s.shots === 'cmd-3'); t += 200) { await sleep(200); s = await p.eval(STATE); }
    report(s.text === END && s.shots === 'cmd-3', `${key}画面（${w}×${h}）`, `節の高さ ${s.h} px。${s.text === END && s.shots === 'cmd-3' ? '終わりの形になった' : `40 秒で終わらない（絵 ${s.shots}・左の最後の行「${last(s)}」）`}`);
    await p.close();
  }
} finally {
  await b.close();
}
if (bad) { console.error(`コマンドプロンプトと Jade の節の確かめで落ちた: ${bad} 件`); process.exit(1); }
