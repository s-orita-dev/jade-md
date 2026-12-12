// 下絵を、幅 1440px と 375px で撮り、機械で見られる決まりを確かめる。手元のサーバー（node site/serve.mjs。4173）が要る。
// 使い方: node site/design/tools/shots.mjs [a b c now site …] [--live] [--seg]   now は、前のページ（比べる用）。site は、本番のページ（Astro の site/dist。
//   先に node site/build.mjs。サーバーは要らない。url.mjs が dist を返す）
//   名前を省くと a・b・c を撮る。--live を付けると、実物の画面を重ねた状態（<名前>-1440-live.png）も撮る。
//   --seg を付けると、幅 1440 のページを 1 画面ずつ等倍で撮る（<名前>-1440-s<番号>.png。細かい所を見るため）。
// 出す物（site/design/shots/）:
//   <名前>-1440.png        幅 1440 の最初の 1 画面
//   <名前>-1440-sheet.png  幅 1440 のページ全体（半分に縮めて、1500px ごとに横へ並べた物）
//   <名前>-375.png         幅 375 の最初の 1 画面（倍率 2）
//   <名前>-375-sheet.png   幅 375 のページ全体（1500px ごとに横へ並べた物）
//   <名前>-hover-<番号>.png マウスを載せた部品の周り（倍率 2）。<名前>-focus.png は Tab を 3 回押した後
//   checks.json            はみ出し・押す所の高さ・書体・グラデーション・斜体・ぼかした影の一覧
//   畳んだ節（<details>）のあるページは、全部開いた形（?open）でも、同じ物を <名前>-open-… に撮って確かめる（落ちる条件も同じ）。
//   ホバーは、開いた形で撮る
// 落ちる条件: 横のはみ出しがある、Inter を使っている、斜体がある、後から読む絵（loading="lazy"）を読んだ後にページの高さが変わる
//   （絵の箱の大きさが、絵を読むまで決まっていない。読んだ後に、下の中身が動く。2026-12-08、A 案の図 2・図 3 で 874px 動いていた）、
//   幅 480px 以下で字の欄が狭い（幅 180px 未満の欄に、16 字以上の文が 4 行以上に折れる。広い幅用の 2 列の決まりが、狭い幅に残ったときに出る。
//   2026-12-08、C 案で文と手順が 150px ずつの 2 列になった）。
//   shadcn/ui の部品（data-slot）の幅か高さが 0（部品のクラスの決まりが効いていない。2026-12-08、区切りの線が高さ 0 で消えていた）。
//   文の中の札（kbd・code）が、上下の行で 6px 未満に近い。頭のナビの最後の字の右端が、中身の右端から 2px より離れる（ナビが頭の行にあるときだけ）。
//   （どちらも 2026-12-08、本番のページの初見の審査で見つかった。札の間は 4px、ナビの字は 14px 内側だった）。
//   ほかは一覧を出すだけ（目で見て決める）。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { launch, sleep } from './cdp.mjs';
import { pageUrl } from './url.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, '..', 'shots');
fs.mkdirSync(out, { recursive: true });

// マウスを載せて撮る部品（案ごと）。無い部品は、名前を出して飛ばす
const HOVERS = {
  a: ['.btn', '.top nav a:nth-child(2)', '.thumbs button:nth-of-type(3)', '.zip', '.dl th a', '.foot .links a'],
  b: ['.btn', '.head nav a:nth-child(2)', '.zip', '.files th a', '.foot a'],
  c: ['.btn', '.links a:nth-child(2)', '#legend-a li:nth-child(3) .row', '.try', '#fig-a .marks li[data-n="5"] b', '.keys li:nth-child(3)', '.files a'],
  // 本番のページ（2026-12-11 に、体験版を主役にして、細かい説明を畳んだ形。ホバーは、節を全部開いた形で撮る）
  site: ['.btn', '.ext a', '.try[data-op="find"]', '#look > summary', '.files a', '.fine a', '.foot a', '.meta a'],
};

const args = process.argv.slice(2);
const LIVE = args.includes('--live');
const SEG = args.includes('--seg');
const names = args.filter((a) => !a.startsWith('--'));
const list = names.length ? names : ['a', 'b', 'c'];

