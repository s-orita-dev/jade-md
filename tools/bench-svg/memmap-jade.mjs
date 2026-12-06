// 描いて捨てた後に Private に残る分（R128）の持ち主を分ける。機能 alloc-count で作った版（数えるアロケータと mem_map）で回す:
//   cargo build --release -p jade-gpui --features alloc-count
//   node tools/bench-svg/memmap-jade.mjs [lightbox|tabs]   （JADE_E2E_EXE で別の場所の版）
// 操作の前と後で、このプロセスの使っている私用の領域（割り当ての元の番地ごと）を比べ、増えた物を、プロセスのヒープの
// 領域の中か（どのヒープか）・スレッドのスタックか（見張りのページを含む）・ヒープの外で直に取った物か、に分けて出す
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { App, processMemory } from '../e2e/lib.mjs';
import { png, sleep } from '../bench-image-lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const mode = process.argv[2] ?? 'lightbox';
const hex = (s) => BigInt('0x' + s);

async function snap(app) {
  const m = await app.area('image-paint', 'mem_map');
  if (!m) throw new Error('mem_map がありません（機能 alloc-count で作った版で回す）');
  return m;
}

// 割り当ての元の番地 → { kb, guard, owner }
function classify(m) {
  const heaps = m.heaps.map((h, i) => ({ i, handle: h.handle, ranges: h.ranges.map(([a, b]) => [hex(a), hex(b)]) }));
  const out = new Map();
  for (const [base, kb, guard] of m.blocks) {
    const b = hex(base);
    const heap = heaps.find((h) => h.ranges.some(([a, e]) => b >= a && b < e));
    const owner = guard ? 'スタック' : heap ? `ヒープ${heap.i}（${heap.handle}）` : '直に取った物';
    out.set(base, { kb, guard, owner });
  }
  return out;
}

function diff(before, after, label, priv) {
  const a = classify(before);
  const b = classify(after);
  const grown = [];
  for (const [base, x] of b) {
    const d = x.kb - (a.get(base)?.kb ?? 0);
    if (d > 0) grown.push({ base, d, owner: x.owner, total: x.kb });
  }
  for (const [base, x] of a) if (!b.has(base)) grown.push({ base, d: -x.kb, owner: x.owner + '（消えた）', total: 0 });
  const byOwner = new Map();
  for (const g of grown) {
    const k = g.owner.replace(/（.*/, '');
    byOwner.set(k, (byOwner.get(k) ?? 0) + g.d);
  }
  const mb = (kb) => Math.round(kb / 1024);
  console.log(`\n== ${label}（Private の増え +${priv} MB）`);
  console.log('持ち主ごとの増え: ' + [...byOwner].map(([k, v]) => `${k} ${mb(v)} MB`).join('・'));
  grown.sort((x, y) => Math.abs(y.d) - Math.abs(x.d));
  for (const g of grown.slice(0, 12)) console.log(`  ${g.base.padStart(12)} ${String(mb(g.d)).padStart(5)} MB（今 ${mb(g.total)} MB）${g.owner}`);
  const hs = after.heaps.map((h, i) => `ヒープ${i} ${mb(h.committed_kb)} MB`).join('・');
  console.log('ヒープの使っている分（後）: ' + hs);
}

if (mode === 'lightbox') {
  const n = 5;
  const files = { '本文.md': '写真\n\n' + Array.from({ length: n }, (_, i) => `![写真](写真/p${i}.png)\n\n段落\n`).join('\n') };
  for (let i = 0; i < n; i++) files[`写真/p${i}.png`] = png(80 + i, 4000, 3000);
  const app = await App.launch({ files });
  try {
    await app.openMemo('本文');
    for (let k = 0; k < 10; k++) { await app.scroll('#pane-l', 600); await sleep(200); }
    for (let k = 0; k < 10; k++) await app.scroll('#pane-l', -600);
    await sleep(3000);
    const p0 = processMemory(app.proc.pid).priv;
    const before = await snap(app);
    const doc = await app.doc();
    for (let i = 0; i < n; i++) {
      const id = `#image-${Buffer.byteLength(doc.slice(0, doc.indexOf(`![写真](写真/p${i}.png)`)))}`;
      for (let k = 0; k < 10; k++) await app.scroll('#pane-l', -600);
      for (let k = 0; k < 40 && !(await app.shown(id)); k++) { await app.scroll('#pane-l', 300); await sleep(100); }
      await app.click(id, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab);
      await sleep(1500);
      await app.key('Escape');
      await app.waitFor((s) => !s.viewer.view);
      await sleep(1000);
    }
    await sleep(3000);
    const after = await snap(app);
    const s = await app.state();
    diff(before, after, `拡大表示で 4000×3000 を ${n} 枚開いて閉じた後。Rust の持ち ${s.rust_heap?.join('/')} MB`, processMemory(app.proc.pid).priv - p0);
  } finally {
    await app.close();
  }
} else {
  const svgs = ['puml-9680x1820', 'puml-19280x940', 'puml-2686x2225', 'puml-2779x2832', 'puml-1013x5825'];
  const files = { '文字.md': '文字\n' };
  for (let i = 0; i < 10; i++) files[`図/f${i}.svg`] = readFileSync(join(HERE, 'samples', `${svgs[i % 5]}.svg`));
  const app = await App.launch({ files, prefs: { treeExts: 'svg png' } });
  try {
    await app.openMemo('文字');
    await sleep(2000);
    const p0 = processMemory(app.proc.pid).priv;
    const before = await snap(app);
    for (let i = 0; i < 10; i++) {
      await app.click(`row:file:vault/図/f${i}.svg`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view?.path?.endsWith(`f${i}.svg`));
      await sleep(800);
    }
    await sleep(20000);
    const after = await snap(app);
    const s = await app.state();
    diff(before, after, `SVG の画像のタブ 10 を開いて 20 秒置いた後。Rust の持ち ${s.rust_heap?.join('/')} MB`, processMemory(app.proc.pid).priv - p0);
  } finally {
    await app.close();
  }
}
process.exit(0);
