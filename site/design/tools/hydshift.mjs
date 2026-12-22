// 部品（Astro の島）を組み立てた時に、下の物が動かないかを、幅ごとに調べる。横に送る枠の案内と棒も見る。どれか 1 つでも合わなければ、終了コード 1。
// 比べる 2 つの形:
//   組み立てる前 … 部品の JS（/assets/*.js）を止めて開いた形。書き出した HTML と CSS と、ページに書いた短い script だけ。遅い端末で、初めに見える形
//   組み立てた後 … ふつうに開き、画面に入った時に組み立てる部品（client:visible）を上から順に画面に通し、組み立てるはずの部品が全部組み立て終わった形
// 章の頭（id のある section と、その中の id のある箱）とフッターの、ページの上からの位置と、ページの高さを比べる。
// きっかけ: 幅 375px で、横に送る絵（.pan）が組み立てられた時に、送る線の場所（30px）を空けていて、下の物が 52px 下がった。
// 目次から「よくある質問」へ飛ぶと、ずれた所で止まった（2026-12-08。目次を押して確かめる使い捨ての道具で見つけた）。
// 初めの版は、同じページの、開いて 1 秒ほど後の位置を「組み立てる前」にしていた。開いた時に組み立てる部品（client:load・client:media）と、
// 開いた時に画面の中にある部品は、その時にはもう組み立てていることがあり、動かしても見えない。待ちも決めた時間だったので、
// ほかの道具と続けて回した時に 1 度だけ落ちた（何が動いたかは残っていない。回し直した 7 回は通った）。それで、JS を止めた形と比べ、組み立て終わるまで待つ。
// 横に送る枠（shadcn/ui の ScrollArea）では、次の 3 つも見る:
//   案内 … 「横に送れます」が、組み立ての前後で同じか（組み立てる前は CSS が出し、後は送れる枠にだけ出す。前だけ出ていれば、送れない枠に「送れます」と書いている）
//   場所 … 組み立てた後、枠の下に空けた場所（線と案内の分の margin-bottom）が、案内に合っているか（出ない枠は 0、出る枠は案内の下の端まで）。
//          2026-12-08、幅 546〜600px の図 3 の手順 2 が、送らないのに下を 30px 空けていて、手順の枠の間がそこだけ広かった（撮った絵を目で見て見つけた）
//   棒   … 送れる枠のつまみが、見えている範囲を示すか（幅は、溝の幅 × 見える幅 ÷ 中の幅。右の端まで送ると、溝の右の端に来る）。
//          2026-12-08 まで、つまみが溝の幅いっぱいに伸びていて、右の端まで送ると、溝の外の「横に送れます」の上へ 86px はみ出した（幅 375px。
//          横の棒で shadcn/ui の flex-col を落としていて、つまみの flex-1 が、Base UI の決めた幅を上書きしていた。撮った絵を目で見て見つけた）
// 使い方: node hydshift.mjs <名前（site。url.mjs）…> [--w 360,375,414,560,600,800,1024,1440]
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const { launch, sleep } = await import(pathToFileURL(path.join(here, 'cdp.mjs')).href);
const { pageUrl } = await import(pathToFileURL(path.join(here, 'url.mjs')).href);
const args = process.argv.slice(2);
const wi = args.indexOf('--w');
const widths = (wi >= 0 ? args[wi + 1] : '360,375,414,560,600,800,1024,1440').split(',').map(Number);
const names = args.filter((a, i) => !a.startsWith('--') && (wi < 0 || i !== wi + 1));
if (!names.length) { console.error('使い方: node hydshift.mjs <名前…> [--w 375,1440]'); process.exit(2); }

