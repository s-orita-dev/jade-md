// 字の量（字の濃さ）を、描いた画素から測る。E2E のケース（cases/text-ink.test.mjs）と、その基準の値を Electron 版の画像から
//   作る道具が、同じ測り方を使う。測り方は .audit/colors/ink.mjs と同じ:
//   - 字の箱（論理ピクセル）を倍率で物理ピクセルにし、上下に 3 論理ピクセルずつ広げる（GPUI 版は 1〜3px ずれる所がある）
//   - 地の色は、箱の中でいちばん多い色
//   - 字の量 = 地からの輝度の離れ方の合計 ÷（字の色そのものの、地からの輝度の離れ）÷ 箱の幅（物理ピクセル）。
//     「1 列あたり、字の色で塗りつぶした画素がいくつ分あるか」にあたる
//
// 基準を作る: node tools/e2e/ink.mjs ref <Electron 版の取り出し.json> <場面> <Electron 版の画像.png> [倍率]
//   取り出し（字の箱と色）は .audit/colors/dump-electron.js、画像は tools/visual/run.ps1 の electron\<場面>.png
import { readFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';

export const lum = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];

// at(x, y) は物理ピクセルの [r, g, b]。box は { x, y, w, h }（論理ピクセル）、color は字の色 [r, g, b]
export function measureInk({ at, w: imgW, h: imgH }, box, color, scale) {
  const x0 = Math.max(0, Math.floor(box.x * scale));
  const x1 = Math.min(imgW, Math.ceil((box.x + box.w) * scale));
  const y0 = Math.max(0, Math.floor((box.y - 3) * scale));
  const y1 = Math.min(imgH, Math.ceil((box.y + box.h + 3) * scale));
  const count = new Map();
  const all = [];
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const c = at(x, y);
      all.push(c);
      const k = (c[0] << 16) | (c[1] << 8) | c[2];
      count.set(k, (count.get(k) ?? 0) + 1);
    }
  }
  if (!all.length) return { bg: [0, 0, 0], amount: 0 };
  const bk = [...count.entries()].sort((a, b) => b[1] - a[1])[0][0];
  const bg = [bk >> 16, (bk >> 8) & 255, bk & 255];
  let sum = 0;
  for (const c of all) sum += Math.abs(lum(c) - lum(bg));
  const full = Math.abs(lum(color) - lum(bg)) || 1;
  return { bg, amount: sum / full / ((x1 - x0) || 1) };
}

// 8 ビットの RGB・RGBA の PNG を読む（基準を作るときだけ使う）
export function readPng(file) {
  const b = readFileSync(file);
  let p = 8;
  let w = 0;
  let h = 0;
  let depth = 0;
  let type = 0;
  const idat = [];
  while (p < b.length) {
    const len = b.readUInt32BE(p);
    const name = b.toString('latin1', p + 4, p + 8);
    const data = b.subarray(p + 8, p + 8 + len);
    if (name === 'IHDR') {
      w = data.readUInt32BE(0);
      h = data.readUInt32BE(4);
      depth = data[8];
      type = data[9];
    } else if (name === 'IDAT') idat.push(data);
    p += 12 + len;
  }
  if (depth !== 8 || (type !== 2 && type !== 6)) throw new Error(`読めない PNG: depth ${depth} type ${type}`);
  const bpp = type === 6 ? 4 : 3;
  const raw = inflateSync(Buffer.concat(idat));
  const stride = w * bpp;
  const px = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? px[y * stride + x - bpp] : 0;
      const up = y ? px[(y - 1) * stride + x] : 0;
      const c = x >= bpp && y ? px[(y - 1) * stride + x - bpp] : 0;
      let v = line[x];
      if (f === 1) v += a;
      else if (f === 2) v += up;
      else if (f === 3) v += (a + up) >> 1;
      else if (f === 4) {
        const pa = Math.abs(up - c);
        const pb = Math.abs(a - c);
        const pc = Math.abs(a + up - 2 * c);
        v += pa <= pb && pa <= pc ? a : pb <= pc ? up : c;
      }
      px[y * stride + x] = v & 255;
    }
  }
  return { w, h, at: (x, y) => { const i = y * stride + x * bpp; return [px[i], px[i + 1], px[i + 2]]; } };
}

// 基準の行: [x, y, w, h, 字の色 '#rrggbb', 地の色 '#rrggbb', 字の量]（x〜h は論理ピクセル、字の量は小数 3 桁）。
//   .audit/colors/ink.mjs と同じく、幅 20 未満と、字の色が半透明の箱は除く。字の量が 0.5 未満（ほとんど何も無い）も除く
if (process.argv[2] === 'ref') {
  const [, , , dump, scene, image, scaleArg] = process.argv;
  const scale = Number(scaleArg || 1.25);
  const img = readPng(image);
  const hex = (c) => '#' + c.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
  const rows = [];
  for (const it of JSON.parse(readFileSync(dump, 'utf8'))[scene]) {
    if (it.kind !== 'text' || it.w < 20 || it.color[3] < 1) continue;
    const color = it.color.slice(0, 3);
    // ケースが持つ値（小数 2 桁）の箱で測る（ケースと同じ箱にするため）
    const r = (v) => Math.round(v * 100) / 100;
    const box = { x: r(it.x), y: r(it.y), w: r(it.w), h: r(it.h) };
    const m = measureInk(img, box, color, scale);
    if (m.amount < 0.5) continue;
    rows.push(`  [${box.x}, ${box.y}, ${box.w}, ${box.h}, '${hex(color)}', '${hex(m.bg)}', ${m.amount.toFixed(3)}], // ${JSON.stringify(it.text)}`);
  }
  console.log(rows.join('\n'));
}
