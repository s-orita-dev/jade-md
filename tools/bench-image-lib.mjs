// 画像のメモリを測る道具（bench-image-memory.mjs・bench-image-memory-electron.mjs）が共に使うもの:
// 試しの PNG を作る・試しのメモの一揃いを作る・プロセス（とその子のプロセス）のメモリを外から測る。
import { deflateSync } from 'node:zlib';
import { execFileSync } from 'node:child_process';

// CRC32（PNG の塊の検査の値）
const CRC = new Int32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c;
});
const crc32 = (buf) => {
  let c = -1;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ -1) >>> 0;
};
const chunk = (type, data) => {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
};

// w×h の PNG（色の段のある絵）。seed ごとに色を変える（同じ画像として 1 つにまとめられないように）。
//   alpha なら透明のある PNG（左上から右下へ、だんだん透明になる。画面の写しのような、透明のある画像の重さを見る）
export function png(seed, w, h, alpha = false) {
  const ch = alpha ? 4 : 3;
  const row = 1 + w * ch;
  const raw = Buffer.alloc(row * h);
  for (let y = 0; y < h; y++) {
    raw[y * row] = 0; // フィルタなし
    for (let x = 0; x < w; x++) {
      const i = y * row + 1 + x * ch;
      raw[i] = (x + seed * 37) & 0xff;
      raw[i + 1] = (y + seed * 91) & 0xff;
      raw[i + 2] = ((x ^ y) + seed) & 0xff;
      if (alpha) raw[i + 3] = Math.round((255 * (w - x)) / w);
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // 8 bit
  ihdr[9] = alpha ? 6 : 2; // RGBA か RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 1 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// R・G・B・A の並び（w×h）を PNG にする（無作為の操作のテストが、失敗したときの描いた画面を残すのに使う。tools/e2e/random/app.mjs）
export function encodeRgbaPng(w, h, rgba) {
  const row = 1 + w * 4;
  const raw = Buffer.alloc(row * h);
  for (let y = 0; y < h; y++) rgba.copy(raw, y * row + 1, y * w * 4, (y + 1) * w * 4);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 1 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// 試しのメモの一揃い: 「空」と、画像を images 枚貼った「画像0」〜（memos 個）。{ 相対パス: 中身 }
export function imageMemos({ memos, images, w, h, alpha = false }) {
  const files = { '空.md': '画像の無いメモ\n' };
  for (let m = 0; m < memos; m++) {
    const lines = [];
    for (let i = 0; i < images; i++) {
      files[`images/p${m}-${i}.png`] = png(m * images + i, w, h, alpha);
      lines.push(`![画像${i}](images/p${m}-${i}.png)`);
    }
    files[`画像${m}.md`] = `画像のメモ ${m}\n\n${lines.join('\n\n')}\n`;
  }
  return files;
}

// pid のプロセスと、その子・孫のプロセスのメモリの合計（MB）。Working Set・Private Bytes と、
// GPU の専用メモリ・共有メモリ（性能カウンタの GPU Process Memory）。count はプロセスの数
export function memory(pid) {
  const script = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, WorkingSetSize, PrivatePageCount
$ids = New-Object System.Collections.Generic.List[int]
$ids.Add(${pid})
for ($i = 0; $i -lt $ids.Count; $i++) { foreach ($c in $all | Where-Object ParentProcessId -eq $ids[$i]) { $ids.Add([int]$c.ProcessId) } }
$mine = $all | Where-Object { $ids.Contains([int]$_.ProcessId) }
$ws = ($mine | Measure-Object WorkingSetSize -Sum).Sum
$priv = ($mine | Measure-Object PrivatePageCount -Sum).Sum
$paths = foreach ($id in $ids) { "\\GPU Process Memory(pid_$($id)_*)\\Dedicated Usage"; "\\GPU Process Memory(pid_$($id)_*)\\Shared Usage" }
$g = (Get-Counter $paths -ErrorAction SilentlyContinue).CounterSamples
$d = ($g | Where-Object Path -like '*dedicated*' | Measure-Object CookedValue -Sum).Sum
$s = ($g | Where-Object Path -like '*shared*' | Measure-Object CookedValue -Sum).Sum
"$([long]$ws) $([long]$priv) $([long]$d) $([long]$s) $($ids.Count)"`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
  const [ws, priv, gpu, shared, count] = out.split(/\s+/).map(Number);
  const mb = (n) => Math.round(n / 1024 / 1024);
  return { ws: mb(ws), priv: mb(priv), gpu: mb(gpu), shared: mb(shared), count };
}

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export const line = (m) => `WS ${m.ws}・Private ${m.priv}・GPU ${m.gpu}+共有 ${m.shared} MB`;

// JPEG に、EXIF の向き（Orientation。6 なら右へ 90 度回して見せる）の APP1 を足す。中身の画素は変えない
//   （スマートフォンの縦の写真は、横のまま画素を持ち、この印で縦に見せる）
export function withOrientation(jpeg, orientation) {
  const tiff = Buffer.from([
    0x49, 0x49, 0x2a, 0x00, 0x08, 0x00, 0x00, 0x00, // II・42・IFD0 は 8 バイト目
    0x01, 0x00, // 項目 1 つ
    0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, orientation, 0x00, 0x00, 0x00, // 0x0112 Orientation・SHORT・1 つ
    0x00, 0x00, 0x00, 0x00, // 次の IFD は無い
  ]);
  const body = Buffer.concat([Buffer.from('Exif\0\0', 'latin1'), tiff]);
  const len = Buffer.alloc(2);
  len.writeUInt16BE(body.length + 2);
  // SOI（FF D8）のすぐ後ろに置く
  return Buffer.concat([jpeg.subarray(0, 2), Buffer.from([0xff, 0xe1]), len, body, jpeg.subarray(2)]);
}