// ページの中で動かす確かめ
const CHECK = `(() => {
  const vw = document.documentElement.clientWidth;
  // 閉じた <details> の中身は、描かれないのに古い場所を返す。checkVisibility で除く（C 案の閉じた目次が、はみ出しに数えられていた）
  const vis = (e) => { if (e.checkVisibility && !e.checkVisibility()) return false; const b = e.getBoundingClientRect(), s = getComputedStyle(e); return b.width > 0 && b.height > 0 && s.visibility !== 'hidden' && s.display !== 'none'; };
  const label = (e) => (e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (e.className && typeof e.className === 'string' ? '.' + e.className.trim().split(/\\s+/).join('.') : '') + ' "' + (e.innerText || '').trim().replace(/\\s+/g, ' ').slice(0, 24) + '"');
  const over = [], small = [], gradients = [], italics = [], blurs = [], narrow = [], faint = [], collapsed = [], chips = [];
  const fonts = {};
  // 字と地の色の差（WCAG のコントラスト比）。色は「rgb(r, g, b)」「rgba(r, g, b, a)」か、color-mix の答えの「color(srgb r g b / a)」の形で返る。
  // ほかの形は null を返す（下で、「色が読めない」として一覧に出す。黙って飛ばすと、別の地と比べた、うその比が出る）
  const rgba = (t) => {
    const inner = t.slice(t.indexOf('(') + 1, t.lastIndexOf(')'));
    if (t.startsWith('rgb')) { const p = inner.split(',').map(parseFloat); return p.length >= 3 && p.every((v) => v === v) ? [p[0], p[1], p[2], p.length > 3 ? p[3] : 1] : null; }
    if (t.startsWith('color(srgb ')) { const q = inner.split('/'), p = q[0].trim().split(' ').slice(1).map(parseFloat); return p.length === 3 && p.every((v) => v === v) ? [p[0] * 255, p[1] * 255, p[2] * 255, q.length > 1 ? parseFloat(q[1]) : 1] : null; }
    return null;
  };
  const mix = (top, under) => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3])).concat(1);
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
  // 地の色: 自分から親へたどって、色の付いた地を重ねる（透ける地は、その下の地と混ぜる）。絵の上の字は、測れない
  const ground = (e) => { const st = []; for (let p = e; p; p = p.parentElement) { const t = getComputedStyle(p).backgroundColor, c = rgba(t); if (!c) return '地の色が読めない: ' + t; if (c[3] > 0) { st.push(c); if (c[3] >= 1) break; } } let g = [255, 255, 255, 1]; for (let i = st.length - 1; i >= 0; i--) g = mix(st[i], g); return g; };
  for (const e of document.querySelectorAll('body *')) {
    if (!vis(e)) continue;
    const s = getComputedStyle(e), b = e.getBoundingClientRect();
    // 横のはみ出し: 画面の右へ出ている要素（わざと切っている箱の中身は除く）
    if (b.right > vw + 1 || b.left < -1) {
      let p = e.parentElement, clipped = false;
      while (p && p !== document.body) { const o = getComputedStyle(p); if (o.overflowX !== 'visible' || o.overflow !== 'visible') { clipped = true; break; } p = p.parentElement; }
      if (!clipped) over.push(label(e) + ' right=' + Math.round(b.right));
    }
    if (s.backgroundImage.includes('gradient')) gradients.push(label(e) + ' :: ' + s.backgroundImage.slice(0, 90));
    if (s.fontStyle === 'italic') italics.push(label(e));
    if (s.boxShadow !== 'none' && /(a|button)/.test(e.tagName.toLowerCase())) {
      // 影のぼかしの半径（3 つ目の長さ）が 0 でない物を、ぼかした影として出す
      const m = s.boxShadow.match(/(-?[\\d.]+)px (-?[\\d.]+)px ([\\d.]+)px/);
      if (m && parseFloat(m[3]) > 0) blurs.push(label(e) + ' :: ' + s.boxShadow.slice(0, 70));
    }
    const own = [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent.trim()).join('').length;
    if (own > 0) { const f = s.fontFamily.split(',')[0].replace(/"/g, '').trim(); fonts[f] = (fonts[f] || 0) + own; }
    // スマホの幅で、字の欄が狭すぎる所: 幅 180px 未満の欄に、16 字以上の文が 4 行以上に折れている物。
    // 広い幅用の「2 列に並べる」決まりが、狭い幅まで残ったときに出る（C 案で、文と手順が 150px ずつの 2 列になった。2026-12-08）
    if (vw <= 480 && own >= 16 && s.display !== 'inline' && b.width < 180) {
      const rg = document.createRange(); rg.selectNodeContents(e);
      const rs = [...rg.getClientRects()].filter((r) => r.width > 0).sort((p, q) => p.top - q.top);
      let lines = 0, bottom = -1e9;
      for (const r of rs) { if (r.top > bottom - 2) lines++; bottom = Math.max(bottom, r.bottom); }
      if (lines >= 4) narrow.push(label(e) + ' 幅=' + Math.round(b.width) + ' 行=' + lines);
    }
    // 薄い字: コントラスト比が、ふつうの字で 4.5、大きい字（24px 以上か、太字の 18.66px 以上）で 3 に足りない物（WCAG 2 の AA）
    if (own > 0) {
      const fg = rgba(s.color), g = ground(e);
      if (!fg || typeof g === 'string') faint.push(label(e) + ' ' + (fg ? g : '字の色が読めない: ' + s.color));
      else {
        let op = 1; for (let p = e; p; p = p.parentElement) op *= parseFloat(getComputedStyle(p).opacity);
        const ink = mix([fg[0], fg[1], fg[2], fg[3] * op], g);
        const l1 = lum(ink), l2 = lum(g), ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
        const px = parseFloat(s.fontSize), big = px >= 24 || (px >= 18.66 && parseInt(s.fontWeight, 10) >= 700);
        if (ratio < (big ? 3 : 4.5)) faint.push(label(e) + ' 比=' + ratio.toFixed(2) + ' 字=' + px + 'px');
      }
    }
  }
  // 大きさが 0 の部品（shadcn/ui の data-slot の付いた物）。部品のクラスの決まり（data-horizontal: など）が効いていないと、線や棒が 0px になって消える
  //（2026-12-08、本番のページの区切りの線が、shadcn/tailwind.css を読んでいなかったため、高さ 0 で見えていなかった）
  for (const e of document.querySelectorAll('[data-slot]')) {
    const s = getComputedStyle(e);
    if ((e.checkVisibility && !e.checkVisibility()) || s.display === 'none' || s.visibility === 'hidden') continue;
    const b = e.getBoundingClientRect();
    if (b.width === 0 || b.height === 0) collapsed.push(label(e) + ' ' + Math.round(b.width) + 'x' + Math.round(b.height));
  }
  // 文の中の札（kbd・code）が、上下の行で近すぎる所。行の高さに対して札が高いと、2 行に分かれた札どうしがほぼ接する
  //（2026-12-08、本番のページの「入れたら、試せること」で、Ctrl+P と Ctrl+Shift+P の札の間が 4px だった）
  const chipRects = [];
  for (const e of document.querySelectorAll('kbd, code')) {
    if (e.closest('pre') || (e.parentElement && e.parentElement.closest('kbd, code')) || !vis(e)) continue;
    for (const r of e.getClientRects()) if (r.width > 0 && r.height > 0) chipRects.push({ e, r });
  }
  for (const p of chipRects) for (const q of chipRects) {
    if (q.r.top <= p.r.top + p.r.height / 2) continue;                                  // 同じ行か、上の行
    const gap = q.r.top - p.r.bottom;
    if (gap >= 6 || Math.min(p.r.right, q.r.right) - Math.max(p.r.left, q.r.left) <= 0) continue;   // 離れているか、横に重ならない
    chips.push(label(p.e) + ' と ' + label(q.e) + ' 間=' + gap.toFixed(1) + 'px');
  }
  // 頭のナビの最後の字の右端が、中身の右端にそろうか。ナビの札の内側の余白の分だけ、字が内へ寄っていた（2026-12-08、幅 1440px で 14px）。
  // ナビが頭の行に無い狭い幅（1 行の帯で、字を真ん中に置く）は見ない。ナビを名前のすぐ右に並べる組み方（C 案。ナビの右端が頭の行の
  // 左半分にある）も見ない（右にそろえる物ではない。2026-12-08、C 案の組み方に替えた本番のページで、字の右端 500・中身の右端 1400 と出た）
  let navEdge = null;
  const head = document.querySelector('header'), brand = head && head.querySelector('.brand');
  const navLinks = head ? [...head.querySelectorAll('nav a')].filter(vis) : [];
  if (brand && navLinks.length) {
    const last = navLinks[navLinks.length - 1], lb = last.getBoundingClientRect(), bb = brand.getBoundingClientRect();
    const hb = head.getBoundingClientRect();
    if (lb.top < bb.bottom && lb.bottom > bb.top && lb.right > hb.left + hb.width / 2) {
      const rg = document.createRange(); rg.selectNodeContents(last);
      const textRight = Math.max(...[...rg.getClientRects()].map((q) => q.right));
      const contentRight = head.getBoundingClientRect().right - parseFloat(getComputedStyle(head).paddingRight);
      if (Math.abs(textRight - contentRight) > 2) navEdge = '字の右端 ' + Math.round(textRight) + '・中身の右端 ' + Math.round(contentRight);
    }
  }
  // 押す所の高さ（狭い画面で 44px に足りない物）。文の中のリンクは inline と出す（文の中は決まりの外）
  for (const e of document.querySelectorAll('a, button, summary, [role=button]')) {
    if (!vis(e)) continue;
    const b = e.getBoundingClientRect();
    if (b.height < 43.5) small.push(label(e) + ' h=' + Math.round(b.height) + (getComputedStyle(e).display === 'inline' ? ' inline' : ''));
  }
  return { width: vw, scrollWidth: document.documentElement.scrollWidth, height: document.documentElement.scrollHeight, over: over.slice(0, 20), small, gradients: gradients.slice(0, 20), italics: italics.slice(0, 20), blurs, narrow: narrow.slice(0, 20), faint: faint.slice(0, 40), collapsed: collapsed.slice(0, 20), chips: chips.slice(0, 20), navEdge,
    fonts: Object.entries(fonts).sort((a, b) => b[1] - a[1]).map(([k, v]) => k + ' (' + v + ')'),
    loaded: [...new Set([...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family.replace(/"/g, '')))] };
})()`;