// 章の頭の、ページの上からの位置と、ページの高さ
const tops = `(() => {
  const out = { ページの高さ: document.documentElement.scrollHeight };
  for (const e of document.querySelectorAll('section[id], section [id], footer')) {
    if (!e.offsetParent) continue;
    out[e.id || e.tagName.toLowerCase()] = Math.round(e.getBoundingClientRect().top + scrollY);
  }
  return out;
})()`;
// 横に送る枠の案内が出ているかと、枠の下に空けた場所（ページの中の順に）。組み立てる前の CSS は、送れない枠の案内の幅を 0 にして隠すので、
// 幅と高さの両方を見る。need は、出ている案内の下の端までの、枠の下からの高さ（出ていなければ 0）
const hints = `[...document.querySelectorAll('[data-slot="scroll-area-hint"]')].map((e) => {
  const r = e.getBoundingClientRect();
  const root = e.closest('[data-slot="scroll-area"]');
  const shown = r.width > 0 && r.height > 0;
  return { shown, room: Math.round(parseFloat(getComputedStyle(root).marginBottom)), need: shown ? Math.ceil(r.bottom - root.getBoundingClientRect().bottom) : 0 };
})`;
// 組み立てるはずなのに、まだ組み立てていない部品の名前と、ページの中の順番（組み立てると、Astro が ssr の印を外す）。
// 見えない部品（狭い・広い画面の片方で隠した物）と、幅の条件に合わない client:media の部品は、組み立てないので数えない。閉じた節（<details>）の中の部品は、見えないので組み立てない（checkVisibility。2026-12-11）
const unbuilt = `[...document.querySelectorAll('astro-island')].map((isl, i) => [isl, i]).filter(([isl]) => {
  if (!isl.hasAttribute('ssr')) return false;
  if (![...isl.querySelectorAll('*')].some((e) => e.getBoundingClientRect().height > 0 && e.checkVisibility())) return false;
  if (isl.getAttribute('client') !== 'media') return true;
  return matchMedia(JSON.parse(isl.getAttribute('opts')).value).matches;
}).map(([isl, i]) => JSON.parse(isl.getAttribute('opts')).name + '#' + i)`;
// ページの頭で、エラーを書き留める。Astro は、部品の JS を読めない・組み立てで投げた時に console.error に出し、ssr の印を外さない
const catchErrors = `(() => {
  const log = (window.__hydErrors = []);
  const err = console.error;
  console.error = (...a) => { log.push(a.map((x) => (x && x.stack) || String(x)).join(' ')); return err.apply(console, a); };
  addEventListener('error', (e) => log.push('error ' + (e.message || (e.target && (e.target.src || e.target.href)) || '')), true);
  addEventListener('unhandledrejection', (e) => log.push('reject ' + ((e.reason && (e.reason.stack || e.reason.message)) || e.reason)));
})()`;
// 送れる枠（Base UI が data-has-overflow-x を付けた枠）の、棒のつまみ。want は見えている範囲の幅、over は、右の端まで送った時の、
// つまみの右の端の、溝の右の端からの出っ張り。測ったら左の端へ戻す
const thumbs = `(async () => {
  const out = [];
  for (const root of document.querySelectorAll('[data-slot="scroll-area"][data-has-overflow-x]')) {
    const vp = root.querySelector('[data-slot="scroll-area-viewport"]');
    const bar = root.querySelector('[data-slot="scroll-area-scrollbar"]');
    const th = root.querySelector('[data-slot="scroll-area-thumb"]');
    if (!bar || !th || !bar.getBoundingClientRect().width) { out.push({ missing: true }); continue; }
    const want = bar.getBoundingClientRect().width * vp.clientWidth / vp.scrollWidth;
    const width = th.getBoundingClientRect().width;
    vp.scrollLeft = vp.scrollWidth;
    // つまみは、送った後の描き直しで動く。右の端に来るまで（2 秒まで）待ち、来なければ最後に測った所で落とす。
    // 初めは 300ms 待ってから測っていて、15 通りの幅を続けて回した時に 1 度、つまみが動く前に測った（479px。回し直した 3 回は通った）
    let over = 0;
    for (let t = 0; t < 40; t++) {
      await new Promise((r) => setTimeout(r, 50));
      over = th.getBoundingClientRect().right - bar.getBoundingClientRect().right;
      if (Math.abs(over) <= 1) break;
    }
    vp.scrollLeft = 0;
    out.push({ want: Math.round(want), width: Math.round(width), over: Math.round(over) });
  }
  return out;
})()`;

