// 長い SVG の速さを測る見本を作る（横に長い・縦に長い・ふつう・大きさを持たないもの）。
// 中身は Mermaid のガント図・シーケンス図を書き出したものに近い形（文字・線・四角が数千個）。
// 使い方: node tools/bench-svg/make-samples.mjs [出力のフォルダ]（既定は tools/bench-svg/samples）
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), 'samples');
mkdirSync(out, { recursive: true });

// 決まった種の乱数（撮るたびに同じ図にする）
function rng(seed) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32);
}

// 横に長いガント図、縦に長いシーケンス図の形で、w×h を要素で埋める
function diagram(w, h, { viewBoxOnly = false } = {}) {
  const r = rng(w * 31 + h);
  const horizontal = w >= h;
  const parts = [];
  const lane = 24;
  if (horizontal) {
    // ガント図: 行ごとに四角（作業）と文字、縦の目盛り線
    for (let x = 0; x < w; x += 100) parts.push(`<line x1="${x}" y1="0" x2="${x}" y2="${h}" stroke="#ddd" stroke-width="1"/>`);
    for (let y = 30; y + lane < h; y += lane + 6) {
      let x = r() * 200;
      while (x < w) {
        const len = 60 + r() * 400;
        parts.push(`<rect x="${x.toFixed(1)}" y="${y}" width="${len.toFixed(1)}" height="${lane}" rx="3" fill="#8ab4f8" stroke="#3367d6"/>`);
        parts.push(`<text x="${(x + 6).toFixed(1)}" y="${y + 16}" font-size="12" font-family="sans-serif" fill="#111">作業 ${Math.floor(r() * 999)}</text>`);
        x += len + 40 + r() * 200;
      }
    }
  } else {
    // シーケンス図: 縦の生存線と、行ごとの矢印と文字
    const actors = Math.max(2, Math.floor(w / 150));
    for (let i = 0; i < actors; i++) {
      const x = 75 + i * 150;
      parts.push(`<rect x="${x - 60}" y="10" width="120" height="30" fill="#eee" stroke="#333"/>`);
      parts.push(`<text x="${x}" y="30" text-anchor="middle" font-size="13" font-family="sans-serif">参加者${i + 1}</text>`);
      parts.push(`<line x1="${x}" y1="40" x2="${x}" y2="${h}" stroke="#999" stroke-dasharray="4 4"/>`);
    }
    for (let y = 70; y < h; y += 28) {
      const a = Math.floor(r() * actors);
      const b = Math.floor(r() * actors);
      const x1 = 75 + a * 150, x2 = 75 + (b === a ? (a + 1) % actors : b) * 150;
      parts.push(`<line x1="${x1}" y1="${y}" x2="${x2}" y2="${y}" stroke="#333" stroke-width="1.5" marker-end="url(#arrow)"/>`);
      parts.push(`<text x="${(x1 + x2) / 2}" y="${y - 4}" text-anchor="middle" font-size="11" font-family="sans-serif">メッセージ ${Math.floor(r() * 9999)}</text>`);
    }
  }
  const size = viewBoxOnly ? '' : ` width="${w}" height="${h}"`;
  return `<svg xmlns="http://www.w3.org/2000/svg"${size} viewBox="0 0 ${w} ${h}">
<defs><marker id="arrow" markerWidth="8" markerHeight="8" refX="8" refY="4" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#333"/></marker></defs>
<rect width="100%" height="100%" fill="#fff"/>
${parts.join('\n')}
</svg>
`;
}

const samples = [
  ['wide-30000x600', 30000, 600],
  ['wide-12000x400', 12000, 400],
  ['wide-8000x300', 8000, 300],
  ['tall-600x30000', 600, 30000],
  ['tall-400x12000', 400, 12000],
  ['normal-1200x800', 1200, 800],
];
for (const [name, w, h] of samples) {
  const svg = diagram(w, h);
  writeFileSync(join(out, `${name}.svg`), svg);
  console.log(`${name}.svg  要素 ${(svg.match(/<(rect|line|text)/g) ?? []).length}  ${(svg.length / 1024).toFixed(0)}KB`);
}
const vb = diagram(12000, 400, { viewBoxOnly: true });
writeFileSync(join(out, 'viewbox-only-12000x400.svg'), vb);
console.log(`viewbox-only-12000x400.svg  要素 ${(vb.match(/<(rect|line|text)/g) ?? []).length}  ${(vb.length / 1024).toFixed(0)}KB`);