// 長い画像を、colH ごとに切って横へ並べた 1 枚にする
async function sheet(browser, file, width, height, colH, dest) {
  const cols = Math.ceil(height / colH);
  const url = pathToFileURL(file).href;
  const cells = Array.from({ length: cols }, (_, i) => `<div style="width:${width}px;height:${colH}px;background:#888 url('${url}') 0 ${-i * colH}px / ${width}px auto no-repeat"></div>`).join('');
  const html = `<!doctype html><meta charset="utf-8"><body style="margin:0;display:flex;gap:12px;background:#888;width:max-content">${cells}`;
  const tmp = dest.replace(/\.png$/, '.html');
  fs.writeFileSync(tmp, html);
  const page = await browser.page();
  await page.size(cols * width + (cols - 1) * 12, colH);
  await page.goto(pathToFileURL(tmp).href, { wait: 500 });
  await page.shot(dest);
  await page.close();
  fs.rmSync(tmp);
}

const browser = await launch();
const checks = {};
let failed = 0;
try {
  for (const name of list) {
    // 畳んだ節（<details>）のあるページは、閉じた形と、全部開いた形（?open。<名前>-open-…）の両方を撮って確かめる。
    // 閉じた形だけでは、節の中の物（はみ出し・薄い字・狭い欄・札の近さ）を見られない（2026-12-11、細かい説明を畳んだ時に足した）
    const forms = [{ sfx: '', open: false }];
    let hasDetails = false;
    for (const form of forms) {
    const url = await pageUrl(name, { open: form.open });
    const key = name + form.sfx;
    checks[key] = {};
    for (const [w, h, mobile] of [[1440, 900, false], [375, 812, true]]) {
      const page = await browser.page();
      await page.size(w, h, { dpr: mobile ? 2 : 1, mobile });
      await page.goto(url, { wait: 800 });
      await page.eval('document.fonts.ready.then(() => true)');
      await sleep(400);
      if (!form.open && !hasDetails && (await page.eval(`!!document.querySelector('details')`))) {
        hasDetails = true;
        forms.push({ sfx: '-open', open: true });
      }
      if (form.open) {
        const shut = await page.eval(`[...document.querySelectorAll('details')].filter((d) => !d.open).length`);
        if (shut) throw new Error(`${name} の ?open で、閉じたままの節が ${shut} 個ある`);
      }
      await page.shot(path.join(out, `${key}-${w}.png`));
      const c = await page.eval(CHECK);
      checks[key][w] = c;
      // ページ全体。後から読む画像（loading="lazy"）は、撮る前に全部読ませて、読み終わりを待つ
      await page.eval(`(async () => {
        for (const i of document.querySelectorAll('img[loading=lazy]')) i.loading = 'eager';
        await Promise.all([...document.images].map((i) => i.complete ? null : new Promise((r) => { i.onload = i.onerror = r; })));
        await Promise.all([...document.images].map((i) => i.decode().catch(() => null)));
      })()`);
      await page.scrollThrough({ step: 500, pause: 80 });
      // 絵を読む前（c.height）と、全部読んだ後で、ページの高さを比べる
      c.heightAfterImages = await page.eval('document.documentElement.scrollHeight');
      if (SEG && !mobile) {
        for (let y = 0, n = 1; y < c.height; y += 860, n++) await page.shot(path.join(out, `${key}-${w}-s${n}.png`), { clip: { x: 0, y, width: w, height: Math.min(900, c.height - y) } });
      }
      const full = path.join(out, `${key}-${w}-full.png`);
      const scale = mobile ? 1 : 0.5;
      await page.size(w, h, { dpr: 1, mobile });
      await page.shot(full, { full: true, scale });
      await page.close();
      await sheet(browser, full, w * scale, Math.ceil(c.height * scale), 1500, path.join(out, `${key}-${w}-sheet.png`));
      fs.rmSync(full);
      const bad = [];
      if (c.scrollWidth > c.width + 1) bad.push(`横にはみ出す（${c.scrollWidth} > ${c.width}）`);
      if (c.fonts.concat(c.loaded).some((f) => /^inter\b/i.test(f))) bad.push('Inter を使っている');
      if (c.italics.length) bad.push(`斜体が ${c.italics.length} 個`);
      if (Math.abs(c.heightAfterImages - c.height) > 1) bad.push(`絵を読んだ後に高さが変わる（${c.height} → ${c.heightAfterImages}）`);
      if (c.narrow.length) bad.push(`字の欄が狭い（${c.narrow.length} 個。初めの物: ${c.narrow[0]}）`);
      if (c.faint.length) bad.push(`薄い字が ${c.faint.length} 個（初めの物: ${c.faint[0]}）`);
      if (c.collapsed.length) bad.push(`大きさ 0 の部品が ${c.collapsed.length} 個（初めの物: ${c.collapsed[0]}）`);
      if (c.chips.length) bad.push(`札が上下の行で近い（${c.chips.length} 組。初めの物: ${c.chips[0]}）`);
      if (c.navEdge) bad.push(`ナビの右端がそろわない（${c.navEdge}）`);
      if (bad.length) failed++;
      console.log(`${bad.length ? 'NG  ' : 'ok  '} ${key} ${w}px  高さ ${c.height}  はみ出し ${c.over.length}  44px 未満 ${c.small.filter((s) => !s.endsWith('inline')).length}（文の中 ${c.small.filter((s) => s.endsWith('inline')).length}）  グラデーション ${c.gradients.length}  ぼかした影 ${c.blurs.length}  ${bad.join('・')}`);
    }
    }

    // マウスを載せた見た目と、Tab のフォーカスの線。畳んだ節のあるページは、節の中の部品にも載せるので、全部開いた形で撮る
    const page = await browser.page();
    await page.size(1440, 900, { dpr: 2 });
    await page.goto(await pageUrl(name, { open: hasDetails }), { wait: 800 });
    await page.eval('document.fonts.ready.then(() => true)');
    let i = 0;
    for (const sel of HOVERS[name] || []) {
      i++;
      try {
        await page.hover(sel);
        // 色の移り（transition）が終わってから撮る。すぐ撮ると、移る途中の色になる（2026-12-08、本番のページのリンクで、途中の色が撮れていた）
        await sleep(400);
        const r = await page.eval(`(() => { const b = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return { x: Math.max(0, b.x - 60 + scrollX), y: Math.max(0, b.y - 40 + scrollY), width: Math.min(b.width + 120, 900), height: Math.min(b.height + 80, 400) }; })()`);
        await page.shot(path.join(out, `${name}-hover-${i}.png`), { clip: r, inView: true });
      } catch (e) {
        console.log(`     飛ばす: ${name} のホバー ${sel}（${e.message}）`);
      }
    }
    await page.eval('scrollTo(0, 0)');
    await page.cmd('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 5, y: 5 });
    for (let k = 0; k < 3; k++) await page.key('Tab', 'Tab', 9);
    await page.shot(path.join(out, `${name}-focus.png`), { clip: { x: 0, y: 0, width: 1440, height: 520 }, scale: 0.5 });
    await page.close();

    if (LIVE) {
      const live = await browser.page();
      await live.size(1440, 900);
      await live.goto(await pageUrl(name, { still: false }), { wait: 6000 });
      const on = await live.eval(`[...document.querySelectorAll('[data-live]')].map((b) => b.getAttribute('data-live') + ':' + b.classList.contains('is-live') + ':' + (b.querySelector('iframe') ? b.querySelector('iframe').contentDocument.documentElement.dataset.theme : '-'))`);
      await live.shot(path.join(out, `${name}-1440-live.png`));
      console.log(`     実物の画面: ${on.join(' ') || '（箱なし）'}`);
      await live.close();
    }
  }
  fs.writeFileSync(path.join(out, 'checks.json'), JSON.stringify(checks, null, 1));
} finally {
  await browser.close();
}
process.exit(failed ? 1 : 0);
