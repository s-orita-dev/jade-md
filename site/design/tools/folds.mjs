// 畳んだ節（<details class="fold">）の開き方を確かめる。1 つでも外れれば、終了コード 1。2026-12-11、細かい説明を畳んだ時に足した。
// 見る物（幅 1440×900 と 375×812）:
//   初め     … 節は全部閉じている。「画面の見方」（#guide）は、どの幅でも出ていて、畳む節の先頭にある（2026-12-11 の直しの 1 回目で、
//              「試す」の説明の段落を無くしたので、幅 801px 以上でも出すようにした）。
//              summary の高さが 56px（幅 800px 以下は 48px）以上。「試す」の行は、幅 801px 以上で出ていて、800px 以下で出ていない
//   ?open    … 節が全部開く
//   リンク   … 注の「zip 版と入れ方」（#get）を押すと、#get が開き、画面の上の方（上から 1/3 まで）に送られる。
//              「画面の見方」の中の「変数付きコピー」（#vars）を押すと、#vars が開き、画面の上の方に送られる
//   #id      … 住所に #vars を付けて開くと、#vars が開き、画面の上の方に送られる（ほかの節は閉じたまま）
//   後から   … 読み込んだ後に住所の #id を替えると（hashchange）、その節が開いて送られる。戻る（history.back）で前の #id に
//              戻った時も、閉じていたその節が開く
//   無い id  … 住所に、無い id（#nope）を付けても、どの節も開かず、ページの誤りも出ない
//   壊れた住所 … 住所に、壊れた %（#%E3）を付けて開いた時・読み込んだ後に替えた時・そのリンクを押した時に、ページの誤り
//              （例外とコンソールの error）が出ない（decodeURIComponent が URIError を投げていた。レビューの指摘）
// 送られた場所は、止まるまで（100ms ごとに読んで、3 回同じ）待って読む。5 秒で止まらなければ、そのときの場所で見る
// （html の scroll-behavior が smooth なので、送っている途中で読まない）。
// 使い方: node folds.mjs <名前（site。url.mjs）…>
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const { launch, sleep } = await import(pathToFileURL(path.join(here, 'cdp.mjs')).href);
const { pageUrl } = await import(pathToFileURL(path.join(here, 'url.mjs')).href);
const names = process.argv.slice(2);
if (!names.length) { console.error('使い方: node folds.mjs <名前…>'); process.exit(2); }

// 節ごとの、開いているか・出ているか・summary の高さと、id の要素の画面の中の上の端
const state = (id) => `(() => {
  const f = [...document.querySelectorAll('details.fold')].map((d) => ({ id: d.id, open: d.open, shown: d.checkVisibility(), h: Math.round(d.querySelector('summary').getBoundingClientRect().height) }));
  const t = ${JSON.stringify(id)} && document.getElementById(${JSON.stringify(id)});
  const tr = document.querySelector('.tries');
  return { f, top: t ? Math.round(t.getBoundingClientRect().top) : null, vh: innerHeight, tries: !!(tr && tr.checkVisibility()) };
})()`;
const SETTLE_MS = 5000;
/** 送り終わるまで待つ（scrollY が 100ms ごとに 3 回同じになるまで。SETTLE_MS まで） */
async function settle(p) {
  let last = null, same = 0;
  for (const end = Date.now() + SETTLE_MS; Date.now() < end; ) {
    await sleep(100);
    const y = await p.eval('scrollY');
    same = y === last ? same + 1 : 0;
    last = y;
    if (same >= 3) return true;
  }
  return false;
}
const openIds = (s) => s.f.filter((x) => x.open).map((x) => x.id);

