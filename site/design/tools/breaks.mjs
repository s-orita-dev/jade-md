// 下絵の文の「行の折れ方」を調べる。語の途中で行が分かれている所を、幅ごとに拾って出す。1 件でもあれば、終了コード 1。
// 審査のたびに「メモアプリで／す。」「見た／目」「データベー／ス」のような折れ方を指摘されたので、目で探すのをやめて道具にした（2026-12-08）。
// 使い方: node breaks.mjs <名前（a・b・c・site。url.mjs）…> [--w 375,390,878,1440] [--live]
//   --live: 動く画面を重ねた形（?still なし）で見る。体験版の説明は、動く画面の時だけの文がある（2026-12-08、Tab の抜け方の案内を
//   足した時。?still の形だけでは、その文の折れ方を見られなかった）
// 拾う物:
//   カタカナ … カタカナの語の途中（「データベー／ス」）
//   漢字     … 漢字の続きの途中（「箇条／書き」）
//   英数     … 英数字の語の途中（長い語を途中で折ってよい指定の所は、その語が 1 行に入るときだけ拾う。「{{use／r}}」）
//   名前     … ファイルの名前や、キーの組み合わせの途中（空白の無い、英数字と「-」「_」「.」「+」の続き。「Jade-Setup-／2.8.0.exe」「Ctrl+／Shift」。
//               A 案の入手の表で、幅 761〜1030px のときに折れていた。アプリの画面の欄で、目で見て見つけた。2026-12-08）
//   語       … 下の WORDS にある語の途中（「見た／目」。文節で折る仕組みが、1 語を 2 つに分けることがある）
//   行頭     … 次の行が、1 字と句読点だけで始まる（「…で／す。」「…）／で、」）
//   単位     … 数と単位の間（「53.6／MB」。間に空白があっても拾う。A 案「カタログ」の幅 375px で見つけた。2026-12-08）
//   助詞     … 英数字の語の後の空白で折れて、次の行が助詞で始まる（「Jade／での見た目」。本番のページの幅 1440px の右の細い列で、
//               初見の審査役が見つけた。2026-12-08）
//   名前の組 … 空白を挟んで 1 つになる名前の途中（「Windows／11」「MIT／ライセンス」。下の NAMES。空白で折れるので、ほかの検査では
//               拾えなかった。本番のページの幅 375px・1440px の等倍の画像を目で見て見つけた。2026-12-08）
//   残り     … 段落の最後の行が、1 字だけ（「探す」のような 2 字の語が残るのは、正しい折れ方）
//   はみ出し … 字が、自分の段落の箱から横に出ている（折らない指定の語が、列より長い）
// 撮った絵の中の字（アプリの画面）は、見ない。
// 畳んだ節（<details>）は、全部開いた形（?open）で見る。閉じた形の字（summary と最初の節）は、開いた形にも同じ幅・同じ組み方で
// 出ているので、開いた形だけで両方を見たことになる（2026-12-11、細かい説明を畳んだ時）。
// B 案の端末の窓（.tout）と、元の文字の欄（.code）も見る。5・6 回目の審査で「{{use／r}}」「[[デプ／ロイの流れ]]」「古いバッ／クアップ」を
// 続けて指摘された。前は「本物の端末は、字の数で折る」として、この道具の外に置いていた（2026-12-08）。
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const { launch, sleep } = await import(pathToFileURL(path.join(here, 'cdp.mjs')).href);
const { pageUrl } = await import(pathToFileURL(path.join(here, 'url.mjs')).href);
const args = process.argv.slice(2);
const wi = args.indexOf('--w');
const widths = (wi >= 0 ? args[wi + 1] : '360,375,390,414,768,878,1024,1280,1440,1920').split(',').map(Number);
const live = args.includes('--live');
const names = args.filter((a, i) => !a.startsWith('--') && (wi < 0 || i !== wi + 1));
if (!names.length) { console.error('使い方: node breaks.mjs <名前…> [--w 375,1440] [--live]'); process.exit(2); }
// 動く画面の箱（[data-live]）が、どれも落ち着いたか: 部品を組み立て終え、動く画面が重なったか、読み込まない幅（iframe が無い）か
const liveSettled = `[...document.querySelectorAll('[data-live]')].every((b) => { const i = b.closest('astro-island'); return (!i || !i.hasAttribute('ssr')) && (b.classList.contains('is-live') || !b.querySelector('iframe')); })`;

