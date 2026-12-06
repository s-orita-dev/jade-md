// 状態では比べられない手ざわりのうち、両側で測れる物を測る（docs/cm-parity.md の「手ざわり」の節）。
//   node tools/cm-parity/feel.mjs
//   1. 打鍵の遅れ: 1 字打ってから、その字を描き終える（jade-rs）／CodeMirror が測り終える（Electron 版）まで。
//      jade-rs は e2e/mod.rs の timed（処理 + 描いた 1 コマ。vsync を待つ時間を含めない）。
//      Electron 版は host.mjs の armLatency（keydown から、次のコマで測り終えるまで。描く時間は入らず、次のコマを待つ時間が入る）。
//      測り方が同じではないので、桁と、本文の長さでの伸び方を見る
//   2. ホイール 1 目盛りで流れる量（px）
//   3. ドラッグで本文の下の端にマウスを置いたまま 1 秒待ったときに流れる量（px）。CodeMirror は 50ms ごとに流す（view の MouseSelection）
import { launchBoth } from './sides.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (a) => {
  const s = [...a].sort((x, y) => x - y);
  return s.length ? s[Math.floor(s.length / 2)] : NaN;
};
const p90 = (a) => {
  const s = [...a].sort((x, y) => x - y);
  return s.length ? s[Math.floor(s.length * 0.9)] : NaN;
};
const docOf = (lines) => Array.from({ length: lines }, (_, i) => (i % 40 === 0 ? `## 節 ${i}` : `行 ${i} の本文 **太字** と [[メモ]] と \`code\``)).join('\n') + '\n';

const both = await launchBoth();
const { cm, rs } = both;
const out = [];
try {
  // ---------- 1. 打鍵の遅れ ----------
  for (const lines of [100, 2000, 9000]) {
    const text = docOf(lines);
    const mid = text.indexOf(`行 ${Math.floor(lines / 2) + 1} `);
    await Promise.all([cm.load(text), rs.load(text)]);
    await Promise.all([cm.select(mid), rs.select(mid)]);
    await cm.cm.eval('cm.armLatency()');
    const rsMs = [];
    for (let i = 0; i < 40; i++) {
      await cm.cm.key('a');
      const t = await rs.app.send('timed', { inner: { cmd: 'key', keys: 'a' } });
      rsMs.push((t.handle_us + (t.draw_us ?? 0)) / 1000);
    }
    await sleep(100);
    const cmMs = await cm.cm.eval('cm.latency()');
    out.push(`打鍵の遅れ（${lines} 行・40 打）: CodeMirror 中央 ${median(cmMs).toFixed(1)}ms・90% ${p90(cmMs).toFixed(1)}ms（${cmMs.length} 件）／jade-rs 中央 ${median(rsMs).toFixed(1)}ms・90% ${p90(rsMs).toFixed(1)}ms`);
  }

  // ---------- 2. ホイール 1 目盛り ----------
  const long = docOf(400);
  await Promise.all([cm.load(long), rs.load(long)]);
  const before = await cm.cm.state();
  await cm.cm.wheel(400, 300, 100);
  await sleep(300);
  const after = await cm.cm.state();
  const s0 = (await rs.app.state()).editing.scroll;
  await rs.app.wheelAt(700, 400, 1);
  await rs.app.send('frame');
  await sleep(300);
  const s1 = (await rs.app.state()).editing.scroll;
  out.push(`ホイール 1 目盛り（Chromium の deltaY 100）: CodeMirror ${Math.round(after.scroll.px - before.scroll.px)}px／jade-rs ${((s1[0] - s0[0]) * 28.8 + s1[1] - s0[1]).toFixed(0)}px（行の高さ 28.8 で換算）`);

  // ---------- 3. ドラッグで下の端に置いたままの自動スクロール ----------
  await Promise.all([cm.load(long), rs.load(long)]);
  const c0 = await cm.at(0);
  const cs0 = (await cm.cm.state()).scroll.px;
  await cm.cm.mouse('mousePressed', c0.x, c0.y);
  await cm.cm.mouse('mouseMoved', c0.x, cm.h - 2, { buttons: 1 });
  await sleep(1000);
  const cs1 = (await cm.cm.state()).scroll.px;
  await cm.cm.mouse('mouseReleased', c0.x, cm.h - 2);
  const r0 = await rs.at(0);
  // jade-rs は、スクロールの位置の論理ピクセル（状態の editing.scroll_px）で測る（行の数に行の高さを掛けると、題の行などの高さの違いでずれる）
  // 本文の一覧の見える所の下の端から 2px 内側（窓の下の端は、一覧の下の端より下にある）
  const rsEdge = (await rs.app.state()).editing.viewport_y[1] - 2;
  await rs.app.mouse('down', r0.x, r0.y);
  await rs.app.mouse('move', r0.x, rsEdge);
  const rsA = (await rs.app.state()).editing.scroll_px;
  await sleep(1000);
  const rsB = (await rs.app.state()).editing.scroll_px;
  await rs.app.mouse('up', r0.x, rsEdge);
  out.push(`ドラッグで下の端に 1 秒置く: CodeMirror ${Math.round(cs1 - cs0)}px 流れた／jade-rs ${Math.round(rsB - rsA)}px 流れた`);
} finally {
  await Promise.allSettled([cm.close(), rs.close()]);
}
console.log(out.join('\n'));
