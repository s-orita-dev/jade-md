// 見た目の枠（.look）の左の線に載せた番号（.cn）が、絵の中の字や線に重なっていないかを、幅ごとに調べる。1 つでも重なれば、終了コード 1。
// 番号の下（まわり 2px を含む）の、絵の元の画素を読み、地の色と明るさの違う画素（字・線）が 1% を超えれば、重なりとする。
// きっかけ: 幅 375px の図 4（横に送る絵）で、番号 2 が「1 回の」を隠していた。等倍の画像を目で見て見つけた（2026-12-08）。
// 番号の絵は畳んだ節の中にあるので、全部開いた形（?open）で見る。番号が 1 つも見つからない幅は、落とす（閉じた形で見ると、
// 番号が見えないので何も調べずに通っていた。2026-12-11、細かい説明を畳んだ時）。
// 使い方: node markink.mjs <名前（site。url.mjs）…> [--w 360,375,414,600,800,1440]
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const { launch, sleep } = await import(pathToFileURL(path.join(here, 'cdp.mjs')).href);
const { pageUrl } = await import(pathToFileURL(path.join(here, 'url.mjs')).href);
const args = process.argv.slice(2);
const wi = args.indexOf('--w');
const widths = (wi >= 0 ? args[wi + 1] : '360,375,414,600,800,1024,1440').split(',').map(Number);
const names = args.filter((a, i) => !a.startsWith('--') && (wi < 0 || i !== wi + 1));
if (!names.length) { console.error('使い方: node markink.mjs <名前…> [--w 375,1440]'); process.exit(2); }

const probe = `(async () => {
  const out = [];
  for (const cn of document.querySelectorAll('.look .cn')) {
    if (!cn.checkVisibility()) continue;                              // 出ていない方の箱（幅の広い・狭い）と、閉じた節の中
    const shot = cn.closest('.shot'), crop = shot.querySelector('.crop'), img = crop.querySelector('img');
    cn.scrollIntoView({ block: 'center' });
    await img.decode().catch(() => {});
    const b = cn.getBoundingClientRect(), ir = img.getBoundingClientRect(), cr = crop.getBoundingClientRect();
    // 横に送る枠では、今見えている所だけ（送る枠の外は見えない）
    const view = crop.closest('[data-slot="scroll-area-viewport"]');
    const vr = view ? view.getBoundingClientRect() : cr;
    const x0 = Math.max(b.left - 2, cr.left, vr.left), x1 = Math.min(b.right + 2, cr.right, vr.right);
    const y0 = Math.max(b.top - 2, cr.top, vr.top), y1 = Math.min(b.bottom + 2, cr.bottom, vr.bottom);
    const fig = '「' + shot.closest('figure').querySelector('.cap').textContent.trim().slice(0, 14) + '…」';
    if (x1 - x0 < 1 || y1 - y0 < 1) { out.push({ fig, n: cn.textContent, ink: 0, area: 0 }); continue; }
    const sx = img.naturalWidth / ir.width, sy = img.naturalHeight / ir.height;
    const nx = Math.floor((x0 - ir.left) * sx), ny = Math.floor((y0 - ir.top) * sy);
    const nw = Math.max(1, Math.ceil((x1 - x0) * sx)), nh = Math.max(1, Math.ceil((y1 - y0) * sy));
    const c = document.createElement('canvas');
    c.width = nw; c.height = nh;
    const g = c.getContext('2d');
    g.drawImage(img, nx, ny, nw, nh, 0, 0, nw, nh);
    const d = g.getImageData(0, 0, nw, nh).data;
    const lum = [];
    for (let i = 0; i < d.length; i += 4) lum.push(0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]);
    // 地の色は、この範囲で真ん中の明るさ（番号の下は、ほとんど地）
    const bg = [...lum].sort((p, q) => p - q)[Math.floor(lum.length / 2)];
    const ink = lum.filter((v) => Math.abs(v - bg) > 40).length;
    out.push({ fig, n: cn.textContent, ink, area: lum.length });
  }
  return out;
})()`;

let bad = 0;
const b = await launch();
try {
  for (const name of names) {
    for (const W of widths) {
      const p = await b.page();
      await p.size(W, 900, { dpr: 1 });
      await p.goto(await pageUrl(name, { open: true }), { wait: 900 });
      await p.eval('document.fonts.ready.then(() => true)');
      await sleep(300);
      const rows = await p.eval(probe);
      const ng = rows.filter((r) => r.ink > Math.max(2, r.area * 0.01));
      bad += ng.length + (rows.length ? 0 : 1);
      console.log(`${ng.length || !rows.length ? 'NG' : 'ok'} ${name} ${W}px  番号 ${rows.length} 個${rows.length ? '' : '（見つからない）'}` + ng.map((r) => `  ${r.fig} の ${r.n}: 字・線の画素 ${r.ink}/${r.area}`).join(''));
      await p.close();
    }
  }
} finally { await b.close(); }
console.log(bad ? `絵に重なった番号: ${bad} 個` : '絵に重なった番号は、ありません');
process.exit(bad ? 1 : 0);