// 途中で分けない語。文節で折る仕組み（word-break: auto-phrase）が分けた実例と、分けられやすい形（漢字・かな・漢字）の語
// 「その場」は、本番のページの幅 375px で「その／場で」と折れていた（2026-12-08）
const WORDS = ['見た目', 'その場', '箇条書き', '書き留め', '絞り込', '取り込', '貼り付け', '呼び出', '振り返り', '切り替え', '入れ方', '入れた後', '見出し', '手引き', '値を', '思いつい', '書いた', '開いた', 'として', '使えます', 'できます', 'なります', 'あります', 'ください', 'ません', 'でした', 'ですか', 'ますか'];

// 空白を挟んで 1 つになる名前（ページの文に出てくる物）。空白の数が違っても拾う
const NAMES = ['Windows 11', 'MIT ライセンス', 'VS Code', 'Stone Dark'];

const probe = `(() => {
  const WORDS = ${JSON.stringify(WORDS)};
  const NAMES = ${JSON.stringify(NAMES.map((n) => n.split(' ').join(' +')))};
  const kata = (c) => /[\\u30a1-\\u30fa\\u30fc]/.test(c);
  const kanji = (c) => /[\\u4e00-\\u9fff\\u3005]/.test(c);
  const alnum = (c) => /[A-Za-z0-9]/.test(c);
  const namech = (c) => /[A-Za-z0-9_.+-]/.test(c);
  const punct = (c) => /[。、．，！？」』）)]/.test(c);
  // pre も見る（C 案の「コピーされた文字」。「名前」の検査を足したときに、見る物の一覧から漏れていたのに気づいた。2026-12-08）
  const blocks = [...document.querySelectorAll('p, dd, dt, li, h1, h2, h3, figcaption, th, td, summary, .btn, button, label, caption, pre, .tout .ln, .tout .ln0, .code .l')];
  const seen = new Set();
  const out = [];
  for (const el of blocks) {
    if (!el.offsetParent && getComputedStyle(el).position !== 'fixed') continue;        // 出ていない物
    if (blocks.some((o) => o !== el && el.contains(o) && o.offsetParent)) continue;      // 中に別の段落を持つ物は、中の方で見る
    // 字を 1 つずつ並べる（出ていない字と、絵の説明は入れない）
    const chars = [];
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    // 1 行ずつ別の箱（display: block。題の 2 行・コマンドの出力）の境は、語の途中の改行ではないので、空白と同じに数える（英語のページで拾った。2026-12-22）
    const lineBox = (e) => { while (e !== el && getComputedStyle(e).display.startsWith('inline')) e = e.parentElement; return e; };
    let lastBox = null;
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const pe = n.parentElement;
      const cs = getComputedStyle(pe);
      if (cs.display === 'none' || cs.visibility === 'hidden') continue;
      if (cs.writingMode !== 'horizontal-tb') continue;                                 // 縦書きの札は、1 字ずつ行が変わるのが正しい
      // 段落の行の外に置いた札（position: absolute・fixed。元の文字の枠の左の線に載せた番号 .code .cn など）は、行に入らないので
      // 見ない。本番のページで、行の頭の番号を「はみ出し」として 6 件拾っていた（2026-12-08）
      let aside = false;
      for (let e = pe; e && e !== el; e = e.parentElement) { const ps = getComputedStyle(e).position; if (ps === 'absolute' || ps === 'fixed') { aside = true; break; } }
      if (aside) continue;
      const inBox = lineBox(pe);
      if (lastBox && inBox !== lastBox) chars.push({ ch: ' ', sp: true });
      lastBox = inBox;
      const anywhere = cs.wordBreak === 'break-all' || cs.lineBreak === 'anywhere' || cs.overflowWrap === 'anywhere';
      const r = document.createRange();
      for (let i = 0; i < n.nodeValue.length; i++) {
        const ch = n.nodeValue[i];
        if (/\\s/.test(ch)) { chars.push({ ch: ' ', sp: true }); continue; }
        r.setStart(n, i); r.setEnd(n, i + 1);
        const b = r.getBoundingClientRect();
        if (!b.width && !b.height) continue;
        chars.push({ ch, top: b.top, bottom: b.bottom, left: b.left, right: b.right, h: b.height, anywhere });
      }
    }
    const vis = chars.filter((c) => !c.sp);
    if (vis.length < 2) continue;
    const text = chars.map((c) => c.ch).join('');
    // 字が、段落の箱から横に出ている（1px までは、端数として見ない）
    const box = el.getBoundingClientRect();
    const over = chars.findIndex((c) => !c.sp && (c.right > box.right + 1 || c.left < box.left - 1));
    if (over >= 0) out.push({ kinds: ['はみ出し'], at: text.slice(Math.max(0, over - 12), over + 4).trim() + '（' + Math.round(Math.max(chars[over].right - box.right, box.left - chars[over].left)) + 'px〜）' });
    const idx = []; chars.forEach((c, i) => { if (!c.sp) idx.push(i); });
    let lineStart = 0, lines = 1;
    for (let k = 1; k < vis.length; k++) {
      const p = vis[k - 1], c = vis[k];
      // 次の行に移った: 上の端が、前の字の高さの半分より下
      if (!(c.top > p.top + p.h * 0.5 && c.left < p.left + 4)) continue;
      lines++;
      const at = idx[k];
      const before = text.slice(Math.max(0, at - 7), at).replace(/\\s+$/, ''), after = text.slice(at, at + 7);
      const spaced = idx[k] - idx[k - 1] > 1;   // 間に空白がある（語の切れ目）
      const kinds = [];
      // 数と単位の間（間に空白があっても、1 つの値）
      if (/[0-9]/.test(p.ch) && /^(MB|GB|KB|ms|px|万|件|回|円|行|字|個|枚|日|分|秒|倍|％|%)/.test(text.slice(at))) kinds.push('単位');
      // 英数字の語と、後ろの助詞の間の空白で折れる（助詞が行の頭に来る）
      if (spaced && alnum(p.ch) && /^(での|では|でも|には|とは|から|まで|より|の|を|に|は|が|と|も|へ|や|で)/.test(text.slice(at))) kinds.push('助詞');
      // 空白を挟んで 1 つになる名前の途中
      for (const src of NAMES) {
        const re = new RegExp(src, 'g');
        for (let m = re.exec(text); m; m = re.exec(text)) if (at > m.index && at < m.index + m[0].length) kinds.push('名前の組「' + m[0] + '」');
      }
      if (!spaced) {
        if (kata(p.ch) && kata(c.ch)) kinds.push('カタカナ');
        if (kanji(p.ch) && kanji(c.ch)) kinds.push('漢字');
        if (namech(p.ch) && namech(c.ch)) {
          // 長い語を途中で折ってよい所（overflow-wrap: anywhere など）では、その語が 1 行に入るのに折れているときだけ拾う
          let fits = true;
          if (c.anywhere) {
            let s = at, e = at;
            while (s > 0 && !chars[s - 1].sp) s--;
            while (e < chars.length - 1 && !chars[e + 1].sp) e++;
            let wsum = 0;
            for (let q = s; q <= e; q++) wsum += chars[q].right - chars[q].left;
            const cs = getComputedStyle(el);
            fits = wsum <= box.width - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) + 0.5;
          }
          // 英数字どうしの間は「英数」、「-」「_」「.」「+」を挟む所は「名前」
          if (fits) kinds.push(alnum(p.ch) && alnum(c.ch) ? '英数' : '名前');
        }
        for (const wd of WORDS) {
          for (let s = text.indexOf(wd); s >= 0; s = text.indexOf(wd, s + 1)) if (at > s && at < s + wd.length) kinds.push('語「' + wd + '」');
        }
        // 次の行が、1 字と句読点で始まる（「画面、」「あり、」のような 2 字の語は、行の頭に来てよい）
        const rest = text.slice(at);
        const m = rest.match(/^[^。、！？\\s][。、！？]/);
        if (m && !c.anywhere) kinds.push('行頭');
      }
      if (kinds.length) out.push({ kinds, at: before + '／' + after });
      lineStart = k;
    }
    // 最後の行が 1 字（句読点は数えない）
    if (lines > 1) {
      const tail = vis.slice(lineStart).filter((c) => !punct(c.ch));
      if (tail.length <= 1 && !vis[lineStart].anywhere) out.push({ kinds: ['残り'], at: '…' + text.slice(Math.max(0, idx[lineStart] - 6)).trim() });
    }
  }
  // 同じ文が 2 か所にあれば、1 つにまとめる
  return out.filter((o) => { const k = o.kinds.join() + o.at; if (seen.has(k)) return false; seen.add(k); return true; });
})()`;

const b = await launch();
let bad = 0;
try {
  for (const n of names) {
    for (const W of widths) {
      const p = await b.page();
      await p.size(W, 900, { dpr: 1, mobile: W < 500 });
      await p.goto(await pageUrl(n, { still: !live, open: true }), { wait: 700 });
      // 動く画面が重なるまで待つ（20 秒まで）
      for (let i = 0; live && i < 100 && !(await p.eval(liveSettled)); i++) await sleep(200);
      await p.eval('document.fonts.ready.then(() => true)');
      await sleep(250);
      const r = await p.eval(probe);
      await p.close();
      if (!r.length) { console.log(`ok ${n} ${W}px`); continue; }
      bad += r.length;
      for (const o of r) console.log(`NG ${n} ${W}px [${o.kinds.join('・')}] ${o.at}`);
    }
  }
} finally { await b.close(); }
console.log(bad ? `語の途中で折れている所: ${bad} 件` : '語の途中で折れている所は、ありません');
process.exit(bad ? 1 : 0);