let bad = 0;
const b = await launch();
try {
  for (const name of names) {
    for (const [W, H, mobile] of [[1440, 900, false], [375, 812, true]]) {
      const errs = [];
      const min = mobile ? 48 : 56;
      // ページの誤り（例外と、コンソールの error）を、ページごとに集める
      const open = async (url) => {
        const p = await b.page();
        p.errors = [];
        p.on('Runtime.exceptionThrown', (e) => p.errors.push(e.exceptionDetails.exception?.description || e.exceptionDetails.text));
        p.on('Runtime.consoleAPICalled', (e) => { if (e.type === 'error') p.errors.push(e.args.map((a) => a.value ?? a.description).join(' ')); });
        await p.size(W, H, { dpr: 1, mobile });
        await p.goto(url, { wait: 900 });
        await p.eval('document.fonts.ready.then(() => true)');
        return p;
      };
      const noErrors = (p, what) => { if (p.errors.length) errs.push(`${what}でページの誤り: ${p.errors.join(' / ').slice(0, 300)}`); };
      const base = await pageUrl(name);
      const withHash = (h) => base.replace(/(\?[^#]*)?$/, (q) => (q || '') + h);
      const near = (s, what) => { if (s.top === null || s.top < -2 || s.top > s.vh / 3) errs.push(`${what}の上の端が ${s.top}`); };

      // 初め
      let p = await open(base);
      let s = await p.eval(state(null));
      if (!s.f.length) errs.push('畳んだ節が無い');
      for (const x of s.f) {
        if (x.open) errs.push(`初めから ${x.id} が開いている`);
        if (x.shown && x.h < min) errs.push(`${x.id} の summary が ${x.h}px（${min}px 以上）`);
      }
      const guide = s.f.find((x) => x.id === 'guide');
      if (!guide) errs.push('「画面の見方」（#guide）が無い');
      else if (!guide.shown) errs.push(`幅 ${W}px で「画面の見方」が出ていない`);
      else if (s.f[0].id !== 'guide') errs.push(`「画面の見方」が畳む節の先頭でない（先頭は ${s.f[0].id}）`);
      if (s.tries !== W > 800) errs.push(`幅 ${W}px で「試す」の行が${s.tries ? '出ている' : '出ていない'}`);

      // リンク: 注の「zip 版と入れ方」
      await p.eval(`document.querySelector('.meta a[href="#get"]').click()`);
      await settle(p);
      s = await p.eval(state('get'));
      if (!s.f.find((x) => x.id === 'get').open) errs.push('「zip 版と入れ方」を押しても、#get が開かない');
      near(s, '「zip 版と入れ方」を押した後の #get');

      // 後から: 住所の #id を替える・戻る。#faq を開いてから閉じ、#speed へ替えてから戻ると、#faq がまた開く
      await p.eval(`location.hash = '#faq'`);
      await settle(p);
      s = await p.eval(state('faq'));
      if (!s.f.find((x) => x.id === 'faq').open) errs.push('読み込んだ後に住所を #faq に替えても、#faq が開かない');
      near(s, '住所を #faq に替えた後の #faq');
      await p.eval(`document.getElementById('faq').open = false; location.hash = '#speed'`);
      await settle(p);
      await p.eval(`history.back()`);
      await settle(p);
      s = await p.eval(state('faq'));
      if (!s.f.find((x) => x.id === 'faq').open) errs.push('#speed から戻っても、#faq が開かない');
      near(s, '戻った後の #faq');

      // 無い id: どの節の開き方も変わらない
      const before = openIds(s).join(',');
      await p.eval(`location.hash = '#nope'`);
      await settle(p);
      s = await p.eval(state(null));
      if (openIds(s).join(',') !== before) errs.push(`無い id（#nope）で、開いた節が替わった（${before} → ${openIds(s).join(',')}）`);
      noErrors(p, '#get のリンク・住所の替え・無い id');

      // 壊れた住所: 読み込んだ後に替える、そのリンクを押す
      await p.eval(`location.hash = '#%E3'`);
      await settle(p);
      await p.eval(`(() => { const a = document.createElement('a'); a.href = '#%E3'; a.textContent = 'x'; document.body.append(a); a.click(); a.remove(); })()`);
      await settle(p);
      noErrors(p, '壊れた住所（#%E3）へ替えた時・そのリンクを押した時');
      await p.close();

      // リンク: 「画面の見方」の中の「変数付きコピー」
      p = await open(base);
      await p.eval(`document.getElementById('guide').open = true; document.querySelector('#guide a[href="#vars"]').click()`);
      await settle(p);
      s = await p.eval(state('vars'));
      if (!s.f.find((x) => x.id === 'vars').open) errs.push('「画面の見方」の「変数付きコピー」を押しても、#vars が開かない');
      near(s, '「画面の見方」の「変数付きコピー」を押した後の #vars');
      noErrors(p, '「画面の見方」の「変数付きコピー」');
      await p.close();

      // #id
      p = await open(withHash('#vars'));
      await settle(p);
      s = await p.eval(state('vars'));
      const others = s.f.filter((x) => x.id !== 'vars' && x.open).map((x) => x.id);
      if (!s.f.find((x) => x.id === 'vars').open) errs.push('#vars を付けて開いても、#vars が開かない');
      if (others.length) errs.push(`#vars を付けて開くと、ほかの節（${others.join('・')}）も開く`);
      near(s, '#vars を付けて開いた後の #vars');
      await p.close();

      // 壊れた住所を付けて開く
      p = await open(withHash('#%E3'));
      await settle(p);
      s = await p.eval(state(null));
      if (openIds(s).length) errs.push(`#%E3 を付けて開くと、節（${openIds(s).join('・')}）が開く`);
      noErrors(p, '壊れた住所（#%E3）を付けて開いた時');
      await p.close();

      // ?open
      p = await open(await pageUrl(name, { open: true }));
      s = await p.eval(state(null));
      const shut = s.f.filter((x) => !x.open).map((x) => x.id);
      if (shut.length) errs.push(`?open で開かない節: ${shut.join('・')}`);
      await p.close();

      if (errs.length) bad++;
      console.log(`${errs.length ? 'NG' : 'ok'} ${name} ${W}px  節 ${s.f.length} 個` + (errs.length ? '\n   ' + errs.join('\n   ') : ''));
    }
  }
} finally { await b.close(); }
console.log(bad ? `畳んだ節の開き方で落ちた幅: ${bad}` : '畳んだ節は、初め閉じていて、リンク・#id・住所の替え・?open で開き、無い id・壊れた住所でも誤りが出ません');
process.exit(bad ? 1 : 0);