// PlantUML で書き出した図に近い形（2026-11-30 にユーザーから受け取った 5 つの図と、同じ大きさ・同じ作り）。
//   受け取った図そのものは会社の文書なので、ここには入れない。作りだけを真似る: 一番外に px の幅・高さと viewBox、
//   preserveAspectRatio="none"、style の幅・高さ。中身は四角・多角形（矢印の先）・線・文字（textLength つき）が主で、
//   文字の下地に feFlood＋feComposite のフィルター（filters 個）を使う
function plantuml(w, h, { boxes, filters }) {
  const r = rng(w * 7 + h * 13);
  const defs = [];
  const colors = ['#E3F2FD', '#BBDEFB', '#FFF3E0', '#E8F5E9', '#FCE4EC'];
  for (let i = 0; i < filters; i++) {
    defs.push(`<filter height="1" id="f${i}" width="1" x="0" y="0"><feFlood flood-color="${colors[i % colors.length]}" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter>`);
  }
  const parts = [];
  // 箱を、縦横の格子に並べる（横に長い図は横へ、縦に長い図は縦へ）
  const cols = Math.max(1, Math.round(Math.sqrt((boxes * w) / h)));
  const rows = Math.ceil(boxes / cols);
  const cw = w / cols;
  const ch = h / rows;
  for (let i = 0; i < boxes; i++) {
    const cx = (i % cols) * cw;
    const cy = Math.floor(i / cols) * ch;
    const bw = Math.min(cw * 0.7, 40 + r() * 260);
    const bh = Math.min(ch * 0.5, 30 + r() * 40);
    const x = cx + (cw - bw) / 2;
    const y = cy + (ch - bh) / 2;
    parts.push(`<rect fill="#F1F1F1" height="${bh.toFixed(4)}" rx="12.5" ry="12.5" style="stroke:#181818;stroke-width:0.5;" width="${bw.toFixed(4)}" x="${x.toFixed(4)}" y="${y.toFixed(4)}"/>`);
    const label = `処理 ${i + 1} の手順`;
    const filter = filters && r() < 0.3 ? ` filter="url(#f${Math.floor(r() * filters)})"` : '';
    parts.push(`<text fill="#000000" font-family="sans-serif" font-size="12"${filter} lengthAdjust="spacing" textLength="${(label.length * 11).toFixed(4)}" x="${(x + 10).toFixed(4)}" y="${(y + bh / 2 + 4).toFixed(4)}">${label}</text>`);
    // 次の箱への線と、矢印の先
    const ny = Math.min(h - 1, y + bh + (ch - bh) / 2);
    parts.push(`<line style="stroke:#181818;stroke-width:1;" x1="${(x + bw / 2).toFixed(4)}" x2="${(x + bw / 2).toFixed(4)}" y1="${(y + bh).toFixed(4)}" y2="${ny.toFixed(4)}"/>`);
    parts.push(`<polygon fill="#181818" points="${(x + bw / 2 - 4).toFixed(4)},${(ny - 10).toFixed(4)},${(x + bw / 2).toFixed(4)},${ny.toFixed(4)},${(x + bw / 2 + 4).toFixed(4)},${(ny - 10).toFixed(4)}" style="stroke:#181818;stroke-width:1;"/>`);
  }
  return `<?xml version="1.0" encoding="us-ascii" standalone="no"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" contentStyleType="text/css" height="${h}px" preserveAspectRatio="none" style="width:${w}px;height:${h}px;background:#FFFFFF;" version="1.1" viewBox="0 0 ${w} ${h}" width="${w}px" zoomAndPan="magnify"><defs>${defs.join('')}</defs><g>
${parts.join('\n')}
</g></svg>
`;
}

// 受け取った 5 つと同じ大きさ。箱の数とフィルターの数も、受け取った図の文字の数・フィルターの数に近づける
const plantumls = [
  ['puml-9680x1820', 9680, 1820, 380, 15],
  ['puml-2686x2225', 2686, 2225, 110, 5],
  ['puml-1013x5825', 1013, 5825, 180, 5],
  ['puml-2779x2832', 2779, 2832, 127, 5],
  ['puml-19280x940', 19280, 940, 380, 15],
];
for (const [name, w, h, boxes, filters] of plantumls) {
  const svg = plantuml(w, h, { boxes, filters });
  writeFileSync(join(out, `${name}.svg`), svg);
  console.log(`${name}.svg  要素 ${(svg.match(/<(rect|line|text|polygon)/g) ?? []).length}  ${(svg.length / 1024).toFixed(0)}KB`);
}
