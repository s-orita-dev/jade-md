// bench-electron.mjs の結果（--out の JSON）を、見本 × 場面の表にまとめる。
//   node tools/bench-svg/summarize-electron.mjs 結果.json
import { readFileSync } from 'node:fs';

const all = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const f = (n) => (n == null ? '-' : Number.isInteger(n) ? String(n) : n.toFixed(1));

for (const r of all) {
  if (r.error) {
    console.log(`\n## ${r.name}: 失敗 ${r.error}`);
    continue;
  }
  const g = (label) => r.groups.filter((x) => x.label === label);
  const one = (label) => g(label)[0];
  // 開閉 4 回（サイドバーの閉・開、情報パネルの開・閉）の 1 回あたり
  const panel = (prefix) => {
    const list = ['sidebar-close', 'sidebar-open', 'info-open', 'info-close'].map((k) => one(`${prefix}:${k}`)).filter(Boolean);
    if (!list.length) return null;
    const avg = (k) => list.reduce((s, x) => s + (x[k] ?? 0), 0) / list.length;
    return { paint: avg('paint'), raster: avg('raster'), layout: avg('layout'), frames: avg('frames'), gapMax: Math.max(...list.map((x) => x.gapMax ?? 0)), mainMax: Math.max(...list.map((x) => x.mainMax ?? 0)) };
  };
  const base = panel('text');
  console.log(`\n## ${r.name}（${r.kb}KB）`);
  console.log(`本文の画像 ${JSON.stringify(r.info.body)}・拡大表示はダブルクリックで閉じる: ${r.info.lbClosedByDblClick}`);
  console.log('| 開閉の場面 | 1 回の paint ms | raster ms | layout ms | コマ数（14 で滑らか） | 最大のコマ間隔 ms | 主スレッドの最長 ms | paint の倍率（文字だけ比） |');
  console.log('|---|---|---|---|---|---|---|---|');
  for (const p of ['text', 'body', 'tab(fit)', 'tab(4x)']) {
    const x = panel(p);
    if (x) console.log(`| ${p} | ${f(x.paint)} | ${f(x.raster)} | ${f(x.layout)} | ${f(x.frames)} | ${f(x.gapMax)} | ${f(x.mainMax)} | ${f(x.paint / base.paint)}（raster ${f(x.raster / base.raster)}） |`);
  }
  console.log('| 操作 | 場面 | 時間 ms | コマ数 | 平均のコマ間隔 | 最大のコマ間隔 ms | 長い仕事 | paint ms | raster ms | 主スレッドの最長 ms |');
  console.log('|---|---|---|---|---|---|---|---|---|---|');
  for (const x of r.groups.filter((x) => /^(lb|tab):/.test(x.label) && !/idle/.test(x.label))) {
    const [scene, op] = x.label.split(':');
    console.log(`| ${op} | ${scene} | ${f(x.wall)} | ${x.frames} | ${f(x.gapAvg)} | ${f(x.gapMax)} | ${x.longN}（最大 ${f(x.longMax)}） | ${f(x.paint)} | ${f(x.raster)} | ${f(x.mainMax)} |`);
  }
  console.log('| メモリ（MB） | レンダラー WS / Private | GPU のプロセス WS / Private / GPU 専用+共有 |');
  console.log('|---|---|---|');
  for (const [k, m] of Object.entries(r.mem)) console.log(`| ${k} | ${m.renderer?.ws} / ${m.renderer?.priv} | ${m.gpu?.ws} / ${m.gpu?.priv} / ${m.gpu?.gpu}+${m.gpu?.shared} |`);
  if (r.shots?.some((s) => s.error)) console.log('撮影が返らない:', r.shots.filter((s) => s.error).map((s) => s.name).join(', '));
  if (r.phaseErrors) console.log('場面の失敗:', r.phaseErrors.join(' / '));
  if (r.errors?.length) console.log('画面のエラー:', r.errors.join(' / '));
}