let bad = 0;
const b = await launch();
try {
  for (const name of names) {
    // 畳んだ節（<details>）のあるページは、閉じた形と、全部開いた形（?open）の両方で比べる（節の中の横に送る絵は、開かないと組み立てない。
    // 2026-12-11、細かい説明を畳んだ時）。?open で節を開くのは、ページに書いた script なので、部品の JS を止めた形でも開く
    for (const open of [false, true]) {
    const url = await pageUrl(name, { open });
    const label = name + (open ? '（開く）' : '');
    for (const W of widths) {
      // 組み立てる前
      const p0 = await b.page();
      await p0.size(W, 812, { dpr: 1 });
      await p0.cmd('Network.enable');
      await p0.cmd('Network.setBlockedURLs', { urls: ['*/assets/*.js'] });
      await p0.goto(url, { wait: 900 });
      await p0.eval('document.fonts.ready.then(() => true)');
      await sleep(300);
      const before = await p0.eval(tops);
      const hintsBefore = await p0.eval(hints);
      // JS を止められていなければ、比べる元が違う。結果を出さずに止める
      const early = await p0.eval(`document.querySelectorAll('astro-island:not([ssr])').length`);
      await p0.close();
      if (early) throw new Error(`${label} ${W}px: 部品の JS を止めたのに、${early} 個が組み立てられた（/assets/ の外に JS がある）。比べる元が違うので止める`);

      // 組み立てた後
      const p = await b.page();
      await p.cmd('Page.addScriptToEvaluateOnNewDocument', { source: catchErrors });
      await p.size(W, 812, { dpr: 1 });
      await p.goto(url, { wait: 900 });
      await p.eval('document.fonts.ready.then(() => true)');
      // 画面に入った時に組み立てる部品を、上から順に 1 つずつ画面に通し、組み立て終わるまで（5 秒まで）待ってから次へ送る。
      // astro-island は display: contents で箱が無く、それ自体の scrollIntoView では送られないので、中の、箱のある最初の要素へ送る
      // （狭い・広い画面の片方で隠れた部品は、送らない）
      const n = await p.eval(`document.querySelectorAll('astro-island[client="visible"]').length`);
      for (let i = 0; i < n; i++) {
        const shown = await p.eval(`(() => {
          const isl = document.querySelectorAll('astro-island[client="visible"]')[${i}];
          const box = [...isl.querySelectorAll('*')].find((e) => e.getBoundingClientRect().height > 0 && e.checkVisibility());
          if (box) box.scrollIntoView({ block: 'center', behavior: 'instant' });
          return !!box;
        })()`);
        for (let t = 0; shown && t < 50; t++) {
          if (await p.eval(`!document.querySelectorAll('astro-island[client="visible"]')[${i}].hasAttribute('ssr')`)) break;
          await sleep(100);
        }
      }
      // 上に戻す（画面に貼り付く物（position: sticky）は、送った量で位置が変わる。2026-12-11 に、体験版の sticky は外した）
      await p.eval(`scrollTo({ top: 0, behavior: 'instant' })`);
      // 開いた時に組み立てる部品（client:load・client:media）も含めて、組み立て終わるまで待つ（5 秒まで）
      let left = await p.eval(unbuilt);
      for (let t = 0; t < 50 && left.length; t++) {
        await sleep(100);
        left = await p.eval(unbuilt);
      }
      // 組み立てた後に、大きさを測ってから印を付ける部品がある（ScrollArea の data-has-overflow-x）ので、少し置いてから測る
      await sleep(500);
      const after = await p.eval(tops);
      const hintsAfter = await p.eval(hints);
      const errors = await p.eval('window.__hydErrors');
      const thumbsAfter = await p.eval(thumbs);
      await p.close();

      const moved = Object.keys(before).filter((k) => k in after && Math.abs(after[k] - before[k]) > 1).map((k) => `${k} ${before[k]}→${after[k]}`);
      const say = (v) => (v ? '出る' : '出ない');
      const hintDiff = hintsBefore.map((h, i) => (h.shown === hintsAfter[i].shown ? null : `案内 ${i + 1} が ${say(h.shown)}→${say(hintsAfter[i].shown)}`)).filter(Boolean);
      // 空けた場所は、組み立てた後だけ見る（前と後で違えば、下の章が動くので、上の「動いた」で落ちる）
      const roomBad = hintsAfter.map((h, i) => {
        if (h.shown) return h.room < h.need ? `案内 ${i + 1} は下に ${h.need}px 要るのに ${h.room}px` : null;
        return h.room > 0 ? `案内 ${i + 1} が出ないのに下を ${h.room}px 空けている` : null;
      }).filter(Boolean);
      const thumbBad = thumbsAfter.map((t, i) => {
        if (t.missing) return `送れる枠 ${i + 1} に棒が出ていない`;
        const say2 = [];
        if (Math.abs(t.width - t.want) > 2) say2.push(`つまみの幅が ${t.width}px（見えている範囲なら ${t.want}px）`);
        if (Math.abs(t.over) > 1) say2.push(`右の端まで送ると、つまみが溝の右の端から ${Math.abs(t.over)}px ${t.over > 0 ? '出る' : '届かない'}`);
        return say2.length ? `送れる枠 ${i + 1} の${say2.join('・')}` : null;
      }).filter(Boolean);
      const ng = moved.length || left.length || hintDiff.length || roomBad.length || thumbBad.length;
      if (ng) bad++;
      console.log(`${ng ? 'NG' : 'ok'} ${label} ${W}px  画面に入ると組み立てる部品 ${n} 個  送れる案内 ${hintsAfter.filter((h) => h.shown).length} 個` +
        (left.length ? `  組み立て終わらない: ${left.join('、')}` : '') + (moved.length ? '  動いた: ' + moved.join('、') : '') +
        [...hintDiff, ...roomBad, ...thumbBad].map((s) => '  ' + s).join(''));
      // 落ちた時は、ページの出したエラーも出す（何で組み立てられなかったかの手がかり）
      if (ng) for (const e of errors) console.log('    ページのエラー: ' + e.split('\n').slice(0, 3).join(' / '));
    }
    }
  }
} finally { await b.close(); }
console.log(bad ? `組み立てで下の物が動いた・送る枠の案内や棒が合わない幅: ${bad} 通り` : '組み立てで動いた物も、送る枠の案内と棒の食い違いも、ありません');
process.exit(bad ? 1 : 0);
